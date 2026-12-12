# Hiding and installed-skill checks, by agent release

[loadouts.md](../designs/loadouts.md#risks-and-mitigations) and [installed-loadouts.md](../designs/installed-loadouts.md#open-questions) ask the maintainer to run these checks by hand on each Claude Code and Codex release they install, and to record the result here. A check passes when the session's own skill listing (`cyber loadout check <session>`, which reads the transcript's `skill_listing`) holds exactly what the loadout should have left on.

Each row says "not yet run" until a person runs it and fills in the agent version, the date and what they saw.

## How to run

The agent has to be logged in, so use your own Claude Code profile, with the guard installed in it (`cyber guard install`, which writes to every Claude Code account's user `settings.json`; the launcher refuses an installed loadout in a profile without it), and a throwaway Cyber home, so no installed loadout or log of yours is touched:

```sh
export CYBER_HOME="$(mktemp -d)"
cyber doctor
```

`cyber doctor` shows whether Cyber's hooks (which log the session's loadout for `cyber loadout check`) and the guard are installed in that profile.

You need an installed loadout in that home. No release lists a first-party loadout until step 5, so before then write one by hand in the shape `crates/cyber/tests/installed_fixture/mod.rs` writes (the installed form, plus an `origin.json` receipt whose hashes match), or use a build from step 5 and `cyber add <name>`. Then:

```sh
cyber claude --loadout <name>
```

Ask the agent one short question, quit, and run `cyber loadout check <session>` (`cyber fleet` lists today's sessions). Remove the throwaway home when done.

## Personal loadouts (loadouts.md, step 3)

| Agent release | Date | Check | Result |
|---|---|---|---|
| Claude Code 2.1.129 (oldest supported) | | `cyber claude --loadout <test>`, then `cyber loadout check` | not yet run |
| Claude Code, current release | | the same | not yet run |
| Codex, oldest the gate passed | | `cyber codex --loadout <test>`, then `cyber loadout check` | not yet run |
| Codex, current release | | the same | not yet run |

## Installed loadouts (installed-loadouts.md, step 4), Claude Code only

Each row is one by-hand check of the path `--plugin-dir` takes. Record the Claude Code version with each result.

| Check | What to look for | Claude Code | Date | Result |
|---|---|---|---|---|
| The launch | `cyber claude --loadout <installed>` prints `…: N skills on (M installed), …`, and Claude Code starts | | | not yet run |
| The listing | In the transcript's `skill_listing`, the installed skills appear as `loadout-<name>:<skill>`, and no other plugin skill was added (`cyber loadout check` passes) | | | not yet run |
| Cyber's own plugin | The `cyber:` skills are still listed and Cyber's `SessionStart` hook still runs in the same session | | | not yet run |
| Personal skills | Every personal skill outside the loadout and the `always` instinct is absent from the listing | | | not yet run |
| The variable | In a `Bash` call from the session, `echo $CYBER_INSTALLED` prints the loadout's name, and the guard asks before a call the installed layer recognizes (for example `curl` to an unlisted host) | | | not yet run |
| A planted file | Add `plugin/.mcp.json` to the installed folder, then launch: the line says `installed loadout <name> changed on disk; …` and Claude Code starts with none of the loadout's skills | | | not yet run |
| `` !`…` `` in a skill | Whether a skill loaded from `--plugin-dir` whose body holds a `` !`command` `` line runs it, and whether the run passes through `PreToolUse` (use a command that only writes a marker file in the throwaway home) | 2.1.346 | 2026-12-12 | Runs when the skill loads, outside `PreToolUse`. A plugin skill with `` !`touch marker-bang` ``, loaded with plain `claude -p --plugin-dir`: under the default permission mode Claude Code asked for the command and `-p` refused it; under `bypassPermissions` the marker was written. A project `PreToolUse` hook that logged every call saw only the `Skill` call, never the command. The installer's refusal is the control |

The last row answers the [open question](../designs/installed-loadouts.md#open-questions): if the command runs outside `PreToolUse`, the installer's refusal of that syntax is the only control. Add it to [what the installed layer misses](../designs/installed-loadouts.md#what-the-installed-layer-misses) and to [security](../site/src/security.md), and re-run the check on each Claude Code release before a Cyber release.

## Codex

[installed-loadouts.md](../designs/installed-loadouts.md#open-questions) asks that step 4 check the newest Codex again for a way to add a skill for one run (on 0.175.0, `-c 'skills.config=[{path="<outside>/SKILL.md",enabled=true}]'` did not add a skill from outside Codex's own skill folders).

| Codex release | Date | Check | Result |
|---|---|---|---|
| newest | | the `-c skills.config` form above, with a skill outside Codex's skill folders, then read the session file for the skill | not yet run |

Until a release adds one, `cyber codex --loadout <installed>` fails open with `installed loadouts are claude code only`.
