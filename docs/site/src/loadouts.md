# Instincts and loadouts

A coding agent lists every enabled skill's name and description in each session's system prompt, before you type a word. With a long skills folder, every thread carries all of them. An **instinct** groups skills for one kind of work, and a **loadout** picks the instincts one kind of thread needs. They are two small TOML files you write. Cyber only reads them.

This is the first part of the [loadouts design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/loadouts.md). What works today:

- `cyber skills cost` counts the bytes your skills' names and descriptions add to a session ([commands](commands.md#what-the-skills-cost)).
- `cyber loadout list` and `cyber loadout show` read your files and say which skills a loadout keeps, hides and can't hide ([commands](commands.md#cyber-loadout)).
- `loadout_defaults` in `config.toml` says which loadout a folder or profile should use ([configuration](configuration.md)).
- `cyber doctor` names a loadout or an instinct that can't be read.

What doesn't exist yet: the commands that start an agent with a loadout (`cyber claude --loadout web`, `cyber codex --loadout web`), and the one that switches a profile's skills for apps that start the agent themselves. Writing the files now costs nothing; nothing changes in any agent until those arrive.

## Where the files go

| Path in your home | Holds |
|---|---|
| `instincts/<name>.toml` | One instinct |
| `loadouts/<name>.toml` | One loadout |

Your home is the folder `cyber doctor` shows. A name is lower-case letters, digits and `-`, starting with a letter, at most 32 characters, the same rule as a chip. Instincts and loadouts have separate names: an instinct and a loadout may both be called `web`.

Both files carry `protocol = "CYBER_V1"`. A key other than the ones below, or another `protocol`, is refused with a line naming the file. Cyber never writes these files, so it has no reason to keep keys it doesn't know.

## An instinct

```toml
protocol = "CYBER_V1"
description = "Visual design and UI polish."
skills = ["frontend-design", "native-feel", "feel", "unslop-ui"]
```

- A skill is named by its **folder name**, the key `cyber skills set` uses. For every skill Cyber can hide, it equals the `name` in the skill's `SKILL.md`. That is why one instinct can serve both agents: `native-feel` is a skill of a Claude Code profile in one thread and of Codex in another.
- A skill the agent doesn't have is skipped for that agent and listed by `cyber loadout show` as `Not on claude` or `Not on codex`. It is not an error.
- A skill Cyber can't hide (from a plugin, the project, or Codex itself) may be named. Naming it has no effect, since it stays visible anyway, and `show` says so.
- `description` is optional. `skills` is required and may be empty.

The instinct called `always` is yours to write, and it joins every loadout:

```toml
protocol = "CYBER_V1"
description = "What every thread keeps."
skills = ["cyber", "commit", "review"]
```

## A loadout

```toml
protocol = "CYBER_V1"
description = "Web front ends: React, design, tests."
instincts = ["design", "frontend", "testing"]
```

- `instincts` is required and may be empty, for a loadout of `always` alone.
- A loadout that lists `always` is refused: it joins every loadout already. The name `none` is reserved, because `--loadout none` will mean no loadout, so `loadouts/none.toml` is refused. `cyber doctor` names either.
- A loadout that names an instinct that doesn't exist has a problem, and so does any loadout while `instincts/always.toml` can't be read.

## Looking at them

```text
$ cyber loadout list
Loadouts (2)
  ios  Native iOS work.
    instincts: swift, design
  web  Web front ends: React, design, tests.
    instincts: design, frontend, testing

Instincts (4)
  always    What every thread keeps.
    skills: cyber, commit, review
  design    Visual design and UI polish.
    skills: frontend-design, native-feel, feel, unslop-ui
  ...

$ cyber loadout show web
web for Claude Code (default): 23 skills on, 171 hidden, 8 visible (plugin: 6, project: 2)
Web front ends: React, design, tests.

On (23):
  ...
Bytes: 61204 before, 14310 after, 46894 fewer (76%)
Command: claude --settings '{"skillOverrides":{…}}'
```

`show --agent codex` resolves the same loadout for Codex. The numbers are the ones `cyber skills cost --loadout web` gives, so you can check a loadout against the share of bytes you want to cut before anything launches with it.

## Choosing a loadout by folder or profile

`loadout_defaults` in `config.toml` holds entries in the shape `chip_defaults` uses:

```sh
cyber config add loadout_defaults "project:~/code/site=web" --yes
cyber config add loadout_defaults "profile:codex=ops" --yes
```

When a launcher exists, the order is: `--loadout <name>` (or `--loadout none`), then the `project:` entry with the longest folder that holds the current folder, then the `profile:` entry for the profile (`codex` for Codex), then no loadout. Both commands are for you, at a terminal; an agent's `cyber config add` is refused.

## Example set

A small set to start from. Write the skills you actually have.

`instincts/always.toml`:

```toml
protocol = "CYBER_V1"
skills = ["cyber"]
```

`instincts/design.toml`:

```toml
protocol = "CYBER_V1"
description = "Visual design and UI polish."
skills = ["frontend-design", "native-feel", "feel"]
```

`instincts/release.toml`:

```toml
protocol = "CYBER_V1"
description = "Cutting and checking a release."
skills = ["changelog", "release-notes"]
```

`loadouts/web.toml`:

```toml
protocol = "CYBER_V1"
description = "Web front ends."
instincts = ["design"]
```

`loadouts/ops.toml`:

```toml
protocol = "CYBER_V1"
description = "Releases and operations."
instincts = ["release"]
```
