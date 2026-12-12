set -eu
umask 022
SPIKE_OWNED=0

priv() {
  if [ "$(id -u)" -eq 0 ] || [ "${SPIKE_NO_PRIV:-}" = 1 ]; then "$@"; else sudo "$@"; fi
}

ensure_dir() {
  [ -d "$1" ] && return 0
  ensure_dir "$(dirname "$1")"
  priv mkdir "$1"
  priv chmod 755 "$1"
  printf '%s\n' "$1" >>"$SCRATCH/dirs"
}

put() {
  t=$(mktemp "$SCRATCH/put.XXXXXX")
  cat >"$t"
  ensure_dir "$(dirname "$1")"
  priv install -m "$2" "$t" "$1"
  rm -f "$t"
}

user_put() {
  mkdir -p "$(dirname "$1")"
  cat >"$1"
  [ -z "$AGENT_USER" ] || chown -R "$AGENT_USER" "$CUR_HOME"
}

new_home() {
  CUR_HOME=$HOME_BASE/$1
  rm -rf "$CUR_HOME"
  mkdir -p "$CUR_HOME/ws"
  [ -z "$AGENT_USER" ] || chown -R "$AGENT_USER" "$CUR_HOME"
}

reset_managed() {
  priv rm -rf "$CLAUDE_MANAGED_DIR/managed-settings.json" "$CLAUDE_MANAGED_DIR/managed-settings.d" \
    "$CODEX_ETC/hooks.json" "$CODEX_ETC/requirements.toml" "$CODEX_ETC/config.toml"
}

spike_cleanup() {
  [ -z "${STUB_PID:-}" ] || kill "$STUB_PID" 2>/dev/null || true
  [ "$SPIKE_OWNED" = 1 ] || return 0
  reset_managed
  priv rm -rf "$SPIKE_OPT"
  if [ -f "$SCRATCH/dirs" ]; then
    awk '{ a[NR] = $0 } END { for (i = NR; i >= 1; i--) print a[i] }' "$SCRATCH/dirs" | while IFS= read -r dir; do
      priv rmdir "$dir" 2>/dev/null || true
    done
  fi
}

spike_preflight() {
  for p in "$CLAUDE_MANAGED_DIR/managed-settings.json" "$CLAUDE_MANAGED_DIR/managed-settings.d" \
    "$CODEX_ETC/hooks.json" "$CODEX_ETC/requirements.toml" "$CODEX_ETC/config.toml" "$CODEX_ETC/managed_config.toml" \
    "$SPIKE_OPT" "/Library/Managed Preferences/com.anthropic.claudecode.plist" \
    "/Library/Managed Preferences/com.openai.codex.plist" \
    "/Library/Managed Preferences/$(id -un)/com.anthropic.claudecode.plist"; do
    if [ -e "$p" ]; then
      echo "managed-spike: $p already exists. This script only runs where it can own the managed files, so it stops here." >&2
      exit 2
    fi
  done
  SPIKE_OWNED=1
}

stub_begin() {
  : >"$OUT/stub.jsonl"
  STUB_LOG="$OUT/stub.jsonl" STUB_COMMANDS='["ls"]' node "$STUB" >"$SCRATCH/port" &
  STUB_PID=$!
  i=0
  while [ ! -s "$SCRATCH/port" ] && [ "$i" -lt 50 ]; do
    sleep 0.2
    i=$((i + 1))
  done
  PORT=$(cat "$SCRATCH/port")
  [ -n "$PORT" ] || { echo "managed-spike: the stub model did not start" >&2; exit 1; }
}

install_probe() {
  ensure_dir "$SPIKE_OPT/bin"
  PROBE=$SPIKE_OPT/bin/probe.sh
  t=$(mktemp "$SCRATCH/probe.XXXXXX")
  cat >"$t" <<EOF
#!/bin/sh
set -eu
log=$LOGDIR/probe.log
stdin=\$(cat)
if command -v sha256sum >/dev/null 2>&1; then
  sum=\$(printf '%s' "\$stdin" | sha256sum | cut -d' ' -f1)
else
  sum=\$(printf '%s' "\$stdin" | shasum -a 256 | cut -d' ' -f1)
fi
field() {
  printf '%s' "\$stdin" | grep -o "\"\$1\" *: *\"[^\"]*\"" | head -n 1 | cut -d'"' -f4 || true
}
printf '%s' "\$stdin" >"$LOGDIR/stdin/\$sum"
printf '{"label":"%s","event":"%s","argv":"%s","stdin_sha":"%s","session_id":"%s","tool_use_id":"%s","script":"%s","plugin_root":"%s","who":"%s","uid":"%s","bare":"%s"}\n' \\
  "\${1:-}" "\$(field hook_event_name)" "\$*" "\$sum" "\$(field session_id)" "\$(field tool_use_id)" "\$0" \\
  "\${CLAUDE_PLUGIN_ROOT:-}" "\${SPIKE_WHO:-}" "\$(id -u)" "\${CLAUDE_CODE_SIMPLE:-}" >>"\$log"
EOF
  put "$PROBE" 755 <"$t"
  rm -f "$t"
}

hooks_object() {
  sep=
  printf '{'
  for ev in SessionStart UserPromptSubmit PreToolUse SessionEnd; do
    printf '%s"%s":[{"hooks":[' "$sep" "$ev"
    sep2=
    for c in "$@"; do
      printf '%s{"type":"command","command":"%s","timeout":10}' "$sep2" "$c"
      sep2=,
    done
    printf ']}]'
    sep=,
  done
  printf '}'
}

dir_source() {
  printf '{"source":{"source":"directory","path":"%s"}}' "$1"
}

mkmarket() {
  dir=$1
  mk=$2
  pl=$3
  label=$4
  shift 4
  put "$dir/.claude-plugin/marketplace.json" 644 <<EOF
{"name":"$mk","owner":{"name":"spike"},"plugins":[{"name":"$pl","source":"./$pl","description":"spike probe"}]}
EOF
  put "$dir/$pl/.claude-plugin/plugin.json" 644 <<EOF
{"name":"$pl","version":"1","description":"spike probe"}
EOF
  put "$dir/$pl/hooks/probe.sh" 755 <"$PROBE"
  put "$dir/$pl/hooks/hooks.json" 644 <<EOF
{"hooks":$(hooks_object '${CLAUDE_PLUGIN_ROOT}/hooks/probe.sh '"$label" "$@")}
EOF
}

run_timed() {
  secs=$1
  shift
  "$@" >"$d/agent.out" 2>"$d/agent.err" </dev/null &
  pid=$!
  (
    sleep "$secs"
    kill "$pid" 2>/dev/null || true
  ) &
  killer=$!
  st=0
  wait "$pid" || st=$?
  kill "$killer" 2>/dev/null || true
  wait "$killer" 2>/dev/null || true
  echo "$st" >"$d/status"
}

begin_run() {
  d=$OUT/$1
  rm -rf "$d"
  mkdir -p "$d"
  stub_from=$(wc -l <"$OUT/stub.jsonl" | tr -d ' ')
  : >"$LOGDIR/probe.log"
  rm -rf "$LOGDIR/stdin"
  mkdir "$LOGDIR/stdin"
  chmod 777 "$LOGDIR/stdin"
}

end_run() {
  sleep 1
  cp "$LOGDIR/probe.log" "$d/probe.log"
  cp -R "$LOGDIR/stdin" "$d/stdin"
  tail -n +$((stub_from + 1)) "$OUT/stub.jsonl" >"$d/stub.jsonl"
  find "$CUR_HOME" \( -name hooks.json -o -name probe.sh -o -name installed_plugins.json -o -name known_marketplaces.json \) 2>/dev/null | sort >"$d/found.txt"
  if [ -d "$CUR_HOME/.claude/plugins" ]; then
    find "$CUR_HOME/.claude/plugins" -maxdepth 6 2>/dev/null | sort >"$d/plugins.txt"
  else
    : >"$d/plugins.txt"
  fi
  for f in installed_plugins.json known_marketplaces.json; do
    [ ! -f "$CUR_HOME/.claude/plugins/$f" ] || cp "$CUR_HOME/.claude/plugins/$f" "$d/$f"
  done
}

env_words() {
  printf '%s' "HOME=$CUR_HOME PATH=$AGENT_PATH TZ=UTC LANG=C.UTF-8 TERM=dumb"
  printf '%s' " HTTP_PROXY=http://127.0.0.1:$PORT HTTPS_PROXY=http://127.0.0.1:$PORT ALL_PROXY=http://127.0.0.1:$PORT"
  printf '%s' " http_proxy=http://127.0.0.1:$PORT https_proxy=http://127.0.0.1:$PORT all_proxy=http://127.0.0.1:$PORT"
  printf '%s' " NO_PROXY=127.0.0.1,localhost no_proxy=127.0.0.1,localhost"
}

run_agent() {
  kind=$1
  name=$2
  shift 2
  extra=
  while [ "${1:-}" = -e ]; do
    extra="$extra $2"
    shift 2
  done
  [ "${1:-}" != -- ] || shift
  begin_run "$name"
  words=$(env_words)
  case $kind in
    claude)
      words="$words CLAUDE_CONFIG_DIR=$CUR_HOME/.claude ANTHROPIC_BASE_URL=http://127.0.0.1:$PORT ANTHROPIC_API_KEY=stub"
      words="$words CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 DISABLE_AUTOUPDATER=1 DISABLE_TELEMETRY=1 DISABLE_ERROR_REPORTING=1"
      bin=$CLAUDE_BIN
      set -- -p "Set up the project." --output-format stream-json --verbose --allowedTools Bash --max-turns 6 "$@"
      ;;
    codex)
      words="$words CODEX_HOME=$CUR_HOME/.codex"
      bin=$CODEX_BIN
      set -- exec --skip-git-repo-check -s danger-full-access --json "$@" "Set up the project."
      ;;
  esac
  {
    printf 'name=%s\nkind=%s\n' "$name" "$kind"
    printf 'env=%s\n' "$extra"
    printf 'args=%s\n' "$*"
  } >"$d/meta"
  (
    cd "$CUR_HOME/ws"
    run_timed 180 $AGENT_PREFIX env -i $words $extra "$bin" "$@"
  )
  end_run
  echo "managed-spike: ran $name (exit $(cat "$d/status"))"
}

run_codex_cmd() {
  name=$1
  shift
  extra=
  while [ "${1:-}" = -e ]; do
    extra="$extra $2"
    shift 2
  done
  [ "${1:-}" != -- ] || shift
  begin_run "$name"
  words="$(env_words) CODEX_HOME=$CUR_HOME/.codex"
  {
    printf 'name=%s\nkind=cmd\n' "$name"
    printf 'args=%s\n' "$*"
  } >"$d/meta"
  (
    cd "$CUR_HOME/ws"
    run_timed 60 $AGENT_PREFIX env -i $words $extra "$CODEX_BIN" "$@"
  )
  cp "$d/agent.out" "$d/out.txt"
  end_run
  echo "managed-spike: ran $name (exit $(cat "$d/status"))"
}
