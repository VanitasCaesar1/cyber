# Loadouts: instincts and a launcher

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft
*   **Date:** 2026-12-12
*   **Written against:** `main` at 0536508
*   **Release:** 1.2, in three tags. 1.2.0 is steps 1 to 3 with Claude Code; until 1.2.2, `cyber codex --loadout` fails open with the reason `codex loadouts come in 1.2.2`. 1.2.1 installs first-party loadouts, a separate design, [installed-loadouts.md](installed-loadouts.md) ([Non-Goal 1](#non-goals)). 1.2.2 adds `cyber codex`, the profile-wide route (step 4) and the app's names (step 5). This design's code may merge before its tag, switched off until the person writes a loadout ([Rollout and rollback](#rollout-and-rollback)).
*   **Terms:** as in [cyber 1.0's Terms](cyber-1.0.md#terms) and [chips.md](chips.md), plus *skill*, *instinct*, *loadout* and *launcher*, defined in the [Overview](#overview). "Instincts" and "Loadout" already name parts of the desktop app; [Names](#names) says how those change.

--------------------------------------------------------------------------------

## Overview

A **skill** is a folder with a `SKILL.md` file that an agent can load when the work calls for it. Claude Code and Codex list every enabled skill's name and description in each session's system prompt, before the person types a word. A person with many skills carries all of their descriptions into every session, and the agent chooses from a long list whose descriptions the host may already have shortened to fit. Nothing groups skills by the kind of work, and nothing turns them off for one thread.

This design adds three things to Cyber:

*   **An instinct:** a named group of skills, such as `design` or `release`. It is a short TOML file the person writes, naming skills by their folder names. The skills stay where they are.
*   **A loadout:** the instincts one kind of thread needs. A person keeps a few, such as `web`, `ios` or `ops`. The instinct named `always`, if the person writes one, joins every loadout.
*   **A launcher:** `cyber claude --loadout web` and `cyber codex --loadout web` start the agent with the person's own skills outside the loadout hidden, for that run only, through command-line flags. No file of the agent's changes. Skills Cyber can't hide (from plugins, the project, or the agent itself) stay visible, and the launcher names them.

For apps that start the agent themselves, such as an editor or T3 Code, `cyber loadout apply web --profile work` switches a Claude Code profile's skills outside the loadout off through the writer `cyber skills set` already uses, with undo.

Without a loadout, nothing changes: `cyber claude` runs `claude` with the same arguments, and every hook and log line is what Cyber writes today. Cyber's code opens no network connection for any of this.

## The problem

*   **Every session carries every skill's description.** The maintainer has 202 skills in `~/.agents/skills`. Claude Code lists each enabled skill's name and description in every session's system prompt, and Codex does the same. How many bytes that is per session, and how many of those skills Cyber could hide, has not been measured; [Goal 1](#goals) measures it before anything else is built.
*   **The list is long and shortened.** A host that lists many skills cuts their descriptions to fit; a Claude Code session's listing says so ("to save room"). An agent choosing from a long list of shortened descriptions can pick the wrong skill or none. How often that happens is unknown, and this design measures loads with and without a loadout without claiming an answer in advance.
*   **Turning skills off is all or nothing.** `cyber skills set` ([skill-toggles.md](skill-toggles.md)) switches a personal Claude Code skill off for a whole profile, for every thread. A person who does iOS work in the morning and web work in the afternoon has to choose one list for both, one skill at a time.
*   **Some skills can't be hidden one at a time.** Claude Code's per-skill switch doesn't reach skills from plugins ([skill-toggles.md](skill-toggles.md)); the only lever turns off a whole plugin, with its hooks and MCP servers. Nobody has counted how many of the maintainer's skills come from plugins. If most do, hiding personal skills changes little, which is what Goal 1's gate tests.

## Goals

1.  **Measure first, and stop if it doesn't pay.** `cyber skills cost` records, for each Claude Code profile and for Codex, the skills a session starts with, the bytes of their names and descriptions, and how many of those bytes come from skills Cyber can hide. The gate: on the maintainer's machine, the maintainer's own loadouts must cut those bytes by at least half against the profile as it is. If none does, 1.2 ships the measuring commands and stops there.
2.  **A thread carries only its loadout's personal skills.** A thread started with `cyber claude --loadout web` or `cyber codex --loadout web` lists none of the person's own skills outside the loadout's instincts and `always`. Every other skill is listed by the launcher as visible, with the reason. This is checked in the session's transcript, never by asking the model.
3.  **No agent file changes to start a thread.** The launcher passes command-line flags and environment variables only. The profile-wide route writes through the `skills::set` path [Invariant 7](../site/src/architecture.md#invariants) already names, with undo.
4.  **Nothing changes when unused.** With no loadout file, no `loadout_defaults` entry and no applied loadout, every existing hook test passes unedited and no log line carries a loadout field. `cyber claude` runs `claude` with the same arguments, environment and umask. If the launcher can't apply a loadout, it starts the real agent unmodified and says why.
5.  **Every launch is traceable.** The hook log records each session's loadout, its hash and how it was chosen. `cyber xray` shows them, and `cyber doctor --coverage` counts sessions in a folder or profile with a loadout default that started without one.
6.  **Files the person writes.** Instincts and loadouts are small TOML files the person writes and Cyber only reads. Each carries `protocol = "CYBER_V1"` from its first release.

## Non-Goals

1.  **Sharing.** Installing first-party loadouts, the review of what is installed and a stricter guard for sessions that carry it are a separate design, [installed-loadouts.md](installed-loadouts.md). Loadouts from anyone else, publishing, a hosted hub and Cyber accounts are left to 1.3, proposed in pull request [#335](https://github.com/VanitasCaesar1/cyber/pull/335).
2.  **Chips in loadouts.** A loadout names no chip. A chip the launcher picked would arrive through `CYBER_CHIP`, which the Scorecard counts as a default and may hold out ([scorecard.md](scorecard.md)); a person who typed `--loadout web` chose it for this thread's work. Revisit after the Scorecard's verdict, as an amendment to chips.md and scorecard.md.
3.  **Switching chips inside a thread.** The rule stays as [chips.md](chips.md) has it: a second chip is refused, and the refusal says to start a new session. The person carries the work across with a short summary, or with the handoff note `cyber session end --handoff` already records.
4.  **Hiding plugin, project or system skills,** or turning off a plugin that carries hooks or MCP servers. The launcher lists them as visible.
5.  **Adding skills** a profile doesn't already have. That needs installed skills, which come with sharing.
6.  **Writing into agents' skill folders or shell startup files.** A shell alias such as `alias claude='cyber claude'` is the person's own line; the docs show it and Cyber never writes it.
7.  **Agents other than Claude Code and Codex,** and Windows. OpenCode, Gemini CLI, Cursor and DeepSeek Harness are untouched until each has a verified way to hide skills for one run. The launcher replaces itself with the agent, which is a macOS and Linux call.
8.  **Telemetry.** Nothing reports what anyone launched or loaded.

## Open Questions

Each question names the step that answers it and what happens if the answer is no.

*   **Does `--settings` merge with the profile's own `skillOverrides` or replace them?** Answered on 2026-12-12 by the gate at the start of [step 3](#3-the-launcher-and-the-log): on Claude Code 2.1.346 the flag merges with the settings file's `skillOverrides`, so a skill the person turned off stays off and the launcher copies nothing from the profile.
*   **Does a `--settings` value of `"on"` win over `"off"` in the profile's `settings.json`?** Answered on 2026-12-13 by the gate at the start of [step 4](#4-the-profile-wide-route): on Claude Code 2.1.346, with `caveman` and `feel` set to `"off"` in a throwaway project's `.claude/settings.json`, `claude -p --settings '{"skillOverrides":{"caveman":"on"}}'` listed `caveman` in the transcript's `skill_listing` and kept `feel` hidden, and the same run without `--settings` hid both. It does: project settings outrank user settings, and the flag outranks both, so the launcher passes `"on"` in an applied profile for the skills in the launched loadout that the applied record switched off. The run used a project's settings file, not a profile's own `settings.json`; the order of precedence is the documented one, and the check before step 4 merges (a new session in an applied profile) covers the profile's file.
*   **Does Codex's `-c skills.config` hold on more runs and versions?** One run on codex-cli 0.175.0 hid one skill and kept the config's own disabled skills disabled, checked in the session file. That run named the skill's folder; the Codex docs name the `SKILL.md` file. The gate at the start of step 3 repeated it on 2026-12-12: codex-cli 0.177.3 hid a skill named by the documented `SKILL.md` path. The launcher uses that selector, and 0.175.0 was only run with the folder, so `MIN_CODEX` is 0.177.3; the gate before 1.2.2 turns `cyber codex` on may lower it after running the `SKILL.md` path on an older release. Step 3 builds `cyber codex` in full behind one constant, `CODEX_LOADOUTS`, which is off until 1.2.2; while it is off, `cyber codex --loadout` fails open with the reason `codex loadouts come in 1.2.2`. On 2026-12-13, with codex-cli 0.177.3 still the current release and the step 3 result standing, 1.2.2 removed the constant and turned `cyber codex` on; `MIN_CODEX` stays 0.177.3, since no older release was run with the `SKILL.md` path.
*   **How many of the maintainer's skills Cyber can hide.** Answered by [step 1](#1-measure) on 2026-12-12, and Goal 1's gate passed. The main Claude Code profile carries 202 skills and 81,531 bytes, of which Cyber can hide 55,677; the rest are 49 plugin skills. Codex carries 207 skills and 71,531 bytes, of which Cyber can hide 69,558. Four trial loadouts drawn from the maintainer's own projects (a Rust CLI with only `always`, a mobile app, websites, and 3D work) cut the main profile by 51% to 62% and Codex by 78% to 91%. The maintainer's smaller profiles cut by 2% to 38%, because plugin skills make up most of their bytes, so the launcher pays off where personal skills dominate and not in plugin-heavy profiles. `cyber skills cost` shows the split for any profile.
*   **What share of sessions start from a shell.** The launcher reaches only those. `cyber doctor --coverage` (Goal 5) answers it after the fact; the profile-wide route covers the rest.

## Critical User Journeys (CUJs)

### CUJ 1: Measuring before changing anything

1.  Ravi has 202 skills. He runs `cyber skills cost`. For each Claude Code profile and for Codex, it prints the number of skills a session starts with in the current folder, the bytes of their names and descriptions, and how many of those bytes are from skills Cyber can hide (personal skills) and how many it can't, by reason.
2.  It says the bytes are counted from each `SKILL.md`, before any cut the host makes.

### CUJ 2: Keeping each thread small

1.  Ravi writes four instincts (`ios`, `web`, `release`, `writing`) and an `always` instinct with the five skills he wants in every thread. Then he writes two loadouts, also named `ios` and `web`; instincts and loadouts have separate names.
2.  `cyber loadout show ios --agent codex` prints the skills the loadout keeps, the ones it hides, the ones that stay visible and why, the bytes before and after, and the exact command the launcher would run.
3.  Each morning he types `cyber codex --loadout ios`; in the afternoon, in another terminal, `cyber claude --loadout web`. Each prints one line, such as `cyber: web: 23 skills on, 171 hidden, 8 visible (plugin: 6, project: 2)`, and starts the agent.
4.  To make `web` the default in one folder, he runs `cyber config add loadout_defaults "project:~/code/site=web" --yes`. From then on `cyber claude` in that folder uses it.
5.  A week later, `cyber stats skills` shows which skills sessions loaded, with and without a loadout, and whether the agent or the person started each load.

### CUJ 3: An app that starts the agent itself

1.  Sam uses Claude Code through T3 Code, which starts `claude` itself, so `cyber claude` never runs.
2.  At a terminal, Sam runs `cyber loadout apply web --profile work`. Cyber prints the skills it will switch off in that profile, and the ones it can't, and asks once.
3.  It writes them through `skills::set`. Every new session in that profile, in any app, starts with `web`'s personal skills on and the rest off. The hook log records `loadout_via: apply`.
4.  While `web` is applied, `cyber skills set` in that profile refuses and points to the loadout, so the one undo record isn't replaced.
5.  `cyber loadout apply --undo --profile work` puts each skill back as it was.

### CUJ 4: A launch that can't apply its loadout

1.  Mira's `web` loadout names an instinct she deleted. She types `cyber claude --loadout web`.
2.  Cyber prints `cyber: web not applied: instinct "frontend" not found; starting claude unchanged` and starts Claude Code with the arguments she gave, as plain `claude` would.
3.  The hook log records the session with no loadout. `cyber doctor` lists the broken loadout and the fix.

## Technical Plan

### What changes, in one picture

```text
  instincts/*.toml ─┐
  loadouts/*.toml ──┼─► resolve ─► skill list for this agent, profile and folder
  loadout_defaults ─┘                  │
                                       ├─► cyber claude: --settings '{"skillOverrides":{…"off"}}'
                                       ├─► cyber codex:  -c 'skills.config=[{path=…,enabled=false}…]'
                                       │      + CYBER_LOADOUT, CYBER_LOADOUT_HASH,
                                       │        CYBER_LOADOUT_VIA, CYBER_LAUNCHED
                                       │      then restore the umask and exec the real agent
                                       └─► cyber loadout apply: skills::set_many (one write, one record)

  session-start hook ─► the variables, if the launcher is its parent or grandparent,
                        else the applied record
                     ─► HookRun.loadout, .loadout_hash, .loadout_via
                     ─► cyber xray, cyber doctor --coverage
```

Nothing else in Cyber changes: chips, the guard's rules, packs, the registry and the Scorecard read and write what they do today.

### Files

| Path in Cyber's home | Holds | Written by |
|---|---|---|
| `instincts/<name>.toml` | One instinct | The person |
| `loadouts/<name>.toml` | One loadout | The person |
| `config.toml`, key `loadout_defaults` | Default loadouts by folder and profile | `cyber config add` |
| `skills-undo/claude-code-<profile>.json` (the existing record) | The applied loadout's undo, its name and hash | `cyber loadout apply` through `skills::set_many` |

Cyber's home is the one `cyber doctor` shows. Nothing is written in a project or an agent's folder except by `cyber loadout apply`, through the existing writer.

**Names** follow the chip rule ([chips.md](chips.md)): `[a-z][a-z0-9-]{0,31}`, checked by the existing `chips::name`. Instincts and loadouts have separate names, so an instinct and a loadout may both be called `web`; `--loadout` looks only in `loadouts/` and `instincts =` only in `instincts/`. The two reserved names work differently. `instincts/always.toml` is the person's instinct that joins every loadout, so a loadout that lists `always` in its `instincts` is refused. The loadout name `none` means no loadout, so `loadouts/none.toml` is refused. `cyber doctor` names either.

### An instinct

```toml
protocol = "CYBER_V1"
description = "Visual design and UI polish."
skills = ["frontend-design", "native-feel", "feel", "unslop-ui"]
```

*   **A skill is named by its folder name,** the key `cyber skills set` already uses. For every skill Cyber can hide, it equals the `name` in the skill's `SKILL.md`; skill-toggles leaves skills where the two differ read-only. That lets one instinct work in both agents: `native-feel` is the Claude Code profile's skill in one thread and Codex's in another.
*   **A Codex plugin's skill is named `<plugin>:<skill>`,** as Codex lists it. It can't be hidden, so naming it in an instinct has no effect.
*   **A skill the agent doesn't have** is skipped on that agent and listed by `cyber loadout show` as `not on codex`. It is not an error, so an instinct can name skills one agent lacks.
*   **A skill Cyber can't hide** may be named; naming it has no effect, since it stays visible anyway, and `show` says so.
*   **The file's name is the instinct's name.** A key other than `protocol`, `description` and `skills`, and a `protocol` other than `CYBER_V1`, are refused with a line naming the file. Cyber never writes these files, so it never has to keep keys it doesn't know.

### A loadout

```toml
protocol = "CYBER_V1"
description = "Web front ends: React, design, tests."
instincts = ["design", "frontend", "testing"]
```

*   `instincts` is required and may be empty, for a loadout of `always` alone. The allowed keys are `protocol`, `description` and `instincts`.
*   **The `always` instinct** joins every loadout. `--loadout none` starts the agent with no loadout at all, `always` included, as plain `claude` would.
*   **The hash** is the SHA-256, in lower-case hex, of these UTF-8 lines: `agent\t<claude-code|codex>`, `profile\t<name>`, then `on\t<folder name>` for each skill kept, then `hidden\t<folder name>` for each skill hidden, each group sorted by bytes, each line ending in `\n`. Two launches with the same hash had the same skill list. `cyber xray` shows its first 12 characters.

### Which skills Cyber can hide

`skills::installed` reads personal and plugin skills for each Claude Code profile and, for Codex, the user skills, `$CODEX_HOME/skills/<name>`, and the plugin skills. Step 1 adds project and system skills, and maps each source to whether a run can hide it. On 2026-12-13 a real `cyber codex` run on codex-cli 0.177.3 showed that Codex lists more than `~/.agents/skills/<name>`: it reads `~/.agents/skills` recursively, reads `$CODEX_HOME/skills/<name>`, and lists enabled plugins' skills, so the rows below read all three, and a launcher that hid only the first kept dozens of skills visible.

| Agent | Source | Where | Hidden for one run |
|---|---|---|---|
| Claude Code | Personal | `<profile>/skills/<name>/SKILL.md` | Yes, when its `Switch` is on or off |
| Claude Code | Personal, `Switch` is `NameDiffers`, `Words` or `Unavailable` | as above | No: folder and name differ, a value Cyber doesn't write is set, or `settings.json` can't be read |
| Claude Code | Plugin | the plugin's `skills/` | No |
| Claude Code | Project | `<folder>/.claude/skills/<name>/SKILL.md` | No |
| Codex | User | `~/.agents/skills/**/SKILL.md` (any depth Codex scans) and `$CODEX_HOME/skills/<name>/SKILL.md` | Yes, through `-c` (its `Switch` is `Unavailable` only because Cyber writes no Codex file) |
| Codex | Plugin | `$CODEX_HOME/plugins/cache/<marketplace>/<plugin>/<version>/skills/**/SKILL.md`, for an enabled plugin's current version | No |
| Codex | Project | `<folder>/.agents/skills/**/SKILL.md` | No |
| Codex | System | `$CODEX_HOME/skills/.system/<name>/SKILL.md` | No |

Claude Code's own built-in skills have no `SKILL.md` on disk; `cyber skills cost` names them as not counted.

How Cyber reads Codex's folders follows what Codex does, as far as one machine and Codex's published behaviour show:

*   **User and project folders are walked recursively** (skipping names that start with `.`, following links and the walk's reach into a skill folder were checked against a real session listing; the six-level limit is not yet confirmed), to six levels of folders below the root, in a breadth-first walk that skips every name starting with `.` (so `.trash`, `.system` and a sync tool's staging folders are not read), follows links to folders once each, and keeps looking inside a folder that already holds a `SKILL.md`. A skill's folder name is the name of the folder holding its `SKILL.md`, however deep. Two skills may share a folder name; both are read, and hiding that name names both paths in `-c`. A `SKILL.md` reached through two roots (a link from `$CODEX_HOME/skills` to `~/.agents/skills`, say) is read once.
*   **A plugin is active** when `$CODEX_HOME/config.toml` has `[plugins."<plugin>@<marketplace>"]` without `enabled = false`, and also, for the marketplace `openai-curated-remote`, when its folder is in the cache with no entry in the config (the real machine listed such plugins with none). Its current version is the folder named `local`, else the last one by name. Its namespace is the `name` in `.codex-plugin/plugin.json` (else `.claude-plugin/plugin.json`, else the plugin's name), and its skills are in the folder that manifest's `skills` key names, `skills` by default. Cyber names each plugin skill `<namespace>:<name>`, as Codex lists it, so two plugins that both ship a `pdf` skill stay two. Cyber does not read which plugins an account has installed remotely, and does not follow a plugin that Codex shadows with another of the same name (the real machine listed the remote `visualize` and not the bundled one); where two active plugins give one namespaced name, the later marketplace in sorted order wins.
*   **Not read:** the `[[skills.config]]` entries in the person's own `config.toml`, and a skill's own opt-outs (`allow_implicit_invocation: false`, `disable-model-invocation`). Codex leaves such a skill out of its listing, and Cyber still counts it (it hides it too, which changes nothing), so Cyber's count can be higher than the listing by those skills (on the maintainer's machine, 25 disabled in the config and one with an opt-out).

### Commands

| Command | What it does |
|---|---|
| `cyber claude [--loadout <name>\|none] [--quiet] [--] [<args>…]` | Starts Claude Code with the loadout's personal skills on and the rest hidden |
| `cyber codex [--loadout <name>\|none] [--quiet] [--] [<args>…]` | The same for Codex |
| `cyber loadout list [--json]` | Loadouts and instincts, each with any problem |
| `cyber loadout show <name> [--agent claude\|codex] [--profile <p>] [--json]` | Skills on, hidden, visible (with the reason) and not on the agent; bytes before and after; the exact command |
| `cyber loadout check <session> [--json]` | Reads the session's transcript and compares the skills it listed with the loadout's list |
| `cyber loadout apply <name> --profile <p>` | Person-only. Switches the profile's skills outside the loadout off, after one question |
| `cyber loadout apply --undo --profile <p>` | Person-only. Puts each skill back |
| `cyber skills cost [--loadout <name>] [--json]` | Skills and description bytes per profile and for Codex in the current folder, split into hideable and not |
| `cyber stats skills [--days <n>] [--json]` | Skills sessions loaded, by loadout, each counted as started by the agent or the person |
| `cyber config add\|remove loadout_defaults <entry> --yes` | The existing person-only command, with a new key |
| `cyber doctor` | Adds broken loadouts and instincts, reserved names, and an agent on `PATH` too old for the launcher's flags |
| `cyber doctor --coverage` | Adds sessions started without a loadout in a folder or profile that has a default |

`claude`, `codex` and `loadout` join the help group "Every day", beside `chip` and `skills`; `help_groups_hold_every_command_once` checks it.

"Person-only" is the check `cyber skills set` uses: `accept::person_refusal` refuses under any agent marker or without a terminal on stdin and stdout ([skill-toggles.md](skill-toggles.md)).

**JSON outputs.** Each is an object with `"v": 1`:

*   `loadout list`: `loadouts` and `instincts`, arrays of `{name, path, problem}`, where `problem` is a string or null.
*   `loadout show`: `{loadout, agent, profile, hash, on: [name], hidden: [name], visible: [{name, why}], missing: [name], bytes_before, bytes_after, command: [arg], command_problem}`, where `command_problem` is null, or the reason `command` is empty because a hidden Codex skill's path can't be passed (step 3's launcher fails open with the same reason).
*   `loadout check`: `{session, agent, loadout, expected_hash, listed: [name], unexpected: [name], absent: [name], result}`, where `result` is `pass`, `mismatch` or `unreadable`.
*   `skills cost`: `profiles`, an array of `{agent, profile, skills, bytes, hideable_bytes, visible: [{why, skills, bytes}], loadout: null or {name, bytes_after}}`, plus `not_counted: [string]`.
*   `stats skills`: `{days, loads: [{skill, loadout, agent_loads, person_loads}], sessions_with_loadout, sessions_without}`.

### The launcher

**Arguments.** `cyber claude` and `cyber codex` take `--loadout <name>` and `--quiet` only before the first argument that is neither, or before `--`. Everything from there on goes to the agent unchanged, including `-h`, `--help` and `--version`; Cyber's help for the launchers is `cyber help claude`. In clap terms: the help and version flags are turned off for these two subcommands, and the rest is one `trailing_var_arg` list that allows hyphen values.

**Which loadout, in order:**

1.  `--loadout <name>`, or `--loadout none` for no loadout.
2.  The `project:` entry in `loadout_defaults` with the longest folder that holds the current folder, then the `profile:` entry for the profile (`codex` for Codex). Entries have the shape `chip_defaults` uses ([chips.md](chips.md)): `loadout_defaults = ["profile:work=web", "project:~/code/site=web"]`. Parsing and the longest-folder rule are `chips::Entry` and `chips::default_for`, made generic over what an entry names rather than copied.
3.  None: the launcher starts the real agent with the person's arguments and nothing added.

A resumed session goes through the same order. A person who started a thread with `--loadout ios` resumes it with `cyber claude --loadout ios --resume <id>`, and the docs say so.

**For Claude Code:**

1.  Resolve the loadout for the profile in `CLAUDE_CONFIG_DIR`, or the default profile, with `skills::profile_dir` and the profile reader, and the project skills of the current folder.
2.  For each personal skill outside the loadout and `always` that a run can hide, an entry `"<name>": "off"` in `skillOverrides`, passed as `--settings '<json>'`. The value is the one `cyber skills set` writes.
3.  Set `CYBER_LOADOUT=<name>`, `CYBER_LOADOUT_HASH=<hash>`, `CYBER_LOADOUT_VIA=<flag|project|profile>` and `CYBER_LAUNCHED=<the launcher's process id>`.
4.  Print one line to stderr: `cyber: <name>: <n> skills on, <n> hidden, <n> visible (<reason>: <n>, …)`, or `…, nothing visible`. `--quiet` drops it.
5.  Restore the umask Cyber's `main` changed with `perms::private_umask`, then replace itself with the agent (`exec`), so the agent's terminal, signals, umask and exit code are what plain `claude` would have.

**For Codex:** the same, but step 2 is one `-c 'skills.config=[{path="<path>",enabled=false},…]'` naming each hidden skill, where `<path>` is the absolute path to its `SKILL.md` as `Skill.path` gives it (not resolved through links), written as a TOML basic string with `\` and `"` escaped. Codex's docs give that selector ([skill-toggles.md](skill-toggles.md)); the gate at the start of step 3 confirmed it on codex-cli 0.177.3.

**Failing open.** If the loadout can't be applied, the agent still starts. The cases, each with its reason in the printed line:

*   the loadout file is missing (`loadout "<name>" not found`), or an instinct it names is (`instinct "<name>" not found`);
*   a file doesn't parse, has a key it shouldn't, or a `protocol` other than `CYBER_V1` (`<path>: <problem>`);
*   for Claude Code, the person's own arguments hold `--settings` or `--settings=…` (`your --settings is passed as given`), since merging would copy a settings file that may hold tokens onto the command line;
*   for Codex, the person's own arguments hold `-c` or `--config` with a value starting `skills.` or `skills=` (`your skills config is passed as given`);
*   a hidden skill's path isn't UTF-8 or holds a control character (`a skill path Codex can't take`);
*   for Codex, while the `CODEX_LOADOUTS` constant is off (`codex loadouts come in 1.2.2`).

The launcher prints `cyber: <name> not applied: <reason>; starting <agent> unchanged` and runs the agent with the person's arguments alone.

**Finding the real agent.** The launcher looks through `PATH` in order for an executable file named `claude` or `codex`, with the lookup `model.rs` already has (`find_on`), made public. It skips a file whose canonical path is the canonical path of Cyber's own binary (`current_exe`), as `cmd/mod.rs` already compares them. A script named `claude` that itself runs `cyber claude` would loop, so the launcher refuses when `CYBER_LAUNCHED` equals its own process id or its parent's: `cyber: the claude on PATH runs cyber claude again; run the real claude by its path`, exit 127. A launched agent that starts `cyber claude` from its own shell has a different process id and parent, so that works. When no real agent is found: `cyber: no claude on PATH besides cyber`, exit 127.

**No version check on each launch.** A Claude Code older than 2.1.129 ignores `skillOverrides` and shows every skill, which is what failing open does anyway. `cyber doctor` reports a Claude Code or Codex on `PATH` older than the launcher needs, finding it with the same lookup as the launcher, so it checks the binary the launcher would run. The launcher doesn't start `claude --version` on every run.

### The profile-wide route

`cyber loadout apply <name> --profile <p>` (CUJ 3) is for people whose apps start the agent themselves. It is Claude Code only: Codex has no profile-wide switch without a new settings writer. It amends [skill-toggles.md](skill-toggles.md) as follows.

| Question | What happens |
|---|---|
| Which skills it switches off | Each personal skill outside the loadout and `always` whose `Switch` is `On`. A skill already off is left out of the record, so undo leaves it off. A skill `skills::set` would refuse (`NameDiffers`, `Words`, a plugin's) is left out and listed in the question as one it can't switch off |
| How it writes | A new `skills::set_many(profile, list, proof)` and `plan_set_many`, beside the one-skill `set` and `plan_set`, which keep their signatures for `cyber skills set` and the app. One lock, one check that the file changed only in the listed keys, one write, and one `claude --version` check per apply rather than per skill |
| The question | Lists every skill it will switch off and every one it can't. The yes builds an `accept::PersonConfirmed` for the new action `LoadoutApply { agent, profile, loadout, hash }`, where `hash` is the loadout hash; `set_many` refuses a proof for any other list |
| The record | A second form in `skills-undo/claude-code-<profile>.json`: `{"v": 2, "at", "agent", "profile", "loadout", "hash", "skills": [{"skill", "before", "after"}], "added_parent"}`. In Rust, `enum StoredRecord { One(Record), Loadout(LoadoutRecord) }`; a file with a `v` key is read as the second form, under `deny_unknown_fields`. Valid when `v` is 2, `skills` is not empty, no skill appears twice, every `after` is `off`, every pair is one `skills::set` could produce, and `added_parent` is true only if every `before` is null |
| Undo | `cyber loadout apply --undo` builds a proof for the new action `LoadoutUndo { agent, profile, loadout, record_sha256 }`. Under the lock, `skills::undo` checks the record's SHA-256, then restores each skill's `before` where the skill still holds its `after`. A skill the person changed since is left alone and named |
| Applying a second loadout | One write: the first record's skills are restored as undo would restore them, then the second loadout's list is applied. The new record keeps, for any skill in both, the `before` from the first record, so undo returns to the state before the first apply |
| The one undo slot | While the record names a loadout, `cyber skills set` and `cyber skills undo` in that profile refuse in `cmd/skills.rs`, before calling the writer: `cyber: loadout web is applied in Claude Code (work); undo it with cyber loadout apply --undo first.` The app's skill switch shows the same line |
| Sweep | `skills::sweep` keeps a record that names a loadout, however old; it still removes one-skill records after 90 days |
| The person log | Two new entries in `person_log`: `loadout-apply` and `loadout-undo`, with the target `claude-code/<profile>/<loadout>` and the fields `hash` and `skills` (the count). chips.md's log section, the log's one definition, gains both rows |
| The guard | `cyber loadout apply` joins `cyber skills set\|undo` in the guard's list of person-only commands an agent's shell call may not run |
| Invariant 7 | The writers it lists are unchanged. Its text, in `architecture.md` and its copy in `AGENTS.md`, changes from "the one key `skillOverrides.<name>`" to "keys `skillOverrides.<name>`", and names `cyber loadout apply` as a caller |

### The launcher in an applied profile

A profile with `web` applied has `web`'s outside skills off in `settings.json`. A terminal thread started with `cyber claude --loadout ios` in that profile also passes `"on"` for each skill in `ios` that the applied record switched off. It passes `"on"` only for those, so a skill the person turned off themselves stays off. This depends on `"on"` in `--settings` winning over `"off"` in the file ([Open Questions](#open-questions)).

### What the hooks and the log record

*   **The session-start hook** uses the three variables only when `CYBER_LAUNCHED` is the process id of its parent or its parent's parent (an agent may start a hook through a shell). A `claude -p` that an agent starts from its own shell inherits the variables, but its hooks' parent is that new agent, so it is logged without the loadout it never had. With no usable variables, if the profile's undo record names a loadout, the hook logs that loadout, its hash and `via: apply`.
*   **`HookRun` gains three optional fields:** `loadout`, `loadout_hash` and `loadout_via`. `loadout_via` is an open enum like `ChipVia`, with the values `flag`, `project`, `profile` and `apply`. All three are skipped when empty and start empty in `HookRun::new`. `finish` keeps them even when the hook printed nothing, unlike the chip fields, so a session with an empty start block still counts as launched.
*   **`cyber xray`** shows a session's loadout, the short hash and how it was chosen, in text and JSON.
*   **`cyber doctor --coverage`** adds `started without a loadout`: sessions with no loadout in a folder or profile that has a `loadout_defaults` entry.

### Measuring

*   **`cyber skills cost`** reads each `SKILL.md` from every source in [Which skills Cyber can hide](#which-skills-cyber-can-hide), in the current folder, and counts the bytes of its name and description as written. It parses the frontmatter itself rather than through `skills::read`, which cuts descriptions at 1,024 characters, so the count is before any cut. With `--loadout`, it adds the loadout's bytes and the difference.
*   **`cyber stats skills`** reads the agents' own transcripts from the last `--days` days (default 30, at most 365), found the way ingest finds them, and stores nothing. It prints skill names and counts only.
    *   **Claude Code:** an *agent* load is an assistant `tool_use` named `Skill`; its `input.skill` is the name. A *person* load is a user message holding `<command-name>/<name></command-name>` followed by the `Base directory for this skill:` message.
    *   **Codex:** an *agent* load is a tool call whose command reads a path ending in `/<name>/SKILL.md`. A *person* load is a prompt that names `$<name>`. Codex has no load marker of its own, so these counts are a floor.
    *   **By loadout:** each session's loadout comes from the hook log (step 3). Before step 3, every load counts as "no loadout".
    *   A rising *person* share may mean the agent misses skills it should have used; the command reports the numbers and claims nothing about them.
*   **What Codex lists.** A Codex skill whose `agents/openai.yaml` sets `policy.allow_implicit_invocation: false`, or that `[[skills.config]]` in `config.toml` turns off, is not in a session's `host_skills` listing (codex-cli 0.177.3, 2026-12-13: three of seven system skills set the policy and were not listed). `cost` counts neither, `show` and the launcher leave them out of the skills on and visible, and a loadout that doesn't keep one still names it in `-c`.
*   **The gate** is Goal 1's: the bytes a loadout removes, from `cyber skills cost --loadout`, at least half of what the profile carries today, on the maintainer's machine, decided at the end of [step 1](#1-measure).
*   **Hiding is checked in the transcript.** In a Claude Code transcript, the listing is a record of type `attachment` whose `attachment` has `"type": "skill_listing"` and a `content` of one line per skill, `- <name>: <description>` (observed on Claude Code 2.1.340, 2026-12-12; the reader also accepts the same fields at the top of the record). In a Codex session file, it is `payload.state.host_skills.body`, a Markdown list whose rows end in `(file: rN/<folder>/SKILL.md)`, from which the folder name is taken (codex-cli 0.175.0, 2026-12-12). `cyber loadout check` finds the session's transcript with `cmd::resolve_session` and the index's source path, reads the first listing, and compares its names with the loadout's list: every hideable skill hidden is absent, every skill kept is present. If the loadout's files changed since the session, its hash differs from the logged one and `check` says it compared with today's list. Exit 0 on pass, 1 on mismatch, 2 when the listing can't be read.

### Per agent

| Agent | Hidden for one thread | Stays visible | Profile-wide |
|---|---|---|---|
| Claude Code | Personal skills, through `--settings` | Plugin and project skills; personal skills whose folder name and `name` differ, that carry a value Cyber doesn't write, or whose `settings.json` can't be read | `cyber loadout apply` |
| Codex | User skills in `~/.agents/skills` (nested ones too) and `$CODEX_HOME/skills`, through `-c` | Plugin, project and system skills | None |
| Others | Nothing | Everything | None |

### Names

*   **Instinct, loadout and launcher** are the words in the product and the docs. The glossary in [concepts.md](../site/src/concepts.md) gains them.
*   **The app's Settings pane "Instincts, chips and skills"** holds what a session starts with: the base instruction file, chip defaults, the Scorecard's holdout and the skills list. It becomes **"Session start and skills"**.
*   **The app's chip editor, labelled "Loadout"** in the sidebar, the menu, search and its icon's label, becomes **"Chips"**.
*   The app shows nothing new in 1.2; loadouts are files. [desktop.md](desktop.md) and chips.md, which name the editor "Loadout", change with it.

### Formats this touches

*   **New:** `instincts/<name>.toml` and `loadouts/<name>.toml`, each with `protocol = "CYBER_V1"`.
*   **Amended:**
    *   `HookRun`: three optional fields.
    *   `config.toml`: the key `loadout_defaults`, person-only.
    *   The skills undo record: the second form, `v: 2` (amends [skill-toggles.md](skill-toggles.md)).
    *   The person log: `loadout-apply` and `loadout-undo` (amends [chips.md](chips.md)).
    *   `accept::Action`: `LoadoutApply` and `LoadoutUndo`.
*   **Unchanged:** notes, session records, chips and chip state, packs and their manifests, the registry and its index, guard rules, dreaming reports, the web theme contract.

## Non-Functional Requirements

### Security

*   **No new writer of agent files.** The launcher writes nothing. `cyber loadout apply` writes only through `skills::set_many` and `skills::undo`, behind the person-only check, a yes bound to the exact list, and the guard's refusal of the command from an agent's shell.
*   **The environment variables only label a session.** Setting `CYBER_LOADOUT` by hand changes what the log says, nothing else.
*   **Instinct and loadout files are read, never run.** They hold names. A file that fails to parse stops the loadout, never the agent.
*   **The agent's umask is restored.** Cyber runs with a private umask; the launcher puts the person's back before `exec`, so files the agent creates have the permissions plain `claude` would give them.
*   **No network code.** `crates/cyber/tests/network_crates.rs` passes unchanged. `docs/is-it-safe.md` gains `claude` and `codex` in its table of programs Cyber starts.
*   **Visible in the process list.** The launcher's `--settings` and `-c` arguments name hidden skills, and Codex's names their paths. Those are names and paths under the person's home, not secrets.

### Privacy

*   `cyber stats skills` reads local transcripts when asked, prints only skill names and counts, and stores nothing. Nothing reports what anyone launched.

### Performance

*   The launcher reads a few small files and the skill folders, then replaces itself with the agent. Target: p50 under 50 ms and p99 under 150 ms from start to `exec`, over 1,000 runs on the maintainer's 202 skills.
*   The session-start hook reads four variables and two process ids, or one small record when the variables are absent.

### Rollout and rollback

*   **Off until used.** With no loadout file, no `loadout_defaults` and no applied loadout, nothing changes, so each step can merge as it lands.
*   **Measurement windows.** The launcher doesn't touch chips, so the Scorecard's two arms see it equally, and installing a build with it doesn't change what scorecard.md holds back. The routes goal in [plan-1.2.md](../plan-1.2.md) compares the 4 weeks before and after the maintainer installed 1.0.0. Changing a session's skills partway through that window would mix into the comparison, so the maintainer starts using loadouts only after it closes.
*   **Rollback.** Run `cyber loadout apply --undo` for any applied profile, then delete the loadout files. Older Cyber versions ignore the files, the config key and the new log fields; an older Cyber reading a second-form undo record refuses it as it refuses any record it can't parse, and leaves the file.

## Alternatives Considered

### Chips that list skills, with no instinct

*   **What it was:** a chip names the skills it needs, and choosing a chip brings them.
*   **For it:** one concept fewer.
*   **Why it lost:** skills are fixed when the agent starts, and a chip may be chosen in the first prompt, after the start. A group of skills is also reused across many threads and kinds of work, so it needs a name of its own.

### Loadouts that include loadouts, with no instinct

*   **What it was:** one file type; a loadout may include other loadouts.
*   **For it:** one file type and one word fewer.
*   **Why it lost:** a loadout that includes another is harder to read than one that lists groups, and a cycle has to be refused. The two words split the job: an instinct groups skills, a loadout picks groups for a thread. If people find two words harder than one, this is the change to make.

### Loadouts that name chips

*   **What it was:** a loadout lists chips, and its first chip starts the thread.
*   **For it:** one command gives a thread its skills and its prose.
*   **Why it lost:** the chip would arrive through `CYBER_CHIP`, which the Scorecard counts as a default and may hold out. That withholds a chip the person chose for this thread, which scorecard.md rejected. Deferred to after the Scorecard's verdict.

### A handoff for switching chips in a thread

*   **What it was:** a second `chip:` line asks the agent to write a handoff; after `/clear`, the new chip arrives with it.
*   **For it:** one thread can move from building to reviewing without losing its place.
*   **Why it lost:** it isn't part of the problem this design solves. It needs a new file, a claim rule and a change to the chip refusal that one Scorecard arm would see and the other wouldn't. A new session with a short summary does the job, and `cyber session end --handoff` already records a handoff note.

### Add skills, never hide

*   **What it was:** a loadout only adds skills for a thread.
*   **For it:** nothing visible goes away.
*   **Why it lost:** the session still lists every skill, so the list stays as long and as shortened.

### Shorten instead of hide

*   **What it was:** Claude Code's `skillOverrides` also takes `"name-only"` (the description goes, the name stays) and `"user-invocable-only"` (hidden from the model, still typed by the person).
*   **For it:** the person can still call a skill outside the loadout, and the agent still knows it exists.
*   **Why it lost:** their meaning isn't fully documented ([skill-toggles.md](skill-toggles.md)), Codex has only on and off, and a skill the person can still type would make the *person* count in `cyber stats skills` mean two things. Worth a test after 1.2.

### One Claude Code profile per loadout

*   **What it was:** a `CLAUDE_CONFIG_DIR` per loadout, each with its own skills switched off.
*   **For it:** works in any app that lets the person pick a profile.
*   **Why it lost:** each profile has its own sign-in, history and settings, and the person's other settings would have to be copied into each. chips.md rejected profiles per chip for the same reasons.

### A Codex profile file per loadout

*   **What it was:** write a Codex profile per loadout and start Codex with `--profile`.
*   **For it:** it works in apps that pass a Codex profile.
*   **Why it lost:** it adds a writer of an agent's settings, which needs an amendment to Invariant 7. `-c` does the job with no file.

### Only the launcher

*   **What it was:** no profile-wide route.
*   **For it:** no write to `settings.json` at all.
*   **Why it lost:** apps that start agents themselves would get nothing, and many of the maintainer's own sessions start in one. The profile-wide route reuses the writer that already exists.

### Version check on every launch

*   **What it was:** the launcher runs `claude --version` or `codex --version` and refuses an old agent.
*   **For it:** a clear message on an old agent.
*   **Why it lost:** an old Claude Code ignores the flag, which is the same as failing open, and starting another process on every launch costs up to the 2-second timeout skill-toggles allows. `cyber doctor` reports it instead.

## Risks and Mitigations

| Risk | Impact | Mitigation | Owner |
|---|---|---|---|
| `--settings` replaces the profile's own `skillOverrides` | Skills the person turned off come back in launched threads | The gate at the start of step 3; if so, the launcher copies the profile's values into its JSON | Maintainer |
| A new Claude Code or Codex release changes how the flags work | Skills stop being hidden, silently | The maintainer runs the hiding check on each agent release they install and records it in `docs/eval/loadouts-hiding.md` | Maintainer |
| The transcript's listing record changes shape | Hiding can't be checked | `loadout check` exits 2 and says it can't read the listing, rather than passing | Maintainer |
| Most skills come from plugins | Hiding saves little | Goal 1's gate stops 1.2 at measurement | Maintainer |
| Most sessions start outside the launcher | Few threads get a loadout | `doctor --coverage` counts it; the profile-wide route covers Claude Code | Maintainer |
| A `cyber skills set` or the 90-day sweep removes the applied loadout's undo | The loadout can't be undone | `skills set` and `skills undo` refuse while a loadout is applied; the sweep keeps loadout records | Maintainer |
| A child agent inherits the launcher's variables | Its sessions are logged with a loadout they didn't have | The hook takes the variables only when the launcher is its parent or grandparent | Maintainer |

## Detailed Implementation Plan

Each step is one pull request, merged in this order, and passes the checks in the [Verification Plan](#verification-plan). Paths are at `main` 0536508. Steps 1 to 3 are tagged 1.2.0, with `cyber codex --loadout` failing open until 1.2.2; steps 4 and 5, with `cyber codex` turned on once its gate passes, are tagged 1.2.2.

### 1. Measure and read

*   `crates/cyber-core/src/skills/read.rs`: read project skills for Claude Code and Codex, and Codex system skills, as new `Source` variants (`Project`, `CodexProject`, `CodexSystem`), with a function `hideable(agent, &Skill) -> Result<(), Why>` that implements the table in [Which skills Cyber can hide](#which-skills-cyber-can-hide).
*   `crates/cyber-core/src/skills/cost.rs` (new), declared and re-exported in `crates/cyber-core/src/skills.rs`: its own frontmatter reader for names and descriptions without the 1,024-character cut, and the byte counts per profile and for Codex.
*   `crates/cyber-core/src/loadouts.rs` (new) and `crates/cyber-core/src/loadouts/resolve.rs` (new), declared in `crates/cyber-core/src/lib.rs`: parse instincts and loadouts, refuse unknown keys, a `protocol` other than `CYBER_V1`, bad names and reserved names; resolve a loadout to a skill list per agent, profile and folder; compute the hash.
*   `crates/cyber/src/cmd/skills.rs`: `cyber skills cost` with `--loadout` and its own `--json`.
*   `crates/cyber-core/src/skill_loads.rs` (new): the transcript reader for skill loads, by the rules in [Measuring](#measuring), with synthetic fixtures.
*   `crates/cyber/src/cmd/stats.rs`: `cyber stats skills` with `--days` and `--json`.
*   `docs/site/src/commands.md`: both commands. `CHANGELOG.md`.
*   **Then the gate.** The maintainer writes their loadouts and runs `cyber skills cost --loadout <name>` for each. The result goes in this design's Open Questions. If no loadout removes at least half the bytes, steps 2 to 5 don't start, and 1.2 ships this step alone.

### 2. List, show and defaults

*   `crates/cyber-core/src/chips.rs`: `Entry`, `parse_entry`, `normalise_entry` and `default_for` made generic over what an entry names, so `loadout_defaults` reuses them.
*   `crates/cyber-core/src/settings.rs`: the `loadout_defaults` row in `KEYS` (shape as `chip_defaults`), in `PERSON_KEYS`, and in add and remove.
*   `crates/cyber/src/cmd/settings.rs`: the key in the person check and the help text.
*   `crates/cyber-core/src/config.rs`: `loadout_defaults` beside `chip_defaults`.
*   `crates/cyber/src/cmd/loadout.rs` (new): `list` and `show`. `crates/cyber/src/main.rs` and `crates/cyber/src/cmd/mod.rs`: the `loadout` command, its dispatch and its help group.
*   `crates/cyber-core/src/doctor.rs`: broken loadouts and instincts, reserved names, and `loadout_defaults` entries that don't parse.
*   `docs/site/src/concepts.md`, `docs/site/src/configuration.md`, `docs/site/src/commands.md`; a new page `docs/site/src/loadouts.md` with example instincts and loadouts, listed in `docs/site/src/SUMMARY.md`. `CHANGELOG.md`.

### 3. The launcher and the log

*   **Gate first,** run by hand on 2026-12-12 and recorded in the pull request:
    *   `--settings` merges with the profile's `skillOverrides` (Claude Code 2.1.346), so `launch.rs` copies nothing from the profile;
    *   Codex's `-c skills.config` hides a skill by its `SKILL.md` path on codex-cli 0.177.3, the oldest checked with that selector and the one `docs/site/src/loadouts.md` names (0.175.0 hid a skill by its folder). `cyber codex` is built in full behind the `CODEX_LOADOUTS` constant, off until 1.2.2.
*   `crates/cyber-core/src/model.rs`: `find_on` made public for the launcher and `doctor`.
*   `crates/cyber/src/main.rs`: keep the umask `perms::private_umask` returns, for the launcher.
*   `crates/cyber/src/cmd/launch.rs` (new): `cyber claude` and `cyber codex`, the argument split, the order of choice, the flags, failing open, finding the real agent, the loop refusal, restoring the umask, `exec`. `#[cfg(unix)]`.
*   `crates/cyber/src/main.rs` and `crates/cyber/src/cmd/mod.rs`: the two commands and their help group.
*   `crates/cyber-core/src/hook_log.rs`: `LoggedLoadoutVia` and the three optional fields on `HookRun`.
*   `crates/cyber/src/cmd/hook.rs`: read the variables at session start when the launcher is the parent or grandparent; fill the fields in `finish`, kept when nothing is printed.
*   `crates/cyber-core/src/xray.rs`: the loadout in the session line. `crates/cyber/src/cmd/xray.rs`: its JSON.
*   `crates/cyber/src/cmd/doctor/coverage.rs` and `crates/cyber-core/src/coverage/report.rs`: the `started without a loadout` count.
*   `crates/cyber-core/src/doctor.rs`: an agent on `PATH` older than the launcher needs.
*   `crates/cyber-core/src/loadouts/check.rs` (new): the listing readers for both agents, with synthetic fixtures. `crates/cyber/src/cmd/loadout.rs`: `check`.
*   `crates/cyber-core/src/skill_loads.rs`: group loads by the hook log's `loadout`.
*   `docs/is-it-safe.md`: `launch.rs` and the `claude` and `codex` it starts, in the programs table `crates/cyber/tests/is_it_safe.rs` checks.
*   `docs/site/src/loadouts.md`: the launcher, the alias line, resuming. `CHANGELOG.md`.

### 4. The profile-wide route

*   **Gate first:** whether `"on"` in `--settings` wins over `"off"` in the profile's `settings.json`, recorded in the pull request. If it doesn't, `launch.rs` fails open in an applied profile instead of passing `"on"`.
*   `crates/cyber-core/src/skills/write.rs`: `set_many`, `plan_set_many`, `LoadoutRecord`, `StoredRecord` and its parser, undo for the second form, and `sweep` keeping loadout records. `crates/cyber-core/src/skills.rs`: the re-exports.
*   `crates/cyber-core/src/accept.rs`: `LoadoutApply` and `LoadoutUndo`.
*   `crates/cyber-core/src/person_log.rs`: `loadout-apply` and `loadout-undo`.
*   `crates/cyber-core/src/guard/check.rs` and `crates/cyber-core/src/guard/tests.rs`: `cyber loadout apply` in the person-only list.
*   `crates/cyber/src/cmd/skills.rs`: the refusal in `set` and `undo` while a loadout is applied; `undo` names the loadout record instead of treating it as its own.
*   `crates/cyber/src/cmd/loadout.rs`: `apply` and `apply --undo`.
*   `crates/cyber/src/cmd/hook.rs`: `loadout_via: apply` from the record.
*   `crates/cyber/src/cmd/launch.rs`: `"on"` for skills the applied record switched off.
*   `app/cyber-app/src/skill_edit.rs` and `app/cyber-app/src/instincts.rs`: read `StoredRecord`, and show the refusal line on a profile with a loadout applied.
*   `docs/designs/skill-toggles.md` (the second form, the refusal, the sweep), `docs/designs/chips.md` (the two log rows), `docs/site/src/architecture.md` and `AGENTS.md` (Invariant 7's text), `docs/designs/cyber-1.0.md` (the person-only list), `docs/site/src/commands.md` and `docs/site/src/loadouts.md` (`apply`). `CHANGELOG.md`.

### 5. The app's names

*   `app/cyber-app/src/settings_view.rs` (the pane title), `instincts_view.rs` (its labels), `loadout_view.rs`, `shell.rs` (the sidebar), `lib.rs` (the menu), `search.rs` and `ui/icons.rs`: "Instincts, chips and skills" becomes "Session start and skills", and "Loadout" becomes "Chips". Only the labels change; file and type names stay.
*   `app/cyber-app/tests/shell.rs`, `tests/search.rs` and `tests/instincts.rs`: the asserted labels.
*   `app/README.md`, `docs/designs/desktop.md`, `docs/designs/chips.md`: the editor's name.
*   `README.md` and `ROADMAP.md`: 1.2's status. `CHANGELOG.md`.

## Verification Plan

*   **No change when unused** (step 3). Every existing hook test passes unedited. A new test runs every hook with no loadout file, no `loadout_defaults` and no applied record, and checks that no log line has a `loadout`, `loadout_hash` or `loadout_via` key. A test with a stub `claude` and `codex` on `PATH` that record their arguments, environment and umask checks that the launcher with no loadout passes the same arguments, adds no `--settings`, `-c` or `CYBER_LOADOUT*` variable, and keeps the umask.
*   **The launcher** (step 3), with the stub agents:
    *   the exact `--settings` JSON and the exact Codex `-c` argument for a fixture home, including a path that needs escaping;
    *   the argument split: Cyber's flags before the agent's, `--`, and `--help` passed to the agent;
    *   the stderr line, its `nothing visible` form, and `--quiet`;
    *   the agent's exit code passed back through `exec`;
    *   one test per failing-open case in [The launcher](#the-launcher), each printing its line and running the stub with the person's arguments alone;
    *   the loop refusal and the no-agent case, each with its line and exit 127.
*   **Resolution** (step 1): `always`; `--loadout none`; a skill not on the agent; each row of the hideable table; an instinct and a loadout with the same name; reserved names; the hash fixed to a known digest for a fixture list; the hash changing exactly when the list does.
*   **Defaults** (step 2): `--loadout` over a default; the longest `project:` entry over a shorter one and over a `profile:` entry; `profile:codex` for Codex.
*   **The log** (step 3): each `HookRun` field serialises, round-trips and is skipped when empty; fields kept when nothing is printed; variables ignored when `CYBER_LAUNCHED` is neither the parent nor the grandparent; the `xray` line and the coverage count in text and JSON.
*   **Hiding, checked in the transcript.**
    *   Before step 3 merges: `cyber claude --loadout <test>` and `cyber codex --loadout <test>` in a fixture home with known personal skills, then `cyber loadout check` on each session, on the current release and on the oldest supported release of each agent (Claude Code 2.1.129, and the oldest Codex the gate passed).
    *   Before step 4 merges: a new session in a profile with `<test>` applied, and `cyber claude --loadout <other>` in that profile.
    *   Each listing holds exactly the expected personal skills. Results go in the step's pull request, and for each later agent release in `docs/eval/loadouts-hiding.md`. Where the stub-model harness in `scripts/setup-e2e/run.sh` can capture the agent's first request, the check runs there too.
*   **`loadout check`** (step 3): synthetic Claude Code and Codex transcripts for pass, mismatch, unreadable, and a loadout changed since the session.
*   **The profile-wide route** (step 4):
    *   `apply` then `--undo` leaves a `settings.json` already in the writer's two-space form byte for byte as it was; on any other file, the same keys and values;
    *   skills already off, `NameDiffers`, `Words` and plugin skills are left out of the record;
    *   a first-form record still reads and undoes;
    *   the second form's validity rules each refuse a bad record;
    *   a second `apply` keeps the first record's `before` values;
    *   undo leaves a skill the person changed and names it;
    *   `sweep` keeps a loadout record older than 90 days;
    *   `skills set` and `skills undo` print the exact refusal while a loadout is applied;
    *   a proof for one list is refused for another;
    *   `apply` refuses under an agent marker and without a terminal, and the guard refuses it from an agent's shell;
    *   the launcher passes `"on"` only for skills the applied record switched off.
*   **Measuring** (step 1): `skills cost` on a fixture home gives known byte counts, split by reason, with a description longer than 1,024 characters counted in full. `stats skills` on synthetic transcripts counts agent and person loads for both agents.
*   **Performance** (step 3): a test build flag stops the launcher just before `exec`; a script times 1,000 runs on the maintainer's 202 skills and records p50 and p99 in the pull request, against 50 ms and 150 ms.
*   **The app** (steps 4 and 5): `cargo test` in `app/cyber-app`, which isn't in the workspace and runs in the app's own CI, and the renamed labels checked in the running app.
*   **The repo's checks,** at every step: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` (which runs `no_comments`, `network_crates` and `is_it_safe`), `gitleaks` and `cargo deny check`.
