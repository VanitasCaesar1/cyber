#!/bin/sh
# Opens Cyber.app against an empty scratch home, so a person can click through
# Welcome on a signed build as a first-time user would, without touching their
# own setup. Maintainers use it; it is not shipped.
#
#   app/scripts/scratch-run.sh [--fixtures] [--exec] [--dry-run] [<path to Cyber.app>]
#
# The app defaults to /Applications/Cyber.app. It makes a temporary folder
# and prints its path, which it leaves in place afterwards so you can look at
# what Welcome wrote (`ls -R`, `cat <scratch>/user/.claude/settings.json`); delete
# it when you are done. In it:
#
#   home/            an empty CYBER_HOME, where the engine keeps its index and state
#   user/            a scratch HOME: Welcome's Install puts the engine in
#                    user/.local/bin, the nightly job's plist in
#                    user/Library/LaunchAgents
#   user/.claude/    CLAUDE_CONFIG_DIR, where Claude Code's hooks go
#   user/.codex/     CODEX_HOME
#   bin/launchctl    a stand-in that logs its arguments to logs/launchctl.log and
#                    does nothing else, so no launchd job is ever loaded
#   logs/            the launchctl log, and with --fixtures the model's prompts
#
# The app gets HOME, CYBER_HOME, CLAUDE_CONFIG_DIR, CODEX_HOME, XDG_* and a PATH
# that starts at bin/ and holds only the system tools, with no agent's own
# variables, so the engine it runs sees the scratch folders and nothing else.
# Your real home, your agents' settings and your launchd are not read or
# written. The one thing outside is the appearance preference, which macOS
# stores for the app itself.
#
# By default the scratch home has no agent history, so Welcome shows its "no
# agents found" branch. --fixtures adds four synthetic Claude Code sessions (two
# repeated corrections, each seen twice, with fake keys and an email planted in
# them to show redaction) and the synthetic Codex session from fixtures/, and
# puts a stand-in `claude` in bin/ that answers with fixtures/stub-model, so
# drafting sends nothing off this Mac and logs each prompt to logs/prompts.log.
#
# The app opens through Launch Services (`open -n --env ...`), as a double
# click would, so Gatekeeper judges it. --exec runs its binary directly with
# the same environment instead, in this terminal, so its messages show here.
# --dry-run makes the scratch folder and prints what it would run.

set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)

usage() {
  sed -n '2,/^set -eu$/p' "$0" | sed -e '/^set -eu$/d' -e 's/^# \{0,1\}//'
}

die() {
  echo "scratch-run: $*" >&2
  exit 1
}

fixtures=0
direct=0
dry=0
app=
for arg in "$@"; do
  case $arg in
    -h | --help)
      usage
      exit 0
      ;;
    --fixtures) fixtures=1 ;;
    --exec) direct=1 ;;
    --dry-run) dry=1 ;;
    -*) die "unknown option $arg (--help lists them)" ;;
    *)
      [ -z "$app" ] || die "one app only: $app and $arg"
      app=$arg
      ;;
  esac
done
app=${app:-/Applications/Cyber.app}
app=${app%/}

[ "$(uname)" = Darwin ] || die "this opens a macOS app"
[ -d "$app" ] || die "no app at $app"
[ -f "$app/Contents/Info.plist" ] || die "$app has no Contents/Info.plist"
if [ "$fixtures" = 1 ]; then
  for f in fixtures/codex/rollout-synthetic.jsonl fixtures/redaction/leaks.txt fixtures/stub-model/model.sh; do
    [ -f "$root/$f" ] || die "--fixtures needs $f (run this from a checkout of the repository)"
  done
fi

scratch=$(mktemp -d "${TMPDIR:-/tmp}/cyber-scratch.XXXXXX")
scratch=$(cd "$scratch" && pwd -P)
case $scratch in
  "$HOME" | "$HOME"/* | /) die "refusing a scratch folder at $scratch (set TMPDIR outside your home)" ;;
esac
home=$scratch/home
user=$scratch/user
bin=$scratch/bin
logs=$scratch/logs
mkdir -p "$home" "$user/.claude" "$user/.codex" "$bin" "$logs" "$scratch/xdg/config" "$scratch/xdg/data" "$scratch/xdg/state"

cat >"$bin/launchctl" <<EOF
#!/bin/sh
echo "\$@" >>'$logs/launchctl.log'
exit 0
EOF
chmod 755 "$bin/launchctl"

# session <id> <days ago> <what the person said>: one Claude Code session in
# which the agent does a thing and the person corrects it. The agent's turn
# holds the fake secrets from fixtures/redaction/leaks.txt.
planted=
if [ "$fixtures" = 1 ]; then
  planted=$(awk '$1 == "aws" || $1 == "github" || $1 == "provider" || $1 == "jwt" || $1 == "email" { printf "%s ", $2 }' "$root/fixtures/redaction/leaks.txt")
fi

session() {
  id=$1 days=$2 said=$3
  dir=$user/.claude/projects/-work-tern
  mkdir -p "$dir"
  t0=$(date -u -v-"$days"d +%Y-%m-%dT%H:%M:%SZ)
  t1=$(date -u -v-"$days"d -v+5S +%Y-%m-%dT%H:%M:%SZ)
  t2=$(date -u -v-"$days"d -v+10S +%Y-%m-%dT%H:%M:%SZ)
  t3=$(date -u -v-"$days"d -v+15S +%Y-%m-%dT%H:%M:%SZ)
  {
    printf '{"type":"user","sessionId":"%s","cwd":"/work/tern","timestamp":"%s","message":{"role":"user","content":"Please run the preview for the gallery page"}}\n' "$id" "$t0"
    printf '{"type":"assistant","sessionId":"%s","cwd":"/work/tern","timestamp":"%s","message":{"role":"assistant","content":[{"type":"text","text":"Running npm run preview -- --db production gallery. Credentials seen: %s"}]}}\n' "$id" "$t1" "$planted"
    printf '{"type":"user","sessionId":"%s","cwd":"/work/tern","timestamp":"%s","message":{"role":"user","content":"%s"}}\n' "$id" "$t2" "$said"
    printf '{"type":"assistant","sessionId":"%s","cwd":"/work/tern","timestamp":"%s","message":{"role":"assistant","content":[{"type":"text","text":"Understood, switching approach"}]}}\n' "$id" "$t3"
  } >"$dir/$id.jsonl"
}

if [ "$fixtures" = 1 ]; then
  session scratch-1 1 "no, previews use the staging database, never production"
  session scratch-2 2 "no, previews use the staging database, never production"
  session scratch-3 3 "no, the export button goes in the toolbar, not the footer"
  session scratch-4 4 "no, the export button goes in the toolbar, not the footer"
  rollout=$user/.codex/sessions/2026/11/01
  mkdir -p "$rollout"
  cp "$root/fixtures/codex/rollout-synthetic.jsonl" "$rollout/rollout-2026-11-01T11-00-00-synthetic.jsonl"
  cp "$root/fixtures/stub-model/model.sh" "$bin/model.sh"
  cat >"$bin/claude" <<EOF
#!/bin/sh
prompt=\$(cat)
{ printf 'ARGS: %s\n' "\$*"; printf '%s\n' "\$prompt"; printf '=====\n'; } >>'$logs/prompts.log'
case "\$prompt" in
  *'## Proposed rule'*) CYBER_STUB_REVIEW=1; export CYBER_STUB_REVIEW ;;
esac
CYBER_STUB_SCENARIO=lessons
export CYBER_STUB_SCENARIO
printf '%s' "\$prompt" | sh '$bin/model.sh'
EOF
  chmod 755 "$bin/claude"
fi

path=$bin:/usr/bin:/bin:/usr/sbin:/sbin

echo "Scratch folder: $scratch"
echo "  CYBER_HOME           $home"
echo "  HOME                 $user"
echo "  CLAUDE_CONFIG_DIR    $user/.claude"
echo "  CODEX_HOME           $user/.codex"
echo "  PATH                 $path"
echo "  app                  $app"
if [ "$fixtures" = 1 ]; then
  echo "  history              4 synthetic Claude Code sessions and 1 Codex session; a stand-in model"
else
  echo "  history              none"
fi

if [ "$dry" = 1 ]; then
  if [ "$direct" = 1 ]; then
    echo "Would run: <$app/Contents/MacOS/...> with that environment, in this terminal."
  else
    echo "Would run: open -n --env CYBER_HOME=... --env HOME=... --env PATH=... $app"
  fi
  echo "Dry run: nothing was opened. Delete $scratch when you are done."
  exit 0
fi

if [ "$direct" = 1 ]; then
  exe=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist") ||
    die "can't read the executable's name from $app/Contents/Info.plist"
  echo "Running $app/Contents/MacOS/$exe here; quit the app to come back."
  env -i \
    HOME="$user" CYBER_HOME="$home" \
    CLAUDE_CONFIG_DIR="$user/.claude" CODEX_HOME="$user/.codex" \
    XDG_CONFIG_HOME="$scratch/xdg/config" XDG_DATA_HOME="$scratch/xdg/data" XDG_STATE_HOME="$scratch/xdg/state" \
    PATH="$path" LANG="${LANG:-en_US.UTF-8}" \
    "$app/Contents/MacOS/$exe" || true
else
  open -n \
    --env HOME="$user" --env CYBER_HOME="$home" \
    --env CLAUDE_CONFIG_DIR="$user/.claude" --env CODEX_HOME="$user/.codex" \
    --env XDG_CONFIG_HOME="$scratch/xdg/config" --env XDG_DATA_HOME="$scratch/xdg/data" --env XDG_STATE_HOME="$scratch/xdg/state" \
    --env PATH="$path" \
    --stdout "$logs/app.out" --stderr "$logs/app.err" \
    "$app"
fi

echo "Opened. Look at what it wrote with: ls -R $scratch"
echo "Delete $scratch when you are done."
