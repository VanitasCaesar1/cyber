# Instincts and loadouts

A coding agent lists every enabled skill's name and description in each session's system prompt, before you type a word. With a long skills folder, every thread carries all of them. An **instinct** groups skills for one kind of work, and a **loadout** picks the instincts one kind of thread needs. They are two small TOML files you write. Cyber only reads them.

This is the [loadouts design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/loadouts.md), built in steps. What works today:

- `cyber skills cost` counts the bytes your skills' names and descriptions add to a session ([commands](commands.md#what-the-skills-cost)).
- `cyber loadout list` and `cyber loadout show` read your files and say which skills a loadout keeps, hides and can't hide ([commands](commands.md#cyber-loadout)).
- `loadout_defaults` in `config.toml` says which loadout a folder or profile should use ([configuration](configuration.md)).
- `cyber claude --loadout web` starts Claude Code with a loadout, and `cyber loadout check` confirms it took ([below](#starting-an-agent-with-a-loadout)).
- `cyber doctor` names a loadout or an instinct that can't be read.
- `cyber add <name>` installs a first-party loadout, and `cyber loadout remove <name>` removes it ([below](#first-party-loadouts)). This release lists five: web, ios, backend, data and writing.
- `cyber claude --loadout <name>` starts Claude Code with an installed loadout's skills, after checks that fail open ([below](#starting-an-installed-loadout)).
- `cyber loadout apply <name> --profile <p>` switches a Claude Code profile's skills for apps that start the agent themselves, and `--undo` puts them back ([below](#applying-a-loadout-to-a-profile)).
- `cyber codex --loadout web` starts Codex with a loadout the same way ([below](#starting-an-agent-with-a-loadout)).

What doesn't exist yet: a profile-wide switch for Codex, which has none. Writing the files costs nothing; nothing changes in an agent unless you start it with `cyber claude` or `cyber codex`, or apply a loadout to a Claude Code profile.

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
- A skill Cyber can't hide (from a plugin, the project, or Codex itself) may be named. Naming it has no effect, since it stays visible anyway, and `show` says so. A Codex plugin's skill is named `<plugin>:<skill>`, the way Codex lists it.
- Cyber hides the Codex skills in `~/.agents/skills` (nested folders included) and in `$CODEX_HOME/skills`. If two of them share a folder name, a loadout hides both or keeps both.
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

## Starting an agent with a loadout

```sh
cyber claude --loadout web
cyber claude --loadout web --resume <session>
cyber claude --loadout none
cyber claude
```

`cyber claude` runs your real `claude` with the skills outside the loadout hidden for that one run, and with every other argument passed through untouched. It hides them with one `--settings` flag that turns each skill `off`; no settings file is written. Skills you turned off yourself in your own `settings.json` stay off, because Claude Code merges the flag with the file (checked on Claude Code 2.1.346). Claude Code 2.1.129 or later is needed; an older one shows every skill. A skill Cyber can't hide (from a plugin, the project or the agent itself) stays visible, and the one line Cyber prints says how many.

```text
$ cyber claude --loadout web
cyber: web: 23 skills on, 171 hidden, 8 visible (project: 2, plugin: 6)
```

`--quiet` drops that line. A resumed session is not remembered as having a loadout, so resume with `--loadout` again; without it, the folder's and the profile's default apply.

**Without a loadout, `cyber claude` is `claude`.** So `alias claude='cyber claude'` in your own shell file is safe and does no harm to a thread that uses no loadout. Cyber never writes that line for you.

**It fails open.** When the loadout can't be applied (a file doesn't parse, an instinct is missing, your own arguments hold `--settings`), Cyber says so and starts the agent as it would have started without Cyber, for example `cyber: web not applied: instinct design not found; starting claude unchanged`. A loadout is a saving, never a reason an agent doesn't start.

**Codex.** `cyber codex --loadout web` is the same command for Codex, and passes one `-c skills.config=[{path="…/SKILL.md",enabled=false},…]`. Codex 0.177.3 is the oldest version checked with that selector. It hides the skills in `~/.agents/skills` and `$CODEX_HOME/skills`; project, plugin and system skills stay visible, and an installed loadout is Claude Code only, so `cyber codex` fails open for one.

### Checking that it took

Cyber's start hook logs which loadout a session was launched with: its name, a hash of its skill list and how it was chosen (`flag`, `project` or `profile`). It reads that only when the launcher is the hook's parent or grandparent, so an agent's own `claude -p` is never logged as having one. Then:

```sh
cyber loadout check <session>
```

reads the skills the agent listed in that session's transcript and compares them with what the loadout should have hidden and kept: `pass`, `mismatch` (the skills it names) or `unreadable` when the transcript doesn't hold a listing Cyber knows how to read. `cyber xray` shows the loadout of a session, `cyber stats skills` groups skill loads by loadout, and `cyber doctor --coverage` counts the sessions in a folder or profile with a default that started without one, which is how you find the threads the launcher never reached.

## Applying a loadout to a profile

```sh
cyber loadout apply web --profile work
cyber loadout apply --undo --profile work
```

For apps that start Claude Code themselves, where `cyber claude` never runs. `apply` writes `skillOverrides.<skill>: "off"` into that profile's `settings.json` for each personal skill outside the loadout and your `always` instinct, so every new session in the profile starts with the loadout's skills. It is Claude Code only, and it is for you, at a terminal: an agent's call is refused, and the guard stops an agent's shell from running it. `--profile` is required and names the profile as [`cyber hooks status`](commands.md#cyber-hooks) does.

It prints the skills it will switch off, the ones it can't (a plugin's, a skill whose folder and name differ, and the like) and the one file it writes, then asks `[y/N]`. It never prints the rest of the file. A skill already off is left out, so undo leaves it off. A loadout installed from Cyber's list is refused here (`cyber: <name> is installed, and only cyber claude can add its skills`), since only the launcher can add its plugin folder.

- **Undo.** `--undo` puts back each skill that still holds the value apply wrote, names any you changed since and leaves those alone, and deletes the record. Cyber keeps one record per profile in `skills-undo/` in your home.
- **A second apply** restores the first loadout's skills and applies the second's in one write; undo then returns to the state before the first.
- **While a loadout is applied,** `cyber skills set` and `cyber skills undo` for that profile, and the app's skill switch, are refused with `cyber: loadout web is applied in Claude Code (work); undo it with cyber loadout apply --undo first.` The record stays however old it is.
- **`cyber claude --loadout ios`** in an applied profile also passes `"on"` for the skills in `ios` that apply switched off, and only those, so a skill you turned off yourself stays off.
- **The hook log** records `loadout_via: apply` for a session that no launcher started in an applied profile, and `cyber xray` shows it.

New sessions use the change; a session already running may not. The write log gets a `loadout-apply` or `loadout-undo` line with the profile, the loadout, its hash and the number of skills.

## Choosing a loadout by folder or profile

`loadout_defaults` in `config.toml` holds entries in the shape `chip_defaults` uses:

```sh
cyber config add loadout_defaults "project:~/code/site=web" --yes
cyber config add loadout_defaults "profile:codex=ops" --yes
```

The order `cyber claude` and `cyber codex` use is: `--loadout <name>` (or `--loadout none`), then the `project:` entry with the longest folder that holds the current folder, then the `profile:` entry for the profile (`codex` for Codex), then no loadout. Both commands are for you, at a terminal; an agent's `cyber config add` is refused.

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

## First-party loadouts

The maintainers assemble loadouts of their own, one per common kind of work, and carry them inside each release of Cyber ([the design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/installed-loadouts.md)). This release lists five. Each is made of skills other people published under open licences, copied from a pinned commit of their repository with only the edits the format needs, and each was reviewed in a fresh context before it was listed.

| Loadout | For | Skills |
|---|---|---|
| `web` | Web front ends | `vercel-react-best-practices`, `vercel-composition-patterns`, `frontend-design`, `vercel-web-design-guidelines`, `web-performance` |
| `ios` | iOS and Swift apps | `swiftui-pro`, `swift-concurrency-pro`, `swift-testing-expert`, `swiftdata-pro` |
| `backend` | Postgres-backed services | `supabase-postgres-best-practices`, `design-postgres-tables`, `postgres-database-migration`, `systematic-debugging`, `test-driven-development`, `verification-before-completion` |
| `data` | Analysis and analytics engineering | `sql-queries`, `explore-data`, `statistical-analysis`, `validate-data`, `data-visualization`, `dbt-analytics-engineering`, `adding-dbt-unit-test` |
| `writing` | Prose and documents for agents | `humanizer`, `copy-editing`, `draft-content`, `writing-for-agents` |

`cyber loadout show <name>` lists a loadout's instincts and skills, and the approval screen shows every file before anything is installed. Every skill folder carries its upstream `LICENSE` (MIT or Apache-2.0), and a `NOTICE` or `CHANGES.md` that names the source commit and each change made to the upstream files. Their authors did not write them for Cyber and don't endorse the selection.

Gaps, so you don't assume otherwise: `backend` has no API-design or application-security skill, because none under a licence Cyber can carry passed. The loadouts are instructions for the agent, not a check on its work, and none is measured to make an agent better. The skills are the authors' words, edited only for the format; an upstream fix reaches a loadout only in a later release.

```sh
cyber add web
cyber loadout list
cyber loadout show web
cyber loadout remove web
```

`cyber add <name>` works in any folder, with no workspace. Cyber installs a loadout only after every one of these, in order, and writes nothing until the last:

1. It finds the name in the list built into the release, and refuses it if you have your own `loadouts/<name>.toml`.
2. It rebuilds the loadout from the files in the binary and checks that its hash is the one the list gives and that the binary carries the maintainers' review of exactly that content.
3. It scans every file for text that looks like an instruction to an agent, a URL, a shell command, an encoded blob or a credential path. A hit doesn't stop the install; it goes to the review and to you.
4. It sends the loadout's files, the hits and, on an update, the diff to your review runner for a review in a fresh context. It prints the size and the runner first. With no runner set up, it stops.
5. It shows you every file with its size and a number, every skill's full description, every front-matter key it dropped, every flagged line, and the full text of every file that isn't Markdown or plain text. Type a file's number to read it. Type the loadout's name to install it. Anything else asks again, and end of input is a refusal. It never asks without a terminal, and never when an agent runs it.
6. It writes the **installed form** to `installed/loadouts/<name>/` in your home, read-only (files `0444`, folders `0555`), with a receipt, `origin.json`, that records the files' hashes, the review and where the loadout came from. The write goes through a temporary folder and a swap, so an interrupted install is repaired by the next `cyber add`.

Each installed `SKILL.md` is rewritten by Cyber from three values it parsed, the skill's `name`, `description` and `license`; `allowed-tools`, `hooks` and any other key are dropped, and the approval screen lists them. Nothing is written into an agent's skill folder, and Cyber fetches nothing: the only traffic is the review's model run.

**Updating.** When a new release carries a different version of an installed loadout, `cyber doctor` says `installed loadout web differs from cyber <version>'s; cyber add web updates it`. `cyber add web` then runs the steps again, shows the diff against the installed copy, and swaps the folder when you approve. It does the same for a copy that was edited on disk, and says `web is up to date` when nothing differs. A loadout a release withdraws is the first row in `cyber doctor`, with the reason.

**Removing.** `cyber loadout remove web` asks, then deletes the folder.

### Starting an installed loadout

```sh
cyber claude --loadout web
```

Installed skills reach Claude Code through `cyber claude` and nothing else. The launcher checks four things first, and when any fails it prints the reason and starts Claude Code unchanged, as for any loadout that can't be applied:

| Check | When it fails, the line says |
|---|---|
| The guard is installed in this Claude Code profile | `installed skills need the guard in this profile` |
| The release hasn't withdrawn the copy you approved | `installed loadout web was withdrawn in cyber <version>: <reason>; cyber loadout remove web` |
| The installed folder holds exactly the files in its receipt, each matching its hash, and nothing else: no extra file, link, empty folder, hook, MCP file or dot file | `installed loadout web changed on disk; cyber add web reinstalls it` |
| No loadout of yours has the same name | `two loadouts named web: yours and an installed one` |

A copy that is only behind the release (the release carries a newer version) keeps launching until you run `cyber add web`; `cyber doctor` says it differs.

When the checks pass, the launcher adds `--plugin-dir` for the installed `plugin/` folder, which holds Cyber's own `plugin.json` and the skills and nothing else, and sets `CYBER_INSTALLED=web` for the agent and everything it starts. That variable is what makes the guard ask before more kinds of call, from the first call of the session ([security](security.md)). The skills appear in the session as `loadout-web:<skill>`. Your own skills are hidden as for any loadout, except the ones in your `always` instinct. An installed loadout's instincts are the ones it carries; your instincts can't name them.

```text
$ cyber claude --loadout web
cyber: web: 5 skills on (5 installed), 0 hidden, 3 visible (plugin: 3)
```

The count before the parenthesis includes the installed skills. `cyber stats skills` counts a load of `loadout-web:frontend-design` as `frontend-design` under the loadout `web`, and `cyber loadout check` reads the listing's `loadout-web:<skill>` names as the installed skills. It also names a `loadout-…:` skill the loadout didn't install.

`cyber codex --loadout web` fails open with `installed loadouts are claude code only`: Codex has no way to add a skill for one run. The check on the folder catches drift and simple edits, not a determined agent, and the guard is not a security boundary; what it misses is listed with the layer in [security](security.md).
