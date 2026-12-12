# Managed-hooks spike

Answers the Open Questions of [the fleet-hooks design](../../docs/designs/fleet-hooks.md) (PR A, item 1) with a real Claude Code and a real Codex. Neither agent signs in or reaches a model: both talk only to the stub model [`../agent-e2e/stub-model.mjs`](../agent-e2e/stub-model.mjs) on 127.0.0.1, which answers each run with one `ls` call and a final message. Every hook under test is a probe script that appends one JSON line (label, event, argv, source path, a hash of stdin) to a log, so each question is answered from the log.

## Run it

Linux half, in a container built from `debian:12-slim` (Node 22, Claude Code and the Codex release binary at the versions in [`versions.env`](versions.env)). The run uses `docker run --network none`, so nothing but loopback is reachable. It needs Docker, so run it on a Linux host, not on a Mac:

```sh
scripts/managed-spike/run.sh
```

It builds the image, runs every probe inside it as user `agent` (uid 1001, no `sudo`, a fresh `HOME` per probe) while the managed files are written as root, prints the table below, and leaves the raw logs in `scripts/managed-spike/results/<timestamp>/`. `SPIKE_ONLY="q1 plugin"` runs some groups (`q1 plugin hooksonly merge codex_4a codex_4b`).

The [`managed-spike`](../../.github/workflows/managed-spike.yml) workflow runs both halves on GitHub's runners: `run.sh` on `ubuntu-latest`, and `mac.sh --yes` on `macos-latest`, which has passwordless `sudo`. It runs on a pull request that changes this folder, and by hand from the Actions tab. Each job writes its table to the run summary and uploads the raw logs.

Mac half, with `sudo`, as yourself (not root). It needs `node`, `claude` and `codex` on `PATH`, and no MDM profile for either agent:

```sh
scripts/managed-spike/mac.sh --yes
```

It writes `/Library/Application Support/ClaudeCode/managed-settings.json` and `managed-settings.d/`, `/etc/codex/hooks.json` and `/etc/codex/requirements.toml`, and a probe folder `/opt/cyber-managed-spike`, then removes them all when it ends or is interrupted. It refuses to start if any managed file for either agent already exists, so it never replaces a policy and never deletes a file it did not write. Agents run as you with a fresh `HOME` and `CLAUDE_CONFIG_DIR` per probe and a stub model; no sign-in is used. Results go to `scripts/managed-spike/results/mac-<timestamp>/`.

## What it checks

| Q | Probe |
|---|---|
| 1 | A drop-in with probe hooks, and a user-level probe hook as control; `claude -p`, `-p --bare`, `-p --setting-sources ""`, `-p --setting-sources "" --bare`. |
| 2a | Drop-in plus a force-enabled plugin from a local-directory marketplace in a root-owned folder, a fresh home each time: `-p`, a second `-p` in the same home, `--bare`, `--bare --setting-sources ""`, and with `CLAUDE_CODE_SYNC_PLUGIN_INSTALL=1` set in the process environment and in the drop-in's `env`. |
| 2b | The plugin's hook logs its own `$0` and `CLAUDE_PLUGIN_ROOT`, and the run lists what is under `<config>/plugins/`. |
| 3 | The same drop-in and plugin plus a user-level hook and a user-enabled plugin, with and without `allowManagedHooksOnly` (the control shows the plugin loads at all). |
| 4a | `/etc/codex/hooks.json` with a probe, plus a user-level `hooks.json` probe; `codex exec` with no trust state, with `--dangerously-bypass-hook-trust`, and each with `allow_managed_hooks_only = true` in `requirements.toml`. |
| 4b | `/etc/codex/requirements.toml` with only `[features] hooks = true`, against `features.hooks = false` in the user config, `-c features.hooks=false`, `--disable hooks`, `--profile` (a `$CODEX_HOME/off.config.toml`) and a `CODEX_HOME` redirect to a folder with its own config. Every attack also runs without the pin, so a pass means the pin held and not that the attack did nothing. `codex features list` with and without the pin, with and without a `-c` override, shows whether any other key changes. |
| 5 | Not run: it needs a sign-in to a real test organisation. |
| 6a | `managed-settings.json` and five drop-ins: `hooks`, `env`, `enabledPlugins` and `extraKnownMarketplaces` set across them, one `enabledPlugins` key set to `true` and then `false`, and one marketplace name defined twice. |
| 6b | An identical hook command in the drop-in and in the plugin, counted per event. |
| 6c | Hooks in the same event group compared by the hash of their stdin. |
| x1, x2 | Extra: managed hooks under `--setting-sources ""` and under `--settings '{"disableAllHooks":true}'`. |

A row reads `inconclusive` when a control failed or an agent never reached the stub, so a missing hook is never taken for a policy. Each row ends with the counts per event (SS SessionStart, UP UserPromptSubmit, PT PreToolUse, SE SessionEnd) that it was decided from.

## Versions tested

| Agent | Version | Where |
|---|---|---|
| Claude Code | 2.1.346 (pinned) | Linux: not yet run |
| Codex | 0.177.3 (pinned) | Linux: not yet run |
| Node | 22.24.0 (pinned) | container only |

## Linux results

Not run yet. Run the workflow, paste its table here and fold the answers into the design.

| Q | Answer | Evidence |
|---|---|---|
| 1 | not run | |
| 2a | not run | |
| 2b | not run | |
| 3 | not run | |
| 4a (Linux) | not run | |
| 4b | not run | |
| 5 | not answered | needs a real organisation sign-in |
| 6a | not run | |
| 6b | not run | |
| 6c | not run | |

The Mac half (4a on macOS, and Q1 to 3 and 6 on the macOS managed path) is not run either.

## Checks of the harness itself

These ran on the Mac with temporary folders in place of `/etc` and `/Library`, and the pinned agent versions. They do not answer a question, since the agents do not read those folders; they show the harness works.

*   A user-level Claude Code hook fired for SessionStart, UserPromptSubmit, PreToolUse and SessionEnd under `claude -p`, and for none of them under `--bare`.
*   A user-level Codex hook fired for all four events under `codex exec --dangerously-bypass-hook-trust` and for none without it.
*   The stub drove a real `ls` call in both agents, so PreToolUse fires.
*   Without a pin, `features.hooks = false` in the user config, `-c features.hooks=false`, `--disable hooks`, `--profile` and a `CODEX_HOME` redirect each switched the Codex hook off, so each attack is effective and a held pin means something.
*   A plugin built the way `static_trees` builds it loaded from a local-directory marketplace and ran its hooks, with `CLAUDE_PLUGIN_ROOT` pointing into the marketplace folder.

## When Claude Code or Codex changes version

Change the versions in `versions.env` (and both Codex checksums from the release's asset digests), run again, and update the tables above and the design's Open Questions.
