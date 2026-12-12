SYNC=CLAUDE_CODE_SYNC_PLUGIN_INSTALL=1
DROPIN=$CLAUDE_MANAGED_DIR/managed-settings.d

fleet_dropin() {
  put "$DROPIN/50-spike.json" 644 <<EOF
{"hooks":$(hooks_object "$PROBE drop-in-only" "$PROBE same"),"extraKnownMarketplaces":{"cyber-fleet":$(dir_source "$SPIKE_OPT/claude")},"enabledPlugins":{"cyber-node@cyber-fleet":true}$1}
EOF
}

static_trees() {
  install_probe
  mkmarket "$SPIKE_OPT/claude" cyber-fleet cyber-node plugin-only "$PROBE same"
  mkmarket "$SPIKE_OPT/user-mk" user-mk user-plugin user-plugin
  mkmarket "$SPIKE_OPT/mk-a" mk-a pa pa
  mkmarket "$SPIKE_OPT/mk-b" mk-b pb pb
  mkmarket "$SPIKE_OPT/mk-s1" mk-same ps1 ps1
  mkmarket "$SPIKE_OPT/mk-s2" mk-same ps2 ps2
}

scn_q1() {
  reset_managed
  put "$DROPIN/50-spike.json" 644 <<EOF
{"hooks":$(hooks_object "$PROBE drop-in-only" "$PROBE same")}
EOF
  for run in q1-plain q1-bare q1-nosrc q1-nosrc-bare q1-disable-all; do
    new_home "$run"
    user_put "$CUR_HOME/.claude/settings.json" <<EOF
{"hooks":$(hooks_object "$PROBE user")}
EOF
    case $run in
      q1-plain) run_agent claude "$run" -- ;;
      q1-bare) run_agent claude "$run" -- --bare ;;
      q1-nosrc) run_agent claude "$run" -- --setting-sources "" ;;
      q1-nosrc-bare) run_agent claude "$run" -- --setting-sources "" --bare ;;
      q1-disable-all) run_agent claude "$run" -- --setting-sources "" --settings '{"disableAllHooks":true}' ;;
    esac
  done
}

scn_plugin() {
  reset_managed
  fleet_dropin ""
  new_home pl-plain
  run_agent claude pl-plain --
  run_agent claude pl-plain-2 --
  new_home pl-bare
  run_agent claude pl-bare -- --bare
  new_home pl-nosrc-bare
  run_agent claude pl-nosrc-bare -- --setting-sources "" --bare
  new_home pl-sync-env
  run_agent claude pl-sync-env -e "$SYNC" --
  new_home pl-bare-sync
  run_agent claude pl-bare-sync -e "$SYNC" -- --bare
  fleet_dropin ',"env":{"CLAUDE_CODE_SYNC_PLUGIN_INSTALL":"1"}'
  new_home pl-sync-dropin
  run_agent claude pl-sync-dropin --
}

scn_hooksonly() {
  reset_managed
  fleet_dropin ""
  for run in ho-control ho-policy; do
    [ "$run" != ho-policy ] || fleet_dropin ',"allowManagedHooksOnly":true'
    new_home "$run"
    user_put "$CUR_HOME/.claude/settings.json" <<EOF
{"hooks":$(hooks_object "$PROBE user"),"extraKnownMarketplaces":{"user-mk":$(dir_source "$SPIKE_OPT/user-mk")},"enabledPlugins":{"user-plugin@user-mk":true}}
EOF
    run_agent claude "$run" -e "$SYNC" --
  done
}

scn_merge() {
  reset_managed
  put "$CLAUDE_MANAGED_DIR/managed-settings.json" 644 <<EOF
{"hooks":$(hooks_object "$PROBE base"),"env":{"SPIKE_WHO":"base"},"extraKnownMarketplaces":{"mk-a":$(dir_source "$SPIKE_OPT/mk-a")},"enabledPlugins":{"pa@mk-a":true}}
EOF
  put "$DROPIN/10-a.json" 644 <<EOF
{"hooks":$(hooks_object "$PROBE d10"),"env":{"SPIKE_WHO":"10"}}
EOF
  put "$DROPIN/20-b.json" 644 <<EOF
{"hooks":$(hooks_object "$PROBE d20"),"env":{"SPIKE_WHO":"20"},"extraKnownMarketplaces":{"mk-b":$(dir_source "$SPIKE_OPT/mk-b")},"enabledPlugins":{"pb@mk-b":true}}
EOF
  put "$DROPIN/30-c.json" 644 <<EOF
{"hooks":$(hooks_object "$PROBE d30"),"env":{"SPIKE_WHO":"30"},"enabledPlugins":{"pa@mk-a":false}}
EOF
  put "$DROPIN/40-s1.json" 644 <<EOF
{"extraKnownMarketplaces":{"mk-same":$(dir_source "$SPIKE_OPT/mk-s1")},"enabledPlugins":{"ps1@mk-same":true}}
EOF
  put "$DROPIN/50-s2.json" 644 <<EOF
{"extraKnownMarketplaces":{"mk-same":$(dir_source "$SPIKE_OPT/mk-s2")},"enabledPlugins":{"ps2@mk-same":true}}
EOF
  new_home merge
  run_agent claude merge -e "$SYNC" --
}

codex_conf() {
  user_put "$1/config.toml" <<EOF
model = "stub-model"
model_provider = "stub"
check_for_update_on_startup = false

[analytics]
enabled = false

[model_providers.stub]
name = "Stub"
base_url = "http://127.0.0.1:$PORT/v1"
wire_api = "responses"
request_max_retries = 0
stream_max_retries = 0

$2
EOF
}

codex_home() {
  new_home "$1"
  codex_conf "$CUR_HOME/.codex" "$2"
  user_put "$CUR_HOME/.codex/hooks.json" <<EOF
{"hooks":$(hooks_object "$PROBE codex-user")}
EOF
}

codex_system_hooks() {
  put "$CODEX_ETC/hooks.json" 644 <<EOF
{"hooks":$(hooks_object "$PROBE codex-system")}
EOF
}

scn_codex_4a() {
  reset_managed
  codex_system_hooks
  codex_home cx-notrust ""
  run_agent codex cx-notrust --
  codex_home cx-bypass ""
  run_agent codex cx-bypass -- --dangerously-bypass-hook-trust
  put "$CODEX_ETC/requirements.toml" 644 <<EOF
allow_managed_hooks_only = true
EOF
  codex_home cx-managedonly ""
  run_agent codex cx-managedonly --
  codex_home cx-managedonly-bypass ""
  run_agent codex cx-managedonly-bypass -- --dangerously-bypass-hook-trust
}

scn_codex_4b() {
  for mode in nopin pin; do
    reset_managed
    codex_system_hooks
    [ "$mode" != pin ] || put "$CODEX_ETC/requirements.toml" 644 <<EOF
[features]
hooks = true
EOF
    codex_home "cx-4b-base-$mode" ""
    run_agent codex "cx-4b-base-$mode" --
    codex_home "cx-4b-user-$mode" "[features]
hooks = false"
    run_agent codex "cx-4b-user-$mode" --
    codex_home "cx-4b-cflag-$mode" ""
    run_agent codex "cx-4b-cflag-$mode" -- -c features.hooks=false
    codex_home "cx-4b-disable-$mode" ""
    run_agent codex "cx-4b-disable-$mode" -- --disable hooks
    codex_home "cx-4b-profile-$mode" ""
    user_put "$CUR_HOME/.codex/off.config.toml" <<EOF
[features]
hooks = false
EOF
    run_agent codex "cx-4b-profile-$mode" -- -p off
    codex_home "cx-4b-redirect-$mode" ""
    codex_conf "$CUR_HOME/alt" "[features]
hooks = false"
    run_agent codex "cx-4b-redirect-$mode" -e "CODEX_HOME=$CUR_HOME/alt" --
    codex_home "cx-4b-other-$mode" "[features]
plugins = false
recommended_plugins = true"
    run_codex_cmd "cx-4b-other-$mode" -- features list
    run_codex_cmd "cx-4b-otherflag-$mode" -- -c features.recommended_plugins=false features list
  done
  reset_managed
}

spike_run_all() {
  spike_preflight
  mkdir -p "$OUT"
  stub_begin
  static_trees
  {
    echo "claude: $("$CLAUDE_BIN" --version 2>&1 | head -n 1)"
    echo "codex: $("$CODEX_BIN" --version 2>&1 | head -n 1)"
    echo "platform: $(uname -sm)"
    echo "claude_managed_dir: $CLAUDE_MANAGED_DIR"
    echo "codex_etc: $CODEX_ETC"
    echo "spike_opt: $SPIKE_OPT"
  } >"$OUT/versions.txt"
  for part in ${SPIKE_ONLY:-q1 plugin hooksonly merge codex_4a codex_4b}; do
    "scn_$part"
  done
  reset_managed
  node "$SPIKE_HERE/lib/verdict.mjs" "$OUT" >"$OUT/verdicts.md"
  cat "$OUT/verdicts.md"
}
