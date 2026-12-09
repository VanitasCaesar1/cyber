# The rename: hippo becomes Cyber

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft, second revision
*   **Date:** 2026-12-10
*   **Written against:** `main` at `3ff2163` (0.9.0, with chips' PRs 2 to 4). Every `file:line` below was checked there.
*   **Parent:** [hippo 1.0](hippo-1.0.md), decisions 3 and 16; [plan-1.0.md](../plan-1.0.md), Stage 13
*   **Release:** in two phases. [Phase 1](#phase-1-in-10-the-name) is in 1.0, tagged by 12 December 2026. [Phase 2](#phase-2-in-1x-the-binary) is in 1.x and needs its own review before it is built.
*   **Terms:** as in [hippo 1.0's Terms](hippo-1.0.md#terms), plus those [below](#terms).

--------------------------------------------------------------------------------

## Overview

hippo is renamed Cyber and keeps every feature. This design says what each name becomes, what keeps the old name and why, and in what order an existing install moves, so that nothing that works on 0.9.0 stops working on the way.

**The binary's own name does not change in 1.0.** A fresh-context review of the first draft found that moving every hook to a binary named `cyber` can't be made safe in two days:

*   Codex drops trust in any hook whose command changes, so its hooks and its guard go silently off. Headless `codex exec` never asks, so it never runs them again.
*   The way back could leave a guard that fails closed pointing at a deleted binary.
*   Allow-lists that name `hippo` would stop matching what agents are told to run.

So the rename comes in two phases:

*   **Phase 1, in 1.0: the name.** The product, the docs, the app and every message a person reads say Cyber. `cyber` is a command: a link, installed beside the real `hippo` binary, so either name runs the same program. `CYBER_HOME` is read, and a new install's home is `~/.cyber`. Every detector knows both names. **No agent's settings file changes,** no hook, guard or MCP entry is rewritten, and text meant for agents keeps saying `hippo`.
*   **Phase 2, in 1.x: the binary.** The real file becomes `cyber`, `hippo` becomes the link, and the crates are renamed. Entries are moved to `cyber` by an explicit command, Codex's only with a trust step. MCP's new names are a flag in the client's entry. Phase 2 is designed here so phase 1 doesn't block it, and it gets its own review.

What changes for a person in 1.0:

*   **They can type `cyber`.** `hippo` keeps working, and nothing they or their agents already run changes.
*   **The home doesn't move.** An existing, set-up `~/.hippo` is used where it is. A new install gets `~/.cyber`. `CYBER_HOME` is read first; `HIPPO_HOME` still works.
*   **Old transcripts still count,** and the counts of past sessions don't change.
*   **Files keep their format.** `HIPPO_V1`, the workspace's `.hippo/` folder and every other file contract keep their names.

## The problem

The name "hippo" is more than a brand. It is written into places that other programs and other people's files depend on:

1.  **Agents' settings name the binary by absolute path.**
    *   `hippo hooks install --all` writes `/path/to/hippo hook session-start` (and `prompt`, `session-end`) into every Claude Code profile, Codex's `hooks.json`, Gemini CLI's settings and Cursor's `hooks.json`.
    *   The guard writes `/path/to/hippo guard check --agent …` as a pre-tool hook. With `[guard] fail = "closed"`, Claude Code's `onFailure: "block"` and Cursor's `failClosed` refuse every `Bash`, `Read`, `Write`, `Edit`, `WebFetch` and MCP call while that file is missing (`crates/hippo-core/src/hooks.rs:950-990`).
    *   The Claude Code, OpenCode and dsh plugins run the path in `$HIPPO_HOME/bin-path`, then look for `hippo` on `PATH`. launchd jobs name the binary too.
2.  **Agents keep their own record of a hook's command.**
    *   Claude Code reads hook commands when a session starts and uses them until it ends, so a running session keeps calling the old path.
    *   Codex keeps a hash of each hook it trusts, under `[hooks.state."<file>:<event>:<group>:<handler>"]` in its `config.toml`. A hook whose declaration changed is listed for review at the next interactive start. `codex exec` runs only trusted hooks ([codex-hooks.md](codex-hooks.md), Trust; `crates/hippo/src/cmd/hooks.rs:694`).
    *   So rewriting an entry is not free, even when the new command works.
3.  **People's permission rules name the command.** Claude Code's allow rules such as `Bash(hippo ask:*)`, Codex's command prefix rules, and MCP rules such as `mcp__hippo__hippo_ask` decide what runs without a prompt. If agents are told to run `cyber …` or offered `cyber_*` tools, interactive runs prompt and headless runs (`claude -p`, `codex exec`) refuse.
4.  **The code recognises its own work by the name.**
    *   Entries are found with `c.contains("hippo")` (`hooks.rs:823-827`). Start blocks are found by a hook whose program is `hippo` (`xray.rs:140, 175-181`). Its own searches by `hippo ask|recall|context` and the plugins' `hippo_ask` (`ask.rs:250-251`, `xray/searches.rs:324-360`). Notes checks by `hippo lint` (`xray/claims.rs:560`).
    *   Agents trying to switch it off are caught by a program named `hippo` (the guard's self-protection, `guard/check.rs:625-650`; incidents after the fact, `incidents/guard.rs:886-910`).
    *   A `cyber` command that these don't know would let an agent run `cyber hooks uninstall` unnoticed.
5.  **The home is found by name.** `$HIPPO_HOME`, else `~/.hippo`, in five places:
    *   the engine (`config.rs:27-32`);
    *   the hook (`cmd/hook.rs:396-402`);
    *   the Claude Code plugin's shell hook (`plugin/hooks/hooks.json`);
    *   the OpenCode and dsh plugins (`src/hippo.ts`, `src/guard.ts`);
    *   `install.sh` (line 33 and after).
6.  **Files on disk carry the name as a format.** Every record says `"protocol": "HIPPO_V1"`, and a reader refuses anything else (`error.rs:74`). Workspaces keep `.hippo/hippo.toml`, committed to people's repositories and read by teammates' binaries.

## Terms

| Term | Meaning |
|---|---|
| **Entry** | One hook or MCP server that hippo wrote into an agent's own settings file. |
| **The real binary** | The file that is the program: `hippo` in phase 1, `cyber` in phase 2. |
| **The link** | The symbolic link beside the real binary, named for the other name and pointing at it: `cyber` in phase 1, `hippo` in phase 2. |
| **Set up** | A home folder that holds `config.toml` or `index.sqlite`. `hippo init`, `setup`, `start` and `ingest` write one of them; a hook run writes neither (it stops at "no config", `cmd/hook.rs:8-12`). |
| **Detector** | Code that recognises hippo's own hooks, tool calls, output or files, in settings files or in transcripts. |
| **Agent-facing text** | What hippo prints into an agent's context: start blocks, the prompt hook's lines, chip lines, the guard's refusals, and MCP tool output. |
| **Repoint** | Rewrite an entry's command to name another path. |

## Goals

1.  **The rename adds no gap.** Upgrading from 0.9.0 to 1.0, by each channel's documented steps, changes no byte of any agent's settings file. So no session loses its start block and no call is refused that 0.9.0 allowed, with the guard set to fail closed. Each channel's own replace of the binary is unchanged (atomic in `install.sh`, `brew`'s own unlink and link). Measure: the [upgrade tests](#tests-that-prove-old-installs-keep-working).
2.  **Both names, one program.** Every command gives the same result under either name. Measure: CLI tests run through the link.
3.  **Old transcripts match forever, with the same counts.** Every detector accepts both names. Counts for sessions recorded before the rename are the same before and after. Measure: a fixture per detector under each name, a counts fixture, and a source check.
4.  **One home rule, everywhere.** The engine, the hook, the three plugins and `install.sh` pick the same home in every case. Measure: one table of cases, run by the Rust, TypeScript and shell tests.
5.  **A way back.** A person can return to 0.9.0 with their home as it was, without a moment where an entry names a missing file. Measure: the rollback test.
6.  **Phase 1 fits two days.** Five small pull requests, none of which changes an agent's settings.

## Non-Goals

*   **Moving a home.** 1.x's `home-merge.md` decides whether an existing `~/.hippo` moves to `~/.cyber` ([decision 16](hippo-1.0.md#revision-record)).
*   **Renaming a file format.** See [The file contract](#the-file-contract).
*   **Renaming the plugins' install ids,** the MCP server's key or its tools in 1.0.
*   **Renaming the real binary, the crates or the release archive in 1.0.** They are [phase 2](#phase-2-in-1x-the-binary).
*   **Publishing to crates.io** ([Crates](#crates)).
*   **Removing the old names.** `hippo` and `HIPPO_HOME` stay through 1.x; removal is no earlier than 2.0, announced the release before.
*   **Windows**, which hippo doesn't support.

## Open Questions

*   **Can setup-e2e trust Codex hooks without the bypass flag?** Codex records trust only through its interactive review or `/hooks`. The upgrade test needs a trusted 0.9.0 state to prove the trust survives. R3 tries driving the review over a pseudo-terminal. If that can't be made reliable, the Codex case proves only that `hooks.json` and the `[hooks.state]` table are byte-identical across the upgrade, and the pull request says the live Codex run isn't covered.
*   **Does `raw.githubusercontent.com` redirect after the repository is renamed?** 1.0 doesn't depend on the answer: it ships with the old URLs ([Repository](#the-repository-and-its-urls)). Phase 2's docs change the URLs only after it is checked.

--------------------------------------------------------------------------------

## Phase 1, in 1.0: the name

### What changes, in one table

| Thing | 0.9.0 | 1.0 |
|---|---|---|
| The real binary | `hippo` | `hippo`, unchanged |
| `cyber` | none | a link to `hippo`, in every channel ([The link](#the-link)) |
| Agents' settings: hooks, guard, MCP, plugins enabled | name `hippo` | unchanged, byte for byte |
| The home | `$HIPPO_HOME`, else `~/.hippo` | [The home](#the-home) |
| Detectors | `hippo` | both names, for good ([Transcript matching](#transcript-matching)) |
| What a person reads | hippo | Cyber: docs, README, app, and the CLI's output when run as `cyber` ([Text](#text)) |
| Agent-facing text | `hippo` | `hippo`, through 1.x |
| Release archive, formula | `hippo-<v>-<target>.tar.gz`, `hippo.rb` | same names, now holding the `cyber` link |
| `install.sh` variables | `HIPPO_*` | `CYBER_*` first, `HIPPO_*` still read |
| Crates | `hippo-*` | same names; every crate gets `publish = false` |
| Repository URLs in docs and code | `VanitasCaesar1/hippo` | unchanged ([Repository](#the-repository-and-its-urls)) |
| `HIPPO_V1`, `.hippo/`, `hippo.toml` and the rest of [the file contract](#the-file-contract) | | unchanged |

### The link

**`cyber` is a symbolic link to the real `hippo`, made beside it in every channel that can make one.**

| Channel | How |
|---|---|
| `install.sh` | Writes `hippo` as today, by one rename (`install.sh:149`). Then makes the link by one rename: `ln -s hippo .cyber.new.$$ && mv -f .cyber.new.$$ cyber`. |
| Release archive | Holds `hippo` and the link; `tar` keeps links. |
| Homebrew (`hippo.rb`) | `bin.install "hippo"` as today, plus `bin.install_symlink "hippo" => "cyber"`. `brew upgrade` links both from the new keg together. |
| Cargo | Can't make a link. `cargo install` replaces `hippo` as today; a person who wants `cyber` runs `ln -s hippo ~/.cargo/bin/cyber`. |
| By hand from the archive | [The same two renames as `install.sh`](#by-hand-from-the-archive). Never `cp`: it would copy the binary in place of the link. |

**The order closes the guard's gap.** In every channel, `cyber` appears only together with, or after, a 1.0 `hippo` whose guard already treats `cyber …` as `hippo …` (R1). There is no moment when `cyber` exists and a 0.9.0 guard is the one checking calls.

The one way to get that moment is two installs in two places: a 1.0 `cyber` on `PATH` while the hooks still name an older `hippo` elsewhere. Two things catch it:

*   `install.sh` checks the `binary` recorded in the home's `install.json` and in `bin-path`. When either names a file outside the folder it is installing into, it installs into that file's folder instead, unless `CYBER_INSTALL_DIR` or `HIPPO_INSTALL_DIR` says otherwise. That also keeps an old custom install folder in use.
*   `doctor` already shows hooks that name another binary than the running one; it now names the `cyber` beside it too.

**Why `cyber` is the link in 1.0, and not the real binary,** is the review summed up in the [Overview](#overview): every entry keeps naming a file that is the real program, so nothing in any agent changes.

**Finding the stable path to write into hooks** is unchanged: `hooks::linked_binary_for` (`hooks/all.rs:118-131`) still looks for `hippo`. A 1.0 `hooks install` writes the same commands 0.9.0 wrote.

### Text

*   **What a person reads says Cyber:** the docs site, the README, the app, the plugins' descriptions.
*   **The CLI's own messages use the name it was run under.**
    *   Run as `cyber doctor`, its rows say `cyber …`. Run as `hippo doctor`, they say `hippo …`. Commands it suggests (`run cyber hooks install …`) use the same name, so a person copies what they typed.
    *   One function, `names::invoked()`, gives the name: the file name of the program's first argument if it is `cyber`, else `hippo`.
*   **Agent-facing text always says `hippo` through 1.x,** whatever the name. That covers start blocks, the prompt hook, chip lines (`hippo chip: …`), the guard's refusals and the commands they suggest, MCP tool output, and the plugins' skills.
    *   **Why.** People's Bash allow rules and Codex's prefix rules name `hippo`. An agent told to run `cyber ask` would be prompted, or refused when headless.
    *   **When it changes.** Phase 2 decides that, with a way to update allow-lists ([Phase 2, Text](#text-and-allow-lists)).

### Transcript matching

Every detector reads one module, `hippo_core::names`, which holds both names. No detector compares with a quoted name again.

| Detector | Where (`crates/hippo-core/src/`) | Old name | New name accepted in 1.0 |
|---|---|---|---|
| Our hook entries in settings | `hooks.rs:823-827` (`is_hippo`), `:125`, `:970` | `hippo`, `hippo-<sub>`, `hippo-guard` | a command naming `cyber`; `cyber-<sub>`, `cyber-guard` |
| Start blocks in Claude Code transcripts | `xray.rs:140`, `:175-181` | a `hook_success` line naming a program `hippo` | program `cyber` |
| Our own searches | `ask.rs:250-251` (`HIPPO_CALL`), `xray/searches.rs:324-360` | `hippo ask\|recall\|context` in a shell call; a bare tool `hippo_ask` | `cyber ask\|recall\|context`; a bare `cyber_ask`. See [Counts](#counts-across-the-rename). |
| Notes checks | `xray/claims.rs:560` | `hippo lint` | `cyber lint` |
| The guard's self-protection | `guard/check.rs:625-650` | `hippo accept`, `guard accept\|allow\|uninstall`, `hooks uninstall`, `lessons share`, `lessons sources --on`, `config set\|unset\|add\|remove <security key>` | the same under `cyber` |
| The guard's protected paths | `guard/check.rs:566-575` | the hook's home and `~/.hippo` | `~/.cyber` too |
| The project's installer and clone origin, which the guard doesn't flag | `incidents/guard.rs:35`, `:45` | `raw.githubusercontent.com/VanitasCaesar1/hippo/`, `github.com/VanitasCaesar1/hippo` | the same under `cyber`, ready for the repository rename; the old ones stay |
| Incidents after the fact | `incidents/guard.rs:886-910` | text naming `hippo`, program `hippo`, `~/.hippo` state paths | `cyber`, `~/.cyber` |
| The MCP entry in a client's config | `doctor/security.rs:100` | key `hippo` | key `cyber` (written only in phase 2, read from 1.0) |
| The plugin's hook, to avoid a second block | `hooks.rs:654-659` | `enabledPlugins["hippo@hippo"]` | unchanged: the id stays ([The file contract](#the-file-contract)) |
| Chips asked for (chips.md PR 6, when it lands) | `index.rs`'s `chip_asks` | program `hippo`, tool `hippo_chip`, output `hippo chip: ` | `cyber`, `cyber_chip`, `cyber chip: ` |
| Printed text read back (the app's open pull requests read lines such as "hippo has not read") | the app's `hippo-view` code | the `hippo` form | the `cyber` form too; the app's PRs use `names` |

**For good, not for a release.** Transcripts written before the rename never change, and the reports and the Scorecard compare across it. So the old name stays in `names` permanently, unlike the link and `HIPPO_HOME`.

#### Counts across the rename

The new name gets exactly the shapes the old one has today, and no more:

*   A shell call of `cyber ask|recall|context` counts as `hippo …` does.
*   A bare plugin tool `cyber_ask` counts as `hippo_ask` does.
*   **An MCP call isn't counted under either name.** Today `HIPPO_CALL`'s `\bhippo…_ask\b` doesn't match `mcp__hippo__hippo_ask`, because there is no word boundary after `__`, and `tool_search` matches only a bare `hippo_ask`.
    *   Counting MCP calls would change the counts of past sessions, so it isn't part of the rename.
    *   If it is wanted, it is its own change, with its own note in the reports.

**Fixture:** `fixtures/rename/counts/` holds a synthetic pre-rename session with each kind of call, including `mcp__hippo__hippo_ask`. R1's test asserts the search, context and claim counts for it are the same numbers before and after R1. A second session with the `cyber` forms gets the same counts as its `hippo` twin.

**Kept in one place.** A test, `names_in_one_place`, reads every `.rs` file under `crates/*/src`, skipping test modules and `names.rs`. It fails on any of these forms, for either name:

*   comparisons and match arms: `== "hippo"`, `Some("hippo")`, `Some(&"hippo")`, `"hippo" =>`, `"hippo" if`;
*   string tests: `contains("hippo`, `starts_with("hippo`, `ends_with("hippo`;
*   tool-name literals: `"hippo_`;
*   regex literals that contain `\bhippo` or `hippo(`.

A new detector then can't forget the other name. Printed messages (`format!("hippo: …")`) aren't comparisons and aren't flagged; [Text](#text) moves them onto `names::invoked()`.

### The home

**The rule**, the same in every place that finds the home:

1.  `CYBER_HOME`, if set and not empty.
2.  Otherwise `HIPPO_HOME`, if set and not empty.
3.  Otherwise `~/.cyber`, if it is [set up](#terms).
4.  Otherwise `~/.hippo`, if it is set up.
5.  Otherwise `~/.cyber`.

**Why `~/.cyber` is checked first.** The first draft checked `~/.hippo` first, and the review showed how that goes wrong:

*   A new install sets up `~/.cyber`. Then something old sets up `~/.hippo`: a leftover 0.9.0 launchd ingest, a cron line, an old formula reinstalled from a tap.
*   Every 1.0 process would then move to that near-empty home, and the person's memory would seem to vanish.

With `~/.cyber` first:

*   **New installs** stay on `~/.cyber`, whatever an old binary does later.
*   **Upgrades are just as safe.** 1.0 never sets up `~/.cyber` while `~/.hippo` is the home, because every 1.0 write goes to the home the rule chose. So an upgrader's set-up `~/.hippo` stays chosen.
*   **Hand-made folders count for nothing.** A person following 1.0's docs who makes `~/.cyber/chips` doesn't move, because a folder isn't "set up" until it holds `config.toml` or `index.sqlite`.
*   **The 1.x home merge fits.** It produces exactly a set-up `~/.cyber`.

**The cases that remain, each shown by `doctor`:**

*   **Both folders set up.** `~/.cyber` is used. A warning names `~/.hippo` and what it holds, and gives the ways out:
    *   set `CYBER_HOME=~/.hippo` to go back to it;
    *   or move what's needed, until 1.x's merge joins them.
*   **One folder used, the other not empty.** For example, a hand-made `~/.cyber/chips` on an upgrader's machine. A warning names the unused folder and says chips there are not read.
*   **`CYBER_HOME` and `HIPPO_HOME` both set, and different.** `CYBER_HOME` wins, and a warning names both.
    *   This also covers an old project hook pinned with `HIPPO_HOME=…` in front of its command (`hooks/copies.rs:496-515` reads such prefixes) when the agent's environment exports `CYBER_HOME`.
    *   `doctor`'s project-copies rows mark each pinned copy that the exported `CYBER_HOME` overrides.
    *   1.0 never writes a pinned prefix, and nobody has `CYBER_HOME` set until they choose to, so this case needs that choice.
*   **Hooks print nothing about any of this,** since their output goes into the session.

**Why not a marker file** recording the chosen home: every resolver would have to read and trust one more file, including the plugins' shell hook, and a copied or restored home would carry a stale one. Two `stat` calls give the same answer from what the home already holds.

**Where the rule lives:**

*   **Rust:** one function, `names::home(cyber_home, hippo_home, user_home)`, called by `config::home()` and by the hook's `hippo_home(dirs)`.
*   **The plugins:** the same rule in `hippo.ts` and `guard.ts` (OpenCode and dsh, including the guard's fail mode from `guard/compiled.json`), and in the Claude Code plugin's shell hook.
*   **`install.sh`.**
*   **Tests:** all of them run against one table, `fixtures/rename/home-rule.json`. It covers both variables, either one, and neither; each folder absent, empty, holding only `chips/`, or set up; and both set up.

**The cost:** up to four `stat` calls per process when neither variable is set, well inside the hook's budget.

**The hooks' "this home is not the default" warning** (`hooks/all.rs:87-89`, `cmd/hooks.rs:656`) compares with the rule's result instead of `~/.hippo`. `cmd/schedule.rs:432` records `CYBER_HOME` in a launchd plist as it records `HIPPO_HOME`.

### Environment variables

| Variable | 1.0 | The old name |
|---|---|---|
| `CYBER_HOME` | Read first | `HIPPO_HOME`, read second, through 1.x |
| `CYBER_INSTALL_DIR`, `CYBER_VERSION`, `CYBER_BASE_URL`, `CYBER_INSTALL_OS`, `CYBER_INSTALL_ARCH` (`install.sh`) | Read first | the `HIPPO_*` forms, read second |
| `HIPPO_BASE_URL` read by the binary for the app's download (in the app's open pull requests) | `CYBER_BASE_URL` first | `HIPPO_BASE_URL` second |
| `CYBER_CHIP` (the launcher's variable, `scorecard.md`, in review in [#227](https://github.com/VanitasCaesar1/hippo/pull/227)) | New | None: no release shipped `HIPPO_CHIP`, so it gets no fallback. scorecard.md's PR 2 is amended to match. |
| `HIPPO_RUNNER` (`model.rs:489`: set on every model run hippo starts, so its hooks stand aside) | **Kept**, read and written under this name through 1.x | It passes between processes that may be different versions, so a 0.9.0 parent and a 1.0 hook must agree. Phase 2 sets both and reads either. |
| Set only by tests, demos and scripts: `HIPPO_BIN`, `HIPPO_DEMO_WS`, `HIPPO_DIST_DIR`, `HIPPO_GUARD_EVAL_HOME`, `HIPPO_STUB_*`, `HIPPO_TEST_*`, `HIPPO_TRIAL_*`, the state-database override in `rollup/t3.rs:15`, the app's download timeouts | Unchanged in 1.0 | Renamed with the crates in phase 2, with no fallback: people don't set them |

### MCP

**Unchanged in 1.0.**

*   The server keeps the key `hippo` in every client, its tools stay `hippo_*`, and `mcp install` writes what it writes today.
*   A `cyber mcp` started by hand serves the same `hippo_*` tools: tool names don't follow the invoked name.
*   Phase 2 adds the new names as [an explicit flag](#mcp-names).

### Plugins

**What changes in 1.0:**

*   **The Claude Code plugin's shell hook** (`plugin/hooks/hooks.json`) finds the home by [the rule](#the-home). It runs the path in that home's `bin-path`, and otherwise looks for `hippo`, then `cyber`, on `PATH` and in `~/.local/bin` and `~/.cargo/bin`.
*   **The OpenCode and dsh plugins** (`src/hippo.ts`, `src/guard.ts`): `resolveCommand` and the home follow the same rule, and `lib/*.js` is rebuilt.
*   **Descriptions and display names** say Cyber, in the marketplaces and each `plugin.json`.

**What stays through 1.x:**

*   each plugin's install id (`hippo@hippo` in the Claude Code and Codex marketplaces; the packages `opencode-plugin-hippo` and `dsh-plugin-hippo`);
*   so their slash commands (`/hippo:setup`, `/hippo:ask`, `/hippo:day`), the Codex skill `$hippo`, and the OpenCode and dsh tools (`hippo_ask`, `hippo_day`, `hippo_chip`);
*   the skills' `allowed-tools: Bash(hippo *)`, and the `hippo` commands the skills tell an agent to run (agent-facing text).

**Old plugin versions,** which people pin to a release, keep working on an upgraded install: the home is `~/.hippo` and `hippo` is the real binary. On a new install whose home is `~/.cyber`:

*   an old plugin finds no `~/.hippo/bin-path` and runs `hippo` from `PATH`, which works;
*   but its guard finds no fail mode in `~/.hippo` and fails open.

Updating the pin fixes it, and `doctor` names a plugin older than 1.0.

### The repository and its URLs

**1.0 ships with the old URLs.** Every URL in 1.0's code, `install.sh`, formula, plugins and docs still names `github.com/VanitasCaesar1/hippo`.

*   GitHub redirects them once the maintainer renames the repository, whenever that is: its web pages, git URLs and release downloads.
*   So the repository rename doesn't gate 1.0 or any of its pull requests, and it isn't on the cut list.
*   The guard and the installer already accept both URLs ([Transcript matching](#transcript-matching)).
*   **Correction to the 1.0 plan's first revision:** it said GitHub redirects "both ways meanwhile". That is false. A name that doesn't exist yet redirects nowhere, so nothing may name the new URL before the rename.

**After the rename:**

*   **The docs site** moves from `vanitascaesar1.github.io/hippo/` to `vanitascaesar1.github.io/cyber/`, and GitHub Pages doesn't redirect it. A docs pull request after the rename updates the links that point at the site, and the README names the new address.
*   **No new repository named `hippo` is ever made under the account.** It would end the redirect, and old plugin pins and install commands would reach it.
*   **Phase 2's docs switch to the new URLs** only after a check that `raw.githubusercontent.com` redirects too ([Open Questions](#open-questions)).

### Crates

Every crate gets `publish = false` in 1.0; today `hippo`, `hippo-core` and `hippo-view` lack it. Cyber is installed from its releases, Homebrew or a git URL.

**Renaming the crates is phase 2.**

*   The CLI package can only be renamed together with its binary: Cargo refuses to install a package `cyber` whose binary `hippo` belongs to the installed package `hippo`.
*   The sweep of the library crates touches every file, and would conflict with every open pull request in the two days.
*   Nothing a person sees depends on it.

**If the project ever publishes,** `cybermem` is the name to check first: `cyber` is taken on crates.io.

`main` has no other crate. The `hippo-feed` service named in older branches was removed before 0.9.0, and `crates/hippo/tests/docs_current.rs` lists it among removed names.

### The file contract

`AGENTS.md` makes files the contract. These keep the old name through both phases, each for a reason that outlives the brand:

| Name | Where | Why it stays |
|---|---|---|
| `HIPPO_V1` | `protocol` in every record, receipt, report, pack manifest and the registry index | It is format 1's version stamp, not a brand. Every reader refuses another value (`error.rs:74`), so a new stamp would make 0.9.0 refuse everything 1.0 writes, breaking [rollback](#rollback) and teammates on older versions. A format 2, if one comes, can take a new stamp. |
| `.hippo/` and `hippo.toml` | Each workspace, committed to the person's repository | Teammates on older versions read them from git. A change needs a workspace-format design; 1.x's `one-memory.md` already makes workspaces optional. |
| `min_hippo_version`, `hippo_version` | Workspace settings and record fields | Keys in the files above. |
| `hippo:lesson` | Markers on kept bullets in notes | In the person's notes and in git. |
| `hippo-guard` | Fenced blocks of guard rules in notes (`guard.rs:270-283`) | In the person's notes and in git. A later release may also accept `cyber-guard` blocks; it never stops reading the old ones. |
| The repository's URL in the registry | `repo` in `registry/registry.toml` and each pack entry, and in the `origin.json` of every pack a person installed | Pins and reviews match a pack by its GitHub `repo_id`, which a rename keeps, and GitHub redirects the old URL for `git`. Changing the entries is a registry change, so it waits for its own reviewed pull request. |
| `dev.hippo.*` | launchd labels (`cmd/schedule.rs:27-30`) | Renaming a label means booting a job out and in; done once, with 1.x's home move if it happens. |
| The plugins' install ids, the MCP key `hippo` and the `hippo_*` tools | Marketplaces, agents' and clients' settings | [Plugins](#plugins), [MCP](#mcp). |
| `HIPPO_RUNNER` | Between processes | [Environment variables](#environment-variables). |

A format designed after the rename may take the new name; that is its own design's choice. The 1.0 design's memory items are written as `hippo-memory/1`.

### Upgrade path

**From 0.9.0 to 1.0, a person upgrades the way they always have.** No step touches an agent's settings, so there is nothing to repoint, trust again or undo.

#### With the install script

`curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/hippo/main/install.sh | sh`

It replaces `hippo` in one rename, then makes the `cyber` link in another. It installs into the folder of the binary in `install.json` when that differs from the default. It writes `install.json` and `bin-path` in the home [the rule](#the-home) finds, which is `~/.hippo` for an existing install, and reloads the launchd jobs that run `hippo` (`install.sh:187`).

#### Homebrew

There is no official tap; the README tells people to keep `hippo.rb` in a tap of their own ([README](../../README.md)).

1.  Put 1.0's `hippo.rb` into the tap, as for any release.
2.  Run `brew upgrade $USER/local/hippo`. It links `bin/hippo` and `bin/cyber` from the new keg.

`brew upgrade` swaps the link to `bin/hippo` as it does for every release. The rename adds nothing to that.

#### Cargo

1.  `cargo install --locked --git https://github.com/VanitasCaesar1/hippo hippo`, or `cargo install --locked --path crates/hippo` from a checkout, as today.
2.  Optionally, `ln -s hippo ~/.cargo/bin/cyber`. Make the link only after step 1, so `cyber` never points at a 0.9.0 binary.

The maintainer's own machine is installed this way, so their upgrade on 12 December runs these steps on real hooks ([plan-1.0.md](../plan-1.0.md#what-gates-the-tag)).

#### By hand from the archive

The archive holds `hippo` and the `cyber` link. With `dir` set to the folder the old `hippo` is in:

```sh
tar -xzf hippo-1.0.0-<target>.tar.gz -C /tmp/cyber-1.0
mv -f /tmp/cyber-1.0/hippo "$dir/.hippo.new.$$" && mv -f "$dir/.hippo.new.$$" "$dir/hippo"
ln -s hippo "$dir/.cyber.new.$$" && mv -f "$dir/.cyber.new.$$" "$dir/cyber"
```

Never `cp` the binary onto the old one. That writes the running file in place, and on Apple Silicon macOS kills a signed binary that was changed in place, which a guard failing closed turns into refused calls. `cp` of the link would also copy the binary in its place.

#### After any channel

`cyber doctor` (or `hippo doctor`) shows the home and why the rule chose it, and any warning from [The home](#the-home).

### Rollback

Back to 0.9.0. No entry names `cyber` in phase 1, so the way back is the binary, the link and, on a new install, the home. No hook, guard or MCP command runs, so none needs `--yes`, and running sessions, which captured commands naming `hippo`, keep working.

1.  **Check nothing names `cyber`.** `hippo doctor` shows a row listing every entry, plist, MCP entry and plugin `bin-path` that names `cyber`. 1.0 writes none, so the list is empty unless the person wrote one by hand. Change any listed back to `hippo` first.
2.  **Remove the link, then the binary's new version, in that order,** so `cyber` never points at 0.9.0:
    *   **with the script:** `curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/hippo/main/install.sh | CYBER_VERSION=0.9.0 sh`. 1.0's script, given a version before 1.0, first removes a `cyber` link that points at `hippo` in the install folder, then replaces `hippo` by one rename.
    *   **with Homebrew:** put 0.9.0's `hippo.rb` back in the tap, then `brew reinstall $USER/local/hippo`. The old keg has no `cyber`, so Homebrew removes the link.
    *   **with Cargo:** `rm -f ~/.cargo/bin/cyber`, then `cargo install --locked --git https://github.com/VanitasCaesar1/hippo --tag v0.9.0 hippo`.
3.  **A home that 1.0 created at `~/.cyber`:** `ln -s .cyber ~/.hippo`, so 0.9.0 finds it at its own default.
    *   1.0's rule still picks the same folder through either name, so going forward again needs no change.
    *   An upgraded install's home was `~/.hippo` throughout, and needs nothing.

**The home** is as 0.9.0 left it, plus files 0.9.0 ignores (chips' state, the Scorecard's key).

### Rollout

Five pull requests in 1.0, one change each. Every one passes `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo deny check` and `gitleaks`. Those that touch a plugin also pass its `npm test` with `lib/*.js` rebuilt. [plan-1.0.md](../plan-1.0.md#merge-order) places them among the other 1.0 pull requests.

| # | Pull request | Waits for | A person sees |
|---|---|---|---|
| R1 | `core: one list of hippo's names, read by every detector` | this design | nothing |
| R2 | `core: CYBER_HOME, and a new install's home is ~/.cyber` | R1 | a new install's home; `doctor`'s home rows |
| R5 | `plugins: find the home by the rule, and say Cyber` | R2 | plugin descriptions |
| R3 | `release: a cyber link beside hippo in every channel` | R1, R2 | the `cyber` command |
| R6 | `cli, docs: say Cyber` | R3, chips' and the Scorecard's 1.0 pull requests | the new name in the docs and app, and in CLI output run as `cyber` |

#### R1: `core: one list of hippo's names, read by every detector`

| File | Change |
|---|---|
| `crates/hippo-core/src/names.rs` | New. Holds:<br>• `PROGRAMS = ["hippo", "cyber"]`;<br>• `is_program(base)`;<br>• `mentions_program(text)`;<br>• `tool_base(name)`, which strips a `cyber_` or `hippo_` prefix from a bare tool name only;<br>• `is_own_line(text)`, for printed lines read back;<br>• `HOME_DIRS`;<br>• `is_entry_name(name)`, for `hippo-<sub>`, `cyber-<sub>`, `hippo-guard`, `cyber-guard`;<br>• `invoked()`.<br>Unit tests. |
| `hooks.rs` | `is_hippo` becomes `is_ours` through `names`. What it writes is unchanged. |
| `xray.rs`, `xray/searches.rs`, `xray/claims.rs`, `ask.rs` | Through `names`, with [the same shapes](#counts-across-the-rename). |
| `guard/check.rs`, `incidents/guard.rs` | Through `names`:<br>• program and state-path checks;<br>• `~/.cyber` among the protected homes;<br>• the installer URL and clone origin under both repository names. |
| `doctor/security.rs` | The MCP key, either name. |
| `index.rs` | `chip_asks` through `names`, once chips.md's PR 6 has merged; otherwise PR 6 does it. |
| `fixtures/rename/` | New, synthetic only. Claude Code transcript lines with start-block hooks under each name, shell calls, `mcp__hippo__hippo_ask`, the plugins' tool calls, chip asks, printed lines, and the counts sessions. No real session. |
| `crates/hippo-core/tests/names_in_one_place.rs` | New: [the source check](#transcript-matching). |
| Each detector's tests | One case per name, from the fixtures. A Bash call of `cyber hooks uninstall`, `cyber guard uninstall --yes` or `cyber config set guard.fail open` is refused by the self-protection as the `hippo` form is. |

#### R2: `core: CYBER_HOME, and a new install's home is ~/.cyber`

| File | Change |
|---|---|
| `names.rs` | `home(cyber_home, hippo_home, user_home)`, [the rule](#the-home). |
| `config.rs`, `crates/hippo/src/cmd/hook.rs` | `config::home()` and `hippo_home(dirs)` call it. |
| `hooks/all.rs`, `crates/hippo/src/cmd/hooks.rs` | The non-default-home warning compares with the rule's result. |
| `crates/hippo/src/cmd/schedule.rs` | Records `CYBER_HOME` too. |
| `doctor.rs`, `hooks/copies.rs` | The home row says which rule chose it. Warnings for:<br>• both folders set up;<br>• an unused folder that isn't empty;<br>• both variables set and different;<br>• pinned copies that an exported `CYBER_HOME` overrides.<br>Also a row listing anything that names `cyber` ([Rollback](#rollback), step 1). |
| `install.sh` | Its `home=` follows the rule. |
| `fixtures/rename/home-rule.json` | New: the table. |
| Tests | The table. A hook run on an empty home creates neither `config.toml` nor `index.sqlite`. A 0.9.0-style ingest that sets up `~/.hippo` after `~/.cyber` is set up leaves the rule on `~/.cyber`. |

#### R5: `plugins: find the home by the rule, and say Cyber`

| File | Change |
|---|---|
| `plugin/hooks/hooks.json` | The rule in shell; `hippo`, then `cyber`. |
| `plugins/opencode/src/hippo.ts`, `guard.ts`; `plugins/dsh/src/hippo.ts`, `guard.ts` | `resolveCommand` and the home rule. |
| `plugins/*/lib/*.js`, `package.json` | Rebuilt; versions to 1.0.0, as `release.sh` checks. |
| `plugin/.claude-plugin/plugin.json`, `.claude-plugin/marketplace.json`, `plugins/codex/.codex-plugin/plugin.json`, `.agents/plugins/marketplace.json` | Descriptions and display names say Cyber. Ids, commands, skills and tool names are unchanged. |
| `plugins/*/test/*.test.ts`, and the Rust test that runs the shell hook | The home table from `fixtures/rename/home-rule.json`, in TypeScript and through `sh`. |

#### R3: `release: a cyber link beside hippo in every channel`

| File | Change |
|---|---|
| `install.sh` | Reads the `CYBER_*` variables, then `HIPPO_*`. Makes the link after the binary, by rename. Reuses the folder of `install.json`'s binary. Given a version before 1.0, removes a `cyber` link first. |
| `scripts/release.sh` | The archive holds the link. |
| `packaging/homebrew/hippo.rb.in` | Adds `bin.install_symlink "hippo" => "cyber"`. |
| `.github/workflows/release.yml` | Checks the link survives packing. |
| `crates/hippo/tests/cli.rs` | Runs every subcommand's `--help` through a `cyber` link: same exit and output, but for the name. |
| `scripts/setup-e2e/run.sh` | The upgrade and rollback cases ([below](#tests-that-prove-old-installs-keep-working)). |

#### R6: `cli, docs: say Cyber`

*   **The binary:** messages through `names::invoked()`. Agent-facing text keeps `hippo`, and a test asserts a start block, a refusal and a chip line say `hippo` when run as `cyber`.
*   **The docs:**
    *   `README.md` and `docs/site/`: the book's title and every page, saying once near the top that hippo was renamed Cyber, and that the `hippo` command and its files keep working.
    *   `docs/is-it-safe.md`, `docs/mcp.md`, `CONTRIBUTING.md`, the plugins' READMEs, `docs/eval/installs.md`, the CHANGELOG.
    *   `AGENTS.md`: a line saying which names stay, pointing here.
    *   URLs are unchanged ([Repository](#the-repository-and-its-urls)), and design documents keep their words (`docs_current.rs` skips `docs/designs/`).
*   **Crates:** `publish = false` in every crate.

### Tests that prove old installs keep working

Each test can fail. Where a case can't be exercised, it says so.

1.  **Settings don't change (R1, R3).** A scratch home holds 0.9.0-shaped entries for every agent:
    *   two Claude Code profiles;
    *   Codex's `hooks.json`, and a `config.toml` with a `[hooks.state]` table;
    *   Gemini CLI;
    *   Cursor with `failClosed`;
    *   the guard's entries, written by the 0.9.0 binary with `guard install --agent … --yes`;
    *   a project copy pinned with `HIPPO_HOME=`.

    The test then runs 1.0's `install.sh` from a local archive, then `hooks install --all` and `guard install --agent … --yes` for each agent. Every one of those files must be byte-identical to before. A deliberate repoint in a copy of the home makes the comparison fail, which proves the check works.
2.  **Live upgrade, in setup-e2e (R3).** A scratch `HOME`, with the real Claude Code and Codex CLIs:
    *   **Setup:** install the 0.9.0 release archive; run `hippo setup --yes`, then `hippo guard install --agent claude-code --yes` with `[guard] fail = "closed"`.
    *   **A control that can fail:** in a throwaway copy of the home, with the binary moved away, a Claude Code `Bash` call is refused. This proves the guard is live.
    *   **The upgrade:** run 1.0's `install.sh` while a loop runs `hippo --version` every 10 ms. The loop is a smoke check that the script never leaves the path missing; atomicity comes from the rename itself.
    *   **After it:**
        *   a session in each profile gets its start block, and its `Bash` call isn't refused;
        *   `cyber --version` and `hippo --version` agree;
        *   an agent's `cyber guard uninstall --yes` is refused.
    *   **Codex** runs without `--dangerously-bypass-hook-trust` for this case, after its hooks are trusted at 0.9.0 ([Open Questions](#open-questions)). Its start block must arrive after the upgrade. If trusting can't be scripted, the case runs with the bypass, test 1 covers Codex's files, and the pull request says the live run isn't covered.
    *   **Not covered live:** Gemini CLI and Cursor, whose CLIs CI doesn't have; test 1 covers their files.
3.  **Rollback, in setup-e2e (R3).** From the upgraded state, [the rollback steps](#rollback). 0.9.0 serves sessions; `cyber` is gone; settings files are byte-identical to before the upgrade.
4.  **One index, two versions.** `compat.yml` already runs 0.9.0 and the candidate on one home, in both directions.
5.  **Detectors and counts (R1).** A fixture under each name for each row of [Transcript matching](#transcript-matching); the counts fixture; `names_in_one_place`.
6.  **The home (R2, R5).** The table, in Rust, TypeScript and shell.
7.  **Homebrew (R3).** A `workflow_dispatch` job on a macOS runner: install 0.9.0's formula from a scratch tap, upgrade to the candidate's, check `bin/cyber` links to `bin/hippo`'s keg, then roll back.
8.  **Cargo, on a real machine.** The maintainer's own upgrade on 12 December, by [Cargo's steps](#cargo), is the last gate before the tag.

--------------------------------------------------------------------------------

## Phase 2, in 1.x: the binary

Designed here so phase 1 leaves room for it, and reviewed again before it is built. It needs phase 1 in place, and one release of `doctor` rows telling people what it will change.

### What it does

*   **The real binary becomes `cyber`, and `hippo` becomes the link,** by the same renames in each channel: the link replaces the old binary in one rename, right after `cyber` lands.
*   **The CLI package becomes `cyber`,** and the crates are renamed by a rerunnable script with an allow-list of names that stay. The release archive becomes `cyber-<v>-<target>.tar.gz`, and the formula `cyber.rb`.
*   **Cargo users** run `cargo install … cyber`, then `cargo uninstall hippo && ln -s cyber ~/.cargo/bin/hippo`. That second step is required, and `doctor` flags it until done: until then the hooks run a stale `hippo`.
*   **Hooks keep naming `hippo`,** and so keep working through the link. Moving them is a separate, explicit command, below.

### Moving entries to `cyber`

*   **`cyber hooks install --all --name cyber`** repoints Claude Code, Gemini CLI and Cursor entries, the guard's included, and only once `cyber` exists and resolves to the running binary.
    *   **It keeps leading assignments.** It rewrites a `HIPPO_HOME=` prefix to `CYBER_HOME=`, which the inline assignment makes win over an exported value. The current `repoint` (`hooks.rs:486-510`) replaces the whole command and would drop the prefix.
    *   **Claude Code sessions already running** keep the commands they read at start, naming `hippo`, which still works.
*   **Codex entries stay on the `hippo` link by default.**
    *   **Why.** A repoint changes the hook's declaration, so Codex drops its trust. Interactive sessions skip the hooks until the person reviews them. `codex exec` never runs them again, and the Codex guard goes off without a sign.
    *   **Moving them** is `cyber hooks install --agent codex --name cyber`. It prints the trust step (run `/hooks` in Codex, or answer the review at the next start) and says headless runs skip the hooks until then.
    *   **`doctor`** reads Codex's `config.toml`. It flags each of our entries with no `[hooks.state]` entry for its key, and says to trust it.
    *   **2.0** can remove the `hippo` link only after this step, announced the release before.

### Text and allow-lists

*   Agent-facing text keeps `hippo` until the person runs `cyber hooks install --all --name cyber`. That run also prints, and `doctor` lists, each allow rule in Claude Code's and Codex's settings that names `hippo`, with its `cyber` form to add.
*   The plugins' skills allow both `Bash(hippo *)` and `Bash(cyber *)`.

### MCP names

*   **An explicit flag in the client's entry,** `mcp --names cyber`, serves `cyber_*` tools. With no flag, the tools are `hippo_*`, so an entry keeps its tools whatever path or key it has.
*   **`cyber mcp install --rename`** moves an entry to the key `cyber` with `--names cyber`. It prints which allow rules change, and lists instruction files that name the old tools: `CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, Cursor's rules, and the chips in the home, which chips.md lets a person write as "call `hippo_chip`".
*   **Rolling back past this** needs the entry changed back first, since an older binary doesn't know the flag. `doctor` lists such entries.

### Phase 2's rollback, in reverse order

1.  **Point every entry back at the link:** `cyber hooks install --all --name hippo`, and `cyber mcp install --rename --names hippo` for each renamed MCP entry. Codex entries moved to `cyber` need the trust step again.
2.  **Wait for sessions started before step 1 to end.** Claude Code keeps the commands it read at start, so a running session still calls `…/cyber`. `doctor` can't see running sessions; the steps say so plainly.
3.  **Swap the real binary under the link:** install a `hippo`-named release over the `hippo` link by one rename.
4.  **Remove `cyber` last,** only when `hippo hooks status --all` and the `doctor` row show nothing naming it.

No step uninstalls a hook or the guard. If a person chooses to uninstall instead, `hooks uninstall` and `guard uninstall` need `--yes` to write (`cmd/guard.rs:331, 422`), and an uninstall without it leaves the entries as they were.

--------------------------------------------------------------------------------

## Non-Functional Requirements

### Security

*   **The guard knows `cyber` before `cyber` exists.** R1 merges before R3, so in every install the link arrives with a binary whose self-protection, protected paths and incidents match both names ([The link](#the-link)).
*   **The link adds no trust.** It sits in the same user-owned folder as the binary.
*   **Another program named `cyber`.** Hooks name absolute paths to `hippo`, so another `cyber` on `PATH` is never run by a hook. `doctor` warns when `cyber` on `PATH` is another program. The guard may then refuse that program's `cyber accept`, which is harmless. The search counts may count its `cyber ask`, which shifts a count, not a decision.
*   **The repository's redirect** must not be broken by a new repository with the old name.

### Performance

The hook path gains at most four `stat` calls, for the home rule. The link costs nothing at run time. Detectors match one more word.

### Rollout and rollback

*   R1, R2 and R5 change nothing in any agent and revert alone.
*   R3 adds the link. Reverting it, or rolling back, removes the link before the binary changes.
*   R6 is text.
*   A person's rollback is [above](#rollback).

--------------------------------------------------------------------------------

## Alternatives Considered

### Rename the binary in 1.0, with `hippo` as the link (the first draft)

**What it was:** `cyber` as the real binary in 1.0, with `cyber hooks install --all` repointing every entry, and MCP names following the invoked name.
**Why it lost:** the review found:

*   it drops Codex's hook trust, so Codex's hooks and guard go silently off;
*   its rollback could leave a fail-closed guard naming a deleted file;
*   agent-facing text would break allow-lists;
*   MCP names taken from a path change with a hand edit;
*   the Cargo and by-hand channels left a window where `cyber` ran beside a 0.9.0 guard.

Each has a fix, now in [phase 2](#phase-2-in-1x-the-binary), but together they don't fit two days with the tests that prove them. Phase 1 gives the name with no change to any agent.

### Brand and docs only in 1.0, no `cyber` command

**Why it lost:** it is the smallest safe rename, and it was the fallback had R1 not fitted. With R1, the link costs one line per channel and lets people type the new name. The risk the link adds, an agent running `cyber …` past the guard, is exactly what R1 closes before R3 ships the link.

### Check `~/.hippo` first, or count a folder that merely exists

**Why it lost:** a stale 0.9.0 process, or a hand-made folder, would move a new install to an empty home ([The home](#the-home)).

### A marker file recording the chosen home

**Why it lost:** one more file for every resolver to read and trust, the shell hook included, which goes stale when a home is copied.

### Count MCP calls as searches in the rename

**Why it lost:** it changes the counts of past sessions, so the reports would shift for a reason that has nothing to do with chips or memory ([Counts](#counts-across-the-rename)).

### MCP names from the invoked name

**Why it lost:** names would change with the path in an entry, so a copied line or a hand edit would rename every tool, and a chip menu naming `hippo_chip` would point at a tool that isn't listed ([MCP names](#mcp-names)).

### A second `[[bin]]`, or a shim, for the link

**Why they lost:**

*   **A second `[[bin]]`** means two builds and two copies that can drift.
*   **A shim** adds a shell's start-up to every hook run, against a 30 ms p99 budget.

### A new format stamp, `CYBER_V1`

**Why it lost:** it would break rollback and teammates on older versions, for no gain to anyone reading the files ([The file contract](#the-file-contract)).

### Rename the plugins' install ids

**Why it lost:** it orphans every existing install on an id the marketplace no longer lists, and what each agent does on update can't be tested in two days.

--------------------------------------------------------------------------------

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| A detector misses the new name | The guard misses `cyber hooks uninstall`, or the reports lose sessions | One `names` module; a fixture per detector under each name; the source check; R1 before R3 |
| `cyber` arrives beside an older guard | An agent switches the guard off unnoticed | The link only with or after a 1.0 binary; `install.sh` installs where the recorded binary is; `doctor` names two installs |
| Counts shift across the rename | Reports and the Scorecard compare unlike things | Same shapes for both names; the counts fixture |
| A stale 0.9.0 process sets up `~/.hippo` on a new install | A new install loses its home | `~/.cyber` first in the rule |
| `CYBER_HOME` exported over a pinned `HIPPO_HOME` | A project hook reads another home | `CYBER_HOME` wins by rule, `doctor` warns; 1.0 writes no pins; phase 2 rewrites pins |
| An old plugin pin on a new install | The plugin's guard fails open | `doctor` names old pins; the plugins' READMEs say to update |
| Text says `cyber` to agents | Allow-lists stop matching; headless runs refuse | Agent-facing text says `hippo` through 1.x |
| Codex trust | Hooks and guard off without a sign | 1.0 changes no entry; phase 2 leaves Codex on the link unless asked, with a trust step and a `doctor` row |
| The repository rename slips | Nothing in 1.0 | 1.0 ships the old URLs |
| Two days run out | Part of phase 1 misses the tag | R6's docs can follow as 1.0.1; R1 to R3 are the core, since the link needs R1 |

--------------------------------------------------------------------------------

## Revision record

| # | Date | Change | Why |
|---|---|---|---|
| 1 | 2026-12-10 | First draft: `cyber` the real binary in 1.0, with entries repointed. | |
| 2 | 2026-12-10 | Two phases. 1.0 keeps `hippo` as the real binary and adds `cyber` as a link, with no change to any agent's settings. Other changes:<br>• the home rule checks `~/.cyber` first;<br>• agent-facing text keeps `hippo`;<br>• MCP is unchanged in 1.0, and gets an explicit `--names` flag in phase 2;<br>• counts keep their shapes;<br>• 1.0 ships the old URLs;<br>• the crates are renamed in phase 2;<br>• rollback runs in reverse order;<br>• the tests can fail. | A fresh-context design review: two Blockers (Codex trust, rollback) and nine Majors. |
