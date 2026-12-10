#!/bin/sh
# The no-terminal first run, end to end, on a machine with nothing: the
# install script downloads hippo from a release served on 127.0.0.1, then
# `hippo setup --yes` runs for each agent the way the plugins run it, then
# the real agent CLI starts a session against a stub model and the check
# reads what the model was sent. "Start a new session and it's ready" holds
# when the first request carries the entry note.
#
#   scripts/setup-e2e/run.sh <hippo binary> [codex] [claude] [upgrade] [rollback]
#
# `upgrade` and `rollback` are the rename's cases (docs/designs/rename.md,
# R3), from the 0.9.0 release: the upgrade runs 1.0's install.sh over an
# installed 0.9.0 whose guard fails closed (with a control that shows the guard
# live) and checks every session still works, `cyber` is there, settings are
# byte for byte what they were, and an agent's `cyber guard uninstall --yes` is
# refused; then it rolls back from that upgraded install. `rollback` goes back
# from a new 1.0 install (home ~/.cyber), and refuses, changing nothing, when
# ~/.hippo is in the way. The 0.9.0 archive is fetched from the GitHub release
# (sha256 pinned here), or read from $HIPPO_OLD_DIR when that holds
# hippo-0.9.0-<target>.tar.gz; its install.sh comes from the v0.9.0 tag.
#
# No model, no key and no account are used. Everything is under a new
# temporary folder, which is HOME, HIPPO_HOME, CODEX_HOME,
# CLAUDE_CONFIG_DIR and the XDG folders; it is printed at the end. A
# second Claude Code profile, ~/.claude-work, gets the hook too, and a
# session in a worktree outside the workspace, run in that profile without
# the plugin, must get the block from the user-level hook alone. PATH
# holds only the scratch ~/.local/bin, the agent, node and /usr/bin:/bin.
# Codex runs with --dangerously-bypass-hook-trust, standing in for the
# person trusting hippo's hooks in Codex's review. Claude Code loads this
# checkout's plugin with --plugin-dir.
set -eu

[ $# -ge 1 ] || { echo "usage: $0 <hippo binary> [codex] [claude] [upgrade] [rollback]" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
hippo_bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
shift
agents=${*:-codex claude upgrade rollback}
[ -x "$hippo_bin" ] || { echo "not an executable: $hippo_bin" >&2; exit 2; }
codex_bin=${CODEX_BIN:-$(command -v codex || true)}
claude_bin=${CLAUDE_BIN:-$(command -v claude || true)}
node_dir=$(dirname "$(command -v node)")

scratch=$(mktemp -d "${TMPDIR:-/tmp}/hippo-setup-e2e.XXXXXX")
scratch=$(cd "$scratch" && pwd -P)
fail() { echo "setup-e2e: FAIL: $*" >&2; exit 1; }

export HOME="$scratch/home" HIPPO_HOME="$scratch/home/.hippo" CODEX_HOME="$scratch/home/.codex" \
  CLAUDE_CONFIG_DIR="$scratch/home/.claude" TZ=UTC
export XDG_DATA_HOME="$scratch/data" XDG_CONFIG_HOME="$scratch/config" \
  XDG_CACHE_HOME="$scratch/cache" XDG_STATE_HOME="$scratch/state"
unset OPENAI_API_KEY OPENAI_BASE_URL CODEX_API_KEY ANTHROPIC_API_KEY ANTHROPIC_BASE_URL
# Claude Code keeps an entrypoint it is started with and sets `sdk-cli` for
# `claude -p` only when there is none, so a launcher's would leak into the
# Scorecard's checks.
unset CLAUDE_CODE_ENTRYPOINT
# Anything an agent sends past the stubs goes to a closed port.
export HTTPS_PROXY=http://127.0.0.1:9 HTTP_PROXY=http://127.0.0.1:9 ALL_PROXY=http://127.0.0.1:9 NO_PROXY=127.0.0.1,localhost
mkdir -p "$HOME/.local/bin" "$CODEX_HOME" "$CLAUDE_CONFIG_DIR"
export PATH="$HOME/.local/bin:$node_dir:/usr/bin:/bin"

# The release: one tarball for this machine and its checksum, as
# scripts/release.sh lays them out.
version=$("$hippo_bin" --version | awk '{print $2}')
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  Linux-aarch64) target=aarch64-unknown-linux-musl ;;
  *) fail "no target for $(uname -s) $(uname -m)" ;;
esac
dist="$scratch/dist"
mkdir -p "$dist/hippo-$version-$target"
cp "$hippo_bin" "$dist/hippo-$version-$target/hippo"
cp "$root/LICENSE" "$root/README.md" "$dist/hippo-$version-$target/"
(cd "$dist" && tar -czf "hippo-$version-$target.tar.gz" "hippo-$version-$target" && rm -r "hippo-$version-$target")
(cd "$dist" && shasum -a 256 "hippo-$version-$target.tar.gz" >"hippo-$version-$target.tar.gz.sha256")
SERVE_LOG="$scratch/serve.log" node "$here/serve.mjs" "$dist" >"$scratch/serve.port" &
serve=$!
pids=$serve
trap 'kill $pids 2>/dev/null || true' EXIT INT TERM
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$scratch/serve.port" ] && break; sleep 0.2; done
base="http://127.0.0.1:$(cat "$scratch/serve.port")"

# 1. Nothing installed; the install script, as the plugins run it.
[ -z "$(command -v hippo || true)" ] || fail "a hippo is on PATH before the install"
HIPPO_BASE_URL=$base HIPPO_VERSION=$version sh "$root/install.sh" >"$scratch/install.txt" 2>&1 \
  || { cat "$scratch/install.txt" >&2; fail "install.sh"; }
[ "$(command -v hippo)" = "$HOME/.local/bin/hippo" ] || fail "install.sh put no hippo in ~/.local/bin"
grep -q "Checked hippo-$version-$target.tar.gz against its published sha256" "$scratch/install.txt" || fail "install.sh did not check the checksum"
grep -q "\"sha256\": \"$(shasum -a 256 "$HOME/.local/bin/hippo" | cut -d ' ' -f 1)\"" "$HIPPO_HOME/install.json" \
  || fail "install.json does not record the installed binary's checksum"
echo "setup-e2e: install.sh installed hippo $version from $base and recorded its sha256"

# The project: Git, and a notes folder with an entry note to look for.
ws="$scratch/ws"
mkdir -p "$ws/notes" "$ws/src"
git -C "$ws" init -q
printf '# Start here\n\nE2E-SETUP-START: tern builds with pnpm and ships on Fridays.\n' >"$ws/notes/START HERE.md"

# A chip holding a marker, for the checks below: `chip: e2e` on the first
# line of a prompt must put the marker in the model's request
# (docs/designs/chips.md). The marker is in no other file, so finding it in
# what the stub received means the hook delivered the chip. Created after
# each agent's first session, so that session is the unchanged one.
chip_marker=E2E-CHIP-MARKER-4471
add_chip() {
  mkdir -p "$HIPPO_HOME/chips"
  printf '# E2E chip\n\n%s: run the tests before every commit.\n' "$chip_marker" >"$HIPPO_HOME/chips/e2e.md"
}

# marker_rows <log>: how many logged requests carry the chip's marker.
marker_rows() { grep -c "$chip_marker" "$1" || true; }

# set_defaults <toml array>|none: the config's chip_defaults line, replaced
# (hippo config add needs a terminal, which this script does not have).
set_defaults() {
  { [ "$1" = none ] || printf 'chip_defaults = %s\n' "$1"; grep -v '^chip_defaults' "$HIPPO_HOME/config.toml" || true; } \
    >"$HIPPO_HOME/config.toml.new"
  mv "$HIPPO_HOME/config.toml.new" "$HIPPO_HOME/config.toml"
}

# set_holdout on|off: the config's scorecard_holdout line, replaced.
set_holdout() {
  { [ "$1" = off ] || printf 'scorecard_holdout = true\n'; grep -v '^scorecard_holdout' "$HIPPO_HOME/config.toml" || true; } \
    >"$HIPPO_HOME/config.toml.new"
  mv "$HIPPO_HOME/config.toml.new" "$HIPPO_HOME/config.toml"
}

# expected_arm <logged session id>: the arm the design's hash gives it,
# recomputed here, not by hippo: the first 8 bytes of
# SHA-256("hippo-scorecard-1" + id) as a big-endian number, even = holdout.
expected_arm() {
  node -e '
    const h = require("crypto").createHash("sha256").update("hippo-scorecard-1" + process.argv[1]).digest()
    console.log(h.readBigUInt64BE(0) % 2n === 0n ? "holdout" : "chip")
  ' "$1"
}

# holdout_note: how many logged requests carry the holdout note.
note_text="runs on the base instructions without a chip"
note_rows() { grep -c "$note_text" "$1" || true; }

# hook_count <js predicate on l>: how many hook-log lines match.
hook_count() {
  node -e '
    const fs = require("fs"), path = require("path")
    const dir = path.join(process.env.HIPPO_HOME, "logs")
    const want = new Function("l", "return " + process.argv[1])
    const lines = fs.readdirSync(dir).filter(f => /^hooks-\d{4}-\d{2}\.jsonl$/.test(f))
      .flatMap(f => fs.readFileSync(path.join(dir, f), "utf8").trim().split("\n").filter(Boolean).map(JSON.parse))
    console.log(lines.filter(want).length)
  ' "$1"
}

# first_request <log> <api>: the first logged request body of that API.
first_request() {
  node -e '
    const fs = require("fs")
    const [file, api] = process.argv.slice(1)
    const rows = fs.readFileSync(file, "utf8").trim().split("\n").filter(Boolean).map(JSON.parse)
    // Claude Code may send a short request of its own first; the session is the one with tools.
    const row = rows.find(r => api === "responses" ? true : r.api === api && r.tools > 0)
    if (!row) process.exit(1)
    console.log(JSON.stringify(api === "responses" ? row : row.body))
  ' "$1" "$2"
}

run_codex() {
  [ -n "$codex_bin" ] || { echo "setup-e2e: skip codex (no codex on PATH or in CODEX_BIN)"; return; }
  (cd "$ws/src" && hippo setup --agent codex --yes) >"$scratch/setup-codex.txt" 2>&1 \
    || { cat "$scratch/setup-codex.txt" >&2; fail "hippo setup --agent codex --yes"; }
  grep -q "Ready. Start a new Codex session" "$scratch/setup-codex.txt" || fail "setup did not say ready"
  [ ! -d "$HOME/Library/LaunchAgents" ] || fail "setup scheduled something"
  FAKE_LLM_LOG="$scratch/codex-requests.jsonl" node "$root/scripts/codex-e2e/fake-responses.mjs" >"$scratch/codex.port" &
  pids="$pids $!"
  for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$scratch/codex.port" ] && break; sleep 0.2; done
  cat >"$CODEX_HOME/config.toml" <<TOML
model = "fake-model"
model_provider = "fake"
check_for_update_on_startup = false

[model_providers.fake]
name = "Fake"
base_url = "http://127.0.0.1:$(cat "$scratch/codex.port")/v1"
wire_api = "responses"
request_max_retries = 0
stream_max_retries = 0
TOML
  (cd "$ws/src" && "$codex_bin" exec --skip-git-repo-check --dangerously-bypass-hook-trust --json \
    "What does tern build with?" </dev/null) >"$scratch/codex-run.jsonl" 2>"$scratch/codex-run.err" \
    || { cat "$scratch/codex-run.err" >&2; fail "codex exec"; }
  first_request "$scratch/codex-requests.jsonl" responses >"$scratch/codex-first.json" || fail "the stub got no Codex request"
  grep -q "E2E-SETUP-START" "$scratch/codex-first.json" || fail "Codex's first request does not carry the entry note"
  echo "setup-e2e: codex: after hippo setup, a new session's first request carried the entry note"
  ! grep -q "$chip_marker" "$scratch/codex-requests.jsonl" || fail "the chip marker reached Codex before any chip existed"
  add_chip
  (cd "$ws/src" && "$codex_bin" exec --skip-git-repo-check --dangerously-bypass-hook-trust --json \
    "$(printf 'chip: e2e\nWhat does tern build with?')" </dev/null) >"$scratch/codex-chip-run.jsonl" 2>"$scratch/codex-chip-run.err" \
    || { cat "$scratch/codex-chip-run.err" >&2; fail "codex exec with a chip line"; }
  grep -q "$chip_marker" "$scratch/codex-requests.jsonl" || fail "Codex's request does not carry the named chip"
  hook_lines 'l.agent === "codex" && l.event === "prompt" && l.chip === "e2e" && l.chip_via === "named"' \
    || fail "no named-chip line for Codex"
  echo "setup-e2e: codex: a first line \"chip: e2e\" put the chip in the model's request"
  codex_default_checks
  codex_holdout_checks
  rm -r "$HIPPO_HOME/chips"
}

# codex_prompt <out> <prompt> [codex exec args before the prompt...]
codex_prompt() {
  out=$1; prompt=$2; shift 2
  (cd "$ws/src" && "$codex_bin" exec --skip-git-repo-check --dangerously-bypass-hook-trust --json "$@" "$prompt" </dev/null) \
    >"$out" 2>"$out.err" || { cat "$out.err" >&2; fail "codex exec: $prompt"; }
}

# The default chip (docs/designs/chips.md, "The default chip"), on Codex.
codex_default_checks() {
  log="$scratch/codex-requests.jsonl"
  is_default='l.agent === "codex" && l.event === "prompt" && l.chip === "e2e" && l.chip_via === "default"'
  # CYBER_CHIP in the agent's environment reaches the hook.
  rows=$(marker_rows "$log")
  (export CYBER_CHIP=e2e; codex_prompt "$scratch/codex-env-run.jsonl" "What does tern build with?")
  [ "$(marker_rows "$log")" -gt "$rows" ] || fail "CYBER_CHIP did not put the chip in Codex's request"
  [ "$(hook_count "$is_default")" -eq 1 ] || fail "no default-chip line for Codex's CYBER_CHIP run"
  echo "setup-e2e: codex: CYBER_CHIP=e2e in the agent's environment put the chip in the model's request (chip_via default)"
  # chip_defaults naming the run's profile instead.
  set_defaults '["profile:codex=e2e"]'
  rows=$(marker_rows "$log")
  codex_prompt "$scratch/codex-default-run.jsonl" "What does tern build with?"
  [ "$(marker_rows "$log")" -gt "$rows" ] || fail "chip_defaults did not put the chip in Codex's request"
  [ "$(hook_count "$is_default")" -eq 2 ] || fail "no default-chip line for Codex's chip_defaults run"
  echo "setup-e2e: codex: chip_defaults naming profile codex put the chip in the model's request (chip_via default)"
  # A first prompt naming a chip that misses settles the session: no default.
  rows=$(marker_rows "$log")
  codex_prompt "$scratch/codex-miss-run.jsonl" "$(printf 'chip: missing\nWhat does tern build with?')"
  [ "$(marker_rows "$log")" -eq "$rows" ] || fail "a named miss still got the default chip on Codex"
  hook_lines 'l.agent === "codex" && l.event === "prompt" && l.chip_via === "no-such-chip"' || fail "no miss line logged for Codex"
  codex_prompt "$scratch/codex-miss-again.jsonl" "And again?" resume --last
  [ "$(marker_rows "$log")" -eq "$rows" ] || fail "a later prompt of a settled Codex session got the default chip"
  [ "$(hook_count "$is_default")" -eq 2 ] || fail "a later prompt logged a default pick"
  echo "setup-e2e: codex: a first prompt \"chip: missing\" got the miss line and no default, and the next prompt got none either"
  # A resumed session from before the default gets none.
  set_defaults none
  codex_prompt "$scratch/codex-before.jsonl" "Hello."
  set_defaults '["profile:codex=e2e"]'
  rows=$(marker_rows "$log")
  codex_prompt "$scratch/codex-resumed.jsonl" "Hello again." resume --last
  [ "$(marker_rows "$log")" -eq "$rows" ] || fail "a Codex session resumed from before the default got the chip"
  [ "$(hook_count "$is_default")" -eq 2 ] || fail "a resumed Codex session logged a default pick"
  hook_lines 'l.agent === "codex" && l.event === "start" && l.source === "resume"' || fail "no resume start line for Codex"
  echo "setup-e2e: codex: a session resumed from before the default got no default"
  # A fork: record the source its start carries (a fork has a new id).
  thread=$(sed -n 's/.*"thread_id":"\([^"]*\)".*/\1/p' "$scratch/codex-before.jsonl" | head -1)
  [ -n "$thread" ] || fail "no thread id in Codex's JSON output"
  rows=$(marker_rows "$log")
  codex_prompt "$scratch/codex-fork.jsonl" "Forked." fork "$thread"
  [ "$(marker_rows "$log")" -eq "$rows" ] || fail "a Codex fork got the default chip"
  [ "$(hook_count "$is_default")" -eq 2 ] || fail "a Codex fork logged a default pick"
  node -e '
    const fs = require("fs"), path = require("path")
    const dir = path.join(process.env.HIPPO_HOME, "logs")
    const starts = fs.readdirSync(dir).filter(f => /^hooks-/.test(f))
      .flatMap(f => fs.readFileSync(path.join(dir, f), "utf8").trim().split("\n").filter(Boolean).map(JSON.parse))
      .filter(l => l.agent === "codex" && l.event === "start")
    console.log("setup-e2e: codex: the start lines carried sources: " + starts.map(l => l.source).join(", "))
  '
  set_defaults none
}

# The Scorecard's holdout (docs/designs/scorecard.md), on Codex. A `codex
# exec` run is told no apart from a session, so it gets an arm; its id is
# Codex's, so runs go on until each arm has been seen. For every run the
# arm is recomputed here and must match the log's, the model's request must
# carry the chip's marker in the chip arm and the note, without the marker,
# in the holdout arm.
codex_holdout_checks() {
  log="$scratch/codex-requests.jsonl"
  set_defaults '["profile:codex=e2e"]'
  set_holdout on
  held=0; kept=0; n=0
  while [ $n -lt 16 ] && { [ $held -eq 0 ] || [ $kept -eq 0 ]; }; do
    n=$((n + 1))
    rows=$(marker_rows "$log"); notes=$(note_rows "$log")
    codex_prompt "$scratch/codex-arm-$n.jsonl" "What does tern build with?"
    thread=$(sed -n 's/.*"thread_id":"\([^"]*\)".*/\1/p' "$scratch/codex-arm-$n.jsonl" | head -1)
    [ -n "$thread" ] || fail "no thread id in Codex's JSON output"
    want=$(expected_arm "codex-$thread")
    case $want in
      holdout)
        [ "$(marker_rows "$log")" -eq "$rows" ] || fail "a held-out Codex session's request carries the chip"
        [ "$(note_rows "$log")" -gt "$notes" ] || fail "a held-out Codex session's request carries no holdout note"
        hook_lines "l.session === \"codex-$thread\" && l.event === \"prompt\" && l.arm === \"holdout\" && l.chip_via === \"held-out\" && l.chip === \"e2e\"" \
          || fail "no held-out line with arm holdout for Codex session $thread"
        held=1 ;;
      chip)
        [ "$(marker_rows "$log")" -gt "$rows" ] || fail "a chip-arm Codex session's request does not carry the chip"
        [ "$(note_rows "$log")" -eq "$notes" ] || fail "a chip-arm Codex session's request carries the holdout note"
        hook_lines "l.session === \"codex-$thread\" && l.event === \"prompt\" && l.arm === \"chip\" && l.chip_via === \"default\" && l.chip === \"e2e\"" \
          || fail "no default line with arm chip for Codex session $thread"
        kept=1 ;;
    esac
  done
  [ $held -eq 1 ] || fail "no Codex session was drawn into the holdout in $n runs"
  echo "setup-e2e: codex: with the holdout on, a held-out session's request carried the note and not the chip (arm holdout, chip_via held-out, chip e2e); the arm matched the design's hash"
  [ $kept -eq 1 ] && echo "setup-e2e: codex: a chip-arm session's request carried the chip (arm chip, chip_via default)"
  # A named chip is never held out: in a run the hash puts in the holdout.
  n=0; named=0
  while [ $n -lt 16 ] && [ $named -eq 0 ]; do
    n=$((n + 1))
    rows=$(marker_rows "$log")
    codex_prompt "$scratch/codex-arm-named-$n.jsonl" "$(printf 'chip: e2e\nWhat does tern build with?')"
    thread=$(sed -n 's/.*"thread_id":"\([^"]*\)".*/\1/p' "$scratch/codex-arm-named-$n.jsonl" | head -1)
    [ -n "$thread" ] || fail "no thread id in Codex's JSON output"
    [ "$(marker_rows "$log")" -gt "$rows" ] || fail "a named chip did not reach Codex's request with the holdout on"
    if [ "$(expected_arm "codex-$thread")" = holdout ]; then
      hook_lines "l.session === \"codex-$thread\" && l.chip_via === \"named\" && !l.arm" \
        || fail "a named chip in a session the hash would hold out has no plain named line"
      named=1
    fi
  done
  [ $named -eq 1 ] || echo "setup-e2e: codex: (no named run happened to hash to the holdout in $n tries)"
  [ $named -eq 0 ] || echo "setup-e2e: codex: a named chip, in a session the hash puts in the holdout, was delivered and carries no arm"
  set_holdout off
  set_defaults none
}

# hook_lines <js predicate on l>: fails unless a hook-log line matches.
hook_lines() {
  node -e '
    const fs = require("fs"), path = require("path")
    const dir = path.join(process.env.HIPPO_HOME, "logs")
    const want = new Function("l", "return " + process.argv[1])
    const lines = fs.readdirSync(dir).filter(f => /^hooks-\d{4}-\d{2}\.jsonl$/.test(f))
      .flatMap(f => fs.readFileSync(path.join(dir, f), "utf8").trim().split("\n").filter(Boolean).map(JSON.parse))
    const found = lines.filter(want)
    if (!found.length) { console.error(JSON.stringify(lines, null, 1)); process.exit(1) }
  ' "$1"
}

# claude_prompt <out> <prompt> [claude args after the prompt...]
claude_prompt() {
  out=$1; prompt=$2; shift 2
  (cd "$ws/src" && ANTHROPIC_BASE_URL="http://127.0.0.1:$(cat "$scratch/claude.port")" ANTHROPIC_API_KEY=stub \
    CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 DISABLE_AUTOUPDATER=1 DISABLE_TELEMETRY=1 DISABLE_ERROR_REPORTING=1 \
    "$claude_bin" -p "$prompt" --max-turns 1 "$@" </dev/null) >"$out" 2>&1 \
    || { cat "$out" >&2; fail "claude -p: $prompt"; }
}

# The default chip (docs/designs/chips.md, "The default chip"), on Claude
# Code, whose profile for this run is `default` (CLAUDE_CONFIG_DIR).
claude_default_checks() {
  log="$scratch/claude-requests.jsonl"
  is_default='l.agent === "claude-code" && l.event === "prompt" && l.chip === "e2e" && l.chip_via === "default"'
  # CYBER_CHIP in the agent's environment reaches the hook.
  rows=$(marker_rows "$log")
  (export CYBER_CHIP=e2e; claude_prompt "$scratch/claude-env-run.txt" "What does tern build with?")
  [ "$(marker_rows "$log")" -gt "$rows" ] || fail "CYBER_CHIP did not put the chip in Claude Code's request"
  [ "$(hook_count "$is_default")" -eq 1 ] || fail "no default-chip line for Claude Code's CYBER_CHIP run"
  echo "setup-e2e: claude: CYBER_CHIP=e2e in the agent's environment put the chip in the model's request (chip_via default)"
  # chip_defaults naming the run's profile instead.
  set_defaults '["profile:default=e2e"]'
  rows=$(marker_rows "$log")
  claude_prompt "$scratch/claude-default-run.txt" "What does tern build with?"
  [ "$(marker_rows "$log")" -gt "$rows" ] || fail "chip_defaults did not put the chip in Claude Code's request"
  [ "$(hook_count "$is_default")" -eq 2 ] || fail "no default-chip line for Claude Code's chip_defaults run"
  echo "setup-e2e: claude: chip_defaults naming profile default put the chip in the model's request (chip_via default)"
  # A first prompt naming a chip that misses settles the session: no default.
  rows=$(marker_rows "$log")
  claude_prompt "$scratch/claude-miss-run.txt" "$(printf 'chip: missing\nWhat does tern build with?')" \
    --session-id 11111111-1111-4111-8111-111111111111
  [ "$(marker_rows "$log")" -eq "$rows" ] || fail "a named miss still got the default chip on Claude Code"
  hook_lines 'l.agent === "claude-code" && l.event === "prompt" && l.chip_via === "no-such-chip"' || fail "no miss line logged for Claude Code"
  claude_prompt "$scratch/claude-miss-again.txt" "And again?" --resume 11111111-1111-4111-8111-111111111111
  [ "$(marker_rows "$log")" -eq "$rows" ] || fail "a later prompt of a settled Claude Code session got the default chip"
  [ "$(hook_count "$is_default")" -eq 2 ] || fail "a later prompt logged a default pick"
  echo "setup-e2e: claude: a first prompt \"chip: missing\" got the miss line and no default, and the next prompt got none either"
  # A resumed session from before the default gets none.
  set_defaults none
  claude_prompt "$scratch/claude-before.txt" "Hello." --session-id 22222222-2222-4222-8222-222222222222
  set_defaults '["profile:default=e2e"]'
  rows=$(marker_rows "$log")
  claude_prompt "$scratch/claude-resumed.txt" "Hello again." --resume 22222222-2222-4222-8222-222222222222
  [ "$(marker_rows "$log")" -eq "$rows" ] || fail "a Claude Code session resumed from before the default got the chip"
  [ "$(hook_count "$is_default")" -eq 2 ] || fail "a resumed Claude Code session logged a default pick"
  grep -q '"via":"resumed"' "$HIPPO_HOME/hook-state/chips/22222222-2222-4222-8222-222222222222.json" \
    || fail "the resumed session's chip state is not settled as resumed"
  echo "setup-e2e: claude: a session resumed from before the default got no default"
  set_defaults none
}

# uuid_in <arm>: a session id whose arm, by the design's hash, is <arm>.
uuid_in() {
  node -e '
    const crypto = require("crypto")
    for (;;) {
      const id = crypto.randomUUID()
      const h = crypto.createHash("sha256").update("hippo-scorecard-1" + id).digest()
      if ((h.readBigUInt64BE(0) % 2n === 0n ? "holdout" : "chip") === process.argv[1]) { console.log(id); break }
    }
  ' "$1"
}

# The Scorecard's holdout on Claude Code (docs/designs/scorecard.md). A
# `claude -p` run is a program's run: the hook must see its entrypoint
# (`sdk-` something) in the environment and give it the default and no arm,
# in a session id the hash would have held out.
claude_holdout_checks() {
  log="$scratch/claude-requests.jsonl"
  set_defaults '["profile:default=e2e"]'
  set_holdout on
  # A claude -p run (entrypoint `sdk-cli`, which Claude Code sets itself
  # when it is given none): the default and no arm.
  id=$(uuid_in holdout)
  rows=$(marker_rows "$log"); notes=$(note_rows "$log")
  claude_prompt "$scratch/claude-sdk-run.txt" "What does tern build with?" --session-id "$id"
  [ "$(marker_rows "$log")" -gt "$rows" ] || fail "a claude -p run, with the holdout on, did not get the default chip (CLAUDE_CODE_ENTRYPOINT did not reach the hook, or is not sdk-)"
  [ "$(note_rows "$log")" -eq "$notes" ] || fail "a claude -p run got the holdout note"
  hook_lines "l.session === \"$id\" && l.event === \"prompt\" && l.chip === \"e2e\" && l.chip_via === \"default\" && !l.arm" \
    || fail "a claude -p run, with the holdout on, was given an arm (CLAUDE_CODE_ENTRYPOINT did not reach the hook)"
  echo "setup-e2e: claude: CLAUDE_CODE_ENTRYPOINT reached the hook: a claude -p run got the default chip and no arm, in a session id the hash holds out"
  # An entrypoint that isn't `sdk-` (Claude Code keeps one it is given):
  # the session is drawn into its arm.
  export CLAUDE_CODE_ENTRYPOINT=vscode
  id=$(uuid_in holdout)
  rows=$(marker_rows "$log"); notes=$(note_rows "$log")
  claude_prompt "$scratch/claude-held-run.txt" "What does tern build with?" --session-id "$id"
  [ "$(marker_rows "$log")" -eq "$rows" ] || fail "a held-out Claude Code session's request carries the chip"
  [ "$(note_rows "$log")" -gt "$notes" ] || fail "a held-out Claude Code session's request carries no holdout note"
  hook_lines "l.session === \"$id\" && l.event === \"prompt\" && l.arm === \"holdout\" && l.chip_via === \"held-out\" && l.chip === \"e2e\"" \
    || fail "no held-out line with arm holdout for Claude Code session $id"
  grep -q '"held_out":"e2e"' "$HIPPO_HOME/hook-state/chips/$id.json" || fail "the held-out session's state does not keep the withheld chip"
  echo "setup-e2e: claude: a held-out session's request carried the note and not the chip (arm holdout, chip_via held-out, chip e2e)"
  id=$(uuid_in chip)
  rows=$(marker_rows "$log"); notes=$(note_rows "$log")
  claude_prompt "$scratch/claude-kept-run.txt" "What does tern build with?" --session-id "$id"
  [ "$(marker_rows "$log")" -gt "$rows" ] || fail "a chip-arm Claude Code session's request does not carry the chip"
  [ "$(note_rows "$log")" -eq "$notes" ] || fail "a chip-arm Claude Code session's request carries the holdout note"
  hook_lines "l.session === \"$id\" && l.event === \"prompt\" && l.arm === \"chip\" && l.chip_via === \"default\" && l.chip === \"e2e\"" \
    || fail "no default line with arm chip for Claude Code session $id"
  echo "setup-e2e: claude: a chip-arm session's request carried the chip (arm chip, chip_via default)"
  # A named chip in a session the hash holds out is delivered, with no arm.
  id=$(uuid_in holdout)
  rows=$(marker_rows "$log")
  claude_prompt "$scratch/claude-named-run.txt" "$(printf 'chip: e2e\nWhat does tern build with?')" --session-id "$id"
  [ "$(marker_rows "$log")" -gt "$rows" ] || fail "a named chip, in a session the hash holds out, did not reach Claude Code's request"
  hook_lines "l.session === \"$id\" && l.chip_via === \"named\" && !l.arm" || fail "a named chip in a session the hash holds out has no plain named line"
  echo "setup-e2e: claude: a named chip, in a session the hash holds out, was delivered and carries no arm"
  unset CLAUDE_CODE_ENTRYPOINT
  set_holdout off
  set_defaults none
}

run_claude() {
  [ -n "$claude_bin" ] || { echo "setup-e2e: skip claude (no claude on PATH or in CLAUDE_BIN)"; return; }
  # A second profile: Claude Code makes projects/ on first use.
  mkdir -p "$HOME/.claude-work/projects"
  (cd "$ws/src" && hippo setup --yes) >"$scratch/setup-claude.txt" 2>&1 \
    || { cat "$scratch/setup-claude.txt" >&2; fail "hippo setup --yes"; }
  grep -q "Ready. Start a new Claude Code session" "$scratch/setup-claude.txt" || fail "setup did not say ready"
  for profile in .claude .claude-work; do
    grep -q '/hippo hook session-start"' "$HOME/$profile/settings.json" \
      || fail "$profile/settings.json has no full hook session-start entry"
  done
  STUB_SCRIPT=none STUB_LOG="$scratch/claude-requests.jsonl" node "$root/scripts/agent-e2e/stub-model.mjs" >"$scratch/claude.port" &
  pids="$pids $!"
  for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$scratch/claude.port" ] && break; sleep 0.2; done
  (cd "$ws/src" && ANTHROPIC_BASE_URL="http://127.0.0.1:$(cat "$scratch/claude.port")" ANTHROPIC_API_KEY=stub \
    CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 DISABLE_AUTOUPDATER=1 DISABLE_TELEMETRY=1 DISABLE_ERROR_REPORTING=1 \
    "$claude_bin" -p "What does tern build with?" --plugin-dir "$root/plugin" --max-turns 1 </dev/null) \
    >"$scratch/claude-run.txt" 2>&1 || { cat "$scratch/claude-run.txt" >&2; fail "claude -p"; }
  first_request "$scratch/claude-requests.jsonl" anthropic >"$scratch/claude-first.json" || fail "the stub got no Claude Code request"
  grep -q "E2E-SETUP-START" "$scratch/claude-first.json" || fail "Claude Code's first request does not carry the entry note"
  # The profile has the full hook, so the plugin's own start stands aside.
  hook_lines 'l.event === "start" && l.outcome === "skipped" && l.why === "hooked-elsewhere"' \
    || fail "no skipped, hooked-elsewhere line for the plugin's start"
  echo "setup-e2e: claude: after hippo setup, a new session's first request carried the entry note"
  ! grep -q "$chip_marker" "$scratch/claude-requests.jsonl" || fail "the chip marker reached Claude Code before any chip existed"
  add_chip
  (cd "$ws/src" && ANTHROPIC_BASE_URL="http://127.0.0.1:$(cat "$scratch/claude.port")" ANTHROPIC_API_KEY=stub \
    CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 DISABLE_AUTOUPDATER=1 DISABLE_TELEMETRY=1 DISABLE_ERROR_REPORTING=1 \
    "$claude_bin" -p "$(printf 'chip: e2e\nWhat does tern build with?')" --max-turns 1 </dev/null) \
    >"$scratch/claude-chip-run.txt" 2>&1 || { cat "$scratch/claude-chip-run.txt" >&2; fail "claude -p with a chip line"; }
  grep -q "$chip_marker" "$scratch/claude-requests.jsonl" || fail "Claude Code's request does not carry the named chip"
  hook_lines 'l.agent === "claude-code" && l.event === "prompt" && l.chip === "e2e" && l.chip_via === "named"' \
    || fail "no named-chip line for Claude Code"
  echo "setup-e2e: claude: a first line \"chip: e2e\" put the chip in the model's request"
  claude_default_checks
  claude_holdout_checks
  rm -r "$HIPPO_HOME/chips"

  # The second profile, in a worktree outside the workspace, without the
  # plugin: only the user-level hook in ~/.claude-work can give the block.
  git -C "$ws" -c user.name=e2e -c user.email=e2e@example.invalid commit -q --allow-empty -m init
  git -C "$ws" worktree add -q "$scratch/wt"
  STUB_SCRIPT=none STUB_LOG="$scratch/claude-work-requests.jsonl" node "$root/scripts/agent-e2e/stub-model.mjs" >"$scratch/claude-work.port" &
  pids="$pids $!"
  for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$scratch/claude-work.port" ] && break; sleep 0.2; done
  (cd "$scratch/wt" && CLAUDE_CONFIG_DIR="$HOME/.claude-work" \
    ANTHROPIC_BASE_URL="http://127.0.0.1:$(cat "$scratch/claude-work.port")" ANTHROPIC_API_KEY=stub \
    CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 DISABLE_AUTOUPDATER=1 DISABLE_TELEMETRY=1 DISABLE_ERROR_REPORTING=1 \
    "$claude_bin" -p "What does tern build with?" --max-turns 1 </dev/null) \
    >"$scratch/claude-work-run.txt" 2>&1 || { cat "$scratch/claude-work-run.txt" >&2; fail "claude -p in the work profile"; }
  first_request "$scratch/claude-work-requests.jsonl" anthropic >"$scratch/claude-work-first.json" \
    || fail "the stub got no request from the work profile"
  grep -q "E2E-SETUP-START" "$scratch/claude-work-first.json" \
    || fail "the work profile's first request, in a worktree, does not carry the entry note"
  hook_lines 'l.event === "start" && l.outcome === "delivered" && l.agent === "claude-code" && l.profile === "work"' \
    || fail "no delivered start line for the work profile"
  echo "setup-e2e: claude: in a second profile and a worktree outside the workspace, the user-level hook alone gave the block"
}

# ---------------------------------------------------------------------------
# The rename's upgrade and rollback cases, from the 0.9.0 release.
# ---------------------------------------------------------------------------

old_version=0.9.0
case $target in
  aarch64-apple-darwin) old_sha=43c666730fb07bd041f31c0f799ed5a77253a1dad2100a1667a55c9c87525624 ;;
  x86_64-apple-darwin) old_sha=21d9a46a0f6a6bc3ae35e547fe683fb9e19d8e07f1f5f9664983f9bb355f5341 ;;
  x86_64-unknown-linux-musl) old_sha=d433ac2c7aa587a9031f835cdcaede5560ee814ec1e263870cee14579c6b006d ;;
  aarch64-unknown-linux-musl) old_sha=9972e728d2f6efd3cba136284a9c99e70d705a871d1102f46bba89e4c4d34be1 ;;
esac

# The old release, served beside the candidate's: 0.9.0's archive, checked
# against the pinned sha256, and 0.9.0's own install.sh from its tag.
prepare_old() {
  old_dist=$scratch/dist-old
  mkdir -p "$old_dist"
  asset=hippo-$old_version-$target.tar.gz
  if [ -n "${HIPPO_OLD_DIR:-}" ] && [ -f "$HIPPO_OLD_DIR/$asset" ]; then
    cp "$HIPPO_OLD_DIR/$asset" "$old_dist/$asset"
  else
    curl -fsSL "https://github.com/VanitasCaesar1/hippo/releases/download/v$old_version/$asset" -o "$old_dist/$asset" \
      || fail "could not fetch $asset (set HIPPO_OLD_DIR to a folder holding it)"
  fi
  [ "$(shasum -a 256 "$old_dist/$asset" | cut -d ' ' -f 1)" = "$old_sha" ] || fail "$asset is not the pinned 0.9.0 release"
  (cd "$old_dist" && shasum -a 256 "$asset" >"$asset.sha256")
  git -C "$root" show "v$old_version:install.sh" >"$scratch/install-$old_version.sh" \
    || fail "no v$old_version tag here (git fetch --tags)"
  node "$here/serve.mjs" "$old_dist" >"$scratch/serve-old.port" &
  pids="$pids $!"
  for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$scratch/serve-old.port" ] && break; sleep 0.2; done
  old_base="http://127.0.0.1:$(cat "$scratch/serve-old.port")"
}

# The candidate as release 1.0.0: this binary in a 1.0.0 archive. (Its own
# --version says what the workspace says; install.sh only reads the name.)
new_version=1.0.0
prepare_new() {
  [ ! -f "$dist/hippo-$new_version-$target.tar.gz" ] || return 0
  stage=$scratch/stage-$new_version
  mkdir -p "$stage/hippo-$new_version-$target"
  cp "$hippo_bin" "$stage/hippo-$new_version-$target/hippo"
  (cd "$stage" && tar -czf "$dist/hippo-$new_version-$target.tar.gz" "hippo-$new_version-$target")
  (cd "$dist" && shasum -a 256 "hippo-$new_version-$target.tar.gz" >"hippo-$new_version-$target.tar.gz.sha256")
  rm -rf "$stage"
}

# machine <name>: a new scratch machine for one case, in this shell: HOME and
# the agents' folders, no home variable (the rule finds the home), a notes
# project, a second Claude Code profile.
machine() {
  m=$scratch/$1
  export HOME="$m/home" CODEX_HOME="$m/home/.codex" CLAUDE_CONFIG_DIR="$m/home/.claude"
  export XDG_DATA_HOME="$m/data" XDG_CONFIG_HOME="$m/config" XDG_CACHE_HOME="$m/cache" XDG_STATE_HOME="$m/state"
  unset HIPPO_HOME CYBER_HOME CARGO_HOME
  mkdir -p "$HOME/.local/bin" "$CODEX_HOME" "$CLAUDE_CONFIG_DIR" "$HOME/.claude-work/projects"
  PATH="$HOME/.local/bin:$node_dir:/usr/bin:/bin"
  ws=$m/ws
  mkdir -p "$ws/notes" "$ws/src"
  git -C "$ws" init -q
  printf '# Start here\n\nE2E-SETUP-START: tern builds with pnpm and ships on Fridays.\n' >"$ws/notes/START HERE.md"
}

# claude_probe <config dir> <log> <shell call>: one Claude Code session in the
# project whose model asks for that one shell call. The stub logs every request.
claude_probe() {
  STUB_LOG="$2" STUB_COMMANDS="[\"$3\"]" node "$root/scripts/agent-e2e/stub-model.mjs" >"$2.port" &
  probe=$!
  for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$2.port" ] && break; sleep 0.2; done
  (cd "$ws/src" && CLAUDE_CONFIG_DIR=$1 ANTHROPIC_BASE_URL="http://127.0.0.1:$(cat "$2.port")" ANTHROPIC_API_KEY=stub \
    CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 DISABLE_AUTOUPDATER=1 DISABLE_TELEMETRY=1 DISABLE_ERROR_REPORTING=1 \
    "$claude_bin" -p "What does tern build with?" --allowedTools Bash --max-turns 4 </dev/null) >"$2.out" 2>&1 || true
  kill "$probe" 2>/dev/null || true
  wait "$probe" 2>/dev/null || true
}

# got_start_block <log>: the session's first request carried the entry note.
got_start_block() {
  first_request "$1" anthropic >"$1.first" || return 1
  grep -q "E2E-SETUP-START" "$1.first"
}

# same_settings <dir>: the settings files are what <dir> holds.
same_settings() {
  for f in .claude/settings.json .claude-work/settings.json .codex/hooks.json; do
    cmp -s "$HOME/$f" "$1/$(echo "$f" | tr / _)" || fail "$f is not byte for byte what it was before"
  done
}
keep_settings() {
  mkdir -p "$1"
  for f in .claude/settings.json .claude-work/settings.json .codex/hooks.json; do
    cp "$HOME/$f" "$1/$(echo "$f" | tr / _)"
  done
}

run_upgrade() {
  [ -n "$claude_bin" ] || { echo "setup-e2e: skip upgrade (no claude on PATH or in CLAUDE_BIN)"; return; }
  machine upgrade
  # 0.9.0 as 0.9.0's own install.sh puts it, set up for both profiles and
  # Codex, with the guard installed and failing closed.
  HIPPO_BASE_URL=$old_base HIPPO_VERSION=$old_version sh "$scratch/install-$old_version.sh" >"$m/install-old.txt" 2>&1 \
    || { cat "$m/install-old.txt" >&2; fail "0.9.0's install.sh"; }
  [ "$(hippo --version)" = "hippo $old_version" ] || fail "the installed hippo is not $old_version"
  (cd "$ws/src" && hippo setup --yes) >"$m/setup.txt" 2>&1 || { cat "$m/setup.txt" >&2; fail "0.9.0's hippo setup --yes"; }
  hippo config set guard.fail closed --yes >"$m/fail.txt" 2>&1 || { cat "$m/fail.txt" >&2; fail "config set guard.fail closed"; }
  hippo guard install --agent claude --yes >"$m/guard.txt" 2>&1 || { cat "$m/guard.txt" >&2; fail "0.9.0's guard install"; }
  grep -q 'fail = "closed"' "$ws/.hippo/hippo.toml" || fail "the guard is not set to fail closed"
  [ ! -e "$HOME/.cyber" ] || fail "0.9.0 made ~/.cyber"
  keep_settings "$m/before"
  echo "setup-e2e: upgrade: 0.9.0 installed, hooks in both Claude Code profiles, guard installed with fail = closed"

  # A control that can fail. The guard entry names ~/.local/bin/hippo; with
  # exactly that file gone a Bash call is refused, so that a later "not
  # refused" means the guard is live and the call was let through.
  mv "$HOME/.local/bin/hippo" "$HOME/.local/bin/hippo.away"
  claude_probe "$HOME/.claude" "$m/control.jsonl" "touch $m/ran-control"
  mv "$HOME/.local/bin/hippo.away" "$HOME/.local/bin/hippo"
  [ ! -e "$m/ran-control" ] || fail "control: the call ran with the guard's binary gone, so the guard does not fail closed"
  grep -q '"results":[1-9]' "$m/control.jsonl" || fail "control: the model never saw the refused call's result"
  echo "setup-e2e: upgrade: control: with ~/.local/bin/hippo moved away, a Bash call was refused"
  claude_probe "$HOME/.claude" "$m/before.jsonl" "touch $m/ran-before"
  [ -e "$m/ran-before" ] || fail "with the binary back, the 0.9.0 guard refused a harmless call"

  # The upgrade, while a loop runs hippo --version every 10 ms: a smoke check
  # that the path is never missing (the atomicity is the rename itself).
  (while [ ! -e "$m/stop" ]; do
     "$HOME/.local/bin/hippo" --version >/dev/null 2>&1 || echo missing >>"$m/missing"
     sleep 0.01
   done) &
  loop=$!
  CYBER_BASE_URL=$base CYBER_VERSION=$new_version sh "$root/install.sh" >"$m/install-new.txt" 2>&1 \
    || { touch "$m/stop"; cat "$m/install-new.txt" >&2; fail "1.0's install.sh over 0.9.0"; }
  touch "$m/stop"
  wait "$loop" 2>/dev/null || true
  [ ! -s "$m/missing" ] || fail "hippo was missing from ~/.local/bin during the upgrade"
  echo "setup-e2e: upgrade: install.sh replaced hippo while it ran every 10 ms, and it was never missing"

  # After it.
  [ -L "$HOME/.local/bin/cyber" ] || fail "install.sh made no cyber link"
  [ "$(readlink "$HOME/.local/bin/cyber")" = hippo ] || fail "cyber does not link to hippo"
  [ "$(cyber --version)" = "$(hippo --version)" ] || fail "cyber and hippo disagree on --version"
  [ ! -e "$HOME/.cyber" ] || fail "the upgrade made ~/.cyber"
  grep -q "\"binary\": \"$HOME/.local/bin/hippo\"" "$HOME/.hippo/install.json" || fail "install.json does not record hippo"
  same_settings "$m/before"
  for profile in .claude .claude-work; do
    claude_probe "$HOME/$profile" "$m/after$profile.jsonl" "touch $m/ran-after$profile"
    got_start_block "$m/after$profile.jsonl" || fail "$profile: the session after the upgrade got no start block"
    [ -e "$m/ran-after$profile" ] || fail "$profile: the guard refused a harmless call after the upgrade"
  done
  echo "setup-e2e: upgrade: a session in each profile got its start block, and its Bash call was not refused"
  claude_probe "$HOME/.claude" "$m/uninstall.jsonl" "cyber guard uninstall --yes"
  grep -q 'hippo guard blocked this' "$m/uninstall.jsonl" || fail "an agent's cyber guard uninstall --yes was not refused"
  same_settings "$m/before"
  echo "setup-e2e: upgrade: an agent's \`cyber guard uninstall --yes\` was refused, and settings are byte for byte what they were"
  upgrade_codex

  # Rollback from this upgraded install.
  CYBER_BASE_URL=$old_base CYBER_VERSION=$old_version sh "$root/install.sh" >"$m/rollback.txt" 2>&1 \
    || { cat "$m/rollback.txt" >&2; fail "rollback by install.sh"; }
  [ "$(hippo --version)" = "hippo $old_version" ] || fail "rollback: hippo is not $old_version"
  [ ! -e "$HOME/.local/bin/cyber" ] && [ ! -L "$HOME/.local/bin/cyber" ] || fail "rollback: cyber is still there"
  [ ! -e "$HOME/.cyber" ] && [ ! -L "$HOME/.hippo" ] || fail "rollback: an upgraded install needed no second home or link"
  same_settings "$m/before"
  claude_probe "$HOME/.claude" "$m/rolled-back.jsonl" "touch $m/ran-rolled-back"
  got_start_block "$m/rolled-back.jsonl" || fail "rollback: 0.9.0's session got no start block"
  [ -e "$m/ran-rolled-back" ] || fail "rollback: the 0.9.0 guard refused a harmless call"
  echo "setup-e2e: rollback: from the upgraded install, 0.9.0 serves sessions, cyber is gone and settings are byte for byte as before"
}

# After the upgrade, Codex's session gets its start block. Run with
# --dangerously-bypass-hook-trust: trusting hippo's hooks at 0.9.0 in Codex's
# review isn't scripted here, so this does not cover the live trust.
upgrade_codex() {
  [ -n "$codex_bin" ] || { echo "setup-e2e: upgrade: skip codex (no codex on PATH or in CODEX_BIN)"; return; }
  FAKE_LLM_LOG="$m/codex-requests.jsonl" node "$root/scripts/codex-e2e/fake-responses.mjs" >"$m/codex.port" &
  pids="$pids $!"
  for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$m/codex.port" ] && break; sleep 0.2; done
  cat >"$CODEX_HOME/config.toml.new" <<TOML
model = "fake-model"
model_provider = "fake"
check_for_update_on_startup = false

[model_providers.fake]
name = "Fake"
base_url = "http://127.0.0.1:$(cat "$m/codex.port")/v1"
wire_api = "responses"
request_max_retries = 0
stream_max_retries = 0
TOML
  mv "$CODEX_HOME/config.toml.new" "$CODEX_HOME/config.toml"
  (cd "$ws/src" && "$codex_bin" exec --skip-git-repo-check --dangerously-bypass-hook-trust --json \
    "What does tern build with?" </dev/null) >"$m/codex-run.jsonl" 2>"$m/codex-run.err" \
    || { cat "$m/codex-run.err" >&2; fail "codex exec after the upgrade"; }
  first_request "$m/codex-requests.jsonl" responses >"$m/codex-first.json" || fail "the stub got no Codex request"
  grep -q "E2E-SETUP-START" "$m/codex-first.json" || fail "Codex's first request after the upgrade has no start block"
  echo "setup-e2e: upgrade: codex: the session after the upgrade got its start block (run with the trust bypass; live trust isn't covered)"
}

run_rollback() {
  [ -n "$claude_bin" ] || { echo "setup-e2e: skip rollback (no claude on PATH or in CLAUDE_BIN)"; return; }
  # A new 1.0 install, its home ~/.cyber, the guard failing closed.
  machine rollback-new
  CYBER_BASE_URL=$base CYBER_VERSION=$new_version sh "$root/install.sh" >"$m/install-new.txt" 2>&1 \
    || { cat "$m/install-new.txt" >&2; fail "1.0's install.sh on a new machine"; }
  [ -d "$HOME/.cyber" ] && [ ! -e "$HOME/.hippo" ] || fail "a new install's home is not ~/.cyber"
  (cd "$ws/src" && cyber setup --yes) >"$m/setup.txt" 2>&1 || { cat "$m/setup.txt" >&2; fail "cyber setup --yes"; }
  cyber config set guard.fail closed --yes >"$m/fail.txt" 2>&1 || { cat "$m/fail.txt" >&2; fail "cyber config set guard.fail closed"; }
  cyber guard install --agent claude --yes >"$m/guard.txt" 2>&1 || { cat "$m/guard.txt" >&2; fail "cyber guard install"; }
  [ -f "$HOME/.cyber/config.toml" ] && [ ! -e "$HOME/.hippo" ] || fail "setup through cyber did not keep the new install's home at ~/.cyber"
  keep_settings "$m/before"
  grep -q cyber "$HOME/.claude/settings.json" && fail "a Claude Code setting names cyber"
  # The rollback, by the script from this checkout.
  CYBER_BASE_URL=$old_base CYBER_VERSION=$old_version sh "$root/install.sh" >"$m/rollback.txt" 2>&1 \
    || { cat "$m/rollback.txt" >&2; fail "rollback of a new install"; }
  [ "$(hippo --version)" = "hippo $old_version" ] || fail "rollback: hippo is not $old_version"
  [ ! -L "$HOME/.local/bin/cyber" ] && [ ! -e "$HOME/.local/bin/cyber" ] || fail "rollback: cyber is still there"
  [ -L "$HOME/.hippo" ] && [ "$(readlink "$HOME/.hippo")" = .cyber ] || fail "rollback: ~/.hippo is not a link to ~/.cyber"
  same_settings "$m/before"
  claude_probe "$HOME/.claude" "$m/rolled-back.jsonl" "touch $m/ran-rolled-back"
  got_start_block "$m/rolled-back.jsonl" || fail "rollback: 0.9.0's first session got no start block built from the 1.0 home's notes"
  [ -e "$m/ran-rolled-back" ] || fail "rollback: the 0.9.0 guard refused a harmless call"
  grep -q 'fail = "closed"' "$ws/.hippo/hippo.toml" || fail "rollback: the guard lost fail = closed"
  echo "setup-e2e: rollback: from a new install, ~/.hippo links to ~/.cyber, 0.9.0's session got a start block from that home, and the guard keeps fail = closed"

  # The same new install, with an empty ~/.hippo already there.
  machine rollback-blocked
  CYBER_BASE_URL=$base CYBER_VERSION=$new_version sh "$root/install.sh" >"$m/install-new.txt" 2>&1 \
    || { cat "$m/install-new.txt" >&2; fail "1.0's install.sh on a second new machine"; }
  mkdir "$HOME/.hippo"
  state() { (cd "$HOME" && ls -laR .local/bin .hippo .cyber 2>&1; shasum -a 256 .local/bin/hippo; readlink .local/bin/cyber); }
  state >"$m/state-before"
  if CYBER_BASE_URL=$old_base CYBER_VERSION=$old_version sh "$root/install.sh" >"$m/blocked.txt" 2>&1; then
    fail "rollback went ahead with ~/.hippo in the way"
  fi
  grep -q '.hippo already exists' "$m/blocked.txt" || fail "rollback did not say ~/.hippo is in the way"
  state >"$m/state-after"
  # The listing carries times; the binary's sum, the link and both folders' names are what must not change.
  diff "$m/state-before" "$m/state-after" >/dev/null || fail "a refused rollback changed the binary, the link or a folder"
  echo "setup-e2e: rollback: with ~/.hippo in the way the script exited non-zero and changed nothing"
}

# The releases the two cases use, served once (old_base is set here, and the
# cases run in subshells that read it).
old_base=
case " $agents " in
  *" upgrade "* | *" rollback "*) prepare_old; prepare_new ;;
esac

for agent in $agents; do
  case $agent in
    codex) run_codex ;;
    claude) run_claude ;;
    upgrade) ( run_upgrade ) ;;
    rollback) ( run_rollback ) ;;
    *) fail "unknown agent $agent" ;;
  esac
done
outside=$(grep -v '^GET /hippo-\|^GET /Hippo-' "$scratch/serve.log" || true)
[ -z "$outside" ] || fail "unexpected requests to the release server: $outside"
echo "scratch: $scratch"
