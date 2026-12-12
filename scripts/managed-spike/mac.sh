#!/bin/sh
set -eu

here=$(cd "$(dirname "$0")/" && pwd)
. "$here/versions.env"

if [ "${1:-}" != --yes ]; then
  cat >&2 <<MSG
usage: $0 --yes

The Mac half of the managed-hooks spike. With sudo it writes, and then removes:
  /Library/Application Support/ClaudeCode/managed-settings.json and managed-settings.d/
  /etc/codex/hooks.json and /etc/codex/requirements.toml
  /opt/cyber-managed-spike (probe script and local plugin marketplaces)
It refuses to run if any managed Claude Code or Codex file already exists, so it never
replaces an administrator's policy. Agents run as you with a fresh HOME per probe and talk only
to a stub model on 127.0.0.1. Run it on a Mac with no MDM profile for Claude Code or Codex.
MSG
  exit 2
fi

[ "$(uname -s)" = Darwin ] || { echo "managed-spike: mac.sh is for macOS; use run.sh on Linux" >&2; exit 2; }
[ "$(id -u)" -ne 0 ] || { echo "managed-spike: run mac.sh as yourself, not root; it calls sudo where it needs to" >&2; exit 2; }
for tool in node claude codex; do
  command -v "$tool" >/dev/null 2>&1 || { echo "managed-spike: $tool is not on PATH" >&2; exit 2; }
done
if defaults read com.openai.codex >/dev/null 2>&1; then
  echo "managed-spike: an MDM preference domain com.openai.codex exists on this Mac; refusing" >&2
  exit 2
fi

real() {
  (cd "$(dirname "$1")" && p=$(pwd -P)/$(basename "$1"); while [ -L "$p" ]; do l=$(readlink "$p"); case $l in /*) p=$l ;; *) p=$(dirname "$p")/$l ;; esac; done; echo "$p")
}

CLAUDE_BIN=$(real "$(command -v claude)")
CODEX_BIN=$(real "$(command -v codex)")
NODE_BIN=$(real "$(command -v node)")

stamp=$(date -u +%Y%m%dT%H%M%SZ)
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/managed-spike.XXXXXX")
SCRATCH=$(cd "$SCRATCH" && pwd -P)
LOGDIR=$SCRATCH/log
HOME_BASE=$SCRATCH/homes
OUT=${SPIKE_RESULTS:-$here/results}/mac-$stamp
AGENT_USER=
AGENT_PREFIX=
AGENT_PATH=$(dirname "$CLAUDE_BIN"):$(dirname "$CODEX_BIN"):$(dirname "$NODE_BIN"):/usr/bin:/bin:/usr/sbin:/sbin
SPIKE_OPT=/opt/cyber-managed-spike
CLAUDE_MANAGED_DIR="/Library/Application Support/ClaudeCode"
CODEX_ETC=/etc/codex
SPIKE_HERE=$here
STUB=$here/../agent-e2e/stub-model.mjs
CUR_HOME=

mkdir -p "$LOGDIR" "$HOME_BASE" "$OUT"
: >"$LOGDIR/probe.log"

echo "managed-spike: claude $("$CLAUDE_BIN" --version 2>&1 | head -n 1), codex $("$CODEX_BIN" --version 2>&1 | head -n 1); pinned for Linux: $CLAUDE_CODE_VERSION and $CODEX_VERSION"

. "$here/lib/spike.sh"
. "$here/lib/scenarios.sh"

sudo -v
( while sudo -n true 2>/dev/null; do sleep 50; done ) &
keepalive=$!
finish() {
  kill "$keepalive" 2>/dev/null || true
  spike_cleanup
  rm -rf "$SCRATCH"
}
trap finish EXIT
trap 'exit 130' INT TERM

spike_run_all
echo "managed-spike: results in $OUT"
