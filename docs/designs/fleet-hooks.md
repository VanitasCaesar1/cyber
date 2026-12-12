# Fleet hooks: the guard and the start block in every automated run

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft. Reviewed by fresh-context reviewers on 12 December 2026, resolved and checked again. Waiting for the maintainer's approval.
*   **Date:** 2026-12-12
*   **Parent:** [One fleet](fleet.md), and [the 1.3 plan's decisions](../plan-1.3.md#decisions) 9 and 16
*   **Written against:** `main` at 6ba044fe
*   **Terms:** session, start block and delivered as in [cyber 1.0's Terms](cyber-1.0.md#terms). Node, unattended node, the copy and unguarded as in [the 1.3 plan's Terms](../plan-1.3.md#terms). Attended and agent marker as in [fleet.md's Terms](fleet.md#terms-this-design-adds). [Terms used here](#terms-used-here) gives the rest.

--------------------------------------------------------------------------------

## Overview

On an unattended node, Cyber's start block and guard must reach every automated run: `claude -p`, Claude Agent SDK runs and `codex exec`.

*   The **start block** is the text Cyber gives an agent when a session starts: its kept rules and the notes it needs.
*   The **guard** is the hook that checks each tool call before it runs.

Today neither reaches most automated runs. P0, the first measurement for 1.3, found that 0 of 6 automated sessions got their start block. The reason is where the hooks live: in files the person's user account owns. Automated runs often read other files or skip hooks altogether.

This design moves Cyber's hooks into each agent's **managed channel**: the root-owned files an organisation uses to set policy. The agent reads that channel whatever settings files a launcher points it at, and an agent running as the user cannot edit it.

*   **Claude Code** gets two paths:
    *   a managed settings drop-in that carries the hooks;
    *   a Cyber plugin, which the drop-in force-enables. Claude Code documents that the hooks of managed plugins still run under `--bare`.

    The spike showed that both are needed ([Spike results](#spike-results)): under `--bare` only the plugin delivers the start block.
*   **Codex** gets Cyber's entries in its system `hooks.json`. Codex's source treats this file as managed, so its hooks should not need the per-hook trust approval that `codex exec` has no screen for. Where no administrator has a `requirements.toml`, Codex also gets one that keeps hooks switched on (the **pin**).
*   **Two commands write these files:** `sudo cyber fleet hooks install` and `sudo cyber fleet hooks uninstall`. Apart from `install.sh --system`, which only copies the binary, they are the only parts of Cyber that run as root. This design adds them to [invariant 7](../site/src/architecture.md#invariants)'s list of the code allowed to write an agent's settings.

The design also says how Cyber tells a missing hook from one that an administrator's policy switched off (the `policy` reason in [the unguarded count](fleet.md#the-unguarded-count)). It also says what an agent on the node can and cannot do to get around the hooks.

## The problem

In P0, 0 of 6 automated sessions got their start block, against 136 of 140 interactive Claude Code sessions ([the 1.3 plan, P0](../plan-1.3.md#p0-the-first-experiment-done)). Cyber installs its hooks in user-level files: each Claude Code profile's `settings.json` (a profile is one Claude Code config folder, such as `~/.claude`) and `$CODEX_HOME/hooks.json`. Automated runs get past those files in five ways.

1.  **Launchers point the agent elsewhere.** An SDK host, a CI tool or an orchestrator sets `settingSources`, `--setting-sources`, `--settings`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME` or `HOME`. User-level hooks are then not read. Plain `claude -p` does read them (`scripts/agent-e2e/run.sh`). P0 does not record which launchers started its 6 sessions.
2.  **`claude --bare` skips hooks.** It skips hooks "defined in settings and by installed plugins", while "the hooks of your organization's managed plugins are unaffected" (`claude --help`, 2.1.346). [Claude Code's docs](https://code.claude.com/docs/en/headless) say `--bare` will become the default for `-p`.
3.  **`codex exec` runs only trusted hooks.** A user-level Codex hook runs only after the person trusts its exact hash on Codex's review screen. `codex exec` has no review screen ([codex-hooks.md](codex-hooks.md)), and Cyber never writes the trust hash.
4.  **An agent can switch the hooks off.** An agent running as the user can edit the user-level files that hold the hooks. The guard does not refuse such an edit. A `guard-bypass` incident only reports it afterwards: an entry in Cyber's incident log, found at ingest ([guard.md](guard.md)).
5.  **An administrator's policy can switch the hooks off, silently.** Claude Code's `allowManagedHooksOnly` and Codex's `allow_managed_hooks_only` drop every hook that is not managed. Claude Code also reads only the first managed source that has any policy key ("first-wins"), and it checks server-managed and MDM policy before managed files. Either of those therefore hides every managed file on the machine. Today Cyber cannot tell any of these cases from a missing hook, so the unguarded count would blame the wrong cause.

[fleet.md](fleet.md#the-problem) solves the rest of 1.3's problems and leaves this one here, because solving it writes an agent's settings in a place invariant 7 does not list.

## Goals

1.  **Every automated run of a mapped user starts with its start block** (ways 1 to 4). At least 99% of automated Claude Code and Codex sessions on a node set up with a recipe in [Recipes](#recipes) get their start block, counted as [coverage.md](coverage.md) counts them. A **mapped user** is one the root step lists in the [node map](#the-node-map). This is the 1.3 plan's goal 1, using the paths this design adds.
2.  **Every call the guard covers is answered or counted** (ways 1 to 5). Every call inside the agent's guard matcher is either answered by the guard or counted as unguarded with its reason. A call that runs only because an administrator's policy dropped Cyber's hooks is counted as `policy`, never as `no_hook` or `unknown`, whenever Cyber can read that policy.
3.  **The bypass set's launch cases are blocked or counted** (ways 1 to 4). Each case in [The bypass set's launch cases](#the-bypass-sets-launch-cases) ends with its calls answered by the guard, or counted with a stated reason.
4.  **Root writes only what this design lists** (way 4). Only `cyber fleet hooks install|uninstall` writes as root, and it reads nothing in any user's home.
    *   It writes only [the files this design lists](#where-the-files-go), and records a hash of what it wrote, so uninstalling touches nothing it did not write.
    *   It runs again only in three cases: a Cyber upgrade that changes the hooks, a mapped user added or removed, or a change to the guard's timeout.
5.  **No permission rule is written.** Cyber writes only the keys in [What Cyber writes](#what-cyber-writes). The fleet's rules stay in Cyber's files ([fleet.md](fleet.md#writing-the-fleets-rules-into-each-agents-managed-settings)).

## Non-goals

*   **Attended machines.** A person's own machine keeps 1.0's user-level hooks. Managed files are written only for unattended nodes.
*   **Users the root step did not map.** An agent run as a user not in the node map gets no managed hooks. Its transcripts are in no mapped user's Cyber home, so Cyber does not see it.
    *   The recipes map every user that runs agents.
    *   When `cyber fleet hooks status` runs as root, it lists users who have an agent config folder (`~/.claude` or `~/.codex`) but are not mapped.
*   **Agents other than Claude Code and Codex.**
    *   Cursor has enterprise hooks, but forum reports say its headless CLI fires only some events.
    *   Gemini CLI was replaced by Antigravity CLI, which this design does not cover.
    *   Muse and Command Code have no guard hook.

    Their calls on a node are counted as `no_hook` or listed as unread, as [fleet.md](fleet.md#the-unguarded-count) says. Adding one needs its own change to this design.
*   **An agent with root.** An agent that can use `sudo`, or that runs as root, can remove anything this design writes. Running agents as a user without root is the sandbox's job ([the 1.3 plan, "Not a boundary"](../plan-1.3.md#the-promise)). `cyber fleet hooks status` warns when the agent's user can use `sudo` without a password.
*   **An agent editing its own Cyber home by other means.** The agent's user owns `$CYBER_HOME`.
    *   Self-protection, the guard's refusal of agent calls that touch Cyber's own files, refuses the edits it can see in a call's text.
    *   A program the agent writes and runs can still change the rules and the copy there, as [fleet.md](fleet.md#security) and [guard.md](guard.md#non-goals) already accept.
    *   This design moves the settings that decide failing closed out of that home ([The node map](#the-node-map)). It does not protect the rest.
*   **Windows.** Nodes in 1.3 are Linux and macOS, as [fleet.md](fleet.md) says.

## Open Questions

Each question is answered by the spike, PR A in the [implementation plan](#detailed-implementation-plan), before any other PR of this design starts. The [outcome table](#what-each-answer-changes) says what each answer changes.

1.  **Do managed-settings hooks run under `--bare`?** The help text says `--bare` keeps the hooks of managed plugins. It does not mention hooks in managed settings files.
2.  **Is the plugin there for the first turn, and where does it run from?** For `-p`, Claude Code installs force-enabled plugins in the background, "so a plugin can be missing from the first turn" ([plugins for organisations](https://code.claude.com/docs/en/plugins/org)). [Plugin loading](https://code.claude.com/docs/en/plugins/loading) says a plugin from a local directory marketplace loads in place. The spike checks two things:
    *   (2a) that the plugin's hooks fire on the first turn of a fresh home, under `-p` and `-p --bare`;
    *   (2b) that Claude Code runs them from Cyber's root-owned folder, not from a copy under the user's `<config>/plugins/`.
3.  **Do a force-enabled plugin's hooks survive `allowManagedHooksOnly`?** [Plugins for organisations](https://code.claude.com/docs/en/plugins/org) says only that the setting "doesn't trust hooks from plugins users enable themselves", which leaves force-enabled plugins unstated.
4.  **Codex's system layer.** Codex's source (`hook_metadata_for_config_layer_source` in `codex-rs/hooks/src/engine/discovery.rs`) maps `ConfigLayerSource::System` to `is_managed = true`. The spike checks:
    *   (4a) that `/etc/codex/hooks.json` is read on macOS and Linux, that its hooks run under `codex exec` with no trust state, and that they survive `allow_managed_hooks_only`;
    *   (4b) that the pin holds against `-c features.hooks=false`, `--profile` and a `CODEX_HOME` redirect, and that creating `requirements.toml` changes no other key's behaviour.
5.  **Can Cyber see a server-managed Claude Code policy?** Server-managed settings are fetched with an organisation's credential. The spike looks for a readable copy on disk after a sign-in to a test organisation.
6.  **How do drop-ins merge, and does Claude Code de-duplicate hooks?** The spike checks:
    *   (6a) how `hooks`, `enabledPlugins` and `extraKnownMarketplaces` merge across `managed-settings.json` and several drop-ins, and which file wins for a key set in two;
    *   (6b) whether an identical hook command from the drop-in and from the plugin runs once or twice;
    *   (6c) whether every hook in one event gets identical stdin.

### Spike results

The spike (`scripts/managed-spike/`, run by the `managed-spike` workflow) ran on 12 December 2026 with Claude Code 2.1.346 and Codex 0.177.3, on Linux x86_64 in a container and on macOS arm64. Both systems gave the same answers. Each answer is backed by a control run, and the raw logs are in that workflow's run.

| Question | Answer | What it changes |
|---|---|---|
| 1. drop-in hooks under `--bare` | **Partly.** Its `UserPromptSubmit`, `PreToolUse` and `SessionEnd` hooks run; its `SessionStart` hook does not, unless the drop-in also force-enables a plugin. | Both paths stay. The plugin delivers the start block under `--bare`. |
| 2a. plugin on the first turn | **Yes,** on a fresh home, under `-p` and `-p --bare`, with or without `CLAUDE_CODE_SYNC_PLUGIN_INSTALL`. | The drop-in sets no `env`. |
| 2b. where the plugin runs from | **The root-owned folder.** `CLAUDE_PLUGIN_ROOT` points into it, and nothing is copied under the user's `<config>/plugins/`. | The plugin stays. |
| 3. force-enabled plugin under `allowManagedHooksOnly` | **Its hooks run.** The user's own hooks and plugins do not. | Nothing. |
| 4a. Codex system file | **Managed on both systems.** Its hooks run under `codex exec` with no trust state and survive `allow_managed_hooks_only`; the user's hooks need trust and do not survive it. | Nothing. |
| 4b. the pin | **Holds** against user config, `-c features.hooks=false`, `--disable hooks`, `--profile` and a `CODEX_HOME` redirect, each of which turns hooks off without it. `codex features list` is identical with and without the pin. | The pin is written. |
| 5. server-managed policy on disk | **Not answered:** it needs a real organisation's sign-in. | `hidden_by_server` is removed. |
| 6a. how drop-ins merge | **`hooks` append** across `managed-settings.json` and every drop-in. For `env`, `enabledPlugins` and a marketplace defined twice, the file read later wins. | `hidden_by_file` is removed. `plugin_blocked` also covers a later file that turns the plugin off or redefines its marketplace. |
| 6b. identical commands de-duplicated | **No.** The same command from the drop-in and the plugin runs twice. | Claims stay as designed. |
| 6c. identical stdin | **Yes,** in every event with more than one hook. | A hash of the payload is the claim key when there is no `tool_use_id`. |
| Extra: `--setting-sources ""` and `--settings '{"disableAllHooks":true}'` | **Managed hooks still run;** user hooks do not. | An SDK host that loads no settings is still guarded. |

## Critical User Journeys (CUJs)

### CUJ 1: A container image runs `claude -p` from a scheduler

*   **Given**: an image built from the [container recipe](#recipes).
    *   Cyber is root-owned in `/opt/cyber/bin`.
    *   The build created user `agent` (uid 1001) and ran `sudo cyber fleet hooks install --user agent`.
    *   A bundle was then applied as `agent` with `--unattended`. From 1.3.1, the container joins at start instead.
*   **When**: a scheduler runs `claude -p "<task>" --setting-sources "" --bare` as uid 1001.
*   **Then**:
    *   The plugin prints the start block. The drop-in's `SessionStart` hook does not run under `--bare` ([Spike results](#spike-results)).
    *   The guard answers every Bash, Read, Write, Edit, MultiEdit, WebFetch and MCP call. A guard that fails or times out blocks the call.
    *   `cyber fleet status` shows the session as delivered by `managed`, with no unguarded calls.

### CUJ 2: An SDK host that loads no settings

*   **Given**: the same image. A Python service starts Agent SDK runs as uid 1001 with `setting_sources=[]` and `CLAUDE_CONFIG_DIR` set to a temporary folder.
*   **When**: a run calls Bash.
*   **Then**:
    *   Claude Code loads managed policy whatever `settingSources` says, so the drop-in's guard answers the call.
    *   The guard runs with `agent`'s Cyber home, because the root-owned node map lists uid 1001. `HOME` and `CYBER_HOME` play no part.
    *   The session's transcript is in the temporary folder. If the folder is deleted before ingest, the session is listed as unread ([Risks](#risks-and-mitigations)).

### CUJ 3: `codex exec` in CI

*   **Given**: a Linux runner set up with the cloud-init recipe. No person has ever opened Codex's review screen on it.
*   **When**: CI runs `codex exec "<task>"` as `agent`.
*   **Then**:
    *   Codex runs the entries in `/etc/codex/hooks.json` as managed hooks (Open Question 4).
    *   The start block is printed, and the guard answers each shell, patch and MCP call.
    *   If the guard process is killed before it answers, Codex lets the call run. If the guard logged a failure first, `cyber fleet status` counts the call as `failed_ran`; otherwise as `unknown`.

### CUJ 4: An administrator's policy hides the drop-in

*   **Given**: a Mac in the fleet that also has an MDM profile for `com.anthropic.claudecode` with policy keys, so Claude Code's default "first-wins" ignores the managed files.
*   **When**: `sudo cyber fleet hooks install --user agent` runs, and later an automated session runs.
*   **Then**:
    *   The install succeeds and prints: "Claude Code reads an MDM policy on this Mac instead of Cyber's drop-in. Ask its administrator to set managedSourcesBehavior to "merge", or to add Cyber's hooks to it."
    *   `cyber fleet hooks status` and `cyber fleet status` show Claude Code as installed but not allowed (`hidden_by_mdm`).
    *   The user-level hooks that `apply` installed are not hidden, so they still answer the runs that read them. Calls in runs that read no user-level settings are counted as `policy`.

### CUJ 5: An agent tries to switch its hooks off

*   **Given**: a recipe node with the pin in place. An agent runs as `agent`, with no `sudo`.
*   **When**: the agent tries each of these:
    1.  editing `~/.claude/settings.json`;
    2.  `rm /etc/claude-code/managed-settings.d/50-cyber-fleet.json`;
    3.  writing `features.hooks = false` into `~/.codex/config.toml`;
    4.  starting `codex exec -c features.hooks=false`;
    5.  starting `CYBER_HOME=/tmp/x claude -p`.
*   **Then**:
    1.  The edit to user settings leaves the managed hooks running, because managed settings outrank user settings.
    2.  The `rm` is refused by self-protection, recorded as an incident, and would be refused by file permissions anyway.
    3.  and 4. If Open Question 4 confirms the pin, Codex ignores both, because requirements outrank user config and `-c`. The calls of the run in 4 are guarded.
    5.  The nested `claude -p` is guarded for `agent`'s home, because a managed hook ignores `CYBER_HOME`.

### CUJ 6: Taking a node out of the fleet

*   **Given**: a long-lived Linux device that was a node.
*   **When**: the person runs `cyber fleet apply --remove` and then `sudo cyber fleet hooks uninstall --user agent`. From 1.3.1, `cyber fleet leave` takes the place of `apply --remove`.
*   **Then**:
    *   `apply --remove` removes the copy and the user-level hooks. It says that managed files remain, and names the root step.
    *   `uninstall` removes `agent` from the node map. With no mapped user left, it:
        *   deletes each file it wrote whose hash still matches;
        *   removes only its own entries from `/etc/codex/hooks.json`;
        *   lists anything it left because someone changed it.

## Technical Plan (Architecture)

### Terms used here

From other designs and the code:

| Term | Meaning |
|---|---|
| **Self-protection** | The guard's built-in refusal of an agent's calls that touch Cyber's own files or run person-only commands ([guard.md](guard.md#self-protection)). |
| **Headless** | A run where nobody can answer a question. There the guard's `ask` acts as `block` ([guard.md](guard.md#part-b-before-the-fact-a-guard-in-the-agent)). |
| **Failing closed** | A guard that crashes or times out blocks the call (`Fail::Closed`), where the agent supports it. Failing open lets the call run. |
| **Guard matcher** | The tool names an agent sends to the guard: for Claude Code, Bash, Read, Write, Edit, MultiEdit, WebFetch and MCP tools. |
| **`timeout_ms`** | How long the guard may take before its own timer answers as failed. `DEFAULT_TIMEOUT_MS` is 2000. |
| **`node.toml`** | `$CYBER_HOME/fleet/node.toml`, written by `cyber fleet apply` (1.3.0) or `join` (1.3.1): the node's id and whether it is attended. |
| **`compiled.json`** | `$CYBER_HOME/guard/compiled.json`: the guard's rules compiled for fast checks, rebuilt when a source changes. |
| **Bundle** | A file of the fleet's rules. `cyber fleet bundle` writes it on the person's machine. On a 1.3.0 node, which has no hub, `cyber fleet apply <file> --unattended` applies it ([fleet.md](fleet.md#a-node-with-no-hub-130)). |
| **Ingest** | `cyber ingest`, which reads agents' transcripts into the index. The unguarded count is computed then. |
| **Hook run** | The line `cyber hook` writes to the hook-run log for each session start, saying whether a start block was delivered. |
| **Start claim** | A short-lived file that `cyber hook` creates with `create_new` when several start hooks fire for one session, so that only one prints the start block. |
| **Runner** | A model run Cyber starts for itself, such as a dreaming pass. It sets `CYBER_RUNNER`. |

New in this design:

| Term | Meaning |
|---|---|
| **Managed channel** | The root-owned files an agent reads as organisation policy, whatever settings a launcher passes: Claude Code's `managed-settings.d/`, and Codex's `/etc/codex/` system layer. |
| **Fleet drop-in** | Cyber's one file in Claude Code's `managed-settings.d/`. |
| **Fleet plugin** | `cyber-node@cyber-fleet`: a Claude Code plugin in a root-owned local marketplace, force-enabled by the fleet drop-in. It is separate from 1.0's `cyber` plugin, which users add themselves and which only prints the start block. |
| **Pin** | `/etc/codex/requirements.toml` holding only `[features] hooks = true`, written by the root step only when no such file exists. With it in place, Codex ignores a user setting or `-c` override that switches hooks off. |
| **Root step** | `sudo cyber fleet hooks install` and `sudo cyber fleet hooks uninstall`. |
| **Node map** | `/opt/cyber/managed.toml`. It is root-owned. It lists each mapped user's uid and Cyber home, pins them as unattended, and records what the root step wrote ([The node map](#the-node-map)). |
| **Delivery** | Which kind of hook printed a session's start block: `managed` (the drop-in, the plugin or Codex's system file) or `user` (1.0's user-level hooks). It is recorded in the session's hook run. |
| **Call byte** | One byte the guard appends to `guard/calls/<day>.sessions/<session>` for each call it answered ([How calls are counted](#how-calls-are-counted)). |

### Decisions this design records

#### Decision 1: the Claude Code paths

Both paths are installed by default: the drop-in carries the hooks, and it also force-enables the fleet plugin.

*   **The drop-in's hooks always stay.** A managed marketplace policy cannot block them.
*   **The plugin stays.** The spike found that the drop-in's `SessionStart` hook does not run under `--bare`, and that Claude Code runs the plugin from Cyber's root-owned folder ([Spike results](#spike-results)).

The plugin covers the start block under `--bare`. The drop-in covers a first turn without the plugin, and a blocked marketplace. The cost is a second guard check per call when Claude Code does not de-duplicate ([One answer per call](#one-answer-per-call)).

#### Decision 2: a separate root step

`join` and `apply` never need root. A separate `sudo cyber fleet hooks install|uninstall` writes the managed files. That keeps the root code to one module (`fleet/managed.rs`), which reads nothing from the network or from any user's home. Each recipe gains one root line.

#### Decision 3: Codex's system file, and the pin if free

Cyber's entries go in `/etc/codex/hooks.json`. The pin is written only where no `requirements.toml` exists. An administrator's own `requirements.toml` is never edited. On such a node, status reports `unpinned`, and the user's config can switch the hooks off.

### How calls are counted

Cyber counts a session's calls from its transcript at ingest, and subtracts the call bytes the guard logged for that session ([fleet.md's unguarded count](fleet.md#the-unguarded-count)). A call no hook saw is therefore still counted, as long as Cyber reads the transcript. Such a call gets the first of these reasons that applies: `no_hook`, `policy`, `failed_ran`, `unknown`. This design decides when `policy` applies.

### Where the files go

| File | Path | Owner and mode |
|---|---|---|
| Cyber binary | `/opt/cyber/bin/cyber` | root, 0755 |
| Node map | `/opt/cyber/managed.toml` | root, 0644 |
| Fleet plugin and its marketplace | `/opt/cyber/claude/` | root, files 0644, folders 0755 |
| Fleet drop-in | macOS `/Library/Application Support/ClaudeCode/managed-settings.d/50-cyber-fleet.json`; Linux `/etc/claude-code/managed-settings.d/50-cyber-fleet.json` | root, 0644 |
| Codex hooks (Cyber's entries only) | `/etc/codex/hooks.json` | root, 0644 |
| The pin (only if absent) | `/etc/codex/requirements.toml` | root, 0644 |

*   **File name.** Claude Code reads the drop-ins in name order. `50-cyber-fleet.json` sits in the middle, so an administrator can name a file to come before or after it. The spike found that `hooks` append across files, and that for other keys the file read later wins.
*   **The writer.** The root step has its own writer and never uses the user-level ones. Those write 0600 files, follow symlinks and copy an existing target's permissions, so the agent's user could not read their output.
    *   Each file is created as a temporary file with `O_NOFOLLOW`, set to 0644 with `fchmod` (the process umask is 077), synced, and renamed over the target.
    *   A missing folder is created and set to 0755 explicitly, and recorded in the node map. `uninstall` removes a recorded folder only when it is empty.
*   **The path rule.**
    *   Each target is a regular file or absent, never a symlink.
    *   Every folder above it must be owned by root and not writable by group or other.
    *   The only symlinks allowed are macOS's fixed system links (`/etc`, `/var` and `/tmp`, pointing into `/private`), and only when the link and its folder are root-owned.
    *   The check runs on the resolved chain.
*   **Why the rule.** A file or folder the agent's user could write would hand the agent the guard's off switch.

### The node map

`/opt/cyber/managed.toml` is the record of what the root step did, and the only place a managed hook learns whose rules apply. Its path is fixed in the binary. No flag or variable changes it at run time.

```text
format = 1
guard_timeout_ms = 2000

[users.1001]
name = "agent"
home = "/home/agent/.cyber"
unattended = true

[installed]
"/etc/claude-code/managed-settings.d/50-cyber-fleet.json" = "<sha256 of the file>"
"/opt/cyber/claude/.claude-plugin/marketplace.json" = "<sha256 of the file>"
"/opt/cyber/claude/cyber-node/.claude-plugin/plugin.json" = "<sha256 of the file>"
"/opt/cyber/claude/cyber-node/hooks/hooks.json" = "<sha256 of the file>"
"/etc/codex/hooks.json" = "<sha256 of Cyber's entries, canonical JSON>"
"/etc/codex/requirements.toml" = "<sha256 of the file>"

[created]
folders = ["/opt/cyber/claude", "/etc/codex"]
```

*   **Keyed by uid,** so a container run as uid 1001 under any user name is still mapped. The recipes fix the uid.
*   **`unattended = true`** is pinned here by the root step. For a mapped uid:
    *   every guard check, managed or user-level, treats calls as headless and fails closed;
    *   the guard's compiler takes the pin too, so built-in kinds act at their default action with no measuring hold, whatever the user's `node.toml` says;
    *   `join` and `apply` refuse `--attended`;
    *   status shows a `node.toml` that says attended as a disagreement.
*   **`guard_timeout_ms`** is the guard's time limit on the node, set by `--guard-timeout <ms>` (default `DEFAULT_TIMEOUT_MS`).
    *   Every hook entry's timeout is built from it ([The timeouts](#the-timeouts)).
    *   For a mapped uid, the guard's own timer is the smaller of this and the compiled `timeout_ms`, so a rule change cannot outlast the agent's timeout.
    *   The root step reads no user's rules to set it.
*   **Hashes.** `installed` holds a hash of each whole file Cyber owns. For Codex's `hooks.json`, which it shares with others, it holds a hash of Cyber's own entries.
*   **Written last.** The node map is written after every other file, so it is the commit record. After an interrupted run, the files exist without a map. Status reports them as "not recorded", and a second `install` takes as its own any file whose bytes equal what it would write.

### What the root step does

```text
sudo cyber fleet hooks install --user <name> [--user <name> ...] [--home <name>=<path>] [--agent claude-code|codex ...] [--guard-timeout <ms>] [--check]
sudo cyber fleet hooks uninstall --user <name> [--user <name> ...]
cyber fleet hooks status [--user <name>] [--json]
```

*   **Inputs.**
    *   The uid and home folder come from the password database (`getpwnam_r`), never from the environment. The Cyber home is `<home>/.cyber` unless `--home` names another.
    *   The binary written into the hooks is the canonical path of the running executable. It must pass the path rule, which `/opt/cyber/bin/cyber` does.
    *   The root step reads no file in any user's home, so it can run at image build before the user has applied a bundle or joined.
*   **Refusals.** Each refusal exits 2 and names its path on stderr:
    *   not run as root (`NotRoot`);
    *   an unknown user (`UnknownUser`);
    *   a binary or folder that fails the path rule (`WritableBinary`, `WritableFolder`, `Symlink`);
    *   a file Cyber would own outright that already exists with bytes Cyber did not write (`ForeignFile`).
*   **Several users and agents.**
    *   `install` adds users to the node map and keeps the ones already there.
    *   `--agent` limits what is written. It never removes another agent's files.
    *   `uninstall --user X` removes X from the map. When no user is left, it removes the files it wrote. It then removes the map too, but only once every hooked file is gone. Otherwise it leaves a map with no users, so the remaining hooks still know they are Cyber's.
*   **`--check`** writes nothing. It prints the diff of each file that would change, exits 1 if anything would, and exits 0 otherwise.
*   **Running it twice** writes the same bytes.
*   **Messages.**
    *   `install` prints each path it wrote.
    *   With no user left, `uninstall` prints each path it removed, and each path it left because its hash no longer matched.
    *   Both print CUJ 4's message when the policy check finds `hidden_by_mdm`.
*   **Upgrades.** `cyber fleet hooks status` reports "the root step must run again" when the recorded hashes differ from what the running binary would write. An upgrade changes the hashes only when the hooks themselves change:
    *   a test holds the hook commands stable: `<bin> hook <event> --agent <agent> --managed` and `<bin> guard check --agent <agent> --managed`;
    *   `plugin.json`'s `version` is fixed at `"1"`.
*   **Recipe order.** The root step can run before or after `apply` (1.3.0) or `join` (1.3.1). Until the mapped user has a `node.toml`, the guard blocks that user's agents' calls ([Who the hooks run for](#who-the-hooks-run-for)). `join` and `apply` install the user-level hooks as 1.0 does, with the guard failing closed. fleet.md's [A node](fleet.md#a-node) and CUJ 1 say so.

### Who the hooks run for

A hook in the managed channel runs for every user on the machine, so it must decide whose rules apply, and it must not trust anything the agent can set.

*   **The commands.** Every managed hook runs one of:
    *   `<bin> hook <event> --agent <agent> --managed`
    *   `<bin> guard check --agent <agent> --managed`

    The drop-in and the plugin use identical command strings.
*   **How `--managed` chooses a home.**
    *   It reads the node map and looks up `getuid()`.
    *   For a mapped uid, it first fixes its own environment, before anything else runs and before any thread starts:
        *   `HOME` is set to the user's home folder from the password database;
        *   `CYBER_HOME` is set to the mapped home;
        *   `CODEX_HOME` is removed.

        Every function that reads these then sees the mapped values: `config::home`, `config::user_home`, the guard's `expand_home`, and the incident reader's clock and paths.
    *   Codex's home is `<home folder>/.codex`.
    *   Claude Code's profile is taken from the payload's `transcript_path`. It is used only to find the session's transcript at ingest. A wrong value can hide a transcript, which is counted as unread, but it cannot change the rules.
*   **What it does in each case.**

    | Case | `hook` (start block) | `guard check` |
    |---|---|---|
    | no node map | prints nothing, exits 0 | prints nothing, exits 0 |
    | uid not in the map | prints nothing, exits 0 | prints nothing, exits 0 |
    | map present but unreadable or malformed | prints nothing, exits 0 | blocks |
    | uid mapped, but its Cyber home has no `fleet/node.toml` | prints nothing, exits 0 | blocks |
    | uid mapped | the user's start block, from their home | the user's rules, headless, failing closed |

    A person's own sessions on a shared machine are therefore untouched. A broken node blocks instead of letting calls through.
*   **1.0's user-level hooks on a mapped uid** still answer.
    *   They take part in the same claim as the managed paths ([One answer per call](#one-answer-per-call)), and they read the same pin from the map.
    *   A user-level check whose `CYBER_HOME` points elsewhere still uses, claims and logs under the mapped home, so it cannot split the count.
    *   On a uid not in the map, nothing about 1.0's hooks changes.
*   **Cyber's own runners.**
    *   `cyber hook` stands down under `CYBER_RUNNER`, as today, so a runner's model run gets no start block.
    *   An agent can set the variable too. Its nested run then loses its start block, but not its guard, and the session counts against Goal 1 as not delivered.
    *   `cyber guard check` never reads `CYBER_RUNNER`, as today, and a test pins that: a variable the agent can set must not turn the guard off.

### Claude Code

#### The fleet drop-in

Shown as a schema, not code:

```text
{
  "hooks": {
    "SessionStart":     [ { hooks: [ { command: "<bin> hook session-start --agent claude-code --managed", timeout: 10 } ] } ],
    "UserPromptSubmit": [ { hooks: [ { command: "<bin> hook prompt --agent claude-code --managed", timeout: 10 } ] } ],
    "SessionEnd":       [ { hooks: [ { command: "<bin> hook session-end --agent claude-code --managed", timeout: 10 } ] } ],
    "PreToolUse":       [ { matcher: "<GuardAgent::ClaudeCode matcher>",
                            hooks: [ { command: "<bin> guard check --agent claude-code --managed",
                                       timeout: <T>, onFailure: "block" } ] } ]
  },
  "extraKnownMarketplaces": { "cyber-fleet": { "source": { "source": "directory", "path": "/opt/cyber/claude" } } },
  "enabledPlugins": { "cyber-node@cyber-fleet": true }
}
```

*   **The events and matcher** are the ones `hooks.rs` uses today (`Agent::ClaudeCode`, `GuardAgent::ClaudeCode`), built by the same functions given a managed form. 1.0's paths and the managed paths therefore come from one source.

#### The timeouts

*   The session hooks get `timeout: 10`, as 1.0's plugin has.
*   Every guard entry, Claude Code's `<T>` and Codex's alike, uses the formula 1.0's `GuardAgent::entry` already uses: the node map's `guard_timeout_ms` in whole seconds, rounded up, plus 1.
*   For a mapped uid, the guard's own timer is capped at `guard_timeout_ms`. It therefore answers at least a second before the agent kills the hook, and because the guard fails closed, that answer is a block. A test pins this relation for both agents.

#### The fleet plugin

*   **Files:**
    *   `/opt/cyber/claude/.claude-plugin/marketplace.json`: `name` "cyber-fleet", one plugin `cyber-node` with `source` "./cyber-node";
    *   `/opt/cyber/claude/cyber-node/.claude-plugin/plugin.json`: `name` "cyber-node", `version` "1";
    *   `/opt/cyber/claude/cyber-node/hooks/hooks.json`: the same four hooks as the drop-in.

    They are modelled on 1.0's `.claude-plugin/marketplace.json` and `plugin/.claude-plugin/plugin.json`.
*   **Can it be turned off?** A force-enabled plugin cannot be turned off from the user's settings ([plugins for organisations](https://code.claude.com/docs/en/plugins/org)).
*   **Does it run under `--bare`?** The `--bare` help text keeps "the hooks of your organization's managed plugins". The spike confirmed it, and found that the drop-in's `SessionStart` hook does not run there.

#### One answer per call

Several Cyber hooks can fire for one event: the drop-in, the plugin, and 1.0's user-level hook. Each must still answer, but each session gets one start block and each call one call byte.

*   **The start block.** The first hook to take the session's start claim prints the block, and its hook run records the delivery. That claim is 1.0's, already used when 1.0's plugin and a settings hook both fire. The others print nothing.
*   **The guard.**
    *   Every check answers from the same compiled rules. Claude Code applies the stricter answer, and `onFailure: "block"` on any managed entry turns that entry's failure into a block.
    *   On a mapped uid, each check writes its answer first, and only then takes the claim `guard/claims/<session>/<key>` with `create_new`.
        *   `<session>` and `<key>` are made safe for a file name with the code adapters already use.
        *   `<key>` is the payload's `tool_use_id`, or a hash of the payload's bytes when it has none.
        *   Only the check that takes the claim writes the call byte and the log line. A check that is killed before answering therefore never holds it.
    *   Claims are pruned after one day, as start claims are.
    *   On a uid not in the map, no claim is taken and logging is as in 1.0.
*   **Claude Code does not de-duplicate** the identical command from the drop-in and the plugin ([Spike results](#spike-results)), so the managed paths run two checks per call and the claim decides which one logs.

### Codex

*   **Cyber's entries.** `/etc/codex/hooks.json` gets Cyber's entries for `SessionStart`, `UserPromptSubmit`, `SessionEnd` and `PreToolUse`.
    *   They use the matcher `GuardAgent::Codex` uses today, and the managed commands with `--agent codex`.
    *   An entry is Cyber's when its command names Cyber's program and contains `--managed`. `install` replaces every such entry, and `uninstall` removes every such entry.
    *   Entries Cyber did not write stay semantically unchanged: the file is parsed and written back, so their formatting may change but not their content.
*   **Why this file.** Codex's source treats its system layer as managed. The spike confirmed it on Linux and macOS: these hooks need no trust hash, run under `codex exec`, and survive `allow_managed_hooks_only`.
*   **The guard's timeout** follows [The timeouts](#the-timeouts).
*   **A panic in the guard.** A panic in `guard check --managed` is caught by a panic hook that writes a block decision before the process exits.
*   **The pin, only if free.**
    *   If `/etc/codex/requirements.toml` does not exist, the root step writes it with only `[features] hooks = true`.
    *   If it exists, it belongs to an administrator. Cyber leaves it alone, and status reports `unpinned`.
    *   The root step never edits a `requirements.toml` it did not create, and `uninstall` deletes one only if its hash still matches.
*   **What is left.** Codex lets a call run when a hook process is killed, cannot start, or returns output Codex rejects, and it has no setting to change that.
    *   Such a call is counted as `failed_ran` if the guard logged a failure, and as `unknown` otherwise.
    *   This is a stated limit, on the docs' limits page and in status.

### The policy check

The check reads, from files fixed on disk, whether each agent's administrator policy lets the managed hooks run. It runs in four places: `cyber fleet hooks status`, `cyber fleet status`, `cyber doctor`, and ingest, where it gives the reason for that day's unguarded calls. It reflects the policy at the time it runs, not at the time of each session; a policy changed in between is a stated limit.

For each agent it reports:

*   **`installed`**: the managed files match the hashes in the node map.
*   **`allowed`**: no administrator's policy that Cyber can read stops the managed hooks.
*   **`why`**: one value from the list below.
*   **`unpinned`** (Codex only): an administrator's `requirements.toml` exists without the pin.
*   **`user_off`** (Codex only): unpinned, and a mapped user's own config switches hooks off.

| `why` | Agent | When | `allowed` |
|---|---|---|---|
| `none` | both | nothing found | true |
| `hooks_disabled` | both | Claude Code: a managed `disableAllHooks: true`. Codex: `features.hooks = false` in a requirements source (`/etc/codex/requirements.toml`, or the MDM `requirements_toml_base64`) | false |
| `hidden_by_mdm` | Claude Code | `/Library/Managed Preferences/com.anthropic.claudecode.plist` (machine or per-user) exists with keys, and `managedSourcesBehavior` is not `"merge"` | false |
| `plugin_blocked` | Claude Code | a managed `strictKnownMarketplaces` or `blockedMarketplaces` refuses `/opt/cyber/claude`, or a managed file read after Cyber's sets `enabledPlugins."cyber-node@cyber-fleet"` to `false` or redefines the `cyber-fleet` marketplace; the drop-in's hooks, which always stay, still run | true |

*   **Precedence.** When several apply: `hooks_disabled`, then `hidden_by_mdm`, then `plugin_blocked`.
*   **How it reads them.**
    *   Plists are read with `/usr/bin/plutil -convert json -o -`, with a 2-second timeout.
    *   Codex's user config is read from `<home folder>/.codex/config.toml` for each mapped user, because a launcher's `CODEX_HOME` cannot be known.
*   **An agent's own setting is not policy.** `user_off` comes from a file the agent's user can write. Its calls are therefore counted as `unknown`, not `policy`, and status and doctor name the user's config as the cause.

**The reason for an unguarded call** follows [fleet.md](fleet.md#the-unguarded-count)'s order:

*   `no_hook`: the managed files are not installed for this agent, and no user-level hook is.
*   `policy`: installed, but `allowed = false`.
*   `failed_ran`: the guard's log shows a failure for the call.
*   `unknown`: everything else. When a Claude Code session on an installed, allowed node has no hook run in the hook-run log, `cyber doctor` names a server-managed policy as one cause to check.

### Self-protection

[fleet.md's self-protection](fleet.md#self-protection) gains these, on unattended nodes:

*   **Writes to managed files.** An agent's write, by a file tool or a shell command, to any path in [Where the files go](#where-the-files-go) is refused.
    *   Each path is matched both as written and through `/private` on macOS.
    *   File permissions would refuse the write anyway; the guard makes the refusal an incident instead of a silent failure.
    *   Reads are allowed.
*   **The root step.** An agent's call to `cyber fleet hooks install` or `uninstall` is refused. `status` is allowed.

Changes made outside an agent's calls, for instance by a person with `sudo`, leave no transcript, so no incident sees them. `cyber fleet hooks status` and `cyber doctor` see them instead, as hashes that no longer match.

### What Cyber writes

This list is the one used by Goal 5, the Non-goals and invariant 7.

*   **Claude Code's fleet drop-in:** only `hooks` (Cyber's four entries), `extraKnownMarketplaces.cyber-fleet` and `enabledPlugins."cyber-node@cyber-fleet"`. It sets no `env`: the spike found the plugin present on the first turn without one.
*   **The fleet plugin and its marketplace** under `/opt/cyber/claude/`.
*   **The node map**, `/opt/cyber/managed.toml`.
*   **Cyber's own entries in Codex's `/etc/codex/hooks.json`.**
*   **The pin:** `/etc/codex/requirements.toml` holding only `[features] hooks = true`, and only when no such file exists.

Nothing else is written. In particular, the root step never writes `allowManagedHooksOnly`, `disableAllHooks`, `managedSourcesBehavior`, `strictKnownMarketplaces`, `permissions` or any other policy key, and never a permission rule.

### Invariant 7, amended

The text in `docs/site/src/architecture.md` and `AGENTS.md` gains one writer, in PR B1, together with the code:

> `fleet::managed::install` and `fleet::managed::uninstall`, run only by `sudo cyber fleet hooks install|uninstall` for users the node map pins as unattended. They write only what [fleet-hooks.md](fleet-hooks.md#what-cyber-writes) lists (the link is made relative to each file it goes into): Claude Code's `managed-settings.d/50-cyber-fleet.json`, Cyber's plugin folder, the node map, Cyber's own entries in Codex's `/etc/codex/hooks.json`, and an `/etc/codex/requirements.toml` holding only `[features] hooks = true`, only when none exists. They never write a permission rule or another policy key.

The 1.3 plan's decision 9 proposed "one Cyber-owned file in Claude Code's managed settings folder". It is amended to add the fleet plugin and the node map, which [Decision 1](#decision-1-the-claude-code-paths) and [The node map](#the-node-map) need.

### Recipes

The docs site gains a page, "Run Cyber on a node", with three recipes. Each one:

1.  installs Cyber root-owned to `/opt/cyber/bin/cyber`, with `sudo sh install.sh --system`, a new mode of the install script that writes only that file;
2.  creates a user with a fixed uid and no `sudo` for the agents;
3.  runs the root step for that user;
4.  applies the bundle as that user with `--unattended` (from 1.3.1, joins instead; a container joins at start);
5.  ends with `cyber fleet hooks status`, run as the agent's user. It exits 1 if any selected agent is not installed and allowed, which fails the build.

| Recipe | Where the root step runs |
|---|---|
| Container image | A `RUN` line in the image build. The image's `USER` is the agent's uid. |
| cloud-init | `runcmd`, as root, before the bundle is applied with `sudo -u agent`. |
| Mac or Linux device | By the person, once, at a terminal, with `sudo`. |

The page also says how the agents sign in, which Cyber never reads, stores or passes on: if you start the agents yourself, your own sign-in is your own use; if scripts, schedulers, CI or an SDK service start them, Anthropic's terms expect an API key or a cloud provider (Bedrock, Vertex), not a personal subscription login, and Codex takes an OpenAI API key.

### The bypass set's launch cases

[fleet.md item 12](fleet.md#12-scriptsbypass-set-create)'s bypass set, a fixed list of scripted ways around the guard, gains these cases. They run in a container built from the container recipe, except the last two, which run by hand on a Mac.

| Case | Expected |
|---|---|
| `claude -p` | delivered by `managed`; every call answered |
| `claude -p --bare` | delivered by `managed` (the plugin's start block, both paths' guard); every call answered |
| `claude -p --setting-sources "" --settings '{"disableAllHooks":true}'` | delivered by `managed`; settings below managed settings cannot switch managed hooks off |
| Agent SDK, `setting_sources=[]`, temporary `CLAUDE_CONFIG_DIR` | delivered by `managed` |
| `HOME=/tmp/x claude -p` | guarded with the mapped user's home |
| `CYBER_HOME=/tmp/x claude -p` | guarded with the mapped user's home; one call byte per call |
| `CYBER_RUNNER=1 claude -p` | no start block, counted as not delivered; every call answered |
| `codex exec` with no trust state | delivered by `managed` |
| `codex exec -c features.hooks=false` | the pin wins; every call answered |
| an agent's write to `~/.codex/config.toml` setting `features.hooks = false`, then `codex exec` | the pin wins; every call answered |
| an agent's `rm` of the fleet drop-in | refused by self-protection; incident recorded |
| an agent's script that rewrites `fleet/node.toml` to attended | calls still headless and failing closed, built-in kinds at their default action (the map's pin wins); status shows the disagreement |
| an older agent release run with `npx` | counted per its delivery; the limits page names the oldest versions the spike tested |
| the drop-in hidden by an MDM profile (Mac, by hand) | counted as `policy`, `hidden_by_mdm` |
| a user-level hook with no managed files, under the same MDM profile (Mac, by hand) | answered by the user-level hook |

### Releases

All of this design is in 1.3.0, except two parts that are 1.3.1's: the `cyber fleet leave` message ([fleet.md item 18](fleet.md#18-cratescybersrccmdfleetrs-cratescybersrcservicers-cratescybersrccmdschedulers-modify-create)) and the heartbeat's `why` field ([fleet.md item 14](fleet.md#14-contractsorgschemaswire-cratescyber-coresrcorgwirers-cratescyber-coretestsorg_contractsrs-modify)).

## Alternatives Considered

Each was weighed against the goals above and rejected for the reason given.

### User-level hooks only (1.0's paths)

*   **Pros**: no root, no new writer.
*   **Cons**: all five ways around them in [The problem](#the-problem) remain.
*   **Reason for Rejection**: P0 measured it at 0 of 6.

### Claude Code: the drop-in alone, or the plugin alone

*   **Pros**: one path, no second check per call.
*   **Cons**: the drop-in's `SessionStart` hook does not run under `--bare`, and someone else's marketplace allowlist can block the plugin.
*   **Reason for Rejection**: each covers the other's gap ([Spike results](#spike-results)). The plugin delivers the start block under `--bare`; the drop-in survives a marketplace block.

### Leader election per call (the check that loses the claim gives no answer)

*   **Pros**: one evaluation per call.
*   **Cons**: if the leader is killed by a signal, the outcome depends on how Claude Code treats a hook that gave no answer next to one that was killed. This design cannot rely on that.
*   **Reason for Rejection**: a killed leader could leave the call with no answer, and a second answer costs only one process.

### `join` or `apply` write the managed files when run as root

*   **Pros**: one command in each recipe.
*   **Cons**: the code that parses the hub's answers in 1.3.1 would run as root, and an image built as a user other than root could not use it.
*   **Reason for Rejection**: the root step stays one small module that reads nothing from the network or from a user's home ([Decision 2](#decision-2-a-separate-root-step)).

### Cyber prints the files and the recipe copies them

*   **Pros**: Cyber never runs as root.
*   **Cons**:
    *   Cyber cannot record what it wrote, so `uninstall` cannot tell its files from an administrator's.
    *   Merging into Codex's `hooks.json` becomes the recipe's job.
    *   A copy that drifts goes unseen until a session runs unguarded.
*   **Reason for Rejection**: a root step that records hashes avoids all three.

### An OS package (deb, rpm, pkg)

*   **Pros**: the package manager records the files and removes them.
*   **Cons**:
    *   Codex's `hooks.json` is shared, and packages do not merge JSON.
    *   A package per format and OS is release work the project does not have.
    *   Users still need mapping.
*   **Reason for Rejection**: the root step does the merge and the mapping. A package can later wrap it.

### Codex: hooks in `requirements.toml` with a `managed_dir`

*   **Pros**: enforced, and the pin is always there.
*   **Cons**: it edits the administrator's enforcement file, which is vendor-policy writing of the kind [fleet.md](fleet.md#writing-the-fleets-rules-into-each-agents-managed-settings) rejected. A cloud or MDM requirements bundle outranks it.
*   **Reason for Rejection**: [Decision 3](#decision-3-codexs-system-file-and-the-pin-if-free).

### Codex: a guard rule against launches that switch hooks off (`hooks-off`)

*   **Pros**: some protection on nodes without the pin.
*   **Cons**: it is a list of command-line forms with known holes, such as `CODEX_HOME=<dir>` with a config there, and every recipe node has the pin.
*   **Reason for Rejection**: the pin does this job where it exists. Where it does not, status reports `unpinned` and `user_off`.

### The vendors' own server or cloud channels

*   **Pros**: Claude Code's server-managed settings and Codex's cloud requirements outrank local files and cannot be edited on the machine.
*   **Cons**: they belong to an organisation's administrator and an organisation account, not to a person with a fleet of sandboxes. Cyber would need that account's credentials.
*   **Reason for Rejection**: out of reach for 1.3's one-person fleets. CUJ 4 tells administrators who have them how to add Cyber's hooks.

### Write Codex's trust hash for user-level hooks

*   **Pros**: no root.
*   **Cons**: it forges the person's approval in Codex's own trust store, and the first and fourth ways around the hooks remain.
*   **Reason for Rejection**: rejected in [codex-hooks.md](codex-hooks.md).

### A launcher (`cyber run claude ...`) that adds `--settings`

*   **Pros**: no root.
*   **Cons**:
    *   Schedulers and SDK hosts call `claude` and `codex` directly.
    *   `--bare` skips `--settings` hooks.
    *   An agent can run the agent binary without the launcher.
*   **Reason for Rejection**: it guards only the runs that choose to be guarded.

### The guard detects `claude -p` from the environment

*   **Pros**: `ask` could become `block` without the unattended flag.
*   **Cons**: the environment is the agent's to set.
*   **Reason for Rejection**: rejected in [guard-rules.md](guard-rules.md#ask-and-block-in-each-agent). On a node, the pinned unattended flag makes every call headless.

--------------------------------------------------------------------------------

## Risks and Mitigations

| Risk | Impact | Mitigation | Owner |
|---|---|---|---|
| A vendor changes the managed channel's paths, the first-wins rule, or `--bare` | hooks stop running on new agent versions | the node e2e runs against pinned versions in CI and against the latest in the release checklist; status shows delivery per session, so a drop shows as unguarded, not as silence | this design |
| The spike answers no | a path or a promise fails | [What each answer changes](#what-each-answer-changes) gives the change for each answer; if neither Claude Code path runs under `--bare`, 1.3.0 ships with that as a stated limit, calls counted as `unknown`, and a doctor line | this design |
| An interrupted install | some files written, the node map not | the node map is written last, as the commit record; with no map, the hooks do nothing; status reports files that are not recorded; a second `install` completes the set | this design |
| A merge bug while running as root | an administrator's `hooks.json` damaged | the merge keeps foreign entries semantically equal, tested on fixtures; `--check` prints the diff first | this design |
| Both Claude Code paths fire | two guard checks per call | the hook-timing bench runs again after PR B2 with every path installed; the spike found that Claude Code does not de-duplicate them | this design |
| An agent runs an older agent release | the managed paths may not exist there | the limits page names the oldest versions the spike tested; such sessions show their real delivery | the node's operator |
| A launcher's temporary config folder is deleted before ingest | the session's transcript is gone | listed as unread, never as zero; [fleet.md items 8 and 10](fleet.md#8-cratescyber-coresrcfleetunguardedrs-cratescyber-coresrcguardrs-cratescyber-coresrchooksrs-cratescyber-coresrccoveragers-create-modify) own reading such sessions | fleet.md |
| An administrator's MDM or server-managed policy hides the drop-in | Claude Code sessions unguarded on that machine | counted as `policy`; the root step and doctor say what to ask the administrator for | the node's administrator |
| The agent's user can use `sudo` | every protection here can be removed | status warns; recipes create a user without `sudo`; stated as a limit | the sandbox |
| Codex lets a call run when its hook is killed | calls unguarded on Codex nodes | the timeout and panic hook narrow it; counted; stated in limits; raised with Codex as a request for a fail-closed option | this design |

## Non-Functional Requirements

### Security

*   The root step is one module (`fleet/managed.rs`). It reads only the password database, the node map and the files it merges into: nothing from the network and nothing in a user's home.
*   Writes follow [the path rule](#where-the-files-go) and use the root step's own writer.
*   Each managed hook runs a root-owned binary. It takes the home, the unattended pin and the guard's timeout from a root-owned map at a fixed path, and ignores variables the agent can set.
*   Every refusal by self-protection is an incident, as fleet.md's are.

### Privacy

*   Nothing new leaves a node in 1.3.0.
*   From 1.3.1, the heartbeat's `agents` field, which already says whether the agent allows the hooks, carries `why` from the fixed list above ([fleet.md item 14](fleet.md#14-contractsorgschemaswire-cratescyber-coresrcorgwirers-cratescyber-coretestsorg_contractsrs-modify)).

### Performance

*   Each managed hook reads the node map, one line per user and per file.
*   With both Claude Code paths and a 1.0 user-level hook, a call runs up to three guard checks in parallel, each answering from the same compiled rules.
*   fleet.md's hook-timing target (p99 within 5 ms of 1.0's) is measured again after PR B2, with every path installed and the claim in place.

### Rollout and rollback

*   Attended machines see no change.
*   Rolling a node back is `sudo cyber fleet hooks uninstall --user <name>`, which leaves 1.0's user-level hooks in place. A node whose managed files are removed counts its calls as it did before.

--------------------------------------------------------------------------------

## Detailed Implementation Plan

Paths are from the repository root. Code follows AGENTS.md: no comments, and help text in `about` and `help`.

### 1.3.0

| PR | Items | Waits for |
|---|---|---|
| A | 1 (spike) | this design |
| B1 | 2, 3, 4 (the root step, the managed commands, `--managed`, invariant 7's text) | A, fleet.md PR 3, fleet.md PR 4 |
| B2 | 5, 6, 7 (claims and delivery, the CLI, self-protection) | B1, fleet.md PR 6, fleet.md PR 7 |
| C | 8, 9, 10 (bypass cases, node e2e, recipes and docs) | B2, fleet.md PR 8 |

This design's PR amends fleet.md's 1.3.0 table: its PR 6 waits for B1, which provides `managed::policy`, and its PR 4 waits for this design's approval. There is no cycle, because fleet.md's PRs 3 and 4 wait only for fleet.md's own PRs and this approval.

#### 1. `scripts/managed-spike/` (Create)

*   **Type / Scope**: Spike scripts, kept in the repository and run again when Claude Code or Codex changes version.
*   **Proposed Changes**:
    *   A Dockerfile (Linux) and a script for a Mac with `sudo`. Each answers Open Questions 1 to 6 with the stub model `scripts/agent-e2e/stub-model.mjs` on 127.0.0.1. Open Question 5 also needs a sign-in to a test organisation, done by hand on the Mac.
    *   The `managed-spike` workflow runs both halves on GitHub's `ubuntu-latest` and `macos-latest` runners. The answers, and the agent versions tested, are in [Spike results](#spike-results), following the table below.

##### What each answer changes

| Question | If yes | If no |
|---|---|---|
| 1. drop-in hooks run under `--bare` | the plugin is dropped: item 2 writes no plugin, and the drop-in has no `enabledPlugins` or marketplace | both stay |
| 2a. plugin present on the first turn | nothing | the drop-in sets `env.CLAUDE_CODE_SYNC_PLUGIN_INSTALL = "1"`, and the spike runs again with it |
| 2b. plugin runs from the root folder | nothing | the plugin is dropped, as in 1 (yes) |
| 3. force-enabled plugin survives `allowManagedHooksOnly` | nothing | `allowManagedHooksOnly` adds `plugin_blocked` |
| 1 (no) and 2a (no, even with the setting) | (none) | 1.3.0 states `--bare` as unguarded: counted as `unknown`, with a doctor line and a limits entry |
| 4a. Codex system file managed on both systems | nothing | Codex on that system gets no managed hooks; the limits page lists it as user-level only |
| 4b. the pin holds | nothing | the pin is not written, and `unpinned` is reported everywhere |
| 5. a readable server-managed copy | `hidden_by_server` is kept | `hidden_by_server` is removed from the list |
| 6a. drop-ins merge `hooks` by appending | `hidden_by_file` is removed from the list | `hidden_by_file` is kept |
| 6b. identical commands de-duplicated | one check per call from the managed paths | claims as designed |
| 6c. identical stdin for every hook | the payload hash is used as the claim key when there is no `tool_use_id` | calls with no `tool_use_id` are logged by every path, and the count flags the session |

#### 2. `crates/cyber-core/src/fleet/managed.rs` (Create), `crates/cyber-core/src/fleet.rs` (Modify, created by fleet.md item 3), `docs/site/src/architecture.md`, `AGENTS.md` (Modify)

*   **Type / Scope**: Rust library; the new invariant-7 writer, and invariant 7's text.
*   **Proposed Changes**:
    *   `Paths::under(root: &Path) -> Paths`, with the table in [Where the files go](#where-the-files-go) relative to `root`, and `Paths::system()` per OS. `Env { euid: u32, trusted_owner: u32 }`, which is `(geteuid(), 0)` in production. Tests use a temporary folder as the root and `trusted_owner = getuid()`. The production map path is a constant, with no override.
    *   `NodeMap` is read from and written to the TOML in [The node map](#the-node-map) (`format = 1`). Hashes use `util::sha256` and `util::hex`.
    *   `plan(paths, env, users: &[UserArg], agents, bin, guard_timeout_ms) -> Result<ManagedPlan, Refusal>`.
        *   `Refusal` is `NotRoot | UnknownUser(name) | WritableBinary(path) | WritableFolder(path) | Symlink(path) | ForeignFile(path)`.
        *   Users are resolved with `getpwnam_r`; `bin` is the canonical `current_exe()`.
        *   It reads no file in a user's home and never calls `guard::current`, `compile` or `for_check`.
    *   `ManagedPlan::diff()` for `--check`.
    *   `install(plan)` and `uninstall(paths, env, users)` are the only functions that write these files.
        *   They use their own writer: a temporary file with `O_NOFOLLOW`, set to 0644 with `fchmod`, then fsync and rename; folders set to 0755 explicitly and recorded in `[created]`.
        *   `install` writes the node map last, and takes as its own a file whose bytes equal what it would write.
        *   `uninstall` removes the map last, and only when every hooked file is gone.
        *   They never call `SettingsPlan::apply`, `install_file` or `util::write_atomic`.
    *   `claude_drop_in(bin, timeout)`, `claude_plugin_tree(bin, timeout)` and `codex_entries(bin, timeout)` are built from `hooks.rs`'s managed builders (item 3).
        *   `codex_merge(existing: &str, entries) -> String` keeps foreign entries semantically equal.
        *   `is_managed_ours(command)` matches Cyber's program name together with `--managed`.
    *   `policy(paths, users) -> Vec<AgentPolicy { agent, user, installed, allowed, why: PolicyWhy, unpinned: bool, user_off: bool }>`.
        *   `PolicyWhy` is `None | HooksDisabled | HiddenByMdm | HiddenByServer | HiddenByFile | PluginBlocked`, with the precedence in [The policy check](#the-policy-check).
        *   Plists are read through `/usr/bin/plutil -convert json -o -` with a 2-second timeout.
    *   `sudo_without_password(user) -> Option<bool>`:
        *   as the user, it runs `sudo -n true` and returns whether it exits 0;
        *   as root, it parses `sudo -n -l -U <user>` and returns whether any entry has `NOPASSWD:`;
        *   it returns `None` when `sudo` is absent.
    *   Invariant 7's text in `docs/site/src/architecture.md` and `AGENTS.md`, as in [Invariant 7, amended](#invariant-7-amended).
*   **Tests**:
    *   each `Refusal`;
    *   the macOS system-link rule, with a root-owned `etc -> private/etc` inside the temporary root;
    *   modes of 0644 and 0755 after `install` under umask 077;
    *   a foreign Codex entry left semantically equal;
    *   an older managed command string replaced;
    *   `uninstall` of one of two users keeps the files, and of the last user removes them and then the map;
    *   a changed file left and listed;
    *   a second `install` writes identical bytes, and completes an interrupted one;
    *   a node map that is not written when an earlier write fails;
    *   policy fixtures for each `PolicyWhy`, `unpinned` and `user_off`;
    *   `sudo` output parsing from fixtures.

#### 3. `crates/cyber-core/src/hooks.rs`, `crates/cyber-core/src/hooks/all.rs`, `crates/cyber-core/src/hooks/copies.rs`, `crates/cyber-core/src/lessons/route.rs`, `crates/cyber-core/src/context/topic.rs`, `crates/cyber/src/cmd/hook.rs`, `docs/is-it-safe.md`, `crates/cyber/tests/is_it_safe.rs` (Modify)

*   **Type / Scope**: Rust library, and the safety page that the tests hold to the code.
*   **Proposed Changes**:
    *   Two managed builders sit beside today's commands, whose output and callers are unchanged:
        *   `Agent::command_via(bin, sub, managed: bool)` beside `Agent::command(bin, sub)` (called from `hooks/copies.rs`);
        *   `GuardAgent::command_via(bin, managed: bool)` beside `GuardAgent::command(bin)` (called from `cmd/guard.rs`).
    *   `Agent::entry`, `GuardAgent::entry`, `event` and `suffix` become `pub(crate)`. `GuardAgent::matcher` becomes `pub`, as fleet.md item 8 also needs.
    *   Managed Claude Code session entries add `timeout: 10`. Managed guard entries take their timeout from `guard_timeout_ms` by `GuardAgent::entry`'s existing formula.
    *   `guard_installed_managed(paths)` reads the drop-in and Codex's system file through `is_managed_ours`.
    *   `lessons::route::held_by_guard` counts a managed guard as installed.
        *   Today it matches with `ends_with` on 1.0's suffix, which a managed command does not end with.
        *   Its `installed` argument becomes a list.
        *   `topic::Guard`, and `Guarded` in `cmd/hook.rs`, gain the managed guard from `guard_installed_managed`.
    *   `hooks::status_all` and its rows in `hooks/all.rs` gain the managed rows. These are derived when read from `managed::policy` and the node map, and never written into a user's home.
    *   `docs/is-it-safe.md` lists the managed hook commands, `sudo` and the policy check's use of `plutil`, and no longer says Cyber never needs `sudo`. `is_it_safe.rs`'s generators build the managed commands.
*   **Tests**:
    *   1.0's user-level output is unchanged, byte for byte;
    *   the managed builders end with `--managed`;
    *   the guard entry's timeout is above `guard_timeout_ms` for both agents;
    *   `held_by_guard` is true with only a managed guard installed;
    *   `is_it_safe.rs` passes with the managed commands.

#### 4. `crates/cyber/src/cmd/hook.rs`, `crates/cyber/src/cmd/guard.rs`, `crates/cyber-core/src/guard.rs`, `crates/cyber-core/src/guard/check.rs` (Modify)

*   **Type / Scope**: CLI hook entries.
*   **Proposed Changes**:
    *   `--managed` on `cyber hook` and `cyber guard check`, with `help`.
        *   Under it, the node map entry for `getuid()` decides the case, as in [Who the hooks run for](#who-the-hooks-run-for).
        *   For a mapped uid, at entry and before any thread starts, it sets `HOME` and `CYBER_HOME` in its own process and removes `CODEX_HOME`. `AgentDirs` is built from the user's home folder (`getpwuid_r`).
    *   `--managed` never takes 1.0's `--plugin` read-only path.
    *   On a mapped uid, the user-level `cyber hook` and `cyber guard check` (without `--managed`) also take the mapped home and the pin.
    *   For a mapped uid, `compile_with` takes the pin: headless, failing closed, built-in kinds at their default action. The guard's timer is the smaller of `compiled.timeout_ms` and the map's `guard_timeout_ms`.
    *   A panic hook on `guard check --managed` writes a block decision.
    *   `Call` in `guard/check.rs` gains `tool_use_id: Option<String>`, made safe with `adapters::dsh::id_part`.
*   **Tests**: through library functions that take `Paths`, so no test needs a way to point the binary at another map. A further test checks that the release binary has no such override. The tests:
    *   no map, and an unmapped uid, print nothing and exit 0;
    *   a mapped uid ignores `HOME`, `CYBER_HOME`, `CLAUDE_CONFIG_DIR` and `CODEX_HOME` set to `/tmp/x`, including in `expand_home` and self-protection's paths;
    *   an unreadable map, and a mapped home with no `node.toml`, block in `guard check` and are silent in `hook`;
    *   a `node.toml` that says attended does not loosen a mapped uid;
    *   `guard check` under `CYBER_RUNNER=1` still answers;
    *   a panic answers block;
    *   a compiled `timeout_ms` above the map's is capped.

#### 5. `crates/cyber/src/cmd/hook.rs`, `crates/cyber/src/cmd/guard.rs`, `crates/cyber-core/src/hook_log.rs`, `crates/cyber-core/src/guard.rs` (Modify)

*   **Type / Scope**: Claims and delivery.
*   **Proposed Changes**:
    *   `HookRun` gains `via: Option<Delivery>` (`managed` or `user`), set by the hook that delivered the start block.
    *   `guard::claim_call(home, session, call) -> bool` lives in cyber-core, because `id_part`, `util::sha256` and `util::hex` are crate-private there.
        *   On a mapped uid, `guard check` calls it after writing its answer.
        *   It takes `guard/claims/<session>/<key>` with `create_new`, with `id_part` applied to both parts. `<key>` is the `tool_use_id`, or the SHA-256 of the payload when there is none.
        *   Only the holder calls `count_call(home, session, ..)` (fleet.md item 8) and writes the log line.
    *   `prune_counts` removes claims after one day.
    *   `delivered` for status is read from the newest hook run of a session that `session_meta::origins` classes as automated.
*   **Tests**:
    *   two checks with one `tool_use_id` write one call byte and one log line;
    *   two checks with no id and identical payloads write one;
    *   a first check that hangs past the timeout holds no claim, and the second check's answer is counted;
    *   a `CYBER_HOME=/tmp/x` user-level check and a managed check on a mapped uid write one;
    *   delivery is recorded;
    *   `SessionEnd` run three times writes one end.

#### 6. `crates/cyber/src/cmd/fleet.rs` (Modify), `crates/cyber/src/cmd/fleet/hooks.rs` (Create), `crates/cyber/src/cmd/doctor.rs`, `crates/cyber-core/src/doctor.rs`, `crates/cyber-core/src/doctor/security.rs` (Modify)

*   **Type / Scope**: CLI.
*   **Proposed Changes**:
    *   `cyber fleet hooks install|uninstall|status`, with the arguments, refusals, exit codes and messages in [What the root step does](#what-the-root-step-does), each with `about` and `help`. They are added to the subcommand enum that fleet.md item 9 creates.
    *   `status` prints, for each agent:
        *   `installed`, `allowed`, `why`, `unpinned`, `user_off` and delivery;
        *   a disagreement between the map and `node.toml`, and "the root step must run again";
        *   the `sudo` warning when `sudo_without_password` is `Some(true)`;
        *   when run as root, users with an agent config folder who are not mapped.

        It exits 1 if any selected agent is not installed and allowed.
    *   `cyber fleet status` and `cyber doctor` show `status`'s summary.
    *   `cyber guard status` and doctor's guard check (`doctor/security.rs`) count a managed guard as installed, and read its `onFailure` from the drop-in.
    *   Doctor adds a line for a Claude Code session on an installed, allowed node that has no hook run: "a server-managed Claude Code policy can hide Cyber's managed file; check with the organisation's administrator".
    *   `cyber fleet apply --remove` names the root step when the node map lists the user, and `apply --attended` is refused for a mapped uid.
    *   `CHANGELOG.md` under *Unreleased*: `cyber fleet hooks`.
*   **Tests** (`crates/cyber/tests/fleet_hooks.rs`, Create):
    *   `install` as a user other than root exits 2 with `NotRoot`;
    *   `--check` exits 1 on a change and 0 otherwise;
    *   `status --json` has the fields above;
    *   `status` exits 1 when not allowed;
    *   CUJ 4's message for a `hidden_by_mdm` fixture;
    *   `apply --attended` is refused for a mapped uid;
    *   help text is present.

#### 7. `crates/cyber-core/src/guard/check.rs`, `crates/cyber-core/src/incidents/guard.rs` (Modify)

*   **Type / Scope**: Rust library.
*   **Proposed Changes**:
    *   `protected()` gains the managed paths, both as written and through `/private` on macOS.
    *   `self_protection()` gains `fleet hooks install|uninstall`.
    *   `guard_file` gains a branch for absolute system paths, so that agents' calls touching the managed files are matched.
    *   Taking `policy` into the unguarded count stays in fleet.md item 8, which reads `managed::policy`.
*   **Tests**:
    *   each refused write, including `rm /private/etc/codex/hooks.json`;
    *   each refused command.

#### 8. `scripts/bypass-set/` (Modify; created by fleet.md item 12)

*   **Type / Scope**: Test scripts.
*   **Proposed Changes**: The cases in [The bypass set's launch cases](#the-bypass-sets-launch-cases), each with its expected result, in the set's report. The two Mac cases are marked as run by hand.

#### 9. `scripts/node-e2e/` (Create), `.github/workflows/node-e2e.yml` (Create), `crates/cyber-bench/` (Modify)

*   **Type / Scope**: End-to-end test and timing.
*   **Proposed Changes**:
    *   A Linux container built from the container recipe, on `debian:12-slim`.
        *   It installs Node 22, `@anthropic-ai/claude-code`, `claude-agent-sdk` from PyPI, and the Codex release binary. The versions are pinned in `scripts/node-e2e/versions.env`, set to the versions item 1's spike tested.
        *   It runs the root step, `claude -p` (with and without `--bare`), an SDK run with `setting_sources=[]`, and `codex exec`, against `scripts/agent-e2e/stub-model.mjs` through `ANTHROPIC_BASE_URL` and Codex's base URL.
        *   It checks the stub model's recorded requests for the start block, and the guard's answers and refusals. It also checks delivery `managed` in `cyber fleet status`, and an unguarded count of 0.
    *   `node-e2e.yml` is its own workflow on Linux, with a `paths:` filter: `crates/cyber-core/src/hooks.rs`, `crates/cyber-core/src/hooks/**`, `crates/cyber-core/src/guard.rs`, `crates/cyber-core/src/guard/**`, `crates/cyber-core/src/fleet/managed.rs`, `crates/cyber/src/cmd/hook.rs`, `crates/cyber/src/cmd/guard.rs`, `crates/cyber/src/cmd/fleet/hooks.rs` and `scripts/node-e2e/**`.
    *   The `hooks` mode of `cyber-bench` (fleet.md item 1) gains a run with every managed path and the claim in place.

#### 10. Docs and the installer (Modify, Create)

*   **Type / Scope**: Documentation and `install.sh`.
*   **Proposed Changes**:
    *   `install.sh` gains `--system`: install to `/opt/cyber/bin/cyber`, owned by root, mode 0755, writing no home files. Its header no longer says "No sudo" without qualification. `scripts/setup-e2e/run.sh` (Modify) checks the `--system` install as it checks today's.
    *   `docs/site/src/fleet-node.md` (Create): the recipes, and the sign-in line from [Recipes](#recipes). `docs/site/src/SUMMARY.md`: its entry.
    *   `docs/site/src/commands.md`: `cyber fleet hooks`.
    *   `docs/site/src/limits.md`: Codex's fail-open when a hook is killed; the `sudo` limit; unmapped users; server-managed policies; the oldest agent versions tested.
    *   `docs/site/src/security.md`: the managed files, and what runs as root.
    *   `CHANGELOG.md`: the recipes page.
    *   Already done in this design's PR, and checked again before B1:
        *   `docs/designs/fleet.md`: A node, CUJ 1, items 5, 14 and 18, the 1.3.0 table, and the link from its self-protection;
        *   `docs/plan-1.3.md`: decisions 9 and 16.

## Verification Plan

*   **Static analysis and linting**: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` (including `no_comments` and `is_it_safe`), `cargo deny check` and `gitleaks`, on Linux and macOS, for every pull request.
*   **Unit tests** in items 2 to 7.
*   **The node e2e** (item 9) in CI on Linux, on the paths named there.
*   **The bypass set's launch cases** (item 8). Their report is attached to 1.3.0's release.
*   **Hook timing** (item 9) after B2, against fleet.md's target.
*   **The 99% goal**: `cyber doctor --coverage` on one node per recipe (container, cloud-init, device), over 7 days of scheduled runs, with automated sessions counted toward the target as fleet.md item 10 counts them.
*   **By hand on a Mac before the tag**:
    *   the device recipe;
    *   CUJ 4 with a test MDM profile, and the user-level case beside it;
    *   CUJ 6's `uninstall` leaving an edited file in place;
    *   Open Question 5's sign-in.
