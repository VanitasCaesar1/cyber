# The 1.0 plan

The order, the pull requests and the proof for each stage of hippo 1.0, from today to the tag. hippo is to be renamed Cyber in 1.0; this page keeps the name hippo until the rename lands. [`docs/designs/hippo-1.0.md`](designs/hippo-1.0.md) says what 1.0 is and why; this page says how it gets built, and is kept current as pull requests land.

*   **Written:** 2026-12-08, after coverage PR 7c (#191) merged. Stages 1 and 6 updated 2026-12-09, after #204.
*   **Revised:** 2026-12-10, for the maintainer's decisions of 2026-12-09 (decisions 6 to 12): the readings no longer hold the tag, the scope narrows, and the rename, chips, the Scorecard and the app join 1.0. The calendar, the install points and the slip rules are new.
*   **Kept current by:** the pull request that finishes each item ticks it here.
*   **Advice:** a fresh-context review of the 1.0 design, the coverage and cuts designs and the code, on 2026-12-08, shaped the order, the splits and the budgets below. A second opinion on 2026-12-09 shaped the narrower 1.0.

## Where things stand

| Stage | What | Release | State |
|---|---|---|---|
| 1 | Every session gets its memory (`coverage.md`) | 1.0 | Built: coverage PRs 0 to 10 and the coverage part of `hippo_view::delivery` (#204) merged, released in 0.9.0. Left: the 14-day measure on the maintainer's machine, from I0. |
| 2 | The repeats audit | 1.0: the labelled check. 1.0.x: the reading | Not started. Needs 100 labels from the maintainer. |
| 12 | Chips and the Scorecard (`chips.md`, `scorecard.md`) | 1.0; the verdict in a 1.0.x report | `chips.md` in review (#220); its PRs 2 (#221) and 3 (#223) open. `scorecard.md` in review. |
| 3 | One memory, with the home merge and the rename | 1.0 | No design. |
| 4 | Rules that don't pile up | 1.0: group A. 1.x: groups B and C | No design. |
| 5 | The first ten minutes | 1.0: 5.1 to 5.4. 1.x: the rest | No design. |
| 6 | Cuts (`cuts.md`) | 1.0; 6.4 in 1.x | Design #168 merged. #169, #170, #171, #193 (the app) and 6.6 (#212, #213) merged. 6.4 waits for 5.8, in 1.x. |
| 7 | Backup and restore | 1.x | No design. |
| 8 | Speed | 1.x, but for the rules cache | `rules-cache.md` (8.4's first step) in draft; no baseline. |
| 9 | Memory beyond corrections | 1.x | No design. |
| 10 | The desktop app (`desktop.md`) | 1.0 | Design in draft; the 1.0 amendment (the Loadout, the Scorecard on Home) in review. |
| 11 | The second reading | 1.0.x report | Four weeks after I2. |

Stage numbers are names. The order is in [The calendar](#the-calendar): Stage 12 runs after Stage 2's labelling and before Stage 3.

## Decisions

Made by the maintainer. [The parent's revision record](designs/hippo-1.0.md#revision-record) gives each one's reasons for a public reader.

**2026-12-08** (decision 2 revised the same day):

1.  **The new app is 1.1, not part of the 1.0 tag.** *Reversed by decision 9.*
2.  **Today's GPUI app goes now, not at Stage 10** (replacing "keep it until Stage 10"). So:
    *   the cuts gain a pull request that removes `app/`, its CI and release jobs, `hippo app` and `install.sh --app`'s download, and another for the `hippo-view` modules only the app read;
    *   coverage 7d and 9 do no app work: the app parts of `coverage.md` items 24 and 25 wait for the new app, and `delivery` serves `brief` and the CLI;
    *   Goal 10's 90 000 removed lines are in 1.0: the app is about 68 000 of them.

    Done (#193, #212, #213).
3.  **The maintainer's Apple developer team signs and notarises the app,** with a Developer ID Application certificate made for hippo alone (so a revocation touches nothing else), its certificate and notary key in a protected CI environment used only by the tag job, a bundle id on a domain the project controls, and `security.md` saying whose name Gatekeeper shows. The choice is sticky: keychain access and `hippo app install`'s signature check bind to the Team ID. Only the team's Account Holder or an Admin can create the certificate. In 1.x, the CLI is signed too before Stage 7, if Stage 7's spike confirms that an ad-hoc signed binary loses keychain access on every upgrade.
4.  **The maintainer starts the clock** (revised 2026-12-10): installs 0.9.0, which carries coverage PRs 0 to 10, on their own machine with `hippo hooks install --all`, and records the date as T0 and the install as I0 in `docs/eval/installs.md`. The hook log has been written since coverage PR 5, so the reports compute over it afterwards.
5.  **The maintainer labels the repeats sample** in the first week (about an hour), from a file `hippo stats repeats --sample` writes outside the repository. It is the maintainer's judgement and private history; no agent labels it.

**2026-12-09:**

6.  **hippo is renamed Cyber** and keeps every feature. The rename has its own design (`rename.md`) and lands with Stage 3's home merge; until then documents say "hippo (to be renamed Cyber)".
7.  **Chips, the Loadout and the Scorecard are in 1.0.** Chips and the Scorecard come right after Stage 2's labelling (Stage 12).
8.  **The two four-week readings no longer gate the tag.** They run, and are published after it as 1.0.x reports.
9.  **The Rune app is back in 1.0,** with Welcome, Home, Memory (rules only), Search, Settings and the Loadout. Stage 10 moves into 1.0.
10. **1.0's scope:** the rename; Stages 1 and 2; chips, their delivery and the Scorecard; one memory, with the move of `~/.hippo` to `~/.cyber` in the same migration as the home merge; Stage 4's group A; Stage 5's items 5.1 to 5.4; the app. **Moved to 1.x:** backup and restore (Stage 7), memory beyond corrections (Stage 9), Stage 4's groups B and C, the speed budgets in CI (Stage 8), the menu-bar item, Activity, `npx`, and both readings as published reports.
11. **1.0 is local only:** one person, one machine, no hub or sign-in.
12. **Design review stays** for anything that touches homes, hooks or write paths.

**Settled by this plan on 2026-12-10, for the maintainer to confirm:**

13. **Chips turn on no earlier than T0 + 14,** so Goal 1's 14 days and the first reading's weeks after the delivery fix run with nothing else new on the machine.
14. **The Scorecard's holdout is 1 in 2 for its window,** then 1 in 5 ([scorecard.md](designs/scorecard.md#sample-size)).
15. **The target for the tag is T0 + 28, 7 January 2027.**

## The calendar

The tag is set by the work, not by the readings. 1.0 holds about 45 pull requests and six designs still to write (`rename.md`, `one-memory.md`, `home-merge.md`, `lesson-gates.md`, `first-run.md` and `scorecard.md`) beside the desktop amendment. At the rate the coverage work ran (about ten merged pull requests a week, one agent, one heavy job at a time) that is four to five weeks. It fits four by running three tracks side by side, each one pull request at a time and never more than one heavy build at once:

*   **Chips:** chips.md's PRs, the Scorecard's PRs, Stage 2's labelling and fixes;
*   **The app:** the Rune spike, then the screens;
*   **Designs and the migration:** the designs above, each reviewed, then Stages 3, 4 (group A) and 5 (5.1 to 5.4).

### Install points

The maintainer's machine is still where the readings and the Scorecard are measured, so what runs on it changes only at named commits. Each install point is a commit of `main` the maintainer installs, then `hippo hooks install --all`, recorded with its date and commit in `docs/eval/installs.md`. Between install points, merged code waits on `main`. A pull request that changes the hook path or the start block names the install point it waits for. The install points no longer protect a four-week reading before the tag; they keep each reading and the Scorecard able to say what was running when.

| Point | When | What it installs |
|---|---|---|
| I0 | T0 (10 Dec) | 0.9.0: every agent's hooks and `doctor --coverage`. Goal 1's 14 days and the first reading's weeks after the delivery fix start. |
| I1 | T0 + 14 (24 Dec) at the earliest, once chips.md's PRs 4 to 6 have merged and its eval passed | Chips, with the chips folder in one Claude Code profile for a week and the holdout off (chips.md's rollout). The first reading's weeks after the delivery fix end here. |
| I1b | I1 + 7 | No new code: every profile and agent moves to the base, the holdout is set to 1 in 2, and the Scorecard's window opens. Needs the Scorecard's PRs 1 to 4. |
| I2 | T0 + 21 (31 Dec), the target | The release candidate: the rename, one memory, the home merge with the move to `~/.cyber`, Stage 4's group A, Stage 5's 5.1 to 5.4, and the app. Applied to the real homes after a dry run on copies. Inside the Scorecard's window, which is allowed: both arms get it at once ([scorecard.md](designs/scorecard.md#the-arms-share-the-same-base)). |

### The weeks

| When | Built | Designed, measured and installed alongside |
|---|---|---|
| Week 0 (from 10 Dec) | Stage 2.1. chips.md (#220), its PRs 2 (#221) and 3 (#223), then PR 4. The Rune spike. This revision. | I0. Stage 2's sample labelled. `scorecard.md`, the desktop amendment, `rename.md`, `one-memory.md` and `home-merge.md`, `lesson-gates.md` (group A), `first-run.md` (5.1 to 5.4), each reviewed. |
| Week 1 (from 17 Dec) | chips.md's PRs 5 to 7, then its eval run. The Scorecard's PRs 1 to 5. Stage 2.2 if the labels ask for it. Stage 3.1 to 3.5. The rules cache, then Stage 4.1 to 4.4. The app's Home, Search and Settings, reading only. | |
| Week 2 (from 24 Dec) | Stage 3.6 to 3.11 and the rename. Stage 5.1 to 5.4. The app's Welcome, Memory (rules) and Loadout. | I1: chips on, one profile. The home merge's dry run on copies of the real homes. |
| Week 3 (from 31 Dec) | Signing and notarising the app, the cask. README and CHANGELOG. | I1b: the Scorecard's window opens. I2: the release candidate. |
| T0 + 28 (7 Jan) | The tag. | |
| After the tag | | The first reading (1.0.x). The Scorecard's verdict at the end of its window (I1b + 28, or later if it extends). The second reading at I2 + 28. |

**Why this order holds.** Stage 2's labels come first because the Scorecard counts with the same tools. Chips need nothing from Stages 3 to 9, so they start at once; they turn on only after Goal 1's 14 days. One memory, the home merge and the rename are one migration, so each home moves once, and it comes after the open chips pull requests merge, so they aren't renamed twice. Stage 4's group A and the first run read and write the merged home, so they come with it at I2.

**What each reading can and can't say.**
*   **The first reading** compares the four weeks before I0 with the weeks from I0 to I1: at least 14 days, not four weeks, with nothing else new. It says so.
*   **The second reading** compares the four weeks after I2 with the four weeks before I0. Chips run in that window, so it is given for all sessions and for held-out sessions alone; neither can separate one memory from group A or from the shorter base the person adopted with chips, and it says so.
*   **The Scorecard** compares arms in the same weeks, so it can say what chips did, and nothing else ([scorecard.md](designs/scorecard.md)).

**Slip rules.**
*   **The readings and the Scorecard's verdict never move the tag** (decision 8).
*   **A late design review moves the tag.** Nothing that touches homes, hooks or write paths ships unreviewed to keep a date (decision 12).
*   **If chips.md's eval fails or isn't run in time,** chips ship in 1.0 turned off (no chips folder on the maintainer's machine), the Scorecard doesn't start, and the tag keeps its date.
*   **If the migration isn't ready for I2 by T0 + 21,** the tag moves with it: the rename and one memory are 1.0.
*   **If the app isn't signed and notarised by T0 + 28,** the tag moves; 1.0 ships no unsigned app.
*   **After I2, nothing that changes a hook or the start block is installed before the tag,** since Goal 1's 14 days before the tag must cover what ships. A pull request that misses I2 waits for 1.0.1.

## How every pull request is held

*   One change. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo deny check`, and `gitleaks` in CI.
*   A new feature or format starts as a design in `docs/designs/`, reviewed by fresh-context reviewers, approved by the maintainer, before its code.
*   A change to what a new user sees runs `scripts/first-run-check.sh`; a hook change runs `scripts/setup-e2e/run.sh` with the real Claude Code and Codex CLIs.
*   A change on a hot path reports its before and after numbers: against `budgets.toml` once Stage 8 lands in 1.x, and against the table below until then.
*   Every refusal hippo prints names the one command that works. No output asks the person to copy a list of commands.

## Budgets

Provisional until Stage 8's baseline confirms or replaces each one. Stage 8 puts them in `budgets.toml`, and CI fails a change that breaks one; that is 1.x. In 1.0 each hot-path pull request reports its numbers against this table by hand.

| Path | Budget |
|---|---|
| Start hook | p50 20 ms, p99 80 ms |
| Prompt hook (runs on every prompt) | p99 30 ms |
| First run, `hippo` to the list of repeated corrections | 60 s on a 2 GB history, no model |
| First run, to the first kept rule | 5 min |
| Nightly pass, its no-model part | 60 s per 100 sessions |
| Peak memory, any command | 500 MB |
| hippo's own lines in a start block (summary, ask, proposals, health) | 5 lines, 600 bytes |

The real machine is held too: `doctor` warns when the hook log's p95 start time passes its budget.

## Stage 1: every session gets its memory

**Goal 1.** At least 99% of eligible sessions get their start block over any 14 days. Design: [`coverage.md`](designs/coverage.md).

| PR | What | Proof |
|---|---|---|
| 7d | `hippo-view/src/delivery.rs` (rows, copies, the fallback gaps) and `hooks::fallback_gaps`, with `brief`'s reach read from it, in one PR; `first-run-check.sh`'s scratch folder and profile copies. Item 25 and the app's sheets (`hooks_commands`, the dry-run preview) wait for the new app (decision 2); item 24's `manage.rs` and `onboarding.rs` parts (`setup_gaps`, `doctor_fix`, `step_two_commands`) and PR 9's `home.rs` part no longer apply, since 6.6 removed those models. | `delivery::load` on a fake `AgentDirs` equals `hooks status --all --json`; `brief --json`'s reach unchanged on `demo-home.sh`. |
| 8 | OpenCode and dsh call `hippo hook session-start --agent …`; the setup skills say `hooks install --all`. | The plugins' tests (`npm test`), the fallback on an older hippo. |
| 9 | `coverage.rs`, `hippo doctor --coverage` and the doctor row, and coverage in `delivery`. The app's part (the rate on Home, gap rows in the menu bar, the x-ray's reasons) waits for the new app (decision 2). | A test per miss reason; the parity test between `delivery` and `doctor --coverage --json`; first-run-check's doctor runs stay green. |
| 10 | Docs: the ten site pages, README, `install.md` (uninstall before removing hippo), CHANGELOG. | `tests/docs_current.rs`. |

**State:** 7d (#195), 8 (#196), 9's report engine (#198) and `doctor --coverage` (#202) are merged. So are 10, the docs (#203), and the rest of 9, the coverage part of `hippo_view::delivery` (#204). What is left is the proof: 14 days of `doctor --coverage` at 99% or more on the maintainer's machine.

**Risk:** a user-level hook gives two blocks, or misses a profile. **Done when:** setup-e2e passes with two profiles and a worktree (it does since #191), and `doctor --coverage` reads 99% or more over 14 days on the maintainer's machine, counted from I0 (0.9.0 installed), with the p95 start time recorded; and again over the 14 days before the tag, which take in I2. `coverage.md` asks for the 14 days after "one release"; 0.9.0 is that release, and the parent's revision records it.

## Stage 2: the repeats audit

**Goal 8.** Does `hippo stats repeats` count real repeats? No child design; the method is written into the eval file before the data. 2.1 and 2.2 are 1.0, and come first because the Scorecard counts with the same tools; 2.3, the first reading, is a 1.0.x report.

| PR | What | Proof |
|---|---|---|
| 2.1 | `hippo stats repeats --sample 100 --json --out <file>`: a deterministic sample for labelling, written outside the repository. The method (what counts as a real repeat, the window, the seed) in `docs/eval/repeats-<date>.md`, before any label. | Same seed, same sample. |
| 2.2 | Metric fixes, if fewer than 70% of the labels are real: one test per kind of miscount. | The relabelled sample passes 70%. |
| 2.3 | The first reading, after the tag: the rate in the four weeks before I0 against the weeks from I0 to I1 (at least 14), with counts, not only a rate. | Published as a 1.0.x report, positive or negative. Only the shape of the sample is published, never its text. |

**Risk:** a few weeks of one person's history are noisy. The eval states counts and the method fixed in advance.

## Stage 12: chips and the Scorecard

**Goal 14.** Designs: [`chips.md`](designs/chips.md) and [`scorecard.md`](designs/scorecard.md). In 1.0; after Stage 2's labelling, before Stage 3.

| PR | What |
|---|---|
| #220 | `chips.md`, the design. In review. |
| #221 | chips PR 2: `chips.rs`, the chip line and the session's chip. Open. |
| #223 | chips PR 3: `hippo chip list|show` and the `hippo_chip` tool. Open. |
| #224 | chips PR 4: the hook delivers and restores chips. Open. |
| 12.5 | chips PR 5: OpenCode names and restores chips through the plugin. |
| 12.6 | chips PR 6: `stats chips` and each session's chip in `xray`. |
| 12.7 | chips PR 7: the eval's method and harness against the full instruction file; then its run and results. |
| 12.8 | `scorecard.md`, the design. In review. |
| 12.9 | Scorecard PR 1: the method, fixed before any window. |
| 12.10 | Scorecard PR 2: the launcher's variable, `HIPPO_CHIP`. |
| 12.11 | Scorecard PR 3: the model and `hippo stats scorecard`. |
| 12.12 | Scorecard PR 4: arms, the holdout and its line. |
| 12.13 | Scorecard PR 5: the skills a session loaded, in `xray`. |

**Risk:** the holdout holds too few sessions for the kill rule. **Done when (1.0):** chips.md's goals hold, its eval passed before chips turned on, and every eligible session on the maintainer's machine has an arm in the hook log. **After the tag:** the labelled sample, the verdict and its report.

## Stage 3: one memory per person, with the rename

**Goals 3 and 15.** One home for every profile, agent and repository, moved to `~/.cyber` and renamed in the same migration (decisions 6 and 10). Three designs: merging homes is a data migration with its own failure modes, so it gets its own, and the rename gets one too.

**`one-memory.md`**

| PR | What |
|---|---|
| 3.1 | `[[workspaces]]` in the config, the old `workspace` key still loading and still written while there is one. |
| 3.2a | `cmd::load*` becomes "a bound workspace, if any" for the read commands (`recall`, `lessons`, `stats`, `doctor`), each tested with no workspace. |
| 3.2b | The same for the nightly passes (`dream`, the lessons pass, the scheduler). |
| 3.2c | The same for `hippo-view`. |
| 3.3 | Scope backfill for sessions indexed before coverage PR 6. A session's folder may be gone (per-task worktrees), so the backfill falls back to the rollup's stored project and origin. Without it, "a person rule needs two repositories" has no data. |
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
| 3.12 | The move to `~/.cyber` in the same apply: the merged home is written there, every hook, plugin, MCP client and schedule is repointed, and `--undo` puts every home and entry back. |

**`rename.md`**

| PR | What |
|---|---|
| 3.13 | The binary, the crates and the release artefacts become `cyber`; the package name on crates.io settled first. |
| 3.14 | `CYBER_HOME` and `CYBER_CHIP`, with `HIPPO_HOME` and `HIPPO_CHIP` read for one release; the MCP tools as `cyber_*`. |
| 3.15 | The plugins, `install.sh`, the docs site, the brand and the app's name. The repository's rename, which keeps a redirect, is the maintainer's. |

Merged after chips.md's PRs, so they aren't renamed twice, and installed with the home merge at I2.

**Risk:** the backfill, and a merge that loses or doubles rules. **Done when:** on copies of the maintainer's three homes, dry-run counts equal applied counts, `--undo` restores an identical file tree, and each repository's start block holds the union of the homes' rules. Goal 15: after the migration, `doctor --coverage` finds no gap. Installed at I2.

## Stage 4: rules that don't pile up

**Goal 7.** A rule that passes the gates is kept without waiting, shown in the digest with its undo; everything else waits for the person. Design: `lesson-gates.md`, one design in three PR groups. Today an agent may keep only a lesson asked in the last 24 hours (`agent_may_decide`, `cmd/lessons.rs` line 126), which is why an agent hands the person `hippo lessons keep <id>` commands.

Group A is 1.0, built in week 1 and installed at I2. Groups B and C are 1.x (decision 10).

**Group A: the person stops being the agent's clerk**

| PR | What |
|---|---|
| 4.1 | `hippo digest`, built on `hippo-view`'s `night::morning`, with `state/digest.json`. |
| 4.2 | The daily summary in the first start block, and at most one ask per local day on the machine. Today `lessons::ask` offers up to `ASK_MAX` (3) pending rules and quiets each one it shows for 24 hours, so with one home and a queue nearly every session would open with questions. hippo's own lines capped at 5 lines and 600 bytes. |
| 4.3 | **The in-session keep.** When the person says "remember this", the agent runs one command with the rule and a quote. hippo checks in code that the quote is in a turn the person typed in that live session's transcript, and that the default-deny check passes; then a fresh-context review checks the rule against the quote and writes its receipt, and only a confirming receipt keeps the rule, listed in the digest with its undo. Otherwise the rule waits for the person. An agent never decides alone on a safety-related rule. `lesson-gates.md` must say why the person's own words plus a receipt can stand in for the three-sessions evidence other rules need, and settle the new `kept.by` value; the parent revision records it. |
| 4.4 | One verb set: `hippo keep`, `hippo dismiss` and `hippo undo <id>` act on any id, with `lessons …` kept as aliases, instead of three undo commands across lessons, memory and revert. |

**Group B (1.x)**

| PR | What |
|---|---|
| 4.9 | Memory sources (`CLAUDE.md`, `AGENTS.md`, the agents' memory files) become context the lessons pass reads, not lessons it drafts; a one-time migration retires their pending lessons with `retired_reason = "source-file"`, with a dry run. Files: `hippo-core/src/lessons.rs`, the lessons pass, `cmd/lessons.rs`. Test: a home with pending source-file lessons, migrated twice, retires each once and keeps every other lesson byte for byte. Stage 9's `agent-files.md` starts from this result. |

**Group C (1.x)**

| PR | What |
|---|---|
| 4.5 | `lessons/gates.rs` as a pure function, with `hippo lessons gates --explain <id>`. |
| 4.6 | `auto_keep` by scope, with the check that evidence comes from turns the person typed. |
| 4.7 | The brake (`state/brake.json`) and `hippo lessons auto on`. |
| 4.8 | On by default; `hippo stats lessons`. |

**Risk:** the default-deny check blocks nearly everything. It runs over the 33 lessons the maintainer kept while the design is written; below half passing, the classes are revisited before any code. **Done when:** fixtures quoting tool output, relayed turns and injected text all wait; every rule kept without the person appears in the next digest with an undo that works (Goal 7), tested end to end; and, read after the tag, the queue doesn't grow over the four weeks after I2 on the maintainer's machine.

## Stage 5: the first ten minutes

**Goal 12.** One command from install to the first kept rule. Design: `first-run.md`. 5.1 to 5.4 are 1.0, installed at I2; 5.5 to 5.9 are 1.x (decision 10).

| PR | What |
|---|---|
| 5.1 | `hippo_core::onboard`: the resumable steps (detect, index, summary, draft with consent, keep, deliver, schedule), with resume tests at each step. |
| 5.2 | The no-model summary of repeated corrections. Indexing starts with the newest 30 days, shows the result, and fills in the rest in the background, so a 12 GB history doesn't hold up the first minute. |
| 5.3 | `hippo` with no arguments: the flow on a new machine, the digest on a set-up one; `setup` and `start` become other names for it. |
| 5.4 | Draft and keep, tested with a fake model runner. |
| 5.5 (1.x) | The Claude Code and Codex skills run `onboard`. |
| 5.6 (1.x) | The `first-run` CI job, timing both budgets on the synthetic home and a 2 GB generated history. |
| 5.7 (1.x) | The Homebrew tap. |
| 5.8 (1.x) | The terminal recording and the two-line quick start (`README.md`, `quick-start.md`, `install.md`). Unblocks cuts PR 4. |
| 5.9 (1.x) | The `npx` package, last: a scoped name, checked on the registry before the design names it. |

**Risk:** the first minute on a large history. **Done when (1.0):** the resume tests pass at each step, and one run by hand on a fresh macOS account with real agents holds both budgets. **Done when (1.x):** the `first-run` job holds both budgets; a parity test drives `onboard` through the CLI and both agent skills and finds the same steps, the same state file and the same result (Goal 12).

## Stage 6: cuts

**Goal 10, the engine's part.** Design: `cuts.md` (#168). In 1.0, but for 6.4, which waits for 5.8 and so moves to 1.x.

| PR | What |
|---|---|
| #168 | The design. Merged. |
| #169 | Remove the community feed server and its fixtures. Merged. |
| #171 | Remove the `card` command. `scripts/release.sh`, which runs only on a tag, was run once by hand before merging. Merged. |
| #170 | Move `demo-home.sh` to `scripts/`; `brief` and `fleet` get their own test. Merged. |
| 6.4 (1.x) | Remove `hippo view` and the site's live demo, once Stage 5's recording replaces it. |
| #193 | Remove today's GPUI app (`app/`), its CI and release jobs, `hippo app` and `install.sh --app`'s download (decision 2). Merged. |
| 6.6 | Remove the `hippo-view` modules only the app read: `briefing`, `changes`, `conversation`, `finder`, `fuzzy`, `manage`, `markdown`, `memory`, `notepage`, `onboarding`, `pulse`, `sessions` and `setup`; and outside `night`, every item no CLI command reaches (the app's Home and editions, `brain::view`, `dreaming::view` and their tests). The `night` modules are kept models (`cuts.md`); only `night::counts::Counts` goes, with `hippo view` in 6.4. Done: `replay` is the day counts `hippo start` prints, `digest::parse` reads the two sections Morning reads, `Dreaming` keeps only `runs`, and `correction.rs` is gone. Still to check: Home and editions, `brain::view`, `dreaming::view`. |

**Done when:** the workspace builds, tests and passes clippy without them, `tests/docs_current.rs` passes, and each PR reports the lines it removed, and together they remove 90 000 lines or more (Goal 10). The app's 68 000 lines are already gone, so 6.4 moving to 1.x doesn't put the count out of reach; the count is checked at the tag.

## Stage 7: backup and restore

**Goals 2, 4 and 5.** 1.x (decision 10). Design: `backup.md`, with erasure (`forget`) as its own section and a fresh-context security review before code.

**What this plan assumes, for the design to confirm:**
*   **hippo spawns the `restic` binary,** rather than linking `rustic_core` or shipping a separate `hippo-sync`. `forget` needs `rewrite`, which restic has; the repository must open with plain restic anyway; and `rustic_core`'s bucket backends would bring a large async dependency tree. Invariant 6 becomes "only `backup.rs` spawns `restic`", with a test. Homebrew depends on restic; elsewhere setup offers a pinned, checksummed download. The key goes by `--password-command` or a pipe, never in the environment.
*   **The recovery key:** shown at setup, three of its words asked back, offered to save to a file; `hippo backup key show` for the person (never an agent), since the key is in the keychain while the machine lives.

| PR | What |
|---|---|
| 7.0 | Spike: restic `rewrite` and `prune` times, and how well one night's index copy deduplicates, on a copy of the real 6.5 GB home on this Mac. Numbers go into the design. If a night adds more than a tenth of the index's size, the copy is weekly. Also: does an ad-hoc signed `hippo`, rebuilt as an upgrade would, still read its keychain item without a prompt? |
| 7.1 | `forgotten.json` (keyed hashes) and local `forget`, with the store-table test and the raw-byte scan. Lands early, so every later store must register with it. `forget --delete-transcript` removes the agent's own transcript file too, with the person's confirmation. |
| 7.1a | Only if 7.0 finds the prompt: the release job signs the CLI binaries under the project's Developer ID (decision 3), so the keychain item's access survives an upgrade. Before 7.2. |
| 7.2 | Keys in the keychain, and a test that no key appears in any output. |
| 7.3 | The index copy: FTS5 `optimize`, WAL truncate, `VACUUM INTO`, a free-space check. |
| 7.4 | Backup to a folder, and the nightly schedule. |
| 7.5 | `hippo restore --map`, and the `restore-drill` CI job with two hosts. `restore --retire-old-host` marks the old machine's host as gone, so its schedule doesn't count as missing. OpenCode's sessions, kept in a database rather than files, are exported one file per session so they back up and restore like the others. |
| 7.6 | `hippo check`. |
| 7.7 | A bucket backend. |
| 7.8 | `forget` rewrites snapshots, with `--resume` and more than one host. |
| 7.9 | `hippo backup rekey`. |
| 7.10 | Invariants 5 and 6 in `architecture.md` and `AGENTS.md`; `tests/network_crates.rs` drops its `hippo-sync` exemption, since hippo spawns restic and links no network crate; docs. |

**Risk:** a copy survives `forget`; a keychain prompt at 03:30. **Done when:** the byte scan finds no forgotten id or quote in the home or in any snapshot; the drill passes in CI; the maintainer's memory restores onto a second macOS account on the same Mac (never a cloud sandbox: transcripts are private) and a session there gets the same start block. Goal 4 asks for a second machine; a second account on the same Mac proves the restore but not a new machine's paths and keychain, and the parent revision records that weakening.

## Stage 8: speed

**Goal 6.** 1.x (decision 10), but for 8.4's first step, the rules cache, which is 1.0 because group A's summary and ask read it. Design: `incremental.md`, drafted before Stage 9 adds to the start block. Until 8.2, hot-path pull requests report their numbers against [Budgets](#budgets) by hand.

| PR | What |
|---|---|
| 8.1 | Benches and the 0.8.6 baseline on a named machine, measured in week 0. |
| 8.2 | `budgets.toml` and the `bench` CI job. Instruction counts miss file I/O, which dominates the hook, so the hook is also timed wall-clock in the job. |
| 8.3 | `bolero` fuzz targets for the parsers and the redactor, as property tests under `cargo test`; coverage-guided runs nightly, not blocking. |
| 8.4 | The compiled start block per scope: written when a rule or item changes, read whole by the hook, so a hook run no longer reads every lesson file. A rules-only first step, `cache/rules.json` (`docs/designs/rules-cache.md`), serves the kept rules and the ask; it is 1.0 and comes before 4.2; 9.6 follows in 1.x; which add their own entries to `cache/`. |
| 8.5 on | One PR per fix the profile points to, each with its before and after numbers: watermarks, PRAGMAs. Index format 3 only if a fix needs it: scope already lives in an added table. |

**Done when:** every budget holds in CI and the maintainer's p95 start time is under budget.

## Stage 9: memory beyond corrections

**Goal 11.** 1.x (decision 10). Facts, decisions and open work besides rules; nightly upkeep; proposals for the agents' own memory files. Too big for one design; three, each reviewed, the last with a security review.

**`memory-items.md`**

| PR | What |
|---|---|
| 9.1 | The item store and the `hippo-memory/1` format; Goal 9's round trip with an added `team` scope. |
| 9.2 | Open work, built in code with no model, and its delivery. |
| 9.3 | Candidates from sessions. |
| 9.4 | Draft, validate, fresh-context review. |
| 9.5 | Gates by kind. |
| 9.6 | Fact delivery in the start block, through the compiled block (8.4), with cuts logged. |
| 9.7 | Decisions, through the prompt hook. |
| 9.8 | `hippo memory`, MCP's `hippo_memory`, `recall` returning items first. |
| 9.9 | `hippo memory backfill`. |
| 9.10 | Fact misses in `stats repeats`. |

**`memory-upkeep.md`**

| PR | What |
|---|---|
| 9.11 | Staleness checks and `hippo memory check`, with no model call. |
| 9.12 | The `stale` and `unverifiable` states. |
| 9.13 | Duplicates. |
| 9.14 | Contradictions. |
| 9.15 | Notes changes through dreaming's proposals. |

**`agent-files.md`** (security review; built last)

| PR | What |
|---|---|
| 9.16 | `memory_sources` levels (`off`, `read`, `propose`), migrated from what 4.9 left: sources read as context, their lessons retired. |
| 9.17 | Proposals for `CLAUDE.md`, `AGENTS.md` and the agents' memory. |
| 9.18 | `agent_files::apply`, the only writer, person-only; invariant 7; every refusal tested. |
| 9.19 | Undo. |

**Start-block budgets:** facts 1 500 bytes and at most 8 lines, open work 800 bytes, ranked by recency and confirming sessions; revisited from the logged cuts and the "delivered and ignored" share.

**Risk:** a planted fact, through tool output or web content. **Done when:**
*   the injection tests pass;
*   a fact from a Claude Code session reaches a Codex session in the same repository;
*   a planted secret reaches no item, proposal, snapshot or log;
*   Goal 9's round trip: items written as `hippo-memory/1`, with a `team` scope, read back byte for byte by a fresh home;
*   Goal 11's "Safe" end-to-end tests: no agent memory file changes without the person's own apply, a file edited after its proposal is refused, and a settings file is never written;
*   14 days after its install on the maintainer's machine with no stale or duplicate item delivered.

## Stage 10: the desktop app

**Goal 13**, back in 1.0 (decision 9); today's GPUI app is already gone (decision 2). Design: [`desktop.md`](designs/desktop.md), in draft, with its 1.0 amendment in review; reviewed before code. In 1.0, a Rune app with Welcome, Home (with the Scorecard), Memory (rules only), the Loadout, Settings and search (⌘K), and the bundled CLI, reading `hippo-view`, with no write path the CLI lacks. Activity and the menu-bar item are 1.x. Released through `release.yml` with Developer ID signing under the project's team, notarisation and stapling (decision 3), a Homebrew cask and `hippo app install` with signature checks.

| PR | What |
|---|---|
| #225 | The Rune spike: a window, its glass components and a headless render. Open. |
| 10.2 | Home and search, reading only. |
| 10.3 | Settings, with the Chips rows. |
| 10.4 | Welcome. |
| 10.5 | Memory, rules only, with its person-only actions. |
| 10.6 | The Loadout: the chip list, the editor, the limits and the skills each chip expects. |
| 10.7 | The release job: signing, notarisation, stapling, the cask and `hippo app install`. |

**Done when:** every screen renders headless from the synthetic home, light and dark, with its element tree checked, and the app installs from the cask, notarised, on a Mac that has never run hippo.

## Stage 11: the second reading

A 1.0.x report at I2 + 28 (decision 8): the repeat rate in the four weeks after I2 against the four weeks before I0, for all sessions and for held-out sessions alone, as [What each reading can and can't say](#the-calendar) sets out. The 100 labelled misses of rules and facts, and the vector-search decision that follows, move to 1.x with Stage 9, since 1.0 delivers no facts. Both readings go into `README.md`, positive or negative.

## Before the tag

*   `doctor --coverage` at 99% or more over the 14 days before the tag on the maintainer's machine, a window that takes in I2.
*   The home merge, the move to `~/.cyber` and the rename run on the maintainer's real homes, after a dry run on copies whose counts equal the applied counts and an undo tested on the copies.
*   The first run walked through by hand on a fresh macOS account with real agents.
*   The app installed from the cask, notarised, on a Mac that has never run hippo.
*   chips.md's eval passed, or chips ship turned off (the slip rule).

Not before the tag: the readings and the Scorecard's verdict (1.0.x reports), the restore onto a second account, `hippo memory check`, and the budgets in CI (1.x).

## The parent revision

Written by the pull request that revised this plan on 2026-12-10: [the parent's revision record](designs/hippo-1.0.md#revision-record) lists each decision, what it replaced and why, and these points from `coverage.md` and this plan:
*   automated sessions rated outside the 99%;
*   the hook log kept 105 weeks;
*   scope in an added table, so no index format 3 for it;
*   `settings.json` copies listed, not removed;
*   Goal 8's method fixed before its data;
*   Goal 1's 14 days counted from I0, the install of 0.9.0;
*   the in-session keep (4.3): the person's own words and a fresh-context receipt in place of three sessions' evidence.

Left for 1.x's own revision: backup through the `restic` binary, as Stage 7 assumes, and Goal 4 proved on a second macOS account rather than a second machine.

## What the maintainer does

Most of the work is the agent's. These steps are the maintainer's, because they need the maintainer's judgement, private history or accounts:

*   **This week:** install 0.9.0 (I0, which sets T0) and record it in `docs/eval/installs.md`; label the repeats sample.
*   **At each install point (I1, I1b, I2):** install the named commit, or make the named change, the same way, and record it.
*   **As each design is ready:** approve it after its review (six designs and the desktop amendment in about three weeks).
*   **Stage 12:** label the Scorecard's sample at the end of its window.
*   **Stage 3:** run the home merge, the move and the rename on the real homes after the dry run; rename the repository.
*   **Stage 10:** create the Developer ID certificate and the notary key.
*   **After the tag:** the readings' labels, at I1 and at I2 + 28.
