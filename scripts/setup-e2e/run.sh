#!/bin/sh
# The no-terminal first run, end to end, on a machine with nothing: the
# install script downloads cyber from a release served on 127.0.0.1, then
# `cyber setup --yes` runs for each agent the way the plugins run it, then
# the real agent CLI starts a session against a stub model and the check
# reads what the model was sent. "Start a new session and it's ready" holds
# when the first request carries the entry note.
#
#   scripts/setup-e2e/run.sh <cyber binary> [codex] [claude]
#
# No model, no key and no account are used. Everything is under a new
# temporary folder, which is HOME, CYBER_HOME, CODEX_HOME,
# CLAUDE_CONFIG_DIR and the XDG folders; it is printed at the end. A
# second Claude Code profile, ~/.claude-work, gets the hook too, and a
# session in a worktree outside the workspace, run in that profile without
# the plugin, must get the block from the user-level hook alone. PATH
# holds only the scratch ~/.local/bin, the agent, node and /usr/bin:/bin.
# Codex runs with --dangerously-bypass-hook-trust, standing in for the
# person trusting cyber's hooks in Codex's review. Claude Code loads this
# checkout's plugin with --plugin-dir.
set -eu

[ $# -ge 1 ] || { echo "usage: $0 <cyber binary> [codex] [claude]" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cyber_bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
shift
agents=${*:-codex claude}
[ -x "$cyber_bin" ] || { echo "not an executable: $cyber_bin" >&2; exit 2; }
codex_bin=${CODEX_BIN:-$(command -v codex || true)}
claude_bin=${CLAUDE_BIN:-$(command -v claude || true)}
node_dir=$(dirname "$(command -v node)")

scratch=$(mktemp -d "${TMPDIR:-/tmp}/cyber-setup-e2e.XXXXXX")
scratch=$(cd "$scratch" && pwd -P)
fail() { echo "setup-e2e: FAIL: $*" >&2; exit 1; }

export HOME="$scratch/home" CYBER_HOME="$scratch/home/.cyber" CODEX_HOME="$scratch/home/.codex" \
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
version=$("$cyber_bin" --version | awk '{print $2}')
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  Linux-aarch64) target=aarch64-unknown-linux-musl ;;
  *) fail "no target for $(uname -s) $(uname -m)" ;;
esac
dist="$scratch/dist"
mkdir -p "$dist/cyber-$version-$target"
cp "$cyber_bin" "$dist/cyber-$version-$target/cyber"
cp "$root/LICENSE" "$root/README.md" "$dist/cyber-$version-$target/"
(cd "$dist" && tar -czf "cyber-$version-$target.tar.gz" "cyber-$version-$target" && rm -r "cyber-$version-$target")
(cd "$dist" && shasum -a 256 "cyber-$version-$target.tar.gz" >"cyber-$version-$target.tar.gz.sha256")
SERVE_LOG="$scratch/serve.log" node "$here/serve.mjs" "$dist" >"$scratch/serve.port" &
serve=$!
pids=$serve
trap 'kill $pids 2>/dev/null || true' EXIT INT TERM
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$scratch/serve.port" ] && break; sleep 0.2; done
base="http://127.0.0.1:$(cat "$scratch/serve.port")"

# 1. Nothing installed; the install script, as the plugins run it.
[ -z "$(command -v cyber || true)" ] || fail "a cyber is on PATH before the install"
CYBER_BASE_URL=$base CYBER_VERSION=$version sh "$root/install.sh" >"$scratch/install.txt" 2>&1 \
  || { cat "$scratch/install.txt" >&2; fail "install.sh"; }
[ "$(command -v cyber)" = "$HOME/.local/bin/cyber" ] || fail "install.sh put no cyber in ~/.local/bin"
grep -q "Checked cyber-$version-$target.tar.gz against its published sha256" "$scratch/install.txt" || fail "install.sh did not check the checksum"
grep -q "\"sha256\": \"$(shasum -a 256 "$HOME/.local/bin/cyber" | cut -d ' ' -f 1)\"" "$CYBER_HOME/install.json" \
  || fail "install.json does not record the installed binary's checksum"
echo "setup-e2e: install.sh installed cyber $version from $base and recorded its sha256"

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
  mkdir -p "$CYBER_HOME/chips"
  printf '# E2E chip\n\n%s: run the tests before every commit.\n' "$chip_marker" >"$CYBER_HOME/chips/e2e.md"
}

# marker_rows <log>: how many logged requests carry the chip's marker.
marker_rows() { grep -c "$chip_marker" "$1" || true; }

# set_defaults <toml array>|none: the config's chip_defaults line, replaced
# (cyber config add needs a terminal, which this script does not have).
set_defaults() {
  { [ "$1" = none ] || printf 'chip_defaults = %s\n' "$1"; grep -v '^chip_defaults' "$CYBER_HOME/config.toml" || true; } \
    >"$CYBER_HOME/config.toml.new"
  mv "$CYBER_HOME/config.toml.new" "$CYBER_HOME/config.toml"
}

# set_holdout on|off: the config's scorecard_holdout line, replaced.
set_holdout() {
  { [ "$1" = off ] || printf 'scorecard_holdout = true\n'; grep -v '^scorecard_holdout' "$CYBER_HOME/config.toml" || true; } \
    >"$CYBER_HOME/config.toml.new"
  mv "$CYBER_HOME/config.toml.new" "$CYBER_HOME/config.toml"
}

# expected_arm <logged session id>: the arm the design's hash gives it,
# recomputed here, not by cyber: the first 8 bytes of
# SHA-256("cyber-scorecard-1" + id) as a big-endian number, even = holdout.
expected_arm() {
  node -e '
    const h = require("crypto").createHash("sha256").update("cyber-scorecard-1" + process.argv[1]).digest()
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
    const dir = path.join(process.env.CYBER_HOME, "logs")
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
  (cd "$ws/src" && cyber setup --agent codex --yes) >"$scratch/setup-codex.txt" 2>&1 \
    || { cat "$scratch/setup-codex.txt" >&2; fail "cyber setup --agent codex --yes"; }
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
  echo "setup-e2e: codex: after cyber setup, a new session's first request carried the entry note"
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
  rm -r "$CYBER_HOME/chips"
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
    const dir = path.join(process.env.CYBER_HOME, "logs")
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
    const dir = path.join(process.env.CYBER_HOME, "logs")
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
  grep -q '"via":"resumed"' "$CYBER_HOME/hook-state/chips/22222222-2222-4222-8222-222222222222.json" \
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
      const h = crypto.createHash("sha256").update("cyber-scorecard-1" + id).digest()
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
  grep -q '"held_out":"e2e"' "$CYBER_HOME/hook-state/chips/$id.json" || fail "the held-out session's state does not keep the withheld chip"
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
  (cd "$ws/src" && cyber setup --yes) >"$scratch/setup-claude.txt" 2>&1 \
    || { cat "$scratch/setup-claude.txt" >&2; fail "cyber setup --yes"; }
  grep -q "Ready. Start a new Claude Code session" "$scratch/setup-claude.txt" || fail "setup did not say ready"
  for profile in .claude .claude-work; do
    grep -q '/cyber hook session-start"' "$HOME/$profile/settings.json" \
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
  echo "setup-e2e: claude: after cyber setup, a new session's first request carried the entry note"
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
  rm -r "$CYBER_HOME/chips"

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

for agent in $agents; do
  case $agent in
    codex) run_codex ;;
    claude) run_claude ;;
    *) fail "unknown agent $agent" ;;
  esac
done
outside=$(grep -v '^GET /cyber-\|^GET /Cyber-' "$scratch/serve.log" || true)
[ -z "$outside" ] || fail "unexpected requests to the release server: $outside"
echo "scratch: $scratch"
