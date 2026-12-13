# Skill toggles: turning an agent's skill on or off from cyber

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft, revised after a fresh-context design review
*   **Date:** 2026-12-10
*   **Written against:** `main` at 3ff21635
*   **Release:** 1.0 for Claude Code's personal skills; 1.x for every other kind ([Per agent](#per-agent)).
*   **Parent:** [desktop.md](desktop.md)'s Settings page [Session start and skills](desktop.md#session-start-and-skills), and [cyber-1.0.md](cyber-1.0.md)'s security model, whose invariant 7 this design amends ([Security model](#security-model)). It reuses [chips.md](chips.md#writing-a-chip)'s `PersonConfirmed`, `util::write_atomic_unique` and write log.
*   **Terms:** as in [cyber 1.0's Terms](cyber-1.0.md#terms). A **skill** is a folder with a `SKILL.md` that an agent lists to its model and loads on demand. A **toggle** turns one skill on or off for one agent through that agent's own documented setting.

**Revision.** A fresh-context review found that undo trusted a path in its record, that the amended invariant 7 left out writers that exist today, that the switch couldn't show all four of Claude Code's values, that nothing checked Claude Code's version, and that one alternative was rejected on an unlinked decision. This version settles each.

--------------------------------------------------------------------------------

## Overview

The desktop app's Settings page lists each agent's installed skills, and a person asked for a switch on each, so a skill can be turned off for an agent without deleting it. Each agent keeps that switch in its own settings file, which cyber doesn't own. This design is the one path by which cyber writes such a setting.

The path is narrow. It changes one key in one file, only when the person confirms, never touches the agent's permission settings, keeps the previous value for Undo, and refuses if the file changed since it was read. It is built in 1.0 for one case, Claude Code's personal skills, because that agent has a documented per-skill setting, verified in the installed program, in a file cyber already edits. Codex's is designed here and built in 1.x. OpenCode's skills stay read-only, because its only per-skill switch is a permission rule.

## Goals

1.  A person can turn a Claude Code personal skill off, or back on, for one profile, from the app's Settings page or from the CLI, and undo it.
2.  Every write changes only the one key, keeps the rest of the file's content, and never touches permission settings.
3.  The person is told, before and after, what is documented about when a session sees the change, and nothing more.
4.  Each agent's switch is its own documented setting, cited and checked against the installed version. An agent with none shows its skills read-only, with the reason.

## Non-Goals

*   **Moving, renaming, deleting or editing a skill.** cyber never changes a skill folder or its `SKILL.md`, frontmatter included.
*   **Permission rules.** No toggle is made by writing an allow or deny rule, for any agent.
*   **A repository's or an organisation's settings.** Only the profile's user-level file is written. A repository's `.claude/settings*.json` and managed settings are read by the agent as usual and never written here.
*   **Plugins.** Claude Code has no per-skill switch for a plugin's skills; turning a whole plugin off is Claude Code's own command ([Per agent](#per-agent)).
*   **Claude Code's two other values,** `"name-only"` and `"user-invocable-only"`. The page shows them and never sets them.
*   **Agents writing toggles.** No MCP tool or plugin gains this write.

## Per agent

| Agent and kind | Its own setting | Source | In cyber |
|---|---|---|---|
| **Claude Code, personal skill** (`<profile>/skills/<dir>/SKILL.md`) | `skillOverrides` in the profile's user settings, `<profile>/settings.json`: an object from skill name to `"on"`, `"name-only"`, `"user-invocable-only"` or `"off"`. "A skill that is absent from `skillOverrides` is treated as `"on"`." | Claude Code docs, [Override skill visibility from settings](https://code.claude.com/docs/en/skills#override-skill-visibility-from-settings), read 2026-12-10. Claude Code's changelog, 2.1.129: "`skillOverrides` setting now works". The key appears in the settings code of Claude Code 2.1.340, the version installed where this design was written | **1.0,** from Claude Code 2.1.129 ([The version check](#the-version-check)) |
| **Claude Code, plugin skill** | None per skill: "Plugin skills are not affected by `skillOverrides`." A whole plugin is turned off with `enabledPlugins` or `claude plugin disable <plugin>@<marketplace>` | The same page, and the settings reference's `enabledPlugins` entry | **Read-only.** The row shows Claude Code's command, with **Copy**. Turning a plugin off also turns off its hooks, agents and servers, so it is not a skill toggle |
| **Codex, user skill** (`~/.agents/skills/<name>/SKILL.md`) | A `[[skills.config]]` entry in `~/.codex/config.toml` (`$CODEX_HOME/config.toml`) with one selector, `path = "<absolute path to SKILL.md>"`, and `enabled = false`; the last matching entry wins; "Restart Codex after changing the configuration" | Codex docs, [Enable or disable local Codex skills](https://developers.openai.com/codex/skills#enable-or-disable-local-codex-skills), read 2026-12-10 | **1.x** ([Codex, in 1.x](#codex-in-1x)). Read-only in 1.0 |
| **OpenCode** | None outside permissions. A skill is hidden by a `skill` rule under `permissions`, or by `opencode/autoinvoke: false` or `disable-model-invocation: true` in the skill's own frontmatter | OpenCode docs, [Skills](https://opencode.ai/docs/skills/) (Frontmatter, Permissions), read 2026-12-10 | **Read-only.** The first is a permission rule, which cyber never writes; the second edits the skill folder, which cyber never does |
| **Gemini CLI and the rest** | Not researched for 1.0 | — | Not listed in 1.0 ([desktop.md](desktop.md#session-start-and-skills)) |

### What the switch shows, and which name it uses

*   **The name.** Claude Code names a personal skill by its frontmatter `name` when it sets one, else by its folder's name ([How a skill gets its command name](https://code.claude.com/docs/en/skills#how-a-skill-gets-its-command-name)), and "matches entries against skill names". The switch is offered only when the two agree: the frontmatter has no `name`, or its `name` equals the folder's name. That name is the key. When they differ, the row is read-only and says "Change it in Claude Code's `/skills` menu", which writes the key Claude Code itself expects.
*   **Several skills, one key.** A repository skill with the same name is affected by the same entry. The row says so when the read path finds one.
*   **The four values:**

    | The profile's `skillOverrides.<name>` | The switch | What on and off write |
    |---|---|---|
    | absent, or `"on"` | On | Off writes `"off"` |
    | `"off"` | Off | On removes the key, since absent is documented as `"on"`; an emptied `skillOverrides` is left as `{}` |
    | `"name-only"` | Shown in words, "Name only", switch disabled | Nothing; "Change it in Claude Code's `/skills` menu" |
    | `"user-invocable-only"` | Shown in words, "You only", switch disabled | The same |
    | any other value | Shown as "Unknown value", switch disabled | Nothing |

    A switch that is already in the state asked for writes nothing and keeps no record: `cyber: design is already off for Claude Code (default).`
*   **The profile's value, not the session's.** A repository's or an organisation's settings can set the same name, and Claude Code decides which applies. The row says "In this profile's settings" and doesn't compute the result.

### The version check

*   **Which `claude`.** A macOS app started from Finder or at login gets launchd's `PATH` (`/usr/bin:/bin:/usr/sbin:/sbin`), which holds no `claude`. So cyber looks, in this order, for the first executable file at:
    1.  `~/.local/bin/claude` (Claude Code's native installer);
    2.  `/opt/homebrew/bin/claude` and `/usr/local/bin/claude` (Homebrew, and npm's global prefix on many machines);
    3.  `~/.claude/local/claude` (Claude Code's older local install);
    4.  then the person's login shell's answer: `$SHELL -lc 'command -v claude'`, run with a 2-second timeout, which finds a version manager's path such as nvm's.

    The CLI does the same, so the app and the CLI check the same binary.
*   **The check.** cyber runs `<that path> --version` with a 2-second timeout and reads its `X.Y.Z (Claude Code)` line. cyber sends nothing; whether `claude --version` itself contacts a server isn't documented, and the timeout bounds it either way. It runs before the page shows the switch and again before each write.
*   **The page says which binary was checked:** "Claude Code 2.1.340 at ~/.local/bin/claude".
*   **From 2.1.129** the switch is offered: Claude Code's changelog for 2.1.129 says "`skillOverrides` setting now works". Below that version cyber never writes the key, so whether an older version would reject an unknown key never arises.
*   **Read-only otherwise.** No `claude` found, a timeout, output that doesn't parse, or a version below 2.1.129: the skills are read-only, and the row shows the reason and the fallback, "Use `/skills` in Claude Code", with **Copy**. cyber never writes the key for a version it can't confirm.
*   **One lookup covers every profile.** A profile is a settings folder (`~/.claude`, `~/.claude-<name>`, `CLAUDE_CONFIG_DIR`), not a program, so every profile is run by the same `claude` unless the person starts one with another binary or an alias. That case isn't detected, and is accepted.

## The write

### Commands and functions

*   **`cyber skills set <name> on|off --agent claude-code [--profile <name>]`** changes the toggle. `--profile` defaults to `default` (`~/.claude`); a profile is named as `cyber hooks status` names it. It prints the one key's change and the file it lands in (after following a link), then asks on the terminal:

    ```text
    Claude Code (default): /Users/me/dotfiles/claude/settings.json
    skillOverrides.design: (absent, so on) -> "off"
    New Claude Code sessions in default use this.
    Turn off skill design for Claude Code (default)? [y/N]
    ```

    When the write will reindent the file, a line says so. Only `y` writes. It never prints the rest of the file, which can hold an `env` block with tokens.
*   **`cyber skills undo --agent claude-code [--profile <name>]`** puts back the value the last `cyber skills set` replaced in that profile's file. It reads the record and the file once, before the question, and asks the same kind of question: `Put back skillOverrides.design ("off" -> absent) in ~/.claude/settings.json, as before cyber skills set on 10 Dec 2026 at 14:02? [y/N]`.
*   **`cyber skills [--json]`** lists skills and their state; it is the read path [desktop.md](desktop.md#session-start-and-skills) describes, and writes nothing.
*   **In `cyber-core`:** `skills::set(target, name, value, expected, PersonConfirmed)` and `skills::undo(target, expected, PersonConfirmed)`, where `target` is an agent and a profile, `value` is `Off` or `On`, and `expected` is the settings file's bytes as read before the question (the app passes the bytes its page read). The CLI and the app call these and nothing else to write a toggle.

### Who may write: the person only

*   **In the CLI,** both commands run `accept::person_refusal` before reading anything, as `cyber chip write` does ([chips.md](chips.md#who-may-write-the-person-only)): refused under any agent marker in `accept.rs` or without a terminal on stdin and stdout.
*   **In the app,** through [desktop.md](desktop.md#person-only-actions)'s confirmation sheet, whose confirm button isn't the default, refused in headless mode and under an agent marker. Undo takes the same sheet. The sheet shows the one key, never the file.
*   **In code,** both functions take an `accept::PersonConfirmed` by value, built only after the person's yes and bound to its action ([chips.md](chips.md#who-may-write-the-person-only)). This design adds two actions: `SkillSet { agent, profile, name, value }` and `SkillUndo { agent, profile, skill, before, after }`, the last three being the record the question showed. A value made for any other action, target or value is refused, and `skills::undo` refuses when the record it reads under the lock names another skill or other values: `cyber: the undo record for Claude Code (default) changed since you were asked; nothing undone.`
*   **The guard's self-protection** refuses an agent's call to `cyber skills set` and `cyber skills undo`, and an agent's file write under `$CYBER_HOME/skills-undo/`, as chips.md has it for `chips-undo/`. It already counts an agent's write to `~/.claude*/settings*.json` as a bypass ([guard.md](guard.md)).
*   **Known bypasses:** the same two as chips.md's: a pseudo-terminal with the markers removed, and macOS Accessibility ([chips.md](chips.md#known-bypasses-of-the-person-check)). The log of writes records honest use; it is no defence against either.

### What a write checks, in order

Each refusal writes nothing and says what to do. Everything the write needs is computed before check 6, and checks 6 to 8 run while the lock is held.

1.  **The target file** is the profile's `settings.json`, derived from the agent and the profile, never taken from input or a record. It is the same file `hooks::install` already writes for that profile. When it is a symbolic link (a dotfiles repository's settings), the write lands in the file it points to, through `hooks::write_target`, so the link survives. A link whose target, or whose target's folder, doesn't exist is refused: cyber never creates folders where a link points. The file it lands in must be a regular file or absent; anything else is refused. An absent file is created as `{"skillOverrides": {"<name>": "off"}}`, 0600.
2.  **The version and the name.** [The version check](#the-version-check) passes, and the name is a personal skill the read path found in that profile's own skills folder, with the switch offered by [the name rule](#what-the-switch-shows-and-which-name-it-uses). A plugin's skill, or a name found nowhere, is refused.
3.  **The file is strict JSON:** an object, with no comments, no trailing commas and no duplicate key. A file that isn't is refused and left alone, saying which: `cyber: ~/.claude/settings.json has a duplicate key "env"; nothing written.` A duplicate key is refused because writing the file back would keep only one of them.
4.  **The new text is built from the bytes read before the question.** cyber sets or removes `skillOverrides.<name>` in the order-keeping tree `hooks` uses, adding `skillOverrides` at the end of the object when it is absent, and serialises it.
5.  **Only the one key changes.** cyber parses its own output and compares it with the input's tree: equal except for `skillOverrides.<name>` (and, when cyber added it, `skillOverrides` itself). As a second check, the output's `permissions` value must be identical to the input's. Anything else is a bug, and the write is refused.
6.  **The lock,** `$CYBER_HOME/skills-undo/claude-code-<profile>.lock`, taken as chips.md takes a chip's: `try_lock`, retried every 50 ms for at most 5 seconds. cyber's other writers of the same `settings.json`, `hooks::install_file`, `hooks::uninstall_file` and `SettingsPlan::apply` (the hooks' and the guard's plans), take the same lock when the file is a Claude Code profile's, so a Repair from Settings › Agents and a switch never interleave. They keep their own behaviour otherwise; PR 1 adds the lock to them.
7.  **Nothing changed since it was read.** The file's bytes now must equal the bytes read before the question (the CLI's read, or the bytes the app's page read). If not: `cyber: ~/.claude/settings.json changed since it was read; nothing written.` So an edit made while the question waited, such as a rule the person added with `/permissions`, is never overwritten.
8.  **The write,** with chips.md's `util::write_atomic_unique`: a uniquely named temporary file beside the target, created `O_EXCL | O_NOFOLLOW`, synced, given the file's permissions, renamed over it, and the folder synced. Then the undo record and a line in `logs/person-<yyyy-mm>.jsonl` ([The log of writes](#the-log-of-writes)). If the record can't be written, the old record is removed and the command says the change can't be undone.

**Formatting.** Keys keep their order and their values keep their meaning. Whitespace is rewritten with two-space indentation, the rule `cyber hooks install` already uses for the same file (`crates/cyber-core/src/hooks.rs`). Escapes and numbers are written as the JSON parser reads them, so `"é"` comes back as `"é"` and `1.0` may come back as `1`. When the output differs from the input anywhere but the one key, by whitespace or by such a rewrite, the question says "This also reformats the file". Nothing is lost, since check 3 refuses comments and duplicate keys.

**Leftover temporary files.** A crash between creating and renaming the temporary file leaves `.settings.json.<hex>.tmp` beside the target, which in a dotfiles repository could be committed. The next write by cyber removes its own leftovers of that exact pattern, and `cyber doctor` names any it finds.

**Claude Code writes this file too** (`/skills`, `/permissions`, plugin installs). It takes no lock, so its save between check 7 and the rename is lost. The window is one small write and two syncs, and the log line records the value cyber wrote.

### Undo

*   **One level per profile,** in `$CYBER_HOME/skills-undo/claude-code-<profile>.json`: `{"at": "<RFC 3339 UTC>", "agent": "claude-code", "profile": "<name>", "skill": "<name>", "before": "on" | "off" | null, "after": "off" | null, "added_parent": true | false}`. These are the only values a set can produce: an off replaces absent or `"on"` with `"off"`, and an on replaces `"off"` with absent; `before` is null when the key was absent; `added_parent` is true when the write added `skillOverrides` itself. It holds the one value, never the file: a settings file can hold an API key or a token, and cyber copies none of it. There is no path in the record.
*   **Undo checks the record before trusting it,** because an agent's file tools can reach cyber's home: the record parses; `agent` and `profile` match the command's, and the file is derived from them by check 1; `before` is null, `"on"` or `"off"`, `after` is `"off"` or null, and they differ (so an undo can never write `"name-only"` or `"user-invocable-only"`, which cyber never sets); `skill`, `before` and `after` equal the proof's `SkillUndo`; `skill` passes check 2. Then checks 3 and 4 build the undo from the bytes read before the question: the key's current value must equal `after` (`cyber: skillOverrides.design changed after cyber skills set; nothing undone.`); the key is set to `before`, or removed when `before` is null; and `skillOverrides` is removed too when `added_parent` is true and it is now empty. Check 5 allows exactly that change, then checks 6 to 8 run as for a set, check 7 against `expected`, and the record is deleted.
*   **No redo.** A later `set` in the same profile replaces the record. Records older than 90 days are deleted by `skills::sweep`, called from `hook_log::sweep`; it never deletes a `*.lock`.
*   **A loadout's record is a second form** of the same file, written by `cyber loadout apply` ([loadouts.md](loadouts.md#the-profile-wide-route)): `{"v": 2, "at", "agent", "profile", "loadout", "hash", "skills": [{"skill", "before", "after"}, …], "added_parent"}`, where every `after` is `"off"`, `before` is null, `"on"` or `"off"`, and `added_parent` is true only when every `before` is null. A file with a `v` key is read as this form, and nothing else is; the first form has none. It is held to the same checks: unknown keys refused, `agent` and `profile` matching the file's name, a loadout name and a 64-character lowercase hash that parse, a non-empty list with no skill twice.
*   **While that record exists,** `cyber skills set` and `cyber skills undo` for the profile, and the app's switch, are refused: `cyber: loadout web is applied in Claude Code (work); undo it with cyber loadout apply --undo first.` The switch can't tell its own change from the loadout's. `cyber loadout apply --undo` restores each skill that still holds `"off"` from the record, names any the person changed since and leaves them, and deletes the record.
*   **The sweep keeps a loadout's record however old.** It deletes only first-form records over 90 days, since a loadout stays applied until the person undoes it.

### The log of writes

This design amends chips.md's [The log of writes](chips.md#the-log-of-writes), the log's only definition, by adding two rows to its table of actions, in the same pull request:

| `action` | `target` | Its own fields |
|---|---|---|
| `skill-set` | `claude-code/<profile>/<skill>` | `value_before`: the key's value before, `"on"`, `"off"` or null for absent; `value_after`: `"off"` or null |
| `skill-undo` | `claude-code/<profile>/<skill>` | `value_before` and `value_after`, the same shapes, for the undo itself |

The field names differ from the chip actions' `chip_before` and `chip_after`, so no field changes meaning with `action`. A reader that knows only the chip actions skips these lines, by the log's rule for unknown actions.

### What a running session sees

*   **Documented:** Claude Code "watches your settings files and reloads them when they change, so it applies most edits to the running session without a restart" ([When edits take effect](https://code.claude.com/docs/en/settings#when-edits-take-effect)). `skillOverrides` is not among the keys it reads only at start.
*   **Not documented:** whether a running session's list of skills, already given to the model, changes. cyber doesn't claim it.
*   **So the CLI and the app say only:** "New Claude Code sessions in default use this. A running session may not; restart it to be sure."
*   **Codex (1.x):** "Applies when Codex restarts," from Codex's own docs.

### Codex, in 1.x

Designed here so the 1.x work starts from it; not built in 1.0.

*   **The write appends** one `[[skills.config]]` entry to `$CODEX_HOME/config.toml`, with `path` set to the skill's absolute `SKILL.md` path and `enabled` set to `false` or `true`. The last matching entry wins (Codex's docs), so no existing entry is edited, and every other byte is kept.
*   **The checks:** the same as Claude Code's checks 1, 6, 7 and 8, then: the file with the entry appended must parse, and parse to the old file's table plus the one entry. A file that defines `skills` in a form an appended table can't extend (an inline table, for example) is refused.
*   **Undo** removes exactly the entry cyber appended, found by its exact text. If Codex itself rewrites the file and the entry is gone or changed, undo refuses. Whether Codex rewrites `config.toml` is to be checked before the 1.x pull request.
*   **Why not in 1.0:** cyber has never written Codex's `config.toml` (`hooks.rs`: "nothing here reads or writes its `config.toml`"), that file holds Codex's approval and sandbox settings, and checking a new writer of it on real configurations doesn't fit in the two days before the tag.

## Security model

*   **The rule today.** cyber-1.0.md's invariant 7 ends: "Permission and settings files are never written." It sits in the invariant about `agent_files::apply`. Other code in `main` already writes agents' settings and configuration files: `hooks::install_file` and `hooks::uninstall_file` (cyber's own hooks, in each profile's `settings.json`, a workspace's `.claude/settings.local.json`, Codex's `hooks.json` and the other agents' hook files); `SettingsPlan::apply` (`GuardPlan` is the same type), which writes the plans `hooks::plan_*`, `guard_plan` and `guard_remove_plan` build; the cleanup of cyber's own leftover project copies (`hooks::remove_project_copies`); and `cyber mcp install --write` (`cmd/mcp/install.rs`, `merge`), which adds cyber's MCP-server entry to Cursor's, Claude Desktop's, Gemini CLI's, Windsurf's, Zed's, VS Code's and Claude Code's MCP configuration. So the sentence describes what `agent_files::apply` may write, and the invariant as written is already false.
*   **The amendment, made in cyber-1.0.md by this pull request.** Invariant 7's last sentence becomes:

    > `agent_files::apply` writes no permission or settings file. An agent's settings, hooks or MCP configuration file is written only by: `hooks::install_file` and `hooks::uninstall_file`, for cyber's own hook entries; `SettingsPlan::apply`, for the hook and guard entries its plans name; `hooks::remove_project_copies`, for cyber's own unedited project copies; `cyber mcp install --write` (`cmd/mcp/install.rs`), for cyber's own MCP-server entry; and `skills::set` and `skills::undo`, for the one key `skillOverrides.<name>` in a Claude Code profile's `<profile>/settings.json`, for the person only ([skill-toggles.md](skill-toggles.md)). No path writes an agent's permission rules, and a new writer or a new key needs a design that amends this list.

    The same pull request changes cyber-1.0.md's table of agent files ("Permissions and settings … Never touched") to "Never touched by the memory pass; written only by the paths invariant 7 lists", adds `chip write|undo` and `skills set|undo` to its list of person-only commands, narrows the two sentences that call `agent_files::apply` and `agent_files.rs` the only writer of an agent's file to "of an agent's memory file", and rewords the residual-risk line so the write log is a record of honest use and the digest is named as 1.x.
*   **Where else the invariant lives.** cyber-1.0.md says invariant 7 is added to `docs/site/src/architecture.md` and `AGENTS.md` by Stage 9, and neither has it yet. This design's code pull request adds invariant 7, in the amended text, to both if Stage 9 hasn't landed, or amends it there if it has.
*   **What an agent could do with this path:** nothing it can't do alone. The commands refuse agents, the guard refuses the commands and `skills-undo/`, and undo trusts nothing in its record that it can't check. An agent that writes `settings.json` with its own file tools could already change any key there, permissions included; the guard already counts that as a bypass, and the agent's own permission prompt is the other check.
*   **What a toggle can do:** hide or show one of the person's own skills. It grants no tool, runs nothing and sends nothing. The worst case is a skill the person meant to keep is hidden until they turn it on again.
*   **No data leaves the machine.** The undo record and the log hold one short value each.

## Formats this touches

*   **New:** `$CYBER_HOME/skills-undo/` (0700, files 0600), holding records and locks; the commands `cyber skills`, `cyber skills set` and `cyber skills undo`.
*   **Amended:** chips.md's `logs/person-<yyyy-mm>.jsonl` gains the actions `skill-set` and `skill-undo` ([The log of writes](#the-log-of-writes)).
*   **Written, not owned:** one key, `skillOverrides.<name>`, in a Claude Code profile's `settings.json`. Its format is Claude Code's.
*   **Unchanged:** every other cyber record format.

## Alternatives Considered

### Keep Claude Code's skills read-only, and point to `/skills`

*   **Pros:** no write to a file cyber doesn't own, no amendment to invariant 7, and nothing to build before the tag. It is what the page already does for plugins and OpenCode, and it is the fallback when the version check fails.
*   **Cons:** the person leaves the app for a running Claude Code session to change one value, and `/skills` writes `.claude/settings.local.json` in the repository it runs in, not the profile, so the change doesn't follow the person to other repositories.
*   **Reason for rejection:** the setting is documented, verified in the installed version, and the write is one key with every check above. The read-only form stays as the fallback.

### Rename or move the skill folder to hide it

*   **Pros:** works for every agent, with no settings file.
*   **Cons:** it changes the person's files, breaks other agents that read the same folder (OpenCode reads `~/.claude/skills` and `~/.agents/skills` too), and isn't any agent's documented switch.
*   **Reason for rejection:** a skill folder is the person's, and moving it has effects on every agent that reads it; the agents' own switches do the job without that.

### Deny the skill in the agent's permissions

*   **Pros:** the only per-skill switch OpenCode has; Claude Code can deny the Skill tool.
*   **Cons:** it writes permission rules.
*   **Reason for rejection:** cyber never writes permission rules.

### Write `.claude/settings.local.json`, as Claude Code's `/skills` menu does

*   **Pros:** the file Claude Code's own menu writes.
*   **Cons:** that file is per repository, so a toggle would apply in one repository only, and the page shows a profile's skills.
*   **Reason for rejection:** the profile's `settings.json` matches what the page shows. A repository toggle can come later.

### Turn a skill on by writing `"on"`

*   **Pros:** a set never removes a key.
*   **Cons:** absent is documented as on; an explicit `"on"` is a different state the docs don't fully describe (whether it overrides a skill's own `disable-model-invocation`, for example), so turning a skill off and on again could leave it in a state it never had.
*   **Reason for rejection:** on removes the key, which leaves the file as it was before the first off.

### Keep the whole file for Undo

*   **Pros:** an exact restore of every byte, whitespace included.
*   **Cons:** it copies a settings file, which can hold keys and tokens, into cyber's home, and restoring it would throw away every other change made since.
*   **Reason for rejection:** the one value is enough, since the write changes one key.

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Claude Code renames or drops `skillOverrides` | A toggle does nothing | The version check and the citation; a later Claude Code version that drops it is found by the PR's test on the installed version and by the person seeing no effect. Below 2.1.129 cyber doesn't write the key at all |
| A repository or managed setting overrides the profile's value | The page shows "off" while a session sees "on" | The row says the value is the profile's |
| Reformatting the file surprises the person | A diff in a file they keep in git | The question says when it reformats; the rule is the one `hooks install` already applies to the same file |
| Claude Code saves the file during cyber's write | One of the two edits is lost | Check 7 under the lock; the window left is one small write and two syncs |
| An agent edits an undo record | The person's undo writes the agent's value | Undo derives the file itself, allows only the values a set produces, and applies only the record the question showed (`SkillUndo`); the guard protects `skills-undo/` |
| The app finds no `claude` or a slow one | Every switch is read-only | The fixed install paths, then the login shell, each with a 2-second timeout; the page says which binary it checked, or why none |

## Detailed Implementation Plan

### PR 1 (1.0): `core, cli: turn a Claude Code skill on or off, for the person only`

Stacked on chips.md's PR 8, which adds `PersonConfirmed`, `util::write_atomic_unique` and the write log.

| File | Change |
|---|---|
| `crates/cyber-core/src/skills.rs` | New. `installed(&AgentDirs)`, the read path desktop.md names, with each skill's name rule and value; `claude_binary()` and `claude_version()`, with the lookup order and 2-second timeouts above; `set` and `undo` with the checks above, reusing `hooks`' order-keeping tree and `hooks::write_target`; `sweep` for records over 90 days, never a `*.lock` |
| `crates/cyber-core/src/hooks.rs` | `install_file`, `uninstall_file` and `SettingsPlan::apply` take the profile lock when the file is a Claude Code profile's `settings.json` |
| `crates/cyber-core/src/hook_log.rs` | `sweep` also calls `skills::sweep` |
| `crates/cyber-core/src/person_log.rs` | The `skill-set` and `skill-undo` line types, from chips.md's PR 8 module |
| `crates/cyber-core/src/skills/tests.rs` | Each check: a symlinked file (written through, the link kept), a link to a missing folder (refused, nothing created), a FIFO, a missing file (created), comments, a trailing comma, a duplicate key, a changed file, a plugin skill, a name not found, a name that differs from its folder; the output differs only in the one key; `permissions` identical; reformatting reported; each of the four values shown as the table says; on removes the key; a no-op writes nothing; undo of an absent key removes it, and `added_parent` removes the emptied object; undo refuses an edited record (another profile, `"name-only"`, `before` equal to `after`), a record replaced after the question (another skill), and a later change; the version check below 2.1.129, with no `claude`, with a `claude` that sleeps past the timeout, and finding `claude` only through the login shell; a hook install during a toggle waits for the lock |
| `crates/cyber-core/src/accept.rs` | The `SkillSet` and `SkillUndo` actions |
| `crates/cyber/src/cmd/skills.rs`, `main.rs` | `cyber skills [--json]`, `set` and `undo`, in the order chips.md gives for `chip write` |
| `crates/cyber/tests/skills_toggle.rs` | End to end on a temporary profile: refused under each agent marker in `accept.rs`, and without a terminal |
| `crates/cyber-core/src/guard/check.rs` | `cyber skills set` and `undo` in the self-protection list; `$CYBER_HOME/skills-undo/` in `protected()` |
| `docs/site/src/architecture.md`, `AGENTS.md` | Invariant 7 in its amended text ([Security model](#security-model)) |
| `docs/site/src/commands.md`, `docs/is-it-safe.md`, `CHANGELOG.md` | The commands, and the one key cyber may write in a Claude Code settings file |

This design's own pull request changes `docs/designs/skill-toggles.md`, `docs/designs/chips.md` (the two log actions) and `docs/designs/cyber-1.0.md` (invariant 7, the agent-files table, the person-only list, the two "only writer" sentences and the residual-risk line).

### In 1.x

*   **Codex,** as [above](#codex-in-1x).
*   **Repository skills** for Claude Code, through `.claude/settings.local.json`, if asked for.
