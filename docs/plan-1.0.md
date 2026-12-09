# The 1.0 plan

The order, the pull requests and the proof for hippo 1.0, from 10 December 2026 to the tag on 12 December 2026, and the order of what follows in 1.x. hippo is renamed Cyber in 1.0 ([Stage 13](#stage-13-the-rename-in-10)); until the rename lands, this page says hippo. [`docs/designs/hippo-1.0.md`](designs/hippo-1.0.md) says what 1.0 is and why; this page says how it gets built, and is kept current as pull requests land.

*   **Written:** 2026-12-08, after coverage PR 7c (#191) merged. Stages 1 and 6 updated 2026-12-09, after #204.
*   **Revised:** 2026-12-10, three times. First for decisions 3 to 10 (the rename, chips, the Scorecard and the app join 1.0; the readings no longer hold the tag). Then for decisions 14 to 16: the tag is on 12 December, 1.0 narrows to chips, the Scorecard's holdout, the app's four screens and the rename, and everything else moves to 1.x with its design and its order. The calendar, the install points and the slip rules of the first revision are replaced by [The two days](#the-two-days). A third pass followed rename.md's review: 1.0 takes the rename's first phase (the name, with `cyber` a link to the real `hippo`), and the binary's own rename, the crate sweep, the hook repoint and MCP's new names move to 1.x ([decision 17](designs/hippo-1.0.md#revision-record)).
*   **Kept current by:** the pull request that finishes each item ticks it here.
*   **Advice:** a fresh-context review of the 1.0 design, the coverage and cuts designs and the code, on 2026-12-08, shaped the order, the splits and the budgets. A second fresh-context review, of this plan's first 2026-12-10 revision, found a calendar that didn't fit, tag gates that couldn't be met and a rename with no way for old installs to keep working; this revision answers each finding that still applies, and the pull request that made it lists the ones the narrower scope makes moot.

## Terms

| Term | Meaning |
|---|---|
| **T0** | The day the maintainer installs 0.9.0 on their own machine with `hippo hooks install --all`, recorded as install point I0 in [`docs/eval/installs.md`](eval/installs.md). Planned for 10 December 2026. The reports after the tag count from it; the tag's date does not move with it. |
| **The tag** | `v1.0.0`, on 12 December 2026 ([decision 14](designs/hippo-1.0.md#revision-record)). |
| **1.0.1, 1.0.x** | 1.0.1 is the first patch release after the tag; it takes what the [cut list](#the-cut-list) dropped. A *1.0.x report* is an evaluation published after the tag, in `docs/eval/`, with no code. |
| **1.x, 1.1** | 1.x is every minor release after 1.0. 1.1 is the first; the 1.x stages below say their order, not their release. |
| **Start block** | What hippo's start hook gives a session before its first turn ([parent's Terms](designs/hippo-1.0.md#terms)). |
| **Base, chip, chip menu** | The short, always-on part of the person's instruction file; one Markdown file per kind of work, of which a session holds at most one; the base's list of which chip fits which work ([chips.md](designs/chips.md#overview)). |
| **Inert** | Merged and installed, but with no effect until the person turns it on. Chips are inert until the chips folder exists; a default chip until `chip_defaults` or `CYBER_CHIP` is set; the holdout while `scorecard_holdout` is off, its default. Each has a test that every hook's output, log and state are then byte for byte what they were. |
| **The write path** | The person-only command (and the app's matching action) that saves a chip, designed in an amendment to [chips.md](designs/chips.md). Agents can't run it. |
| **Loadout** | The app's screen for chips: the list, each chip's size against each agent's limit, and the editor that saves through the write path ([desktop.md](designs/desktop.md)). |
| **Default chip, Scorecard, holdout, arm, window, the rule** | A *default chip* is set for a Claude Code profile, Codex or a project in `chip_defaults`, or by `CYBER_CHIP` from a launcher; a session whose first prompt names no chip gets it (a *default pick*). The *Scorecard* measures whether chips cut corrections: while the *holdout* is on, one default pick in two on Claude Code and Codex gets the base and a note instead, and each one's *arm* is recorded. The *window* opens on the day the holdout is turned on, after a week with at least 86 eligible default picks. *The rule* keeps chips only if chip sessions show at least 20% fewer corrections, counting at most 3 per session; too few sessions means no verdict ([scorecard.md](designs/scorecard.md)). |
| **Chips' eval** | chips.md's PR 7: the base and a chip against the full instruction file, on tasks run three times each. It gates turning chips on, not the tag. |
| **The readings** | Goal 8's repeat rate before and after a change, on the maintainer's history: the first around the delivery fix (0.9.0), the second around 1.x's one memory. Both are 1.0.x reports. |
| **Approved** | A design reviewed by fresh-context reviewers and approved by the maintainer, with the review recorded in its pull request. |
| **The release check** | `scripts/release.sh <version> --no-build`: the versions, the lock file, the CHANGELOG and the docs agree with the version being tagged. |
| **Rune** | The Rust UI framework the new app is built on ([desktop.md](designs/desktop.md)). |

## Where things stand

| Stage | What | Release | State on 2026-12-10 |
|---|---|---|---|
| 1 | Every session gets its memory (`coverage.md`) | 1.0 | Built and released in 0.9.0 (coverage PRs 0 to 10, #204). Its 14-day measure from I0 is a report. |
| 6 | Cuts (`cuts.md`) | 1.0; 6.4 in 1.x | Done: #169, #170, #171, #193 and 6.6 (#212, #213). 6.4 waits for 1.x's first run. |
| 12 | Chips and the Scorecard (`chips.md`, `scorecard.md`) | 1.0: chips, the write path, the Scorecard's method, default chip and holdout; `stats scorecard` in 1.0 or 1.0.x. After the tag: the eval, the window, the verdict | chips.md merged (#220); its PRs 2 to 4 merged (#221, #223, #224). The write path's amendment is being written. `scorecard.md` in review (#227). |
| 10 | The app (`desktop.md`) | 1.0: Home, Search, Settings, the Loadout. 1.x: the rest | The spike (#225) and Home, Search and Settings (#229, #230, #231) open. The amendment (#228) in review. |
| 13 | The rename (`rename.md`) | 1.0 | Design in review. |
| 2 | The repeats audit | After the tag | Not started. |
| 11 | The readings | 1.0.x reports | The first counts from I0. |
| 3, 4, 5, 7, 8, 9 | One memory and the home merge; the lesson gates; the first run; backup; speed; memory items | 1.x | No designs yet, but for `rules-cache.md` (8.4's first step, in draft). |

Stage numbers are names, not the order ([decision 10](designs/hippo-1.0.md#revision-record)). The rename was part of Stage 3; with Stage 3 in 1.x, it is Stage 13.

## Decisions

The maintainer's decisions, numbered as in [the parent's revision record](designs/hippo-1.0.md#revision-record), which gives each one's reasons:

1.  The new app is 1.1. *Reversed by 6.*
2.  Today's GPUI app goes now, in the cuts. Done (#193, #212, #213).
3.  hippo is renamed Cyber and keeps every feature. *The home move is reversed by 16.*
4.  Chips, the Loadout and the Scorecard join 1.0.
5.  The two four-week readings don't gate the tag; they are published after it.
6.  The Rune app is back in 1.0. *Its screens are narrowed by 15.*
7.  1.0's scope, first form. *Replaced by 15.*
8.  1.0 is local only: one person, one machine.
9.  Design review stays mandatory for anything that touches homes, hooks or write paths.
10. Stage numbers stay as they were.
11. The maintainer's Apple developer team signs the app. *Amended by 15: notarisation is 1.x, and 1.0's app is unsigned unless a Developer ID certificate is ready.*
12. The maintainer starts the clock: installs 0.9.0 with `hippo hooks install --all` and records T0 as I0.
13. The maintainer labels the repeats sample. *Moved after the tag by 15.*
14. **1.0 is tagged by 12 December 2026.** Neither reading, Goal 1's 14 days nor the Scorecard's verdict gates it; each is published later as a report.
15. **1.0's scope:** chips; the person-only chip write path; the Scorecard's holdout, its logging and `stats` by chip, with the verdict read later (too few sessions means no verdict); the Rune app with Home, Search, Settings and the Loadout, unsigned unless a Developer ID certificate is available; the rename. **To 1.x:** one memory and the home merge (with any move to `~/.cyber`), the lesson gates, the first run, backup, memory items, keeping rules without the person, the speed budgets, the menu-bar item, Activity, `npx` and notarisation.
16. **The rename moves no home** ([rename.md](designs/rename.md)): an existing `~/.hippo` is used as it is; a new install gets `~/.cyber`.
17. **The rename comes in two phases** ([rename.md](designs/rename.md)): 1.0 keeps `hippo` as the real binary and adds `cyber` as a link to it, changing no agent's settings; the binary, the crates, the hook repoint and MCP's new names are 1.x.

**Proposed by this plan, for the maintainer to confirm** (not yet the maintainer's):

*   **P1.** Stage 2's labelling and any fix to `stats repeats` come after the tag, before the first reading is published. 15 doesn't list them for 1.0.
*   **P2.** Chips ship inert. The maintainer creates the chips folder after chips' eval passes and no earlier than T0 + 14 days, so the first reading has 14 days with nothing else new.
*   **P3.** *Withdrawn:* scorecard.md now fixes the holdout at one default pick in two, a switch with no rate, turned off after the verdict ([scorecard.md](designs/scorecard.md#assignment)).
*   **P4.** The [cut list](#the-cut-list) and its order.

## The two days

### What 1.0 holds

*   **Chips,** as merged (#221, #223, #224), plus chips.md's PR 6 (`stats chips`, each session's chip in `xray`) and, if time allows, PR 5 (OpenCode).
*   **The write path:** the person-only command that saves a chip, from chips.md's amendment.
*   **The Scorecard's code,** by scorecard.md's [cut line](designs/scorecard.md#the-cut-line): PR 1, the method; PR 2, the default chip (`chip_defaults`, and `CYBER_CHIP` as one standing default); PR 3, the holdout and its arms. PR 4 (`hippo stats scorecard` and the arm in `xray`) and the app's Scorecard counts may follow in 1.0.x, as long as they merge before the window opens. The window opens after the tag, once chips are on and a week counts at least 86 eligible default picks, so no verdict is possible before it.
*   **The app:** Home, Search, Settings and the Loadout, on Rune, for macOS.
*   **The rename's first phase:** the name. Cyber in the docs, the app and the brand; `cyber` as a link to the real `hippo` binary in every channel; `CYBER_HOME`, and `~/.cyber` for a new install; every detector knowing both names. No agent's settings change. The binary, the crates, the hook repoint and MCP's new names are the second phase, in 1.x ([rename.md](designs/rename.md)).

About 19 code pull requests and seven designs, on top of what has merged. That is two days only because the designs are short, most code is written or small, and the cut list is decided in advance.

### Reviews the tag waits for

| Design | Pull request | State on 2026-12-10 | Unblocks |
|---|---|---|---|
| This revision (`hippo-1.0.md`, this plan, ROADMAP) | #226 | In review | The scope every other row assumes |
| `rename.md` | #235 | In review, second revision | R1, R2, R3, R5, R6 |
| `chips.md`'s amendment: writing and undoing a chip | #234 | In review | W1, L2; `scorecard.md`, which is stacked on it |
| `scorecard.md` (also amends `chips.md` with the default chip) | #227 | In review, after #234 | S1 to S4 |
| `skill-toggles.md` | #236 | In review | The skill switches in Settings; its rows join the merge order from its file plan once approved |
| `desktop.md`'s amendment: the Loadout and the 1.0 screens | #228 | In review, after #227 | L1, L2, the Chips rows in Settings |

**The designs merge in this order:** #234, then #227 and #236, then #228, which uses the words of the others. #226 and #235 don't depend on them.

`chips.md` itself is approved and merged (#220), so chips PRs 5 and 6 wait for nothing. The app's first PRs (#225, #229 to #231) build `desktop.md` as merged (#159). Each design is reviewed by fresh-context reviewers before the maintainer approves it, and the review is recorded in its pull request ([decision 9](designs/hippo-1.0.md#revision-record)). A code pull request whose design isn't approved by the end of 11 December doesn't merge for 1.0; it goes to the [cut list](#the-cut-list) or, if it is in the core, to the maintainer's choice.

### Merge order

One pull request at a time on `main`, each rebased and green before the next. CI's runners are the build slot, so local machines run only the end-to-end scripts. Each pull request starts from its design's file plan: what it creates, modifies and deletes, with the tests ([How every pull request is held](#how-every-pull-request-is-held)).

| # | ID | GitHub | What | Waits for | Proof | Day |
|---|---|---|---|---|---|---|
| 1 | C6 | | chips.md PR 6: `stats chips`, each session's chip in `xray` | #224 | chips.md's PR 6 tests | 11 Dec |
| 2 | A0 | #225 | The Rune spike: `app/`, a window, the glass components, a headless render | `desktop.md` | The app workflow's headless render on macOS | 11 Dec |
| 3 | A1 | #229 | Home, read only | A0 | Headless renders, light and dark, from `demo-home.sh` | 11 Dec |
| 4 | A2 | #230 | Search (⌘K) | A1 | The app's search tests, renders | 11 Dec |
| 5 | A3 | #231 | Settings, read only, each change copying its command | A2 | Renders; every row's command exists in the CLI | 11 Dec |
| 6 | R1 | | One list of hippo's names; every detector accepts both | `rename.md` | Old- and new-name transcript fixtures for each detector | 11 Dec |
| 7 | R2 | | `CYBER_HOME`; a set-up `~/.hippo` stays the home, a new one is `~/.cyber`; the guard keeps agents from creating the other home | R1 | The home table test in Rust and in each plugin, stray-file cases included | 11 Dec |
| 8 | W1 | | The write path | the amendment | Its tests, including an agent marker refused | 11 Dec |
| 9 | S1 | | Scorecard PR 1: the method, `docs/eval/scorecard-method.md`, fixed before any window | #227 | Its review | 11 Dec |
| 10 | S2 | | Scorecard PR 2: the default chip, `chip_defaults` and `CYBER_CHIP` | #227 | `hook_chips.rs`'s default cases; setup-e2e's `CYBER_CHIP` and `chip_defaults` cases; every hook byte for byte with no default set | 11 Dec |
| 11 | S3 | | Scorecard PR 3: the holdout and its arms, `scorecard_holdout` | S2 | Every row of "What each arm gets"; two hook copies agree on the arm; byte for byte with the holdout off; setup-e2e's held-out case | 11 Dec |
| 12 | L1 | | The Loadout, reading: the chips, sizes against each agent's limit | #228, A3 | Renders with and without a chips folder | 11 Dec |
| 13 | L2 | | The Loadout's editor, saving through the write path | W1, L1 | The app has no writer of its own (Goal 13's test); a save equals the CLI's | 11 Dec |
| 14 | C5 | | chips.md PR 5: OpenCode names and restores chips | #224 | The plugin's `npm test` | 11 Dec |
| 15 | S4 | | Scorecard PR 4: `hippo stats scorecard` and the arm in `xray`; the app's counts read it | S3, C6 | `tests/cli.rs`'s scorecard cases on a synthetic log, index and rollup | 12 Dec |
| 16 | R5 | | The plugins find the home by the rule and say Cyber; ids, commands and tool names unchanged | R2 | Each plugin's `npm test`; the home table | 12 Dec |
| 17 | R3 | | A `cyber` link beside `hippo` in `install.sh`, the archive and the formula; `schedule` and `setup` write the stable `hippo` path; `install.sh` adopts only folders it wrote and removes `cyber` before any downgrade | R1, R2 | Byte-identical settings with every writer run through `cyber`; setup-e2e's upgrade, and rollback from an upgraded and a new install | 12 Dec |
| 18 | AR | | The app's build in `release.yml`: an unsigned zip, or Developer ID signed if the certificate is ready | A0 | The tag job's dry run on a branch | 12 Dec |
| 19 | R6 | | The name in text: the docs site, README, the brand, CLI output run as `cyber` (agent-facing text keeps `hippo`); `publish = false` everywhere | every user-facing PR above | `crates/hippo/tests/docs_current.rs`; the release check | 12 Dec |
| 20 | REL | | Version 1.0.0, CHANGELOG, README's status | all above | The release check | 12 Dec |

Then the maintainer upgrades their own machine by [rename.md's steps](designs/rename.md#upgrade-path), checks it (the last gate below) and tags `v1.0.0`. 1.0 ships with the old repository URLs, so the repository can be renamed before or after the tag; GitHub redirects the old name once the new one exists, and not before.

**Why this order.** R1 teaches every detector, the guard's self-protection included, the name `cyber` before R3 ships the link, so no install has a `cyber` its guard doesn't know. R1, R2 and R5 change nothing in any agent, so each can merge early and be reverted alone. R6 goes last, when the pull requests that add their own strings have merged. The binary's own rename, the crate sweep, the hook repoint and MCP's new names are rename.md's phase 2, in 1.x. Chips and the Scorecard need nothing from the rename and go first; S4 is the one hook-path change in them, and is inert at rate 0.

### What gates the tag

1.  **CI is green** at the tag's commit: `ci.yml` on Linux and macOS (build, lint, test; `deny` and `gitleaks` on Linux; the plugins' tests on both), `compat.yml` against the 0.9.0 release, and the app's workflow on macOS.
2.  **Every design behind merged code is approved:** chips.md and its amendment, `scorecard.md`, `desktop.md` and its amendment, `rename.md`, and this revision.
3.  **The release check passes** for 1.0.0.
4.  **Old installs keep working:** every agent's settings byte-identical across the upgrade; setup-e2e's upgrade case from the 0.9.0 release, with the guard installed (`--yes`) and set to `fail = "closed"` and a control that shows it live; and its rollback case ([rename.md](designs/rename.md#tests-that-prove-old-installs-keep-working)).
5.  **Chips, defaults and the holdout are inert:** with no chips folder, every hook's output is byte for byte 0.9.0's; with no default set, or the holdout off, every hook's output, log and state are what chips.md's are.
6.  **The maintainer's machine runs the candidate:** upgraded by rename.md's steps; `hippo hooks status --all` shows every entry as before and `cyber --version` matches `hippo --version`; `cyber doctor --coverage --days 1` shows sessions delivered after the upgrade in each hooked agent.
7.  **`README.md` says** that 1.0 ships before its readings, that chips are off until the person creates the folder and not yet measured, and that the app is unsigned.

**Not gates:** the readings, Goal 1's 14 days, chips' eval (it gates turning chips on), the Scorecard's window and verdict, notarisation, and Stage 2's labels.

**A fix found on 12 December** to something in the core goes in before the tag, with the gates run again. Any other fix goes to 1.0.1.

### The cut list

If the two days run out, these drop in this order. Each one goes to 1.0.1, keeps its design, and saves the time stated.

1.  **S4, `stats scorecard` and the app's Scorecard counts.** scorecard.md allows them in 1.0.x, as long as they merge before the window opens; no data depends on the tag, since the arms are logged from S3.
2.  **C5, OpenCode's chips.** OpenCode sessions get chips by asking, through the plugin's tools.
3.  **AR, the app's download.** The app is built from `app/` by hand (`app/README.md`), and the download comes in 1.0.1.
4.  **L2, the Loadout's editor.** The Loadout reads; chips are saved with the write path's command, which it shows.
5.  **R6's docs,** if R6 runs late: the docs site and README move to the new name in 1.0.1; the CLI's text and `publish = false` stay in 1.0.

The repository rename isn't on the list: 1.0 ships with the old URLs and doesn't depend on it ([rename.md](designs/rename.md#the-repository-and-its-urls)). The first revision of this plan said GitHub redirects "both ways meanwhile"; it doesn't: a name that doesn't exist yet redirects nowhere.

**The core is not on the list:** R1, R2, R3, R5, W1, C6, S1 to S3, A0 to A3 and L1. If one of them misses, the maintainer chooses: tag without it, saying so in `README.md` and the CHANGELOG, or move the date. This plan doesn't choose for them.

### Install points

What runs on the maintainer's machine changes only at recorded installs, so each report can say what was running when ([`docs/eval/installs.md`](eval/installs.md)).

| Point | When | What |
|---|---|---|
| I0 | T0, planned 10 Dec | 0.9.0, every agent's hooks, `doctor --coverage`. Goal 1's 14 days and the first reading's "after" weeks start. |
| I1 | 12 Dec, before the tag | The release candidate, by rename.md's upgrade steps. Chips and the holdout inert, so start blocks don't change. |
| C | T0 + 14 at the earliest, after chips' eval passes | The chips folder in one Claude Code profile, holdout off, for a week (chips.md's rollout). The first reading's "after" weeks end. |
| D | C + 7, if chips.md's week holds | Every profile and Codex on the base, and the default chips set (`chip_defaults`), holdout off: a week that counts eligible default picks. S4 must be installed by now. |
| W | D + 7, if that week counted at least 86 | `scorecard_holdout` on: the Scorecard's window opens. With fewer than 86, it doesn't open, and the week's counts are published. |

### What the maintainer does

These steps need the maintainer's judgement, accounts or private history:

*   **10 Dec:** install 0.9.0 (I0) if not done, and record it; read the five designs.
*   **11 Dec, by midday:** approve or return each design after its review.
*   **12 Dec:** upgrade their own machine (I1) and check it; tag and publish the release (the owner's step). If a Developer ID certificate is ready, put it and its password in the release job's protected environment first; otherwise the app ships unsigned.
*   **After the tag:** run chips' eval; turn chips on (C); set the defaults (D); open the window (W) if the week counts enough; label the repeats sample (Stage 2) and the Scorecard's sample.

## How every pull request is held

*   One change. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo deny check`, and `gitleaks` in CI. Under `app/`, the same four in `app/`, and a run of the app on the synthetic home.
*   A new feature or format starts as a design in `docs/designs/`, approved before its code. Each design gives a file plan (create, modify, delete, with the tests), and no pull request starts without one.
*   A change to what a new user sees runs `scripts/first-run-check.sh`; a hook change runs `scripts/setup-e2e/run.sh` with the real Claude Code and Codex CLIs.
*   A change on a hot path reports its before and after numbers against the table below, by hand, until 1.x's Stage 8 puts them in CI.
*   Every refusal hippo prints names the one command that works.

## Budgets

Provisional until Stage 8's baseline (1.x) confirms or replaces each one.

| Path | Budget |
|---|---|
| Start hook | p50 20 ms, p99 80 ms |
| Prompt hook (runs on every prompt) | p99 30 ms |
| First run, to the list of repeated corrections (1.x) | 60 s on a 2 GB history, no model |
| First run, to the first kept rule (1.x) | 5 min |
| Nightly pass, its no-model part | 60 s per 100 sessions |
| Peak memory, any command | 500 MB |
| hippo's own lines in a start block | 5 lines, 600 bytes |

`doctor` warns when the hook log's p95 start time passes its budget. The maintainer's machine is also the build machine, so a p95 recorded while it builds is marked as such.

## Stage 1: every session gets its memory

**Goal 1.** At least 99% of eligible sessions get their start block over any 14 days. Design: [`coverage.md`](designs/coverage.md). Built and released in 0.9.0: 7d (#195), 8 (#196), 9 (#198, #202, #204) and 10 (#203). The app's parts of coverage (the rate on Home) are in Home (#229).

**Done when:** setup-e2e passes with two profiles and a worktree (it does since #191). **Reported after the tag:** `doctor --coverage` over the 14 days from I0 on the maintainer's machine, with the p95 start time, published as a 1.0.x report whether or not it reaches 99%.

## Stage 12: chips and the Scorecard, in 1.0

**Goal 14.** Designs: [`chips.md`](designs/chips.md), its write-path amendment, and [`scorecard.md`](designs/scorecard.md).

| ID | Design's PR | GitHub | What | Waits for | Proof | State |
|---|---|---|---|---|---|---|
| 12.1 | chips 1 | #220 | The design | | | Merged |
| 12.2 | chips 2 | #221 | `chips.rs`, the chip line, the session's chip | 12.1 | Its unit tests | Merged |
| 12.3 | chips 3 | #223 | `hippo chip list` and `show`, the `hippo_chip` tool | 12.2 | CLI and MCP tests | Merged |
| 12.4 | chips 4 | #224 | The hook delivers and restores chips | 12.3 | `tests/delivery.rs`; the inert test | Merged |
| 12.5 | chips 5 | | OpenCode names and restores chips (C5) | 12.4 | `npm test` | Cut 3 |
| 12.6 | chips 6 | | `stats chips`, each session's chip in `xray` (C6) | 12.4 | `tests/cli.rs` cases | 1.0 |
| 12.7a | chips 7 | | The eval's method and harness | 12.4 | Merged before any run | After the tag |
| 12.7b | chips 7, results | | The eval's run and results | 12.7a | Aggregate numbers only | After the tag |
| 12.8 | amendment | #234 | Writing and undoing a chip, the write path's design | 12.1 | Its review | In review |
| 12.9 | amendment's PRs | | The write path (W1) | 12.8 | Its tests | 1.0 |
| 12.10 | Scorecard design | #227 | `scorecard.md`, stacked on #234 | 12.8 | Its review | In review |
| 12.11 | Scorecard 1 | | The method, `docs/eval/scorecard-method.md` (S1) | 12.10 | Merged before the holdout is first turned on | 1.0 |
| 12.12 | Scorecard 2 | | The default chip: `chip_defaults` and `CYBER_CHIP` (S2) | 12.10, 12.4 | Default cases; setup-e2e; inert with no default | 1.0 |
| 12.13 | Scorecard 3 | | The holdout and its arms, `scorecard_holdout` (S3) | 12.12 | Every arm row; inert with the holdout off; setup-e2e | 1.0 |
| 12.14 | Scorecard 4 | | `hippo stats scorecard` and the arm in `xray` (S4); the app's counts read it | 12.13, 12.6 | `tests/cli.rs` cases | 1.0 or 1.0.x (cut 1) |
| 12.15 | After the tag | | The verdict's tools (`--verdict`, `--sample`, `--labels`); skills by chip if the report wants them; the verdict on Home | 12.14 | scorecard.md's In 1.x | 1.x |

**`CYBER_CHIP` is one standing default** for everything a launcher starts, not a pick per session. No release shipped `HIPPO_CHIP`, so it gets no fallback ([rename.md](designs/rename.md#environment-variables)).

**Risk:** too few default picks. The window doesn't open below 86 eligible ones in the week before it; inside it, 16 weeks without enough sessions means no verdict. Either way the counts are published, and missing data never counts as chips failing.

**Done when (1.0):** chips.md's PR 6 and the write path are merged with their tests; S1 to S3 are merged; with no chips folder every hook's output is byte for byte 0.9.0's, and with no default set or the holdout off it is chips.md's; `stats scorecard` reports by arm and by chip from a fixture, in 1.0 or 1.0.x. **On the maintainer's machine, after the tag:** chips' eval passes before the folder is created (C), chips.md's one-profile week holds, the week from D counts at least 86 eligible default picks, and from W every default pick on Claude Code and Codex has an arm in the hook log. **The verdict** is a 1.0.x report at the end of the window, whatever it says.

**Chips off.** Until the maintainer creates the chips folder, chips are off: the hook does what 0.9.0 does, the Loadout shows its empty state with the write path's command, and Home doesn't show the Scorecard. Saving the first chip creates the folder and so turns chips on; the write path's amendment says so where the person confirms it.

## Stage 10: the app, in 1.0

**Goal 13, 1.0's part.** Design: [`desktop.md`](designs/desktop.md) and its amendment (#228). A Rune app in `app/`, its own Cargo workspace, for macOS. 1.0 has Home, Search, Settings and the Loadout. It reads the home through `hippo-core`, as `desktop.md` lists for each screen, and writes nothing but chips, through the write path. It doesn't bundle the CLI in 1.0.

| ID | GitHub | What | Waits for | Proof | State |
|---|---|---|---|---|---|
| 10.1 (A0) | #225 | The spike: a window, the glass components, a headless render | `desktop.md` | The app workflow's render | Open |
| 10.2 (A1) | #229 | Home, read only, from the home's own files | 10.1 | Renders, light and dark | Open |
| 10.3 (A2) | #230 | Search (⌘K) over sessions, rules and notes | 10.2 | `tests/search.rs`, renders | Open |
| 10.4 (A3) | #231 | Settings, read only; each change copies its command | 10.3 | Renders; each command exists | Open |
| 10.5 (L1) | | The Loadout, reading | #228, 10.4 | Renders with and without chips | 1.0 |
| 10.6 (L2) | | The Loadout's editor, through the write path | W1, 10.5 | No writer of its own; a save equals the CLI's | 1.0 (cut 5) |
| 10.7 (AR) | | The app's zip in `release.yml`: unsigned, or Developer ID signed when the certificate is in the protected environment | 10.1 | A dry run of the job on a branch | 1.0 (cut 4) |

**Done when (1.0):** each screen renders headless from the synthetic home (`scripts/demo-home.sh`, which seeds chips and arms), light and dark, with its element tree checked; a test shows the app crate has no writer besides the write path; and the app, downloaded from the release, opens on the maintainer's Mac (System Settings' Open Anyway for an unsigned build). **Moved to 1.x:** Welcome and Memory, Activity, the menu-bar item, the bundled CLI and `format.json`, notarisation and stapling, the Homebrew cask and `hippo app install`.

## Stage 13: the rename, in 1.0

**Goal 15.** Design: [`rename.md`](designs/rename.md), which gives each pull request's files, tests and order. No home moves in 1.0 ([decision 16](designs/hippo-1.0.md#revision-record)); the move to `~/.cyber` for an existing home, if it happens, comes with 1.x's home merge.

| ID | What | Waits for | Proof | State |
|---|---|---|---|---|
| R1 | `names.rs`; every detector, the guard's self-protection included, accepts both names, with the same counts for past sessions | `rename.md` | Old- and new-name fixtures for each detector; the counts fixture; the source check | 1.0 |
| R2 | `CYBER_HOME`, then `HIPPO_HOME`, then `~/.hippo` if set up (`config.toml` or `guard/machine.toml`), else `~/.cyber` | R1 | The home table, in Rust and in each plugin's tests | 1.0 |
| R5 | The plugins find the home by the rule and say Cyber; ids, commands and tool names unchanged | R2 | `npm test` in each plugin; the home table | 1.0 |
| R3 | A `cyber` link beside the real `hippo` in `install.sh`, the archive and the formula; the stable path in `schedule` and `setup`; downgrades remove `cyber` first | R1, R2 | Byte-identical settings with every writer run through `cyber`; setup-e2e's upgrade and rollback cases | 1.0 |
| R6 | The name in text and docs; agent-facing text keeps `hippo`; `publish = false` | the rest | `docs_current.rs`; the release check | 1.0 (its docs, cut 6) |
| Phase 2 | The real binary `cyber` with a `hippo` link, the crates, `hooks install --name cyber` (Codex only with a trust step), MCP's `--names` flag | 1.0, its own review | rename.md's phase 2 | 1.x |

**Done when:** the gates' upgrade and rollback cases pass, and the maintainer's own upgrade leaves every agent's settings as they were, `cyber` and `hippo` the same program, and no gap in a day's coverage.

## Stage 6: cuts

**Goal 10, the engine's part.** Design: `cuts.md` (#168). Done in 1.0: the community feed (#169), `demo-home.sh` moved (#170), the card command (#171), the GPUI app (#193) and the `hippo-view` modules only it read (6.6: #212, #213). 6.4, removing `hippo view` and the site's live demo, waits for 1.x's first-run recording.

**Done when:** together the removals take out 90 000 lines or more (Goal 10), counted at the tag; each PR reported its count.

## After the tag: the reports

*   **Goal 1's 14 days**, from I0 (Stage 1).
*   **The first reading** (Stage 2, 2.3): the four weeks before I0 against the weeks from I0 to C, at least 14 days, with nothing else new on the machine (P2). It says it is shorter than four weeks.
*   **Chips' eval**, before C (Stage 12).
*   **The Scorecard's verdict**, from W: the arms in the same weeks, so it can say what chips did and nothing else ([scorecard.md](designs/scorecard.md#the-rule)). It falls due at the first weekly check from day 28 with enough sessions. The bar is 20% fewer corrections, counting at most 3 per session. 112 days without enough sessions, or a failed check, means no verdict, and the report says so. After the verdict, the holdout is turned off.
*   **The second reading** (Stage 11), after 1.x's one memory: four weeks after against the four weeks before I0, for all sessions and for held-out sessions alone. It can't separate one memory from chips or the lesson gates, and says so.

### Stage 2: the repeats audit

**Goal 8.** Does `hippo stats repeats` count real repeats? The method is written into the eval file before the data. After the tag (P1).

| PR | What | Proof |
|---|---|---|
| 2.1 | `hippo stats repeats --sample 100 --json --out <file>`: a deterministic sample for labelling, written outside the repository. The method (what counts as a real repeat, the window, the seed) in `docs/eval/repeats-<date>.md`, before any label. | Same seed, same sample. |
| 2.2 | Metric fixes, if fewer than 70% of the labels are real: one test per kind of miscount. | The relabelled sample passes 70%. |
| 2.3 | The first reading. | Published either way; only the sample's shape, never its text. |

The maintainer labels the sample (decision 13); no agent does.

### Stage 11: the second reading

A 1.0.x report four weeks after 1.x's one memory is installed. The 100 labelled misses of rules and facts, and the vector-search decision, come with Stage 9. Both readings go into `README.md`, positive or negative.

## 1.x, in order

Each stage keeps its design (to be written) and its pull requests below, and is approved before its code. The order:

1.  **Stage 3, one memory and the home merge,** with the move of an existing `~/.hippo` to `~/.cyber` if `home-merge.md` keeps it, and the launchd labels renamed with it.
2.  **The rename's phase 2:** the real binary `cyber` with a `hippo` link, the crates, moving entries to `cyber` by an explicit command (Codex's only with a trust step) and MCP's `--names` flag ([rename.md](designs/rename.md#phase-2-in-1x-the-binary)). Its own review first.
3.  **Stage 4's group A, the lesson gates for the person:** the digest, the in-session keep, one set of verbs; with the rules cache (8.4's first step) before 4.2.
4.  **Stage 5, the first run:** 5.1 to 5.4, then the app's Welcome and Memory screens on them, then 5.5 to 5.8.
5.  **Stage 10's 1.x part:** notarisation and stapling, the bundled CLI with `format.json`, the cask and `hippo app install`, Activity and the menu-bar item.
6.  **Stage 7, backup and restore.**
7.  **Stage 9, memory items.**
8.  **Stage 4's groups B and C,** keeping rules without the person.
9.  **Stage 8, the speed budgets in CI.**
10.  **`npx`** (5.9), last.

### Stage 3: one memory per person, with the home merge

**Goal 3.** Two designs: `one-memory.md` and `home-merge.md`. What the second review found in the earlier version, which these designs must answer:

*   `one-memory.md` re-lists the callers that require a workspace from the code as it is then (the start hook, `context`, `brief`, MCP and the guard among them), reuses `load_history`, gives the hook, MCP and the guard their own pull requests, replaces the "one workspace" invariant in `config.rs`, and defines binding with several `[[workspaces]]`.
*   3.3's fallback names the column and repository key it reads from the rollup, or adds a pull request that records them, and says how many sessions stay unscoped.
*   `home-merge.md` gives a merge rule per store (`config.toml`, `groups.json`, `lessons-state.json`, `lessons-asked.json`, `guard/` with `compiled.json` recompiled, `accepted/`, `logs/`, `hook-state/`, `rollup.sqlite`, `install.json`, `bin-path`, the chips folder and the Scorecard's state), names the pull request that merges the hook logs, and checks that `doctor --coverage --days 14` after the merge equals the sum over the old homes.
*   With no backup until Stage 7, the merge starts by telling the person to copy their homes to another disk, and its own snapshot stays until the person removes it.
*   The move from `~/.hippo` to `~/.cyber`, if kept, follows `rename.md`'s home rule: after the move `~/.hippo` is gone, so the rule finds `~/.cyber`.

**`one-memory.md`**

| PR | What |
|---|---|
| 3.1 | `[[workspaces]]` in the config, the old `workspace` key still loading and still written while there is one. |
| 3.2 | "A bound workspace, if any" for each caller that requires one today, in pull requests by caller group. |
| 3.3 | Scope backfill for sessions indexed before coverage PR 6. |
| 3.4 | Repository scope in `lessons` and in the hook's rule selection. |
| 3.5 | The lessons pass places each rule in its scope. |
| 3.6 | `workspace` rules move to their repository, with a dry run. |
| 3.7 | `tests/one_memory.rs`: three profiles, two agents, two repositories, one with no workspace. Docs. |

**`home-merge.md`**

| PR | What |
|---|---|
| 3.8 | `hippo home merge --dry-run`: a pure planner. |
| 3.9 | Apply, with a snapshot first and `--undo`. |
| 3.10 | Index rows whose transcript is gone are copied too. |
| 3.11 | Project hooks pinned with `HIPPO_HOME=` to a merged home are removed; `doctor` names any second home and prints the merge command. |
| 3.12 | If kept: the move to `~/.cyber` in the same apply, with every hook, plugin, MCP client and schedule repointed (Codex's only with rename.md's trust step), and `--undo` putting them back. |

**Done when:** on copies of the maintainer's homes, dry-run counts equal applied counts per store, `--undo` restores an identical file tree, and each repository's start block holds the union of the homes' rules.

### Stage 4: rules that don't pile up

**Goal 7.** Design: `lesson-gates.md`, in three groups. Today an agent may keep only a lesson asked in the last 24 hours (`agent_may_decide`, `crates/hippo/src/cmd/lessons.rs`), which is why an agent hands the person `hippo lessons keep <id>` commands.

**Group A: the person stops being the agent's clerk**

| PR | What |
|---|---|
| 4.0 | The rules cache, `cache/rules.json` ([`rules-cache.md`](designs/rules-cache.md)), with a proof that hook output is byte for byte the same and that keep, dismiss and undo invalidate it. |
| 4.1 | `hippo digest`, with `state/digest.json`. |
| 4.2 | The daily summary in the first start block, and at most one ask per local day. hippo's own lines capped at 5 lines and 600 bytes. |
| 4.3 | **The in-session keep:** "remember this" keeps a rule when its quote is in a turn the person typed in that session and a fresh-context receipt confirms it. |
| 4.4 | One verb set: `keep`, `dismiss`, `undo <id>` on any id. |

What the second review found, for `lesson-gates.md` to answer: 4.1 depends on 3.2 and on `night::morning` taking no workspace, and checks which edition helpers 6.6 removed; 4.3 states how it identifies the live session and the person for each agent, refuses agents that set no marker, reads the transcript directly, and reuses `detect::person_text`, `relayed` and `replayed_turns`; a new `kept.by` value first gets `Unknown(String)` handling in `Keeper` in an earlier release (`lessons::list` drops unreadable records silently today); 4.4 counts two undo commands, not three, and defines how an id resolves; group A's Done when has one test per pull request, and the queue measure belongs to group C.

**Group B**

| PR | What |
|---|---|
| 4.9 | Memory sources (`CLAUDE.md`, `AGENTS.md`, the agents' memory files) become context the lessons pass reads, not lessons it drafts; a one-time migration retires their pending lessons with `retired_reason = "source-file"`, with a dry run. |

**Group C**

| PR | What |
|---|---|
| 4.5 | `lessons/gates.rs` as a pure function, with `hippo lessons gates --explain <id>`. |
| 4.6 | `auto_keep` by scope, with the check that evidence comes from turns the person typed. |
| 4.7 | The brake (`state/brake.json`) and `hippo lessons auto on`. |
| 4.8 | On by default; `hippo stats lessons`. |

**Risk:** the default-deny check blocks nearly everything. It runs over the 33 lessons the maintainer kept while the design is written; below half passing, the classes are revisited first.

### Stage 5: the first ten minutes

**Goal 12.** Design: `first-run.md`.

| PR | What |
|---|---|
| 5.1 | `hippo_core::onboard`: the resumable steps (detect, index, summary, draft with consent, keep, deliver, schedule), with resume tests at each step. 5.1 can start from `cmd/setup.rs`. |
| 5.2 | The no-model summary of repeated corrections, reusing `detect::corrections` and `detect::cluster_by_terms`. Indexing starts with the newest 30 days. |
| 5.3 | `hippo` with no arguments: the flow on a new machine, the digest on a set-up one. |
| 5.4 | Draft and keep, tested with a fake model runner. |
| 5.5 | The Claude Code and Codex skills run `onboard`. |
| 5.6 | The `first-run` CI job, timing both budgets. |
| 5.7 | The Homebrew tap. |
| 5.8 | The terminal recording and the two-line quick start. Unblocks cuts' 6.4. |
| 5.9 | The `npx` package, last. |

**Done when:** the resume tests pass; a parity test finds the same steps, state and result through the CLI, both skills and the app's Welcome; one run by hand on a fresh macOS account; the `first-run` job holds both budgets.

### Stage 7: backup and restore

**Goals 2, 4 and 5.** Design: `backup.md`, with erasure (`forget`) as its own section and a security review before code.

**What this plan assumes, for the design to confirm:**
*   **hippo spawns the `restic` binary,** rather than linking `rustic_core` or shipping a separate `hippo-sync`. Invariant 6 becomes "only `backup.rs` spawns `restic`", with a test.
*   **The recovery key:** shown at setup, three of its words asked back, offered to save to a file; `hippo backup key show` for the person only.

| PR | What |
|---|---|
| 7.0 | Spike: restic `rewrite` and `prune` times, and how well one night's index copy deduplicates, on a copy of the real home. Also: does an ad-hoc signed binary keep its keychain access across an upgrade? |
| 7.1 | `forgotten.json` (keyed hashes) and local `forget`, with the store-table test and the raw-byte scan. |
| 7.1a | Only if 7.0 finds a keychain prompt: the release job signs the CLI binaries (decision 11). |
| 7.2 | Keys in the keychain, and a test that no key appears in any output. |
| 7.3 | The index copy: FTS5 `optimize`, WAL truncate, `VACUUM INTO`, a free-space check. |
| 7.4 | Backup to a folder, and the nightly schedule. |
| 7.5 | `hippo restore --map`, and the `restore-drill` CI job with two hosts. |
| 7.6 | `hippo check`. |
| 7.7 | A bucket backend. |
| 7.8 | `forget` rewrites snapshots. |
| 7.9 | `hippo backup rekey`. |
| 7.10 | Invariants 5 and 6 in `architecture.md` and `AGENTS.md`; docs. |

**Done when:** the byte scan finds no forgotten id or quote; the drill passes in CI; the maintainer's memory restores onto a second macOS account and a session there gets the same start block.

### Stage 9: memory beyond corrections

**Goal 11.** Three designs, each reviewed, the last with a security review: `memory-items.md` (9.1 to 9.10: the item store and `hippo-memory/1`, open work, candidates, gates by kind, delivery, `hippo memory`, backfill, fact misses), `memory-upkeep.md` (9.11 to 9.15: staleness, duplicates, contradictions) and `agent-files.md` (9.16 to 9.19: proposals for the agents' own memory files, applied only by the person). A memory format designed after the rename takes the new name, for example `cyber-memory/1`.

**Done when:** the injection tests pass; a fact from a Claude Code session reaches a Codex session in the same repository; a planted secret reaches no item, proposal, snapshot or log; no agent memory file changes without the person's apply; 14 days with no stale or duplicate item delivered.

### Stage 8: speed

**Goal 6.** Design: `incremental.md`. 8.1, benches and a baseline on a named machine; 8.2, `budgets.toml` and the `bench` CI job, with the hook timed wall-clock; 8.3, fuzz targets for the parsers and the redactor; 8.4, the compiled start block per scope (the rules cache is its first step, 4.0); 8.5 on, one pull request per fix the profile points to. **Done when:** every budget holds in CI.

## The parent revision

Written by the pull request that revised this plan on 2026-12-10: [the parent's revision record](designs/hippo-1.0.md#revision-record) lists each decision, what it replaced and why, and these points from `coverage.md` and this plan:
*   automated sessions rated outside the 99%;
*   the hook log kept 105 weeks;
*   scope in an added table, so no index format 3 for it;
*   `settings.json` copies listed, not removed;
*   Goal 8's method fixed before its data;
*   Goal 1's 14 days counted from I0, and reported, not gating the tag.

Left for 1.x's own revision: backup through the `restic` binary, as Stage 7 assumes; Goal 4 proved on a second macOS account rather than a second machine; and the in-session keep's evidence (4.3).
