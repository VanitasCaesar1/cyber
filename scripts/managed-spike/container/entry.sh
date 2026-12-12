#!/bin/sh
set -eu

SPIKE_HERE=${SPIKE_HERE:-/spike}
OUT=${OUT:-/out}
SCRATCH=/tmp/spike-scratch
LOGDIR=$SCRATCH/log
HOME_BASE=/home/agent/runs
AGENT_USER=agent
AGENT_PREFIX="runuser -u agent --"
AGENT_PATH=/usr/local/bin:/usr/bin:/bin
CLAUDE_BIN=/usr/local/bin/claude
CODEX_BIN=/usr/local/bin/codex
SPIKE_OPT=/opt/spike
CLAUDE_MANAGED_DIR=/etc/claude-code
CODEX_ETC=/etc/codex
STUB=$SPIKE_HERE/stub-model.mjs
CUR_HOME=

mkdir -p "$SCRATCH" "$LOGDIR" "$HOME_BASE" "$OUT"
chmod 755 "$SCRATCH"
chmod 777 "$LOGDIR"
: >"$LOGDIR/probe.log"
chmod 666 "$LOGDIR/probe.log"
chown agent "$HOME_BASE"

. "$SPIKE_HERE/lib/spike.sh"
. "$SPIKE_HERE/lib/scenarios.sh"
trap spike_cleanup EXIT
spike_run_all
