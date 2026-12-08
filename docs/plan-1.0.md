# The 1.0 plan

The order, the pull requests and the proof for each stage of hippo 1.0, from today to the tag. [`docs/designs/hippo-1.0.md`](designs/hippo-1.0.md) says what 1.0 is and why; this page says how it gets built, and is kept current as pull requests land.

*   **Written:** 2026-12-08, after coverage PR 7c (#191) merged. Stages 1 and 6 updated 2026-12-09, after #204.
*   **Kept current by:** the pull request that finishes each item ticks it here.
*   **Advice:** a fresh-context review of the 1.0 design, the coverage and cuts designs and the code, on 2026-12-08, shaped the order, the splits and the budgets below. Where it disagreed with the 1.0 design, this page says so and names the decision it needs.

## Where things stand

| Stage | What | State |
|---|---|---|
| 1 | Every session gets its memory (`coverage.md`) | Coverage PRs 0 to 8 merged (7d is #195, 8 is #196), and PR 9's report engine (#198) and `doctor --coverage` (#202). PR 10, the docs (#203), and the coverage part of `hippo_view::delivery` (#204) merged. Left: the 14-day measure on the maintainer's machine. |
| 2 | The repeats audit | Not started. Needs 100 labels from the maintainer, and four weeks of use after Stage 1. |
| 3 | One memory per person | No design. |
| 4 | Rules that don't pile up | No design. |
| 5 | The first ten minutes | No design. |
| 6 | Cuts (`cuts.md`) | Design #168 merged. Cuts PRs #169, #170 and #171 merged, #193 (6.5, the app) merged, 6.6 in review. PR 4 waits for Stage 5. |
| 7 | Backup and restore | No design. |
| 8 | Speed | No design, no baseline. |
| 9 | Memory beyond corrections | No design. |
| 10 | A new desktop app (`desktop.md`) | Design in draft. Ships as 1.1. |
| 11 | The second reading | After Stage 4 has run four weeks. |

## Decisions

Made by the maintainer on 2026-12-08 (decision 2 revised the same day). The parent revision (below) writes 1 and 2 into `hippo-1.0.md`.

1.  **The new app is 1.1, not part of the 1.0 tag.** 1.0 is the engine, the CLI and the agent plugins. Goal 13 (the new app) moves to 1.1 with Stage 10.
2.  **Today's GPUI app goes now, not at Stage 10** (decided 2026-12-08, replacing "keep it until Stage 10"). 1.0 has no desktop app. So:
    *   the cuts gain a pull request that removes `app/`, its CI and release jobs, `hippo app` and `install.sh --app`'s download, and another for the `hippo-view` modules only the app read;
    *   coverage 7d and 9 do no app work: the app parts of `coverage.md` items 24 and 25 wait for the new app, and `delivery` serves `brief` and the CLI;
    *   later stages run no `app/` checks and no app;
    *   Goal 10's 90 000 removed lines are back in 1.0: the app is about 68 000 of them.
3.  **Treato's Apple developer team signs and notarises hippo,** with a Developer ID Application certificate made for hippo alone (so a revocation touches nothing else), its certificate and notary key in a protected CI environment used only by the tag job, a bundle id on a domain the project controls, and `security.md` saying whose name Gatekeeper shows. The choice is sticky: keychain access and `hippo app install`'s signature check bind to the Team ID. The CLI is signed too before Stage 7, if Stage 7's spike confirms that an ad-hoc signed binary loses keychain access on every upgrade (a 03:30 backup would then prompt with nobody there). Only the team's Account Holder or an Admin can create the certificate; this Mac holds only Apple Development certificates.
4.  **The maintainer starts the clock:** installs `main` as of #191 on their own machine (`cargo install --path crates/hippo --locked`, then `hippo hooks install --all`) and records the date as T0. The hook log has been written since coverage PR 5, so neither the release nor PR 9 is needed for the reading: the report computes over the log afterwards.
5.  **The maintainer labels the repeats sample** in the first week (about an hour), from a file `hippo stats repeats --sample` writes outside the repository. It is the maintainer's judgement and private history; no agent labels it.

## The calendar

The tag is set by two readings of four weeks each, one after the other. With T0 on 10 December, the dates are below. The plan has about 75 pull requests and ten designs. At the rate the coverage work ran (about ten merged pull requests a week, one agent, one heavy job at a time), that is eight weeks with no slack, so the work that needs no reading is pulled forward into weeks 1 to 4, and the slip rules say what gives way.

### Install points

The maintainer's machine is the experiment, so what runs on it changes only at named commits. Each install point is a commit of `main` the maintainer installs (`cargo install --path crates/hippo --locked`, then `hippo hooks install --all`), recorded with its date and commit in `docs/eval/installs.md`. Between install points, merged code waits on `main`; nothing reaches the maintainer's machine by any other route. A pull request that changes the hook path or the start block names the install point it waits for.

| Point | When | What it installs |
|---|---|---|
| I0 | T0 (10 Dec) | `main` as of #191: the command-line coverage. The first reading's clock starts. |
| I1 | When coverage PRs 8 and 9 merge (week 0 or 1) | Every agent's hooks and `doctor --coverage`. Goal 1's 14-day window starts here. |
| I2 | T0 + 28 (7 Jan) | Stages 3 and 4 (all groups), the homes merged. The second reading's clock starts. |
| I3 | T0 + 42 (21 Jan) | Stage 9's items and upkeep, Stage 7's backup. The last install before the tag. |

### The weeks

| When | Built | Designed and measured alongside |
|---|---|---|
| Week 0 (from 8 Dec) | Cuts: #169, #171, #170. Cuts 6.5 and 6.6. Coverage 7d, 8, 9, 10. The parent revision PR. Stage 2.1. | I0. Stage 2's sample, labelled. `lesson-gates.md` and `incremental.md` drafted. Stage 8's baseline measured. |
| Weeks 1 to 4 | Stage 2's metric fixes. Stage 3 and Stage 4 groups A, B and C, built on `main`, not installed. Stage 8.1 to 8.3, and the compiled start block (8.4). Stage 7.0 to 7.4. Stage 5.1 and 5.2. Stage 9.1 and 9.2. | I1. `one-memory.md`, `home-merge.md`, `backup.md` with its restic spike and security review, `first-run.md`, `memory-items.md`, `memory-upkeep.md`. |
| T0 + 28 (7 Jan) | The first reading published. I2. | |
| Weeks 5 and 6 | Stage 5.3 onwards, then cuts PR 4. Stage 7.5 onwards. Stage 9.3 to 9.15. | `agent-files.md` and its security review. |
| T0 + 42 (21 Jan) | I3. | |
| T0 + 42 to T0 + 56 | **Hook path frozen:** nothing that changes a hook or the start block is installed, since Goal 1's and Goal 11's windows end at the tag. Agent files (9.16 to 9.19), which write no start block, and docs. | Restore onto a second macOS account. Fresh-account first run, by hand. |
| T0 + 56 (4 Feb) | Second reading, README, tag. | |

**Why this order holds.** One memory and the lesson gates come before the first run, which drafts and keeps through both. Stages 3 and 4 are built in weeks 1 to 4 but wait on `main` until I2, so the first reading measures the delivery fix alone. Stage 9 is built before the second reading ends; the first reading only picks whether facts or decisions ship first.

**The second reading's confounds, stated.** I2 installs Stage 3 and all of Stage 4 together, so the second reading measures them together and can't say which one moved the rate; and I3 lands Stage 9 inside its window. The eval reports the rule repeat rate over the four weeks after I2, labels fact misses over Goal 11's own 14 days after I3, and says so. Splitting Stage 4 across two readings would need a third reading and a later tag; one person's history couldn't separate them anyway.

**Slip rules.** If a stage's design review or a reading is late, the tag moves; no stage ships unreviewed to keep a date. If a pull request that changes the hook path misses I3, it waits for 1.0.1. If the agent files (9.16 to 9.19) aren't merged by T0 + 52, they move to 1.1, the tag keeps its date, and the parent revision moves Goal 11's "Safe" part with them.

## How every pull request is held

*   One change. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo deny check`, and `gitleaks` in CI.
*   A new feature or format starts as a design in `docs/designs/`, reviewed by fresh-context reviewers, approved by the maintainer, before its code.
*   A change to what a new user sees runs `scripts/first-run-check.sh`; a hook change runs `scripts/setup-e2e/run.sh` with the real Claude Code and Codex CLIs.
*   A change on a hot path reports its before and after numbers against `budgets.toml` once Stage 8 lands.
*   Every refusal hippo prints names the one command that works. No output asks the person to copy a list of commands.

## Budgets

Provisional until Stage 8's baseline confirms or replaces each one. Stage 8 puts them in `budgets.toml`, and CI fails a change that breaks one.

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

**Risk:** a user-level hook gives two blocks, or misses a profile. **Done when:** setup-e2e passes with two profiles and a worktree (it does since #191), and `doctor --coverage` reads 99% or more over 14 days on the maintainer's machine, counted from I1 (coverage PRs 8 and 9 installed), with the p95 start time recorded. `coverage.md` asks for the 14 days after "one release"; counting from I1 instead lets the window close before the tag, and the parent revision records it.

## Stage 2: the repeats audit

**Goal 8, first reading.** Does `hippo stats repeats` count real repeats? No child design; the method is written into the eval file before the data.

| PR | What | Proof |
|---|---|---|
| 2.1 | `hippo stats repeats --sample 100 --json --out <file>`: a deterministic sample for labelling, written outside the repository. The method (what counts as a real repeat, the window, the seed) in `docs/eval/repeats-<date>.md`, before any label. | Same seed, same sample. |
| 2.2 | Metric fixes, if fewer than 70% of the labels are real: one test per kind of miscount. | The relabelled sample passes 70%. |
| 2.3 | The first reading at T0 + 28: the rate in the four weeks before T0 and after, with counts, not only a rate. | Published, positive or negative. Only the shape of the sample is published, never its text. |

**Risk:** four weeks of one person's history is noisy. The eval states counts and the method fixed in advance.

## Stage 3: one memory per person

**Goal 3.** One `$HIPPO_HOME` for every profile, agent and repository. Too big for one design: merging homes is a data migration with its own failure modes, so it gets its own.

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

**Risk:** the backfill, and a merge that loses or doubles rules. **Done when:** on copies of the maintainer's three homes (`~/.hippo`, `~/.hippo-borrro`, `~/.hippo-hostpog`), dry-run counts equal applied counts, `--undo` restores an identical file tree, and each repository's start block holds the union of the homes' rules. Installed at T0 + 28, after the first reading.

## Stage 4: rules that don't pile up

**Goal 7.** A rule that passes the gates is kept without waiting, shown in the digest with its undo; everything else waits for the person. Design: `lesson-gates.md`, one design in three PR groups. Today an agent may keep only a lesson asked in the last 24 hours (`agent_may_decide`, `cmd/lessons.rs` line 126), which is why an agent hands the person `hippo lessons keep <id>` commands.

All three groups are built in weeks 1 to 4 and installed together at I2, so the first reading measures delivery alone (see the calendar's confounds).

**Group A: the person stops being the agent's clerk**

| PR | What |
|---|---|
| 4.1 | `hippo digest`, built on `hippo-view`'s `night::morning`, with `state/digest.json`. |
| 4.2 | The daily summary in the first start block, and at most one ask per local day on the machine. Today `lessons::ask` offers up to `ASK_MAX` (3) pending rules and quiets each one it shows for 24 hours, so with one home and a queue nearly every session would open with questions. hippo's own lines capped at 5 lines and 600 bytes. |
| 4.3 | **The in-session keep.** When the person says "remember this", the agent runs one command with the rule and a quote. hippo checks in code that the quote is in a turn the person typed in that live session's transcript, and that the default-deny check passes; then a fresh-context review checks the rule against the quote and writes its receipt, and only a confirming receipt keeps the rule, listed in the digest with its undo. Otherwise the rule waits for the person. An agent never decides alone on a safety-related rule. `lesson-gates.md` must say why the person's own words plus a receipt can stand in for the three-sessions evidence other rules need, and settle the new `kept.by` value; the parent revision records it. |
| 4.4 | One verb set: `hippo keep`, `hippo dismiss` and `hippo undo <id>` act on any id, with `lessons …` kept as aliases, instead of three undo commands across lessons, memory and revert. |

**Group B**

| PR | What |
|---|---|
| 4.9 | Memory sources (`CLAUDE.md`, `AGENTS.md`, the agents' memory files) become context the lessons pass reads, not lessons it drafts; a one-time migration retires their pending lessons with `retired_reason = "source-file"`, with a dry run. Files: `hippo-core/src/lessons.rs`, the lessons pass, `cmd/lessons.rs`. Test: a home with pending source-file lessons, migrated twice, retires each once and keeps every other lesson byte for byte. Stage 9's `agent-files.md` starts from this result. |

**Group C**

| PR | What |
|---|---|
| 4.5 | `lessons/gates.rs` as a pure function, with `hippo lessons gates --explain <id>`. |
| 4.6 | `auto_keep` by scope, with the check that evidence comes from turns the person typed. |
| 4.7 | The brake (`state/brake.json`) and `hippo lessons auto on`. |
| 4.8 | On by default; `hippo stats lessons`. |

**Risk:** the default-deny check blocks nearly everything. It runs over the 33 lessons the maintainer kept while the design is written; below half passing, the classes are revisited before any code. **Done when:** fixtures quoting tool output, relayed turns and injected text all wait; every rule kept without the person appears in the next digest with an undo that works (Goal 7), tested end to end; and the queue doesn't grow over the four weeks after I2 on the maintainer's machine.

## Stage 5: the first ten minutes

**Goal 12.** One command from install to the first kept rule. Design: `first-run.md`.

| PR | What |
|---|---|
| 5.1 | `hippo_core::onboard`: the resumable steps (detect, index, summary, draft with consent, keep, deliver, schedule), with resume tests at each step. |
| 5.2 | The no-model summary of repeated corrections. Indexing starts with the newest 30 days, shows the result, and fills in the rest in the background, so a 12 GB history doesn't hold up the first minute. |
| 5.3 | `hippo` with no arguments: the flow on a new machine, the digest on a set-up one; `setup` and `start` become other names for it. |
| 5.4 | Draft and keep, tested with a fake model runner. |
| 5.5 | The Claude Code and Codex skills run `onboard`. |
| 5.6 | The `first-run` CI job, timing both budgets on the synthetic home and a 2 GB generated history. |
| 5.7 | The Homebrew tap. |
| 5.8 | The terminal recording and the two-line quick start (`README.md`, `quick-start.md`, `install.md`). Unblocks cuts PR 4. |
| 5.9 | The `npx` package, last: a scoped name, checked on the registry before the design names it. |

**Risk:** the first minute on a large history. **Done when:** the `first-run` job holds both budgets; a parity test drives `onboard` through the CLI and both agent skills and finds the same steps, the same state file and the same result (Goal 12); and one run by hand on a fresh macOS account with real agents holds both budgets too.

## Stage 6: cuts

**Goal 10, the engine's part.** Design: `cuts.md` (#168).

| PR | What |
|---|---|
| #168 | The design. Merged. |
| #169 | Remove the community feed server and its fixtures. Merged. |
| #171 | Remove the `card` command. `scripts/release.sh`, which runs only on a tag, was run once by hand before merging. Merged. |
| #170 | Move `demo-home.sh` to `scripts/`; `brief` and `fleet` get their own test. Merged. |
| 6.4 | Remove `hippo view` and the site's live demo, once Stage 5's recording replaces it. |
| #193 | Remove today's GPUI app (`app/`), its CI and release jobs, `hippo app` and `install.sh --app`'s download (decision 2). Merged. |
| 6.6 | Remove the `hippo-view` modules only the app read: `briefing`, `changes`, `conversation`, `finder`, `fuzzy`, `manage`, `markdown`, `memory`, `notepage`, `onboarding`, `pulse`, `sessions` and `setup`; and outside `night`, every item no CLI command reaches (the app's Home and editions, `brain::view`, `dreaming::view` and their tests). The `night` modules are kept models (`cuts.md`); only `night::counts::Counts` goes, with `hippo view` in 6.4. Done: `replay` is the day counts `hippo start` prints, `digest::parse` reads the two sections Morning reads, `Dreaming` keeps only `runs`, and `correction.rs` is gone. Still to check: Home and editions, `brain::view`, `dreaming::view`. |

**Done when:** the workspace builds, tests and passes clippy without them, `tests/docs_current.rs` passes, and each PR reports the lines it removed, and together they remove 90 000 lines or more (Goal 10).

## Stage 7: backup and restore

**Goals 2, 4 and 5.** Design: `backup.md`, with erasure (`forget`) as its own section and a fresh-context security review before code.

**What this plan assumes, for the design to confirm:**
*   **hippo spawns the `restic` binary,** rather than linking `rustic_core` or shipping a separate `hippo-sync`. `forget` needs `rewrite`, which restic has; the repository must open with plain restic anyway; and `rustic_core`'s bucket backends would bring a large async dependency tree. Invariant 6 becomes "only `backup.rs` spawns `restic`", with a test. Homebrew depends on restic; elsewhere setup offers a pinned, checksummed download. The key goes by `--password-command` or a pipe, never in the environment.
*   **The recovery key:** shown at setup, three of its words asked back, offered to save to a file; `hippo backup key show` for the person (never an agent), since the key is in the keychain while the machine lives.

| PR | What |
|---|---|
| 7.0 | Spike: restic `rewrite` and `prune` times, and how well one night's index copy deduplicates, on a copy of the real 6.5 GB home on this Mac. Numbers go into the design. If a night adds more than a tenth of the index's size, the copy is weekly. Also: does an ad-hoc signed `hippo`, rebuilt as an upgrade would, still read its keychain item without a prompt? |
| 7.1 | `forgotten.json` (keyed hashes) and local `forget`, with the store-table test and the raw-byte scan. Lands early, so every later store must register with it. `forget --delete-transcript` removes the agent's own transcript file too, with the person's confirmation. |
| 7.1a | Only if 7.0 finds the prompt: the release job signs the CLI binaries under Treato's Developer ID (decision 3), so the keychain item's access survives an upgrade. Before 7.2. |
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

**Goal 6.** Design: `incremental.md`, drafted in week 0 so the compiled start block is settled before Stages 4 and 9 add to the start block.

| PR | What |
|---|---|
| 8.1 | Benches and the 0.8.6 baseline on a named machine, measured in week 0. |
| 8.2 | `budgets.toml` and the `bench` CI job. Instruction counts miss file I/O, which dominates the hook, so the hook is also timed wall-clock in the job. |
| 8.3 | `bolero` fuzz targets for the parsers and the redactor, as property tests under `cargo test`; coverage-guided runs nightly, not blocking. |
| 8.4 | The compiled start block per scope: written when a rule or item changes, read whole by the hook, so a hook run no longer reads every lesson file. A rules-only first step, `cache/rules.json` (`docs/designs/rules-cache.md`), serves the kept rules and the ask; comes before 4.2 and 9.6, which add their own entries to `cache/`. |
| 8.5 on | One PR per fix the profile points to, each with its before and after numbers: watermarks, PRAGMAs. Index format 3 only if a fix needs it: scope already lives in an added table. |

**Done when:** every budget holds in CI and the maintainer's p95 start time is under budget.

## Stage 9: memory beyond corrections

**Goal 11.** Facts, decisions and open work besides rules; nightly upkeep; proposals for the agents' own memory files. Too big for one design; three, each reviewed, the last with a security review.

**`memory-items.md`**

| PR | What |
|---|---|
| 9.1 | The item store and the `hippo-memory/1` format; Goal 9's round trip with an added `team` scope. |
| 9.2 | Open work, built in code with no model, and its delivery. Can start before the first reading. |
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
*   14 days after I3 on the maintainer's machine with no stale or duplicate item delivered.

## Stage 10: the desktop app

**Goal 13**, released as 1.1 (decision 1); today's GPUI app is already gone (decision 2). Design: [`desktop.md`](designs/desktop.md), in draft, reviewed before code. A Rune app with Welcome, Home, Memory, Activity and Settings, search (⌘K), the menu-bar item and the bundled CLI, reading `hippo-view`, with no write path the CLI lacks. Released through `release.yml` with Developer ID signing under Treato's team, notarisation and stapling (decision 3), a Homebrew cask and `hippo app install` with signature checks.

**Done when:** every screen renders headless from the synthetic home, light and dark, with its element tree checked, and the app installs from the cask, notarised, on a Mac that has never run hippo.

## Stage 11: the second reading

At T0 + 56: the repeat rate four weeks before and after Stage 4; 100 labelled misses of rules and facts, with the share that shares no word stem with the prompt that should have found them; the vector-search decision that follows; both readings in `README.md`, positive or negative.

## Before the tag

*   `doctor --coverage` at 99% or more over 14 days on the maintainer's machine.
*   The maintainer's memory restored onto a second macOS account, `hippo check --read-data` passing, deleted sessions searchable.
*   `hippo memory check`: no stale or duplicate item in any start block delivered over 14 days.
*   Both readings published.
*   The first run timed by hand on a fresh account with real agents.
*   Every budget held in CI.

## The parent revision

One PR to `hippo-1.0.md` before the next child design is written against it, since it is behind `coverage.md`:
*   automated sessions rated outside the 99%;
*   the hook log kept 105 weeks;
*   scope in an added table, so no index format 3 for it;
*   `settings.json` copies listed, not removed;
*   decisions 1 and 2 (the new app and Goal 13 as 1.1; today's app removed in 1.0's cuts, so Goal 10 stays in 1.0) and the stage splits above;
*   backup through the `restic` binary, as Stage 7 assumes;
*   Goal 8's method fixed before its data;
*   Goal 1's 14 days counted from I1, not from a release;
*   the in-session keep (4.3): the person's own words and a fresh-context receipt in place of three sessions' evidence;
*   Goal 4 proved on a second macOS account, not a second machine;
*   the agent files and Goal 11's "Safe" part to 1.1, if the slip rule fires.

## What the maintainer does

Most of the work is the agent's. These steps are the maintainer's, because they need the maintainer's judgement, private history or accounts:

*   **This week:** install `main` (I0, which sets T0) and record it in `docs/eval/installs.md`; label the repeats sample.
*   **At each install point (I1, I2, I3):** install the named commit, the same way, and record it.
*   **As each design is ready:** approve it after its review (about ten designs in eight weeks).
*   **Stage 3:** run the home merge on the real homes after its dry run.
*   **Stage 7:** keep the recovery key; run the restore onto a second account.
*   **Stage 10:** create the Developer ID certificate and the notary key.
*   **At T0 + 28 and T0 + 56:** the readings' labels.
