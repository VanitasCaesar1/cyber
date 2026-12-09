# The rename: hippo becomes Cyber

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft
*   **Date:** 2026-12-10
*   **Written against:** `main` at `3ff2163` (0.9.0, with chips' PRs 2 to 4)
*   **Parent:** [hippo 1.0](hippo-1.0.md), decisions 3 and 16; [plan-1.0.md](../plan-1.0.md), Stage 13
*   **Release:** 1.0, tagged by 12 December 2026. Every pull request here fits that date, and the [cut list](../plan-1.0.md#the-cut-list) says which one goes first if it doesn't.
*   **Terms:** as in [hippo 1.0's Terms](hippo-1.0.md#terms), plus those [below](#terms).

--------------------------------------------------------------------------------

## Overview

hippo is renamed Cyber in 1.0 and keeps every feature. This design says what each name becomes, what keeps the old name and why, and in what order an existing install moves, so that nothing that works on 0.9.0 stops working on the way.

What changes for a person:

*   **The command is `cyber`.** `hippo` keeps working through every 1.x release: each install channel puts a `hippo` link beside `cyber`, so both run the same binary.
*   **The home doesn't move.** An existing, set-up `~/.hippo` is used where it is. A new install gets `~/.cyber`. `CYBER_HOME` is read first; `HIPPO_HOME` still works.
*   **Hooks keep working across the upgrade,** because every hook that names `hippo` runs the new binary through the link. One command, `cyber hooks install --all`, then points every hook at `cyber`, the guard's included.
*   **Old transcripts still count.** Everything hippo finds by its own name in past sessions (its hooks, its tool calls, its output) is found under either name, for good.
*   **MCP clients keep their tools.** An existing `hippo` server entry keeps its `hippo_*` tool names, so allow-lists that name them keep matching; a new entry is `cyber` with `cyber_*` tools.
*   **Files keep their format.** `HIPPO_V1`, the workspace's `.hippo/` folder and every other file contract keep their names.

## The problem

The name "hippo" is more than a brand. It is written into places that other programs and other people's files depend on:

1.  **Agents' settings name the binary by absolute path.** `hippo hooks install --all` writes `/path/to/hippo hook session-start` (and `prompt`, `session-end`) into every Claude Code profile, Codex's `hooks.json`, Gemini CLI's settings and Cursor's `hooks.json`. The guard writes `/path/to/hippo guard check --agent …` as a pre-tool hook. The Claude Code, OpenCode and dsh plugins run the path in `$HIPPO_HOME/bin-path`, then look for `hippo` on `PATH`. launchd jobs name the binary too. If the file at that path disappears, every session of every hooked agent runs a missing command at each start, prompt and end. With `[guard] fail = "closed"`, Claude Code's `onFailure: "block"` and Cursor's `failClosed` refuse every `Bash`, `Read`, `Write`, `Edit`, `WebFetch` and MCP call while it is missing (`crates/hippo-core/src/hooks.rs:950-990`).
2.  **The code recognises its own work by the name.** It decides which hook entries are its own with `c.contains("hippo")` (`hooks.rs:823-827`), which drives install, uninstall, repoint and status. It finds its start blocks in Claude Code transcripts by a hook command whose program is named `hippo` (`xray.rs:140, 175-181`); its own searches by `hippo ask|recall|context` and the plugins' `hippo_ask` (`ask.rs:247-252`, `xray/searches.rs:324-360`); and agents trying to switch it off by a program named `hippo` (the guard's self-protection, `guard/check.rs:625-650`, and the incidents after the fact, `incidents/guard.rs:878-910`). Rename the binary without changing these, and hippo stops recognising its own hooks (so a reinstall adds a second start block) and its own history (so the readings and the Scorecard lose their baseline), and an agent could run `cyber hooks uninstall` without the guard noticing.
3.  **The home is found by name.** `$HIPPO_HOME`, else `~/.hippo`, in five places: the engine (`config.rs:27-32`), the hook (`cmd/hook.rs:396-402`), the Claude Code plugin's shell hook, the OpenCode and dsh plugins (`hippo.ts`, `guard.ts`), and `install.sh`.
4.  **MCP tool names are in people's allow-lists.** Claude Code names a tool `mcp__<server>__<tool>`, and people allow `mcp__hippo__hippo_ask` or all of `mcp__hippo`. Gemini CLI and Cursor filter tools by name too. Renaming the server or its tools turns allowed calls into prompts, or into refusals in a headless run.
5.  **Files on disk carry the name as a format.** Every record says `"protocol": "HIPPO_V1"`, and a reader refuses anything else (`error.rs:74`). Workspaces keep `.hippo/hippo.toml`, committed to people's repositories and read by teammates' binaries.

## Terms

| Term | Meaning |
|---|---|
| **Entry** | One hook or MCP server that hippo wrote into an agent's own settings file. |
| **The link** | The symbolic link named `hippo`, next to the `cyber` binary, pointing at it. |
| **Set up** | A home folder that holds `config.toml` or `index.sqlite`. `hippo init`, `setup`, `start` and `ingest` write one of them; a hook run alone writes neither. |
| **Detector** | Code that recognises hippo's own hooks, tool calls, output or files, in settings files or in transcripts. |
| **Repoint** | Rewrite an entry's command to name another path, keeping everything else in it. |

## Goals

1.  **No gap during the upgrade.** By each channel's documented steps, no session loses its start block and no tool call is refused at any point, with the guard set to fail closed. Measure: setup-e2e's upgrade case ([Tests](#tests-that-prove-old-installs-keep-working)).
2.  **`hippo` works through 1.x.** Every command, under either name, with the same result. Measure: a test that runs the binary through the link.
3.  **Old transcripts match forever.** Every detector accepts both names; none will ever drop the old one. Measure: a fixture per detector, under each name, and a source check that keeps the names in one module.
4.  **One home rule, everywhere.** The engine, the hook, the three plugins and `install.sh` pick the same home in every case. Measure: one table of cases, run by the Rust, TypeScript and shell tests.
5.  **A way back.** A person can return to 0.9.0 with their home as it was. Measure: setup-e2e's rollback case.
6.  **Small steps.** Each pull request can be reviewed in one sitting, and the ones before the binary's name changes change nothing a person sees.

## Non-Goals

*   **Moving a home.** 1.x's `home-merge.md` decides whether an existing `~/.hippo` moves to `~/.cyber` ([decision 16](hippo-1.0.md#revision-record)).
*   **Renaming a file format.** See [The file contract](#the-file-contract).
*   **Renaming the plugins' install ids** in 1.0 ([Plugins](#plugins)).
*   **Publishing to crates.io** ([Crates](#crates)).
*   **Removing the old names.** `hippo` and `HIPPO_HOME` are removed no earlier than 2.0, announced in the release before.
*   **Windows**, which hippo doesn't support.

## Open Questions

*   **Does `raw.githubusercontent.com` redirect after the repository is renamed?** GitHub redirects the repository, its git URLs and its release downloads. The install command in 0.9.0's docs and plugin skills fetches `install.sh` from the raw URL. Checked with `curl -fsSI` right after the rename; if it doesn't redirect, only an install through a 0.9.0 plugin that finds no binary is affected, and the plugin's next release names the new URL.
*   **What does Homebrew do with `brew link --overwrite` and a later `brew uninstall hippo`?** [Homebrew](#homebrew) relies on the uninstall removing only links into the `hippo` keg. R3a checks this on a macOS runner before the steps are published.

--------------------------------------------------------------------------------

## Technical Plan

### What changes, in one table

| Thing | 0.9.0 | 1.0 | The old name in 1.0 |
|---|---|---|---|
| The command | `hippo` | `cyber` | a link to `cyber`, through 1.x |
| The CLI package | `hippo` | `cyber`, `publish = false` | none needed |
| The home | `$HIPPO_HOME`, else `~/.hippo` | [The home](#the-home) | `HIPPO_HOME` read second; `~/.hippo` used if set up |
| Hook entries | name `…/hippo` | name `…/cyber` after `cyber hooks install --all` | old entries keep running through the link |
| MCP | server `hippo`, tools `hippo_*` | new entries: server `cyber`, tools `cyber_*` | existing entries unchanged, tools still `hippo_*` |
| Detectors | `hippo` | both names | for good |
| Release archive | `hippo-<v>-<target>.tar.gz` | `cyber-<v>-<target>.tar.gz`, holding `cyber` and the link | none |
| Homebrew formula | `hippo.rb` | `cyber.rb`, installing the link | `hippo.rb` stays in old releases |
| Plugins | run `hippo` | run `cyber`, then `hippo` | install ids, slash commands and tool names unchanged |
| Crates | `hippo-*` | `cyber-*` | none |
| `HIPPO_V1`, `.hippo/`, `hippo.toml` | | unchanged | |
| Docs, README, brand | hippo | Cyber | the docs say once that hippo was renamed |
| Repository | `VanitasCaesar1/hippo` | `VanitasCaesar1/cyber` | GitHub redirects the old name |

### The binary

**Decision: one binary, `cyber`, and a symbolic link `hippo` beside it in every channel that can make one.**

*   **`install.sh`** writes `cyber`, then replaces `hippo` with a link to it in one rename (`ln -s cyber .hippo.new.$$ && mv -f .hippo.new.$$ hippo`). A hook that names `~/.local/bin/hippo` runs 0.9.0 until that instant and 1.0 after it, with no moment where the path is missing.
*   **The release archive** holds `cyber` and the link; `tar` keeps links.
*   **The Homebrew formula** `cyber.rb` installs `cyber` and `bin.install_symlink "cyber" => "hippo"`.
*   **Cargo** can't make a link. The CLI package is renamed `cyber` in the same pull request as the binary, so `cargo install … cyber` is a new package and leaves the old `hippo` package's binary in place until the person removes it ([Cargo](#cargo)).

**Why a link, and not the others:**

*   **A second `[[bin]]` named `hippo`.** It builds and links the binary twice in every CI run and every release, and ships two copies. Two copies can drift: an upgrade through one channel can leave an older `hippo` that hooks still run. It doesn't help Cargo either: Cargo refuses to install a binary named `hippo` that the old `hippo` package owns, unless forced.
*   **A shim script** (`exec cyber "$@"`). It adds a shell's start-up to every hook run, against a prompt-hook budget of 30 ms at p99, and the script must itself find `cyber`, which is one more path to get wrong.
*   **A link** is one file, so it can't drift: upgrading `cyber` upgrades every hook that names `hippo` at the same moment. It costs nothing at run time.

**What the binary does with its name.** Nothing, but in one place: the MCP server picks its tools' prefix from the name it was started under ([MCP](#mcp)). Every command does the same thing under either name and prints `cyber` in its messages.

**Finding the stable path to write into hooks.** `hooks::linked_binary_for` (`hooks/all.rs:115-131`) looks for a file named `hippo` on `PATH`, then in `~/.local/bin`, `~/.cargo/bin`, `/opt/homebrew/bin` and `/usr/local/bin`, that resolves to the running binary. It now looks for `cyber` first, then `hippo`, in the same places. It still requires the candidate to resolve to the running binary, so another program named `cyber` is never chosen.

### Hooks

**How they keep working during the upgrade.** Every entry names an absolute path ending in `hippo`. The link keeps that path valid, so 0.9.0's entries run 1.0 as soon as it is installed. Nothing in 1.0 removes or rewrites an entry on its own; only the commands below do.

**How `cyber hooks install --all` moves them:**

1.  **It finds its entries under either name.** `is_hippo` becomes `is_ours`: a command that names `hippo` or `cyber` and ends with the wanted subcommand (`hooks.rs:823-827`). The loose match stays on purpose: project hooks pinned with `HIPPO_HOME=… /path/hippo hook …` must still be found.
2.  **It repoints them.** `install_tree` already repoints an existing entry whose command differs from the one it would write (`hooks.rs:794-803`), keeping the entry's other fields. Its new command names the path [The binary](#the-binary) chose, which is `cyber` when the link exists.
3.  **It repoints the guard's entries too,** where they exist: Claude Code, Codex, Gemini CLI and Cursor. Today only `hippo guard install` touches them. `hooks install --all` now plans a guard repoint for each agent whose settings already hold one, with the timeout and fail mode the guard's current config gives, and never adds a guard entry the person didn't install.
4.  **New entries carry the new name** in the fields that hold a name: Gemini CLI's `cyber-session-start` (`hooks.rs:125`) and the guard's `cyber-guard` (`hooks.rs:970`). Readers accept both forms.
5.  **It is idempotent.** A second run changes nothing, and the number of entries in each file is the same as before the first: a repoint never adds an entry beside the old one.

**The order that keeps the guard safe.** An entry only stops naming `hippo` when it starts naming a `cyber` that exists and resolves to the running binary, which `chosen_binary` checks before any write. The `hippo` link is never removed by 1.0. So at every moment each entry names an executable file, and a guard set to fail closed never sees a missing binary. The one channel where the old file goes away is Homebrew's last step, `brew uninstall hippo`, which comes after the repoint ([Homebrew](#homebrew)).

**`hippo hooks status --all` and `doctor`** show an entry that still names `hippo` as working, with a note: "names hippo; `cyber hooks install --all` points it at cyber". It isn't a coverage gap.

**The plugins' guard** (OpenCode and dsh) runs through the plugin, so it follows [Plugins](#plugins).

**launchd.** The plists keep their labels (`dev.hippo.ingest`, `dev.hippo.dream`) in 1.0; renaming a label means booting a job out and in, which 1.x's home merge does once if it moves the home. `cyber schedule install` rewrites the program path to `cyber`. `install.sh` already reloads each job whose program is the path it replaced; it now reloads jobs that run either `hippo` or `cyber` in the install folder. The plist records `CYBER_HOME` as it records `HIPPO_HOME` today (`cmd/schedule.rs:433`).

### Transcript matching

Every detector reads one module, `hippo_core::names` (`cyber_core::names` after R7), which holds both names. No detector compares with the literal `"hippo"` again.

| Detector | Where | Old name | New name accepted |
|---|---|---|---|
| Our hook entries in settings | `hooks.rs:823-827`, `:125`, `:970` | `hippo`, `hippo-<sub>`, `hippo-guard` | `cyber`, `cyber-<sub>`, `cyber-guard` |
| The plugin's hook, to avoid a second block | `hooks.rs:654-659` | `enabledPlugins["hippo@hippo"]` | unchanged: the id stays ([Plugins](#plugins)) |
| Start blocks in Claude Code transcripts | `xray.rs:140`, `is_hippo_hook` at `:175-181` | a `hook_success` line naming a program `hippo` | program `cyber` |
| Our own searches and context calls | `ask.rs:247-252` (`HIPPO_CALL`), `xray/searches.rs:324-360` | `hippo ask`, `recall`, `context`; tool `hippo_ask` | `cyber …`; `cyber_ask`; `mcp__<any>__cyber_ask` |
| The guard's self-protection | `guard/check.rs:625-650` | `hippo accept`, `guard accept|allow|uninstall`, `hooks uninstall`, `lessons share`, `lessons sources --on`, `config set|unset|add|remove <security key>` | the same under `cyber` |
| The guard's protected paths | `guard/check.rs:566-575` | the hook's home and `~/.hippo` | `~/.cyber` too |
| The project's own installer and clone origin, which the guard doesn't flag | `incidents/guard.rs:35, 45` | `raw.githubusercontent.com/VanitasCaesar1/hippo/`, `github.com/VanitasCaesar1/hippo` | the same under `cyber`; the old ones stay, since GitHub redirects them |
| Incidents after the fact | `incidents/guard.rs:857-910` | `~/.hippo` state paths, text naming `hippo`, program `hippo` | `~/.cyber`, `cyber` |
| The MCP entry in a client's config | `doctor/security.rs:100` | key `hippo` | key `cyber` |
| Chips asked for (`stats chips`, chips.md PR 6) | `index.rs`'s `chip_asks` | program `hippo`, tool `hippo_chip` or `…__hippo_chip`, output starting `hippo chip: ` | `cyber`, `cyber_chip`, `cyber chip: ` |

**Output read back.** Where a detector reads hippo's own printed lines back from a transcript (the chip line, `hippo: ` miss lines), it accepts the `cyber` form too. R6 changes the printed text only after R1 has taught every reader both forms.

**For good, not for a release.** Transcripts written before the rename never change, and the readings and the Scorecard compare across the rename. So the old name stays in `names` permanently, unlike the link and `HIPPO_HOME`.

**Kept in one place.** A test, `names_in_one_place`, reads every `.rs` file under `crates/*/src` and fails on a comparison with a quoted `hippo` or `cyber` outside `names.rs` and test code (`== "hippo"`, `Some("hippo")`, `"hippo" =>`, `contains("hippo")`, `"hippo_` and the same for `cyber`). A new detector then can't forget the other name.

### The home

**The rule**, the same in every place that finds the home:

1.  `CYBER_HOME`, if set and not empty.
2.  Otherwise `HIPPO_HOME`, if set and not empty.
3.  Otherwise `~/.hippo`, if it is [set up](#terms): it holds `config.toml` or `index.sqlite`.
4.  Otherwise `~/.cyber`.

**Why "set up", not "exists".** Something other than a person's set-up can create an empty or near-empty folder:

*   A 0.9.0 binary left on `PATH` (an old `cargo install`, a second checkout) creates `~/.hippo` when a hook runs it, and writes its hook log there. With "exists", a new install that had set up `~/.cyber` would then switch to that empty folder, and the person's memory would seem to vanish.
*   A person following 1.0's docs could make `~/.cyber/chips` by hand while their memory is in `~/.hippo`. Rule 3 keeps them on `~/.hippo`, since a `~/.cyber` folder alone counts for nothing.

**Both set up.** `~/.hippo` wins (rule 3), and every command keeps working on it. `cyber doctor` shows a warning row naming `~/.cyber` and what it holds, and the two ways out: set `CYBER_HOME=~/.cyber` to use it instead, or keep both until 1.x's home merge joins them. Hooks print nothing about it: a hook's output goes into the session.

**Both variables set, and different.** `CYBER_HOME` wins, and `doctor` warns, naming both.

**What 1.0 creates.** No 1.0 binary ever creates `~/.hippo`; it creates `~/.cyber` only when rule 4 applies.

**Where the rule lives.** In Rust, one function, `names::home(cyber_home, hippo_home, user_home)`, which `config::home()` and the hook's `hippo_home(dirs)` both call. In the plugins, the same rule in `hippo.ts` and `guard.ts` (OpenCode and dsh) and in the Claude Code plugin's shell hook. In `install.sh`. All of them are tested against one table of cases, `fixtures/rename/home-rule.json` (both variables, either, neither; each folder absent, empty, set up; both set up).

**Cost.** Up to two `stat` calls per process when neither variable is set, well inside the hook's budget.

**The hooks' "this home is not the default" warning** (`hooks/all.rs:87-89`, `cmd/hooks.rs:656`) compares with the rule's result instead of `~/.hippo`.

### Environment variables

| Variable | 1.0 | The old name |
|---|---|---|
| `CYBER_HOME` | Read first | `HIPPO_HOME`, read second, through 1.x |
| `CYBER_INSTALL_DIR`, `CYBER_VERSION`, `CYBER_BASE_URL` (`install.sh`) | Read first | `HIPPO_INSTALL_DIR`, `HIPPO_VERSION`, `HIPPO_BASE_URL`, read second |
| `CYBER_CHIP` (the launcher's variable, `scorecard.md`, in review in [#227](https://github.com/VanitasCaesar1/hippo/pull/227)) | New | None: no release shipped `HIPPO_CHIP`, so it gets no fallback. scorecard.md's PR 2 is amended to match. |
| Variables only tests and scripts set (`HIPPO_BIN` in `demo-home.sh`, `HIPPO_DIST_DIR` in `release.sh`, `HIPPO_STUB_*`, `HIPPO_TEST_*`, `HIPPO_TRIAL_*`, `HIPPO_GUARD_EVAL_HOME`, `HIPPO_MODEL_CANARY`) | Renamed by R7 | None: people don't set them |

A hook command pinned with `HIPPO_HOME=…` keeps its prefix when repointed, and keeps working.

### MCP

**Tool names follow the name the server was started under.**

*   **Started as `hippo`** (an existing client entry, which runs the link): the tools are `hippo_context`, `hippo_recall`, `hippo_ask`, `hippo_day`, `hippo_incidents`, `hippo_chip` and `hippo_note_correction`, as today. Every client's allow-list and every `mcp__hippo__hippo_*` rule keeps matching.
*   **Started as `cyber`:** the same tools as `cyber_*`.
*   **Either way,** a call to either prefix is answered, and the server calls itself `cyber` in its `initialize` reply. The list never holds both sets: seven extra tool descriptions in every session would cost context for nothing.

The name comes from the file name of the program's first argument. A client starts the server by the path in its entry, so an entry that names the link gets the old names.

**`cyber mcp install --client <client>`:**

*   **A client with a `hippo` entry:** it updates that entry in place. The key stays `hippo`, and its command names the `hippo` link beside the chosen binary, so the tool names don't change. It says so.
*   **A client with no entry:** it writes a `cyber` entry that runs `cyber mcp`.
*   **`--rename`:** it replaces a `hippo` entry with a `cyber` one, and prints which allow-list names change (`mcp__hippo__…` to `mcp__cyber__…`, `hippo_*` to `cyber_*`).
*   **Claude Code** (which `mcp install` doesn't write) gets the line to run: `claude mcp add cyber -- <path> mcp`, with a note that an existing `hippo` server keeps working and needs nothing.

When `hippo` is removed (2.0 at the earliest), an entry that names the link stops working; that release's notes say to run `mcp install --rename` first.

### Plugins

**What changes:** what each plugin runs, and its text.

*   **The Claude Code plugin** (`plugin/hooks/hooks.json`): its shell hook finds the home by [the rule](#the-home), runs the path in its `bin-path`, and otherwise looks for `cyber`, then `hippo`, on `PATH` and in `~/.local/bin` and `~/.cargo/bin`. Its skills' `allowed-tools` add `Bash(cyber *)` beside `Bash(hippo *)`, and their text says `cyber`.
*   **The Codex plugin** (`plugins/codex/skills/hippo/SKILL.md`): the same in its skill.
*   **The OpenCode and dsh plugins** (`src/hippo.ts`, `src/guard.ts`, OpenCode's `src/index.ts`): `resolveCommand` tries `cyber`, then `hippo`; the home, the chips folder check and the guard's fail mode follow the rule; `lib/*.js` is rebuilt.

**What stays, through 1.x:** each plugin's install id (`hippo@hippo` in the Claude Code and Codex marketplaces, the packages `opencode-plugin-hippo` and `dsh-plugin-hippo`), so its slash commands (`/hippo:setup`, `/hippo:ask`, `/hippo:day`), its Codex skill (`$hippo`), and the OpenCode and dsh tools (`hippo_ask`, `hippo_day`, `hippo_chip`).

*   **Why.** An id is what an agent installs, updates, enables and namespaces by. Changing it would leave every existing install on an id the marketplace no longer lists, and the agents don't document what an update does then; it can't be tested on each agent in two days. hippo's own check for the Claude Code plugin reads `enabledPlugins["hippo@hippo"]` (`hooks.rs:654-659`), which keeps one start block per session.
*   **Their names and descriptions** say Cyber: `displayName`, `description`, the marketplace's description. A later release can move the ids, with each agent's update tested first.

**Old plugin versions** are pinned by people to a release, and keep working: they read `${HIPPO_HOME:-~/.hippo}/bin-path`, which on an existing home names the new binary after `cyber hooks install --all`, or find `hippo` on `PATH`, which is the link. On a new install whose home is `~/.cyber`, an old plugin finds no `bin-path` in `~/.hippo` and runs the link from `PATH`; its guard then reads its fail mode from `~/.hippo`, finds none and fails open. Updating the pin fixes both, and `doctor` names a plugin whose version is older than 1.0.

### Names and branding

*   **Brand text:** Cyber, in the docs site's title, `README.md`, the plugins' descriptions, the app's window title and bundle name, and every message the CLI prints (`cyber: …`, `cyber chip: …`). The docs say once, near the top of the README and the install page, that hippo was renamed Cyber in 1.0.
*   **The docs site** moves with the repository, from `vanitascaesar1.github.io/hippo/` to `vanitascaesar1.github.io/cyber/`. GitHub Pages doesn't redirect a renamed repository's site, so old links to the site break; links in the repository, the plugins and the README are updated.
*   **The repository** is renamed to `VanitasCaesar1/cyber` by the maintainer. GitHub redirects the old name's web pages, git URLs and release downloads. **No new repository named `hippo` is ever made under the account:** that would end the redirect, and old plugin pins and install commands would reach it instead.
*   **`install.sh`** moves with the repository; the old raw URL redirects ([Open Questions](#open-questions)).

### Crates

| 0.9.0 | 1.0 | Binary |
|---|---|---|
| `crates/hippo` (package `hippo`) | `crates/cyber` (package `cyber`) | `cyber` |
| `crates/hippo-core` | `crates/cyber-core` | |
| `crates/hippo-view` | `crates/cyber-view` | |
| `crates/hippo-theme` | `crates/cyber-theme` | |
| `crates/hippo-registry` | `crates/cyber-registry` | `cyber-registry` |
| `crates/hippo-bench` | `crates/cyber-bench` | `cyber-bench` |
| `app/hippo-app` | `app/cyber-app` | |

*   **Not published.** Every crate gets `publish = false`; today `hippo`, `hippo-core` and `hippo-view` lack it. Cyber is installed from its releases, Homebrew or a git URL.
*   **If the project ever publishes,** `cybermem` is the name to check first: `cyber` is taken on crates.io. Nothing in 1.0 depends on that choice.
*   **Two steps.** The CLI package becomes `cyber` with the binary (R3a), because Cargo's upgrade path depends on it. The rest is a scripted sweep, last (R7), because it touches every file and would conflict with every open pull request; it is first on the cut list, and nothing a person sees depends on it.

### The file contract

`AGENTS.md` makes files the contract. These keep the old name, each for a reason that outlives the brand:

| Name | Where | Why it stays |
|---|---|---|
| `HIPPO_V1` | `protocol` in every record, receipt, report, pack manifest and the registry index | It is format 1's version stamp, not a brand. Every reader refuses another value (`error.rs:74`), so a new stamp would make 0.9.0 refuse everything 1.0 writes, and break both [rollback](#rollback) and teammates on older versions. A format 2, if one comes, can take a new stamp. |
| `.hippo/` and `hippo.toml` | Each workspace, committed to the person's repository | Teammates on older versions read them from git. A change needs a workspace-format design; 1.x's `one-memory.md` already makes workspaces optional. |
| `min_hippo_version`, `hippo_version` | Workspace settings and record fields | Keys in the files above. |
| `hippo:lesson` | Markers on kept bullets in notes | In the person's notes and in git. |
| `dev.hippo.*` | launchd labels | Renamed once, with 1.x's home move if it happens. |
| The plugins' install ids | Marketplaces and agents' settings | [Plugins](#plugins). |
| `hippo-guard` | The fenced blocks that hold guard rules in notes (`guard.rs:270-283`) | In the person's notes and in git. A later release may also accept `cyber-guard` blocks; it never stops reading the old ones. |
| The repository's URL in the registry | `repo` in `registry/registry.toml` and each pack entry, and in the `origin.json` of every pack a person installed | Pins and reviews match a pack by its GitHub `repo_id`, which a rename keeps, and GitHub redirects the old URL for `git`. Changing the entries is a registry change, so it waits for a later pull request with its own review. |

A format designed after the rename takes the new name (for example 1.x's memory items, `cyber-memory/1`).

### Formats this touches

*   **Agents' settings:** each entry's command names `cyber` after `hooks install --all`; Gemini CLI's and the guard's entry names become `cyber-…`. No other field changes.
*   **`bin-path` and `install.json`:** name the `cyber` binary.
*   **MCP client configs:** a `cyber` entry for a new client; existing entries keep their key.
*   **launchd plists:** the program path, and `CYBER_HOME` in the environment when set.
*   **Unchanged:** every `HIPPO_V1` file, `config.toml`, the index, the hook log, chips' state, packs and the registry.

--------------------------------------------------------------------------------

## Upgrade path

**What a person on 0.9.0 runs, by how they installed it.** Each channel's steps keep the rule from [Hooks](#hooks): nothing removes a file an entry names until the entry names another.

### With the install script

1.  **Install 1.0:** `curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | sh`. It installs `cyber` beside `hippo`, replaces `hippo` with the link in one rename, writes `bin-path` and `install.json` in the home [the rule](#the-home) finds (`~/.hippo` for an existing install), and reloads the launchd jobs that run either name. From here every hook runs 1.0.
2.  **Point the hooks at `cyber`:** `cyber hooks install --all`. The guard's entries move too.
3.  **If you use the schedule:** `cyber schedule install`.
4.  **Check:** `cyber doctor`. No row names `hippo`, and no second home.

Nothing else needs doing. MCP entries and plugins keep working as they are ([MCP](#mcp), [Plugins](#plugins)); update a plugin's pin when convenient. Skipping steps 2 to 4 is safe: hooks run 1.0 through the link, and `doctor` reminds.

### Homebrew

The formula is in a tap the person made; there is no official tap ([README](../../README.md)).

1.  **Add the new formula to the tap:** `curl -fsSL https://github.com/VanitasCaesar1/cyber/releases/latest/download/cyber.rb -o "$(brew --repo $USER/local)/Formula/cyber.rb"`.
2.  **Install it:** `brew install $USER/local/cyber`. Homebrew installs it, but won't link `bin/hippo` while the `hippo` formula owns it, and says so.
3.  **Link it over the old one:** `brew link --overwrite cyber`. `bin/hippo` now points into `cyber`'s keg; the swap is one delete and one create, a gap of microseconds.
4.  **Point the hooks at `cyber`:** `cyber hooks install --all`, then `cyber schedule install` if you use it.
5.  **Remove the old formula:** `brew uninstall hippo`. It removes only links into its own keg, so `bin/hippo`, which now points into `cyber`'s, stays.

R3a runs these steps on a macOS runner from a 0.9.0 install, with a loop that runs `bin/hippo --version` every 10 ms throughout, before the caveats in `cyber.rb` publish them. If Homebrew behaves otherwise, the caveats change before the tag.

### Cargo

1.  **Install 1.0:** `cargo install --locked --git https://github.com/VanitasCaesar1/cyber cyber`, or from a checkout, `cargo install --locked --path crates/hippo` (`crates/cyber` once R7 lands). It is a new package, so Cargo leaves the old `hippo` binary where it is.
2.  **Point the hooks at `cyber`:** `cyber hooks install --all`, then `cyber schedule install` if you use it.
3.  **Replace the old binary with the link:** `cargo uninstall hippo && ln -s cyber ~/.cargo/bin/hippo`.

The maintainer's own machine is installed this way, so their upgrade on 12 December runs these steps on real hooks ([plan-1.0.md](../plan-1.0.md#what-gates-the-tag)).

### From the release archive by hand

The archive holds `cyber` and the link. Copy both into the folder the old `hippo` is in, `cyber` first, then run steps 2 to 4 of the install script's list.

### What 1.0 does on finding a 0.9.0 install

It uses its home ([the rule](#the-home)) and changes nothing on its own: no entry is rewritten, no file moved. `cyber doctor` names any entry that still names `hippo`, an old plugin pin, and a second home, each with its command.

### Rollback

1.0 changes no format, so going back to 0.9.0 is a matter of binaries and entries. 0.9.0 recognises only entries that name `hippo`, so the entries go first:

1.  **Remove 1.0's entries:** `cyber hooks uninstall --all`, and `cyber guard uninstall --agent <agent>` for each agent that has the guard (`cyber guard status` lists them). 1.0 recognises both names, so this removes every entry.
2.  **Install 0.9.0:**
    *   with the script: `curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | CYBER_VERSION=0.9.0 sh`. 1.0's script knows 0.9.0's archive name, and writes `hippo` as a real file over the link. Then `rm ~/.local/bin/cyber`.
    *   with Homebrew: `brew uninstall cyber`, then `brew install $USER/local/hippo` from the `hippo.rb` still in the tap.
    *   with Cargo: `cargo uninstall cyber`, then `cargo install --locked --git https://github.com/VanitasCaesar1/cyber --tag v0.9.0 hippo`.
3.  **Put 0.9.0's entries back:** `hippo hooks install --all`, `hippo guard install --agent <agent>` for each, `hippo schedule install`.

**The home** is as 0.9.0 left it, plus files 0.9.0 ignores (chips' state, the Scorecard's key). A home that 1.0 created at `~/.cyber` works with 0.9.0 under `HIPPO_HOME=~/.cyber`. **MCP:** a `cyber` entry (written for a new client, or by `--rename`) has no binary after step 2; remove it from the client's config by hand, since 0.9.0 has no command for it.

--------------------------------------------------------------------------------

## Non-Functional Requirements

### Security

*   **The guard's self-protection learns `cyber` before `cyber` exists.** R1, which makes `guard/check.rs` and `incidents/guard.rs` match both names, merges before R3a, which ships the binary. In between, the guard already refuses `cyber hooks uninstall` and `cyber accept` from an agent. A person-only command added later (such as chips' write path) goes through `names` and is covered under both names.
*   **The link adds no trust.** It sits in the same user-owned folder as the binary, as today's `hippo` does.
*   **Another program named `cyber`.** Hooks name absolute paths, and the path search requires a match with the running binary, so another `cyber` on `PATH` is never written into an entry. `doctor` warns when `cyber` on `PATH` is another program. The guard may warn on that program's `cyber accept`, which is harmless. Transcript detectors may count its `cyber ask` as a search, which shifts a count, not a decision.
*   **The repository's redirect** must not be broken by a new repository with the old name ([Names and branding](#names-and-branding)).

### Performance

The hook path gains at most two `stat` calls, for the home rule. The link costs nothing at run time. `is_ours` and the detectors match one more word.

### Rollout and rollback

*   **Before the binary's name changes** (R1, R2, R3b, R4, R5), each pull request is invisible and reverts alone.
*   **R3a and R6 flip the name.** Reverting them restores `hippo` as the binary's name. The entries `hooks install --all` repointed in between name `cyber`, which then no longer exists; so a revert after a release is a 1.0.1 that keeps the binary `cyber`, never a release without it.
*   **A person's rollback** is [above](#rollback).

--------------------------------------------------------------------------------

## Alternatives Considered

### Rebrand only: keep `hippo` as the command and everywhere inside

**What it is:** change the docs, the README and the app's name to Cyber, and nothing a program reads.
**Why it lost:** the command people type would contradict the name for as long as the project lives, and every doc would explain the mismatch. It is partly adopted: the file contract, the plugins' install ids and the launchd labels keep `hippo`, because there the cost of a change is breakage, not confusion.

### Move the home to `~/.cyber` in 1.0

**What it is:** rename `~/.hippo` to `~/.cyber` during the upgrade.
**Why it lost:** it is a migration of the person's real memory, with no backup in 1.0, that every hook, plugin, `bin-path`, MCP entry and launchd job would have to follow in one step. 1.0's home merge moved to 1.x, and it is the one place to move homes once ([decision 16](hippo-1.0.md#revision-record)).

### A second `[[bin]]`, or a shim

See [The binary](#the-binary): two builds and two copies that can drift, or a shell start-up on every hook run.

### Prefer `~/.cyber` when both folders exist, or count a folder that merely exists

**Why it lost:** making `~/.cyber/chips` by hand, or a stale 0.9.0 binary making `~/.hippo`, would switch a person to an empty home. "Set up" can't be produced by either.

### Serve `hippo_*` and `cyber_*` tools from every server

**Why it lost:** every session would carry seven more tool descriptions, and models pick between duplicates unpredictably.

### A new format stamp, `CYBER_V1`

**Why it lost:** [The file contract](#the-file-contract): it would break rollback and teammates on older versions, for no gain to anyone reading the files.

### Rename the plugins' install ids in 1.0

**Why it lost:** it orphans every existing install on an id the marketplace no longer lists, and what each agent does on update can't be tested in two days. It can come later, tested.

### Rename the crates first, in one sweep

**Why it lost:** it conflicts with every open pull request, the app's four and chips' among them. Last, and cut first, it costs nothing a person sees.

### Remove `hippo` in 1.0, with a migration command

**Why it lost:** scripts, aliases, cron lines and other people's docs call `hippo`, and an entry left pointing at a removed binary is the failure this design exists to prevent.

--------------------------------------------------------------------------------

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| A detector misses the new name | hippo doesn't recognise its own hooks (a second start block) or history (the reports lose sessions), or the guard misses an agent switching it off | One `names` module, a fixture per detector under each name, the `names_in_one_place` source check, R1 before R3a |
| An entry names a missing binary during the upgrade | Hook errors in every session; with the guard failing closed, every tool call refused | The link in every channel; repoint before removal; setup-e2e's upgrade case with the guard closed |
| Homebrew links or unlinks differently than assumed | A gap at `brew link --overwrite` or `brew uninstall hippo` | Checked on a macOS runner with a probe loop before publishing the caveats |
| A stale 0.9.0 binary or a hand-made folder creates the other home | A person switched to an empty home | The "set up" rule; `doctor` names a second home |
| An old plugin pin on a new install | The plugin's guard reads no fail mode and fails open | `doctor` names old pins; the plugins' READMEs say to update |
| The raw install URL doesn't redirect | A 0.9.0 plugin skill can't install the binary on a new machine | Checked after the rename; the plugins' next release names the new URL |
| Old links to the docs site break | Readers following an old link land on a 404 | Links in the repository, plugins and README updated; the README names the new site |
| Two days run out | Part of the rename misses the tag | R7 is first on the cut list; R1 to R6 are the core |

--------------------------------------------------------------------------------

## Rollout

Eight pull requests, in this order, one change each. Every one passes `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo deny check` and `gitleaks`; those that touch a plugin pass its `npm test` with `lib/*.js` rebuilt; those that touch the hook path run `scripts/setup-e2e/run.sh` with the real Claude Code and Codex CLIs. CHANGELOG lines go in with R3a (*Changed*: the binary is `cyber`), R4 (*Changed*: MCP names) and R6. [plan-1.0.md](../plan-1.0.md#merge-order) places them among the other 1.0 pull requests.

| # | Pull request | Waits for | A person sees |
|---|---|---|---|
| R1 | `core: one list of hippo's names, read by every detector` | this design | nothing |
| R2 | `core: CYBER_HOME, and the default home stays where it is` | R1 | nothing, unless they set `CYBER_HOME` |
| R3b | `hooks: install --all repoints every entry, the guard's too` | R1 | guard entries repointed by `hooks install --all` |
| R4 | `mcp: tool names follow the name the server runs under` | R1 | nothing yet: the binary is still `hippo` |
| R5 | `plugins: run cyber, then hippo, and find the home by the rule` | R2, R4 | nothing yet |
| R3a | `cli: the binary is cyber, and hippo links to it` | R3b, R5 | the new command, archive, formula and install script |
| R6 | `cli, docs: say cyber` | R3a, chips' and the Scorecard's 1.0 pull requests, the repository renamed | the new name in output and docs |
| R7 | `crates: rename the workspace to cyber` | R6, nothing else open | nothing |

### R1: `core: one list of hippo's names, read by every detector`

| File | Change |
|---|---|
| `crates/hippo-core/src/names.rs` | New. `PROGRAMS = ["cyber", "hippo"]`; `is_program(base)`; `mentions_program(text)`; `tool_base(name)`, which strips an optional `mcp__<server>__` and a `cyber_` or `hippo_` prefix; `is_own_line(text)` for printed lines read back; `HOME_DIRS = [".cyber", ".hippo"]`; `entry_name(sub)` for writing and `is_entry_name(name)` for reading `hippo-<sub>`, `cyber-<sub>`, `hippo-guard`, `cyber-guard`. Unit tests. |
| `crates/hippo-core/src/hooks.rs`, `guard.rs` | `is_hippo` becomes `is_ours`; entry names read through `names`. |
| `crates/hippo-core/src/xray.rs`, `xray/searches.rs`, `ask.rs` | Through `names`. |
| `crates/hippo-core/src/guard/check.rs`, `incidents/guard.rs` | Program and state-path checks through `names`; the protected homes include `~/.cyber`; the project's installer URL and clone origin are accepted under both repository names. |
| `crates/hippo-core/src/doctor/security.rs` | The MCP key, either name. |
| `crates/hippo-core/src/index.rs` | `chip_asks` through `names` (once chips.md's PR 6 has merged; otherwise PR 6 does it). |
| `fixtures/rename/` | New, synthetic only: Claude Code transcript lines with start-block hooks under each name, shell calls, `mcp__hippo__hippo_ask` and `mcp__cyber__cyber_ask`, the plugins' tool calls, chip asks and printed lines. No real session. |
| `crates/hippo-core/tests/names_in_one_place.rs` | New: the source check. |
| Each detector's tests | One case per name, from the fixtures. A Bash call of `cyber hooks uninstall` is refused by the guard's self-protection as `hippo hooks uninstall` is. |

### R2: `core: CYBER_HOME, and the default home stays where it is`

| File | Change |
|---|---|
| `crates/hippo-core/src/names.rs` | `home(cyber_home, hippo_home, user_home)`, [the rule](#the-home). |
| `crates/hippo-core/src/config.rs`, `crates/hippo/src/cmd/hook.rs` | `config::home()` and `hippo_home(dirs)` call it. |
| `crates/hippo-core/src/hooks/all.rs`, `crates/hippo/src/cmd/hooks.rs` | The non-default-home warning compares with the rule's result. |
| `crates/hippo/src/cmd/schedule.rs` | Records `CYBER_HOME` too. |
| `crates/hippo-core/src/doctor.rs` | The home row says which rule chose it; warnings for both variables differing and for a second set-up home. |
| `install.sh` | Its `home=` line follows the rule. |
| `fixtures/rename/home-rule.json` | New: the table of cases. |
| `crates/hippo-core/src/names.rs` tests, `crates/hippo/tests/cli.rs` | The table; a hook run on an empty home creates neither `config.toml` nor `index.sqlite`. |

### R3b: `hooks: install --all repoints every entry, the guard's too`

| File | Change |
|---|---|
| `crates/hippo-core/src/hooks/all.rs` | `linked_binary_for` looks for `cyber`, then `hippo`. |
| `crates/hippo-core/src/hooks.rs`, `crates/hippo/src/cmd/hooks.rs` | `install --all` plans a guard repoint for each agent that has a guard entry, with the current timeout and fail mode; status shows an entry naming `hippo` as working, with the note. |
| `crates/hippo/tests/hooks_all.rs` | A scratch home with 0.9.0-shaped entries naming `<tmp>/bin/hippo` in two Claude Code profiles, Codex, Gemini CLI and Cursor, the guard's included with `onFailure: "block"` and `failClosed`, and a project entry pinned with `HIPPO_HOME=`; `<tmp>/bin/cyber` with the link. After `install --all`: every entry names `cyber`, the pinned prefix is kept, each file has as many entries as before, a second run changes nothing. With no `cyber` present, nothing is repointed. |

### R4: `mcp: tool names follow the name the server runs under`

| File | Change |
|---|---|
| `crates/hippo/src/cmd/mcp/server.rs` | The prefix from the program's name; dispatch through `names::tool_base`; `initialize` says `cyber`. |
| `crates/hippo/src/cmd/mcp/install.rs` | Keep an existing `hippo` entry and its link; write `cyber` for a new client; `--rename`; Claude Code's printed line. |
| `docs/mcp.md` | The two sets of names and `--rename`. |
| Tests in both files | The list under each name; a call to the other prefix answered; each install case, for each client's file shape. |

### R5: `plugins: run cyber, then hippo, and find the home by the rule`

| File | Change |
|---|---|
| `plugin/hooks/hooks.json` | The rule in shell; `cyber`, then `hippo`. |
| `plugin/skills/*/SKILL.md`, `plugins/codex/skills/hippo/SKILL.md` | `allowed-tools` add the `cyber` forms; the steps say `cyber`. |
| `plugins/opencode/src/hippo.ts`, `guard.ts`, `index.ts`; `plugins/dsh/src/hippo.ts`, `guard.ts` | `resolveCommand` and the home rule. |
| `plugins/*/lib/*.js`, `package.json` | Rebuilt; versions to 1.0.0, as `release.sh` checks. |
| `plugin/.claude-plugin/plugin.json`, `.claude-plugin/marketplace.json`, `plugins/codex/.codex-plugin/plugin.json`, `.agents/plugins/marketplace.json` | Descriptions and display names say Cyber; ids unchanged. |
| `plugins/*/test/*.test.ts` | The home table from `fixtures/rename/home-rule.json`; `cyber` found before `hippo`; only `hippo` present still works. |
| `crates/hippo/tests/` (the test that runs the plugin's shell hook) | The same table through `sh`. |

### R3a: `cli: the binary is cyber, and hippo links to it`

| File | Change |
|---|---|
| `crates/hippo/Cargo.toml`, `Cargo.toml`, `Cargo.lock` | Package and binary `cyber`, `publish = false`. |
| `crates/hippo/src/main.rs` | The command's name is `cyber`. |
| `crates/hippo-core/src/hooks.rs` | New entries are named `cyber-…`. |
| `scripts/release.sh` | `-p cyber`; the archive `cyber-<v>-<target>.tar.gz` with `cyber` and the link; the lock check matches both prefixes; `install.md`'s version line says `cyber <v>`; the formula from `cyber.rb.in`. |
| `packaging/homebrew/cyber.rb.in` | New, from `hippo.rb.in`, which is deleted: installs `cyber` and the link; caveats give [Homebrew](#homebrew)'s steps and say to run `cyber hooks uninstall --all` before uninstalling. |
| `.github/workflows/release.yml`, `ci.yml`, `compat.yml` | `cyber-*` artefacts and `cyber.rb`; `-p cyber`; `target/debug/cyber`. |
| `install.sh` | The `CYBER_*` variables, then `HIPPO_*`; the archive and binary name by version (0.9.0 and older: `hippo`); the link by rename; `install.json` and `bin-path` name `cyber`; launchd jobs running either name reloaded; when settings still name `hippo`, the next steps print `cyber hooks install --all`. |
| `scripts/setup-e2e/run.sh` | The upgrade and rollback cases ([below](#tests-that-prove-old-installs-keep-working)). |
| `crates/hippo/tests/cli.rs` | `--version` says `cyber`; every subcommand's `--help` exits the same through the link. |
| A `workflow_dispatch` job in `ci.yml` | Homebrew's steps on a macOS runner, with the probe loop; its result goes in the pull request. |

### R6: the name in text

*   **What the binary prints:** messages (`cyber: …`), the commands that refusals and start blocks name, the chip and holdout lines, and the tests that assert them. R1 has already taught every reader the new forms.
*   **The docs:** `README.md`, `docs/site/` (the book's title and every page), `docs/is-it-safe.md`, `docs/mcp.md`, `CONTRIBUTING.md`, `AGENTS.md` (a line saying which names stay and pointing here), the plugins' READMEs, `docs/eval/installs.md`'s commands, and the CHANGELOG. R6 merges right after the maintainer renames the repository, so its links name the new one. Design documents keep their words (`docs_current.rs` skips `docs/designs/`).

### R7: `crates: rename the workspace to cyber`

| File | Change |
|---|---|
| `scripts/rename-crates.sh` | New, rerunnable: `git mv` each crate folder and `app/hippo-app`; package names, dependency keys and `hippo_core::`-style paths; the variables only tests and scripts set; `publish = false` in every crate; `cargo update --workspace --offline`. It ends by listing every remaining `hippo` under `crates/`, `app/` and `scripts/` that isn't in `scripts/rename-allowed.txt`, and fails if there is one. |
| `scripts/rename-allowed.txt` | New: the names that stay ([The file contract](#the-file-contract), the old name in `names.rs`, the old-name fixtures, the plugins' ids). |
| Everything the script touches | Committed as the script left it, so a reviewer reruns it and compares. |

### Tests that prove old installs keep working

1.  **Upgrade, in setup-e2e (R3a).** A scratch `HOME` with two Claude Code profiles and Codex, using the real CLIs. Install the 0.9.0 release archive, run `hippo hooks install --all` and `hippo guard install --agent claude-code` with `[guard] fail = "closed"`; a session gets its start block. Then run the candidate's `install.sh` from a local archive, while a loop runs `~/.local/bin/hippo --version` every 10 ms and fails on any error. Then:
    *   a session in each profile and in Codex gets its start block, and its `Bash` call isn't refused, before `cyber hooks install --all`;
    *   after it, every entry names `cyber`, no file has more entries than before, and sessions still get their blocks and their calls;
    *   a second `install --all` changes nothing; `cyber doctor` shows no row naming `hippo`.
2.  **Rollback, in setup-e2e (R3a).** From the upgraded state, [the rollback steps](#rollback); 0.9.0 serves sessions, and no file holds two entries for one hook.
3.  **One index, two versions:** `compat.yml` already runs 0.9.0 and the candidate on one home in both directions; it now names the candidate `cyber`.
4.  **Detectors (R1):** a fixture under each name for each row of [Transcript matching](#transcript-matching), and `names_in_one_place`.
5.  **The home (R2, R5):** the table, in Rust, TypeScript and shell.
6.  **Hooks (R3b):** the repoint, prefix, idempotence and no-`cyber` cases.
7.  **MCP (R4):** names by the program's name; the install cases.
8.  **Homebrew (R3a):** the runner job with its probe loop.
9.  **Cargo, on a real machine:** the maintainer's own upgrade on 12 December, by [Cargo's steps](#cargo), is the last gate before the tag.
