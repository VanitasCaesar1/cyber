# Skill toggles: turning an agent's skill on or off from hippo

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft
*   **Date:** 2026-12-10
*   **Written against:** `main` at 3ff21635
*   **Release:** 1.0 for Claude Code's personal skills; 1.x for every other kind ([Per agent](#per-agent)).
*   **Parent:** [desktop.md](desktop.md)'s Settings page [Instincts, chips and skills](desktop.md#instincts-chips-and-skills), and [hippo-1.0.md](hippo-1.0.md)'s security model, whose invariant 7 this design amends ([Security model](#security-model)).
*   **Terms:** as in [hippo 1.0's Terms](hippo-1.0.md#terms). A **skill** is a folder with a `SKILL.md` that an agent lists to its model and loads on demand. A **toggle** turns one skill on or off for one agent through that agent's own documented setting.

--------------------------------------------------------------------------------

## Overview

The desktop app's Settings page lists each agent's installed skills. The maintainer asked for a switch on each, so a person can turn a skill off for an agent without deleting it. Each agent keeps that switch in its own settings file, which hippo doesn't own. This design is the one path by which hippo writes such a setting.

The path is narrow. It changes one key in one file, only when the person confirms, never touches the agent's permission settings, keeps the previous value for Undo, and refuses if the file changed since it was read. It is built in 1.0 for one case, Claude Code's personal skills, because that agent has a documented per-skill setting in a file hippo already edits safely. Codex's is designed here and built in 1.x. OpenCode's skills stay read-only, because its only per-skill switch is a permission rule.

## Goals

1.  A person can turn a Claude Code personal skill on or off for one profile, from the app's Settings page or from the CLI, and undo it.
2.  Every write changes only the one key, keeps the rest of the file's content, and never touches permission settings.
3.  The person sees, before and after, what a running session will notice.
4.  Each agent's switch is its own documented setting, cited. An agent with none shows its skills read-only, with the reason.

## Non-Goals

*   **Moving, renaming, deleting or editing a skill.** hippo never changes a skill folder or its `SKILL.md`, frontmatter included.
*   **Permission rules.** No toggle is made by writing an allow or deny rule, for any agent.
*   **A repository's or an organisation's settings.** Only the person's user-level file is written. A repository's `.claude/settings*.json` and managed settings are read by the agent as usual and never written here.
*   **Plugins.** Claude Code has no per-skill switch for a plugin's skills; turning a whole plugin off is Claude Code's own command ([Per agent](#per-agent)).
*   **Agents writing toggles.** No MCP tool or plugin gains this write.

## Per agent

| Agent and kind | Its own setting | Source | In hippo |
|---|---|---|---|
| **Claude Code, personal skill** (`<profile>/skills/<name>/SKILL.md`) | `skillOverrides` in the profile's user settings, `<profile>/settings.json`: an object from skill name to `"on"`, `"name-only"`, `"user-invocable-only"` or `"off"`; a name absent from it is `"on"` | Claude Code docs, [Override skill visibility from settings](https://code.claude.com/docs/en/skills#override-skill-visibility-from-settings), and the settings reference's `skillOverrides` entry; read 2026-12-10 | **1.0.** Off writes `"off"`; on writes `"on"` |
| **Claude Code, plugin skill** | None per skill: "Plugin skills are not affected by `skillOverrides`." A whole plugin is turned off with `enabledPlugins` or `claude plugin disable <plugin>@<marketplace>` | The same page, and the settings reference's `enabledPlugins` entry | **Read-only.** The row shows the plugin and Claude Code's command, with **Copy**. Turning a plugin off also turns off its hooks, agents and servers, so it is not a skill toggle |
| **Codex, user skill** (`~/.agents/skills/<name>/SKILL.md`) | A `[[skills.config]]` entry in `~/.codex/config.toml` (`$CODEX_HOME/config.toml`) with one selector, `path = "<absolute path to SKILL.md>"`, and `enabled = false`; when several entries match, the last wins; "Restart Codex after changing the configuration" | Codex docs, [Enable or disable local Codex skills](https://developers.openai.com/codex/skills#enable-or-disable-local-codex-skills), read 2026-12-10 | **1.x** ([Codex, in 1.x](#codex-in-1x)). Read-only in 1.0 |
| **OpenCode** | None outside permissions. A skill is hidden by a `skill` rule under `permissions`, or by `opencode/autoinvoke: false` or `disable-model-invocation: true` in the skill's own frontmatter | OpenCode docs, [Skills](https://opencode.ai/docs/skills/) (Frontmatter, Permissions), read 2026-12-10 | **Read-only.** The first is a permission rule, which hippo never writes; the second edits the skill folder, which hippo never does |
| **Gemini CLI and the rest** | Not researched for 1.0 | — | Not listed in 1.0 ([desktop.md](desktop.md#instincts-chips-and-skills)) |

A Claude Code `skillOverrides` entry is keyed by the skill's name, so it applies to every skill of that name the profile sees, a repository's included. The page says so on the row when a repository skill with the same name exists.

## The write

### Commands and functions

*   **`hippo skills set <name> on|off --agent claude-code [--profile <name>]`** changes the toggle. `--profile` defaults to `default` (`~/.claude`); a profile is named as `hippo hooks status` names it. It prints the change, then asks on the terminal:

    ```text
    Claude Code (default) ~/.claude/settings.json
    skillOverrides.design: (absent, so on) -> "off"
    Turn off skill design for Claude Code (default)? [y/N]
    ```

    Only `y` writes.
*   **`hippo skills undo --agent claude-code [--profile <name>]`** puts back the value the last `hippo skills set` replaced in that file. It asks first: `Put back skillOverrides.design (absent) in ~/.claude/settings.json? [y/N]`.
*   **`hippo skills [--json]`** lists skills and their state; it is the read path [desktop.md](desktop.md#instincts-chips-and-skills) describes, and writes nothing.
*   **In `hippo-core`:** `skills::set(target, name, value, expected, &PersonConfirmed)` and `skills::undo(target, &PersonConfirmed)`, where `target` is an agent and a profile. The CLI and the app call these and nothing else to write a toggle.

### Who may write: the person only

*   **In the CLI,** both commands run `accept::person_refusal`, as `hippo chip write` does ([chips.md](chips.md#writing-a-chip)): refused under an agent marker or without a terminal on stdin and stdout.
*   **In the app,** through [desktop.md](desktop.md#person-only-actions)'s confirmation sheet, whose confirm button isn't the default, refused in headless mode and under an agent marker. Undo takes the same sheet.
*   **In code,** both functions take an `accept::PersonConfirmed`, the type chips.md's PR 8 adds. This design adds no constructor.
*   **The guard's self-protection** lists `hippo skills set` and `hippo skills undo` among the commands an agent may not run, as it lists `hippo accept`.

### What a write checks, in order

Each refusal writes nothing and says what to do.

1.  **The target file** is the profile's `settings.json`, the same file `hooks::install` already writes for that profile. When it is a symbolic link (a dotfiles repository's settings), the write lands in the file it points to, through `hooks::write_target`, so the link survives, as it does for hooks. The file it lands in must be a regular file or absent; anything else is refused. An absent file is created as `{}` plus the one key, 0600.
2.  **The name** is a skill the read path found in that profile's own skills folder. A plugin's skill, or a name found nowhere, is refused.
3.  **The file parses** as a JSON object, into the order-keeping tree `hooks` uses. A file that doesn't is refused and left alone.
4.  **Nothing changed since it was read.** The caller passes the bytes it read (the CLI reads them before its question; the app passes the bytes it showed). If the file now differs: `hippo: ~/.claude/settings.json changed since it was read; nothing written.`
5.  **Only the one key changes.** hippo sets `skillOverrides.<name>` in the tree, adding `skillOverrides` at the end of the object when it is absent, then parses its own output and compares it with the file's tree: they must be equal except for that one key. Anything else is a bug, and the write is refused.
6.  **Permission settings are never touched.** Step 5 already rules it out; as a second check, the write is refused if the output's `permissions` value differs from the input's in any way.
7.  **Then the undo record, then the file,** with `util::write_atomic`: a temporary file beside it, synced, renamed over it, the file's permissions kept.

**Formatting.** Keys keep their order and every value keeps its content. Whitespace is rewritten with two-space indentation, which is the rule `hippo hooks install` already uses for the same file (`crates/hippo-core/src/hooks.rs`). A file written with other indentation is reindented; the sheet says so when that will happen ("This also reindents the file with two spaces"). Claude Code's settings are JSON without comments, so no comment is lost.

### Undo

*   **One level per file,** in `$HIPPO_HOME/skills-undo/<agent>-<profile>.json`: `{"at": "<RFC 3339 UTC>", "file": "<path>", "skill": "<name>", "before": "<value>" or null, "after": "<value>"}`. `before` is null when the key was absent. It holds the one value, never the file: a settings file can hold an API key or a token, and hippo copies none of it.
*   **`hippo skills undo` refuses** unless the key's current value equals `after`, so it never throws away a later change: `hippo: skillOverrides.design changed after hippo skills set; nothing undone.` Then it sets the key back to `before`, or removes it when `before` is null (and removes `skillOverrides` if that leaves it empty and hippo's write added it), through steps 3, 5, 6 and 7 above, and deletes the record.
*   **No redo.** A later `set` on the same file replaces the record.

### What a running session sees

*   **Claude Code** watches its settings files and reloads them while it runs (Claude Code docs, [When edits take effect](https://code.claude.com/docs/en/settings#when-edits-take-effect)). New sessions in the profile use the new value. A running session may pick it up, but a skill it already loaded stays in its context.
*   **The app says it on the sheet and the row:** "New Claude Code sessions in default use this. A running session may change too; a skill it already loaded stays loaded."
*   **Codex (1.x):** "Applies when Codex restarts," from Codex's own docs.

### Codex, in 1.x

Designed here so the 1.x work starts from it; not built in 1.0.

*   **The write appends** one `[[skills.config]]` entry to the end of `$CODEX_HOME/config.toml`, with `path` set to the skill's absolute `SKILL.md` path and `enabled` set to `false` or `true`. The last matching entry wins (Codex's docs), so no existing entry is edited or removed, and every other byte of the file is kept. Entries accumulate; that is accepted.
*   **The checks:** the same as Claude Code's steps 1, 4 and 7, then: the file with the entry appended must parse, and parse to the old file's table plus the one entry. A file that defines `skills` in a form an appended table can't extend (an inline table, for example) is refused.
*   **Undo** removes exactly the appended entry, and only while the file ends with it.
*   **Why not in 1.0:** hippo has never written Codex's `config.toml` (`hooks.rs`: "nothing here reads or writes its `config.toml`"), that file holds Codex's approval and sandbox settings, and checking a new writer of it on real configurations doesn't fit in the two days before the tag.

## Security model

*   **The rule today.** hippo-1.0.md's invariant 7 ends: "Permission and settings files are never written." It sits in the invariant about `agent_files::apply`, and `hooks::install` already writes `<profile>/settings.json` for hooks, so the sentence describes what `agent_files::apply` may write, not every path.
*   **The amendment, made in hippo-1.0.md by this pull request.** Invariant 7's last sentence becomes: "`agent_files::apply` writes no permission or settings file. An agent's settings file is written only by `hooks::install` (hippo's own hooks) and `skills::set` and `skills::undo` (one `skillOverrides` key, for the person only, [skill-toggles.md](skill-toggles.md)). No path writes an agent's permission rules."
*   **What an agent could do with this path:** nothing it can't do alone. The commands refuse agents, as above. An agent that writes `settings.json` with its own file tools could already change any key there, permissions included; that is the agent's own permission prompt's to stop, as chips.md says of `chips/*.md`.
*   **What a toggle can do:** hide or show one of the person's own skills. It grants no tool, runs nothing and sends nothing. The worst case is a skill the person meant to keep is hidden until they turn it on again.
*   **No data leaves the machine,** and the undo record holds one short value.

## Formats this touches

*   **New:** `$HIPPO_HOME/skills-undo/` (0700, files 0600); the commands `hippo skills`, `hippo skills set` and `hippo skills undo`.
*   **Written, not owned:** one key, `skillOverrides.<name>`, in a Claude Code profile's `settings.json`. Its format is Claude Code's.
*   **Unchanged:** every hippo record format.

## Alternatives Considered

### Rename or move the skill folder to hide it

*   **Pros:** works for every agent, with no settings file.
*   **Cons:** it changes the person's files, breaks links and other agents that read the same folder (OpenCode reads `~/.claude/skills` and `~/.agents/skills` too), and isn't any agent's documented switch.
*   **Reason for rejection:** the maintainer ruled it out.

### Deny the skill in the agent's permissions

*   **Pros:** the only per-skill switch OpenCode has; Claude Code can deny the Skill tool.
*   **Cons:** it writes permission rules.
*   **Reason for rejection:** hippo never writes permission rules.

### Write `.claude/settings.local.json`, as Claude Code's `/skills` menu does

*   **Pros:** the file Claude Code's own menu writes.
*   **Cons:** that file is per repository, so a toggle would apply in one repository only, and the person turns a skill off for a profile.
*   **Reason for rejection:** the profile's `settings.json` matches what the page shows. A repository toggle can come later.

### Keep the whole file for Undo

*   **Pros:** an exact restore of every byte, whitespace included.
*   **Cons:** it copies a settings file, which can hold keys and tokens, into hippo's home.
*   **Reason for rejection:** the one value is enough, since the write changes one key.

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Claude Code renames or drops `skillOverrides` | A toggle does nothing | The key is documented and cited; `hippo doctor` can later check the profile's Claude Code version. The written value is harmless if ignored |
| A repository or managed setting overrides the profile's value | The page shows "off" while a session sees "on" | The row says the value is the profile's, and Claude Code's settings docs decide; the page doesn't compute the result |
| Reindenting the file surprises the person | A diff in a file they keep in git | The sheet says when it will reindent; the rule is the one `hooks install` already applies to the same file |
| A write races another program's | One edit is lost | Step 4 refuses a changed file; the window left is one small write, the same as chips.md's |

## Detailed Implementation Plan

### PR 1 (1.0): `core, cli: turn a Claude Code skill on or off, for the person only`

Stacked on chips.md's PR 8, which adds `PersonConfirmed`.

| File | Change |
|---|---|
| `crates/hippo-core/src/skills.rs` | New. `installed(&AgentDirs)`, the read path desktop.md names; `set` and `undo` with the checks above, reusing `hooks`' order-keeping tree and `util::write_atomic` |
| `crates/hippo-core/src/skills/tests.rs` | The checks one by one: a symlinked file (written through, the link kept), a FIFO (refused), a missing file (created), a non-object, a changed file, a plugin skill, a name not found; the output differs only in the one key; `permissions` byte-equal; reindenting; undo of an absent key removes it; undo after a later change refuses |
| `crates/hippo/src/cmd/skills.rs`, `main.rs` | `hippo skills [--json]`, `set`, `undo`, with `person_refusal` |
| `crates/hippo/tests/skills_toggle.rs` | End to end on a temporary profile: refused under `CLAUDECODE`, refused without a terminal |
| `crates/hippo-core/src/guard` | `hippo skills set` and `undo` added to the self-protection list |
| `docs/designs/hippo-1.0.md` | Invariant 7's amendment (this pull request) |
| `docs/site/src/commands.md`, `CHANGELOG.md` | The commands |

### In 1.x

*   **Codex,** as [above](#codex-in-1x).
*   **Repository skills** for Claude Code, through `.claude/settings.local.json`, if asked for.
