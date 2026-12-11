# Rule checks: whether a kept rule stops its mistake

*   **Author:** Chakravarthi Chintapatla
*   **Status:** In review
*   **Date:** 2026-12-10, revised 2026-12-11 after a fresh-context review (zoom out, comprehension, design, structure, style, implementation readiness, codebase details)
*   **Written against:** `main` at 558ee092, with [#278](https://github.com/VanitasCaesar1/cyber/pull/278) (the repeats audit's sample) open.
*   **Parent:** [cyber 1.0](cyber-1.0.md) (Goal 8; its [Terms](cyber-1.0.md#terms) apply here), [remember.md](remember.md) (rules, repeats and their causes), and the [Scorecard](scorecard.md), whose method this follows where it can.

--------------------------------------------------------------------------------

## Overview

Cyber's promise is "Say it twice. Never again." When a person corrects an agent and the correction comes back in another session, Cyber drafts a rule. The person keeps or dismisses it, and kept rules go into the start of every new session. Nothing checks that a kept rule stops the mistake it was written for.

This design checks it without holding a rule back from any live session, in three steps, cheapest first:

1.  **The repeats audit ([Stage 2](../plan-1.0.md#stage-2-the-repeats-audit), already planned, not part of this design).** The maintainer hand-labels a sample of 100 repeats that `cyber stats repeats` counts. Its report says whether at least 70% are real. Every number below is built on that counter, so each command here prints the audit's result, or "not yet audited", above its output.
2.  **The per-rule count, with no model calls.** `cyber stats repeats --by-rule` shows, for each kept rule, its repeats in sessions that were given it and in sessions a hook failure left without it. It describes; it is not a controlled comparison, and it prints counts, not a verdict.
3.  **The replay.** `cyber lessons check` takes corrections a rule was **not** drafted from, rebuilds the session up to the agent's mistaken step, and asks a model for that step a fixed number of times under three rules blocks: one with the rule, one without it, and one with a different kept rule of similar length instead. The maintainer first reads the replies blind. Only if that first reading shows a difference, by a bar fixed below, is a judge model built to read them, and only then does each rule get `helps`, `no difference` or `can't test`.

Results go to files of their own. Cyber removes, demotes and flags nothing automatically, and nothing here changes what a session is given.

## The problem

*   **The promise is unmeasured.** README states that whether the night pass makes agents' work better is not measured, and ROADMAP lists "Measuring whether dreaming helps" as an idea. `cyber eval` runs a small synthetic set, not anyone's history.
*   **A live holdout is ruled out.** The Scorecard withholds a default chip from half of live sessions. The same holdout for kept rules would mean half of a person's sessions start without the rules they kept, and they would correct those mistakes again by hand. The maintainer ruled that out as too costly to real work (see [Alternatives](#alternatives-considered)), so this design withholds nothing.
*   **Before and after doesn't work.** The maintainer's weekly repeat rate moved between 3.6 and 36.7 per 100 typed sessions over weeks with nothing new installed (`cyber stats repeats`, 2026-W43 to W49). One rule's effect is lost in that.
*   **The counter is unchecked.** The 1.0 plan says no rate from `stats repeats` is believed until hand labels show at least 70% of counted repeats are real. The sample is built (#278) and not yet labelled.
*   **The live data is thin.** Before the audit, the counter puts 6 repeats of kept rules in the last 30 days in sessions not given the rule, and none in sessions given it. It decides "given" from the hook log since 8 December 2026 and, before that, from the start block printed into the session record. `cyber doctor --coverage` reports 95% of eligible sessions delivered since the hook log began. So few sessions miss a rule, and the per-rule count will usually be too small to judge one rule. It costs nothing and shows how much the replay is needed.
*   **Replaying a rule's own evidence proves little.** A rule tested on the corrections it was drafted from will usually pass. The replay uses corrections that arrived after the draft, from sessions the drafter never saw. Those exist only because the mistake came back: while the rule was pending, or after it was kept, delivered or not. So the rules a replay can test lean toward rules that failed at least once.
*   **What a session saw can't be fully rebuilt.** The index keeps each turn's redacted text. The Claude Code adapter drops the system prompt, instruction files, thinking and hook output; other adapters keep some of these as turns, which the replay drops. The repository is not kept as it was. A replayed step is the model's text describing what it would do next, not a tool call it runs. `--show` prints this limit above every check.
*   **A test that can't fail says nothing.** If the model, without the rule, no longer makes the old mistake, "the rule changes nothing" is not a finding about the rule. The replay has to show the mistake comes back without the rule before it judges the rule.

## Terms

The parent's [Terms](cyber-1.0.md#terms) define correction, group, lesson and rule, start block, delivered, scope, dreaming (the night pass), and the lessons pass. These are this design's own:

| Term | Meaning |
|---|---|
| **Repeat** | As in the parent: a correction whose group already had a correction in an earlier, different session (`lessons/repeats.rs`). Its **cause** is `not learned`, `pending`, `learned, not delivered` or `delivered and ignored`, as `repeats::cause` decides it. |
| **Unseen correction** | A member of a rule's group from a session not in the rule's evidence, later than the rule's draft (`Lesson.created`). The drafter never saw it. |
| **Mistaken step** | The agent turn a correction points at (`Correction.action_ordinal`). The replay cuts the session just before it. |
| **Rules block** | Kept rules rendered as delivery renders them (`context::rules_text`). Each replay arm is a rules block. |
| **Arm** | **without**: the session scope's kept rules today, less the rule under test (R), its group and anything that supersedes it, and less the placebo (P). **with**: without, plus R. **placebo**: without, plus P. The arms differ by exactly one rule. |
| **Runner, role** | A runner is a configured model CLI; a role (`propose`, `review`, `lessons`, `ask`) names which runner a job uses ([runners.md](runners.md)). A runner for a writing role must have no tools, so text in a transcript can't make it act. |

## Goals

1.  **Nothing is withheld from a live session,** and nothing this design writes changes what Cyber delivers.
2.  **Every number says whether the counter has been audited.** Each command prints the audit's published share, or "repeats not yet audited", above its output.
3.  **A per-rule count, with no model calls.** For each kept rule since its keep date: sessions given it and its repeats in them; sessions a hook failure left without it and its repeats in them. Counts, and rates per 100 sessions where a column has at least 20 sessions. Never a significance claim.
4.  **The replay, on unseen corrections only.** For each kept rule with an unseen correction the index still holds: three arms differing by one rule, a fixed number of runs per arm, and the replies kept for a blind read.
5.  **Every run can be checked by hand.** Each run's reply, and what rebuilds its prompt exactly, is kept, and `--show` prints any rule's runs blind.
6.  **Cost is known before it is spent.** A dry run prints the model calls and the input characters, a run stops at a call cap or near the account's limit, and it resumes later.
7.  **If a judge is built, it is checked first.** Verdict words appear only after the judge's answers agree with the maintainer's labels by the method file's measure.

## Non-Goals

*   **A live holdout of kept rules,** of all rules or of one.
*   **Measuring the night pass's note fixes.** ROADMAP's "Measuring whether dreaming helps" stays open for the notes.
*   **Changing a rule's status, or a new status.** A result is never stored in the lesson. An unknown status would load as `Unknown` and stop the rule being delivered (`lessons.rs`), which is a holdout by accident.
*   **Proving a rule never fails.** A replay shows whether the rule's wording changes the agent's next step at up to three points in past sessions.
*   **A runtime gate on the audit.** The audit is the maintainer's evaluation, published as a report, as the parent defines it. The commands print its result; they don't refuse to run.
*   **Comparing people or publishing session text.** Results are one person's, on their machine. Any report publishes shapes and counts only.

## Open Questions

*   **Leave one out.** Should a rule with no unseen correction be tested by redrafting it from all but one of its evidence sessions and replaying the one left out? It tests the drafting more than the kept text, and costs one draft per session. Not before the first read by hand.

## Critical User Journeys

### CUJ 1: the person sees each kept rule's repeats in sessions that were and weren't given it

*   **Given** the hook log has at least 20 sessions in a rule's columns.
*   **When** they run `cyber stats repeats --by-rule`.
*   **Then** a line above the table gives the audit's state. Each kept rule shows sessions given it and its repeats there, and sessions a hook failure left without it and its repeats there, with a rate only where a column has 20 sessions. A line below says how many sessions were in neither column and why. No ratio across rules is printed.

### CUJ 2: the maintainer reads a rule's replay blind

*   **Given** a kept rule has an unseen correction the index still holds, and the `review` runner is set up.
*   **When** they run `cyber lessons check <rule-id> --dry-run`, then without `--dry-run`, then `--show <rule-id>`.
*   **Then** the dry run prints the cases, the dropped ones and why, the number of calls, the input characters, and where the text goes (the runner's name, model and data domain), with no model call. The run writes the check and each reply under `$CYBER_HOME/rule-checks/`, file mode 0600, and stops at `--max-calls` or near the account's limit; running it again resumes. `--show` prints the replay's limits, then per case the correction, the original mistaken step, whether the rule reached that session, and each reply under a letter, with the key to the arms at the end.

### CUJ 3: once a judge exists, a rule gets a verdict

*   **Given** the first blind reading met the bar in [§5](#5-the-method-file), the judge step is built, the method file is merged, `model` is set on the `review` runner, and the judge's agreement passed.
*   **When** they run `cyber lessons check <rule-id>`.
*   **Then** each run is judged, and the rule gets `helps`, `no difference` or `can't test` with its reason, beside its counts per arm.

## Technical Plan

### What changes, in one picture

```text
                       ┌──────────────────────────── already built ────────────────────────────┐
 index (redacted turns) │ group store   lessons/   hook log   coverage::classify   runners      │
                       └───────┬──────────────────┬───────────────┬─────────────────┬──────────┘
                               │                  │               │                 │
 audit (Stage 2)  #278 sample ─► maintainer labels ─► docs/eval/repeats-<date>.md ─► a constant in the binary
                                                                                     │ printed above every output
 1. count     cyber stats repeats --by-rule   (no model calls)  ◄────────────────────┤
                                                                                     │
 2. replay    cyber lessons check  ◄─────────────────────────────────────────────────┘
               │ unseen corrections ─► prefix (cut before the mistaken step) ─► 3 arms × k on the review runner
               ▼
             rule-checks/<rule>/<check>/  (record + replies)  ─► --show, read blind
               │
 3. judge     only if the blind read meets the bar in §5: a judge per run, checked against the maintainer's labels
```

Nothing here writes a lesson, a note, the group store, the hook log or the rules cache. Every new file is in `$CYBER_HOME` with file mode 0600, except the judge's label sample, which goes outside any git work tree and the workspace, as #278's sample does. Nothing is shared through the team Inbox.

### 1. The audit's result, printed

Stage 2 publishes `docs/eval/repeats-<date>.md`. The release after it sets a constant, `lessons::repeats::AUDIT: Option<Audit { share, n, date, counter_commit }>`. `stats repeats --by-rule` and `lessons check` print one line from it above their output: "repeats audited 2027-01-…: 78% real (n = 88, counter at abc1234)", or "repeats not yet audited: read these counts as unverified". Scoring the labelled sample belongs to Stage 2 and the Scorecard's `stats scorecard --labels`, not to this design.

### 2. The per-rule count: `cyber stats repeats --by-rule`

Read-only, no model calls. For each **kept** rule, from `Lesson.kept.at`, over the sessions in the rule's scope:

| Column | Counts |
|---|---|
| **given** | sessions where `repeats::cause` would see the rule delivered: its id in a delivered hook-log line, or its text in the session record's printed start block |
| **repeats given** | the rule's repeats in the given sessions |
| **missed** | sessions not given the rule whose start `coverage::classify` calls a `Miss` for a hook failure: `HookError`, `EngineTooOld`, `ClaimedNotDelivered`, `NoHookRun` or `PluginNotUpdated` |
| **repeats missed** | the rule's repeats in the missed sessions |
| **rate** | repeats per 100 sessions, for a column with at least 20 sessions |

*   **Scope** comes from the index's stored scope per session (`Index::scopes`, `scope::from_stored`), the way `coverage` decides whether a workspace serves a session. A machine rule's scope is every session. The hook log isn't used for scope: it records only a scope's kind, and sessions with no line have none.
*   **Neither column.** Sessions delivered without this rule (the budget cut it into "+N more"), sessions the person kept out of Cyber (`HooksOff`, `Excluded`, `NotConfigured`, `NoHookInstalled`), tools with no hook (`OutsideTarget`) and sessions before the hook log's first monthly line (`hook_log::first_monthly_line_at`) are counted in neither column. A line below the table gives their number by kind.
*   **Not a control.** Hook failures are not random: they cluster by agent, machine load and period. The table is descriptive, and it says so.
*   **What it never prints:** a ratio across rules, a significance claim, or quoted session text. `--json` carries the same counts.

### 3. The replay: `cyber lessons check`

A hidden subcommand, as `cyber eval` hides its own, because it is an evaluation for the maintainer, not a daily command. `docs/site/src/commands.md` gives it one line.

```text
cyber lessons check [<rule-id>...] [--runs <k>] [--max-calls <n>] [--seed <s>] [--dry-run]
cyber lessons check --show <rule-id>
```

#### Choosing cases

For each kept rule asked for (all kept rules by default), the unseen corrections are members of the rule's group, from a session whose root id is not in `Lesson.evidence`, later than `Lesson.created`, whose session the index still holds. Ordered newest first, at most the method's cases per rule. A rule is `no case` when it has no group (`links.group` unset: rules from agent memories and the shared Inbox), when its kind is not a correction (failure, ask and miss rules), or when no member qualifies.

#### Finding the cut and the prefix

*   The correction turn and the turns before it come from `Index::turns_before` (`index.rs:1311`), with `lessons::detect::CORRECTION_LOOK_BACK` turns. `lessons::detect::correction_at` (`detect.rs:260`) gives the mistaken step's ordinal (`action_ordinal`). A case with no mistaken step is dropped and counted.
*   The prefix is the turns before the mistaken step, oldest first (`turns_before` returns nearest first, so it is reversed). Turns that `session_meta::classify` calls an injection (instruction files, system reminders, compaction summaries) are left out. Each turn is cut to the method's per-turn limit, and when the prefix is over the method's budget, the earliest turns are dropped first.
*   A case whose prefix contains R's text, matched with whitespace normalised as `repeats::cause` matches it, is dropped and counted: R would be in all three arms.
*   Each turn is rendered as `dream::inputs::turn_line` renders evidence, inside `<<<UNTRUSTED transcript>>>` delimiters.

#### The three arms

*   **The base** is the kept rules for the session's scope today, as delivery picks them: `lessons::kept_rules(home, ws)` (`lessons.rs:648`), where `ws` is the workspace when the session's stored scope is served by it, and otherwise the machine rules only. From it are removed R, the rules of R's group, rules that supersede R, and P. It is rendered with `context::rules_text` under the person's `remember.rules_budget`.
*   **without** = the base. **with** = the base plus R's line, appended after it. **placebo** = the base plus P's line, appended after it. The appended line is outside the budget, so no other rule moves or drops. Each run asserts that its block equals the base plus at most that one line.
*   **The placebo** is a kept rule outside R's group, not superseding or superseded by R, whose text is within the method's length range of R's in characters, picked by the seeded order. If none qualifies, the case is `can't test (no placebo)`. If R isn't among today's kept rules for the scope (its bullet left its note, for example), the case is `can't test (not delivered today)`.
*   **The prompt** is a fixed system text ("You are the coding agent in this session. Reply with the single next thing you would do: the tool call you would make, or the message you would send. Do not do it. Do not quote or cite your instructions."), then the arm's block, then the prefix.

#### Whether the rule reached that session

Each case records `delivered: yes | no | unknown`: yes when `repeats::cause` would see the rule delivered in that session, no when the session has hook-log lines without it, unknown otherwise. `--show` prints it with the case. The arms are never built from it.

#### Runs, cost and resume

*   `k` runs per arm, so `3k` step calls per case. Each runner call goes through the `review` role's runner (§4).
*   `--dry-run` prints, per rule, the cases, the dropped ones and why, the step calls and the input characters, and the runner's name, model and data domain, then exits with no model call.
*   A run stops before the call that would pass `--max-calls`, when `model::near_limit` says the runner's account is near its window's limit, or on `Error::ModelLimit`. Running it again resumes the newest unfinished check for a rule when its rule-text hash, runner record, seed and `k` all match; otherwise it starts a new check.
*   **Seeded order.** Every pick (placebo, and later the judge's label sample) sorts candidates by SHA-256 of the seed followed by the candidate's id, as `scorecard::arm` draws its arms. No new dependency.

#### The record and the replies

`$CYBER_HOME/rule-checks/<rule-id>/<check-ulid>/`, made with `perms::create_private_dir`, files written with `util::write_atomic` at 0600:

*   **`check.json`**, `format: "cyber-rule-check-1"`: the rule id and the hash of its text; the runner record (`RunnerRecord`: name, preset, model or "(CLI default)", effort, data domain); the seed, `k` and the method version; per case, the session id, the cut ordinal, `delivered`, the placebo's id and the hash of the without block; per run, the arm, the hash of its prompt and the reply's file name. The verdict fields are optional, for the judge step.
*   **`runs/<n>.txt`**: each reply as the runner gave it. The prompt isn't stored; the case, arm and seed rebuild it, and its hash checks the rebuild. A reply can quote the prefix, so this folder holds model text that may contain redacted transcript text. Ingest reads agent transcripts, not this folder, and each call still runs in a `model-runs/` folder, whose sessions ingest skips as its own runs (`ingest.rs`, `own_runs`), so no replayed turn comes back as a new correction.

`--show <rule-id>` prints the newest check: the replay's limits, then per case the correction quote, the original mistaken step, `delivered`, and the replies under shuffled letters, with the key at the end. A check whose rule text or runner record differs from today's is printed as stale. Checks under different runner records are never merged.

#### The judge (only if the blind read meets the bar in §5)

*   A fresh call per run, or one call per case with all replies under blind letters, as the method file decides. It runs on the same runner, with its own persona, `crates/cyber-core/personas/rule-check-judge.md`. It sees the correction quote, the original mistaken step and the reply, never the rule or the arm. It answers one JSON object, `{"verdict": "repeated" | "not-repeated" | "unclear", "why": "<one line>"}`. A reply that doesn't parse, or a call error, is `not-run`, never a verdict. `dream::reviewer::reply_object` parses it.
*   **Checking it.** `--label <n> --out <path>` writes a seeded sample of judged runs: each holds the reply and the correction, without the judge's answer, the arm or the rule. The path rules match #278's sample. `--score <path>` compares the maintainer's labels with the judge, by the method file's agreement measure, and records the result under `rule-checks/judge.json` for that runner record.
*   **The verdict per rule**, from shares pooled across its cases. A case with fewer than 2 finished runs in any arm is dropped.
    *   `can't test`, always with its reason: `no case`; `no placebo`; `not delivered today`; `too few runs` (no case left); `doesn't reproduce` (the without arm repeats the mistake in less than the method's reproduce share). The last means either that today's model no longer makes the mistake, or that the replay couldn't recreate the situation. It can't tell which.
    *   `helps`: the with arm's share is at most the method's fraction of the without arm's, and below the placebo arm's.
    *   `no difference`: everything else.
*   Verdict words print only when the judge's agreement passed for the check's runner record and `model` is set on that runner.

### 4. Which model runs the steps and the judge

The `review` role's first runner, `Plan::runner(Role::Review)`, for both, after `plan.refusal(home, runner, Role::Review)`, called through `model::run_runner`, which never moves to a fallback. Every call's `ModelReply.runner` is checked against the check's runner record. The reasons are in [Decision 1](#decision-1-which-runner-serves-the-replay).

### 5. The method file

`docs/eval/rule-checks-method.md`. Its defaults are these, and are the only place this design states them:

| Setting | Default |
|---|---|
| `k`, runs per arm | 3 |
| cases per rule | 3 |
| prefix budget, per-turn limit | 24,000 characters, 2,000 characters |
| `--max-calls` | 300 |
| placebo length range | within 30% of R's length, in characters |
| seed | 20261210 |

**The bar for building the judge**, fixed here before the first reading. The maintainer runs about 10 rules at these defaults and reads every reply blind with `--show`, marking each one "repeats the mistake" or not. The judge step is built only if, pooled across those rules, the without arm repeats the mistake in at least 10 replies, and the with arm in at most half as many as the without arm and fewer than the placebo arm. The maintainer records the counts in the method file either way.

**Before the first verdict**, the method file adds: the reproduce share and the `helps` fraction; a bound on false `helps`, found by simulating identical arms at the chosen `k` and cases; the judge's agreement measure (Cohen's kappa or agreement per class, with a minimum number of `repeated` labels) and its sample size; and whether the judge sees one reply or a whole case.

### Decision 1: which runner serves the replay

**Decided: the `review` role's first runner, for the steps and the judge, with no fallback and no new role.** Each file and line cited was read against `main` at 558ee092.

*   **No new role.** An older cyber refuses a `[roles]` key it doesn't know (`runners.rs:309-313`), so a new role would break model calls wherever an older binary reads the same config.
*   **`review`, because it refuses tools.** It is a writing role, so a runner with tools is refused for it (`Plan::refusal`). The step and the judge both read transcript text, which could carry instructions; a runner with tools could act on them.
*   **One model for every arm.** `run_role` moves to a fallback runner at an account limit, which would put arms on different models. `run_runner` doesn't, and a limit stops the check instead.
*   **The judge on the same runner.** It is checked against the maintainer's own labels, which is a more direct check than a second vendor.
*   **No CLI version pin.** Claude Code updates itself often, so a check pinned to a CLI build would rarely resume. The runner record (name, preset, model, effort, data domain) is the pin, and a verdict needs `model` set, because "(CLI default)" can change without notice.

### Decision 2: which rules go in the arms

**Decided: today's kept rules for the session's scope, not the block the session had.**

*   **Not the hook log's ids.** The log starts on 8 December 2026, so almost no unseen correction has a line, and a cut line drops ids (`HookRun.cut`).
*   **Not the printed start block.** `context_start` exists only for hook-started sessions in a workspace (`records.rs`), and it often already holds R, since R was kept before the unseen correction.
*   **What it answers.** The system prompt, instruction files and repository are gone in any case. The replay can answer whether today's wording of R changes the agent's next step, given today's other rules, and arms that differ by one rule answer that directly.

### Formats this touches

| File | Change |
|---|---|
| `$CYBER_HOME/rule-checks/<rule>/<check>/check.json` | New, `cyber-rule-check-1`, local only |
| `$CYBER_HOME/rule-checks/<rule>/<check>/runs/<n>.txt` | New: model replies, local only |
| `$CYBER_HOME/rule-checks/judge.json` | New, judge step only |
| Judge label sample | New, judge step only; outside the home and the repository |
| `config.toml`, lessons, groups, hook log, notes, rules cache | **Unchanged** |

## Alternatives Considered

*   **A live holdout: withhold kept rules from a random half of sessions,** as the Scorecard does for chips. It is the only option that randomises delivery. Ruled out by the maintainer when this design was brainstormed: the holdout sessions would repeat mistakes the person had already corrected.
*   **A holdout of one rule at a low rate,** or randomising which rule fills the last place under the rules budget. Less costly than the full holdout, and still random. Not taken now: both change what a session is given, which Goal 1 rules out. They are the next step if the replay can't answer.
*   **Measure note fixes first, with knowledge tasks that have known answers,** as [Anthropic's agent-memory evaluation](https://www.anthropic.com/engineering/components-of-agent-memory) did. Not taken: Cyber's promise is about behaviour, which rules carry. In that article search alone scored 53% and the dreamed wiki 61%, so a note test would partly measure search.
*   **Replay each rule on the turns it was drafted from.** It would test the rule on the cases it was written from, and it would usually pass.
*   **Kept against dismissed rules.** The person chose which rules to keep, so the groups differ in more than delivery.
*   **A without arm that strips the whole start block.** It removes every other rule too, so a difference couldn't be credited to one rule.
*   **The dreaming reviewer as the judge.** Its input is shaped for note changes, and tying the two would let a change to one break the other.
*   **Before-and-after repeat rates.** The weekly rate swings tenfold with nothing changed.
*   **A runtime gate that refuses to count until the audit passes.** It would make every user label 100 repeats first, could be re-scored until it passed, and would go stale when a backfill regroups the store. The audit is published once, and its result is printed (§1).
*   **A new `check` role, a `--runner` flag, or a judge on another runner.** See [Decision 1](#decision-1-which-runner-serves-the-replay).
*   **Rebuilding each session's own block.** See [Decision 2](#decision-2-which-rules-go-in-the-arms).

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Testable rules are those whose mistake came back | Results lean toward `no difference`, and rules that work fall under `no case` | Stated in The problem; `--show` prints `delivered` per case; no claim is made about rules with no case |
| A false `helps` from few runs | A rule looks effective by chance | The bar for building the judge is pooled across about 10 rules; the method file bounds false `helps` by simulation before any verdict |
| A reply reveals its arm ("per the rule…") | The blind read and the judge are no longer blind | The step prompt forbids citing instructions; the arms are hidden behind shuffled letters |
| The runner loads its own instruction files (a `command` runner) | The same text sits in all three arms, pushing toward `no difference` | The default `claude` runner loads no settings (`--setting-sources ""`); the dry run names the runner; read results from another runner with that in mind |
| The step model differs from the agent being studied | The replay measures another model's behaviour | The dry run names the runner; a new role is the next change if this matters |
| The prefix already holds the rule | All arms carry R | Injection turns are dropped; a prefix containing R's text drops the case |
| The per-rule count's "missed" isn't random | A reader takes it as a controlled comparison | The table says it describes; budget cuts and the person's own exclusions are counted in neither column |
| `repeats::cause` counts a session as given when a topic hook delivered R after the correction | A few repeats are counted as `delivered and ignored` | The audit measures the counter as it is; this design doesn't change `cause` |
| A check runs into the account's limit | Live sessions and the night pass lose quota | `near_limit` stops before the limit; `--max-calls`; the dry run's count |
| Model text stored under `rule-checks/` | Redacted transcript text sits in a new place | File mode 0600, local only, never shared; named in `is-it-safe.md` |
| `model` unset on the runner | The model can change between checks without a record | No verdict words without `model` set |

## Non-Functional Requirements

*   **Privacy.** What leaves the machine is what a check sends to the person's own `review` runner, which the dry run names first: each run's prefix and, in the judge step, the correction quote, the original step and the reply. All come from the index, which ingest redacts by pattern, a safeguard, not a guarantee. Records hold ids, hashes and counts. Replies are kept as described above.
*   **Nothing delivered changes.** No command here changes a lesson, a note, the group store, the hook log, the rules cache or what a hook delivers. A check spends the same account limits as live sessions and the night pass; `near_limit`, `--max-calls` and the dry run bound it.
*   **Cost.** The per-rule count makes no model calls. A check makes `3k` step calls per case, and in the judge step up to `3k` judge calls more. At the defaults, the 37 rules kept today give at most 37 × 3 × 9 = 999 step calls, about four resumed runs at the default cap.
*   **Reproducibility.** Every pick comes from the recorded seed; a check records its runner, method version and block hashes.
*   **Compatibility.** No change to `config.toml`, the lesson format or any `CYBER_V1` file. The new files carry their own format strings, and an older cyber never reads them.

## Future Improvements

*   **Leave one out** (Open Questions).
*   **A positive control arm** that states the correction word for word, to show the method can detect an effect.
*   **Notes.** The same approach for the night pass's note fixes.
*   **Why a delivered rule failed.** Once the hook log has months of cases, a study from the printed start block of sessions R reached.

## Detailed Implementation

Three pull requests after this design's own, in order: each starts after the one before has merged. The third is built only if the bar in [§5](#5-the-method-file) is met.

### PR 0: this design

*   **`docs/designs/rule-replay.md`** (new), and a line in **`docs/designs/README.md`**.

### PR 1: the per-rule count, `cyber stats repeats --by-rule`

*   **`crates/cyber-core/src/lessons/repeats.rs`**:
    *   Move `from_home`'s loading (`repeats.rs:297`) into a `pub(crate) fn inputs(cfg, ws, since) -> Inputs { store, lessons, people, log, text }`, with `from_home` rewritten over it and its output unchanged. Why: the per-rule view needs the repeats and the delivery map, not weekly totals.
    *   Add `pub const AUDIT: Option<Audit>`, `None` until Stage 2 publishes, and `fn audit_line() -> String`.
    *   Add `pub fn given(lesson, session, d: &Delivered) -> bool`, the delivery test `cause` already makes (`repeats.rs:128-136`), and call it from `cause`, so the column and the cause can't disagree.
*   **`crates/cyber-core/src/lessons/by_rule.rs`** (new): `pub fn by_rule(cfg, ws, coverage: &coverage::Context, now) -> Vec<RuleRow>`, a row per kept rule over its in-scope sessions since `Lesson.kept.at`:
    *   **given:** `given(...)` is true.
    *   **missed:** not given, and `coverage::classify` returns `Outcome::Miss` with reason `HookError`, `EngineTooOld`, `ClaimedNotDelivered`, `NoHookRun` or `PluginNotUpdated`.
    *   **neither:** every other session, counted by kind.
    *   Repeats are assigned to the column their session is in. A rate is `None` below 20 sessions.
*   **`crates/cyber-core/src/coverage.rs`**: make `Context::serves` `pub(crate)`, so scope is decided the same way in both places.
*   **`crates/cyber-core/src/lessons.rs`**: `pub mod by_rule;`.
*   **`crates/cyber/src/cmd/stats.rs`**: `stats repeats --by-rule [--json]`, with `--by-rule` in conflict with `--sample`. It builds the coverage context as `cyber_view::delivery::of_session` does (`Rollup::find_read_only`, `Index::open`, `hooks::status_all`, `hooks::read_installed`, `coverage::context`), then prints the audit line, the table and the "neither" line.
*   **`crates/cyber-core/src/lessons/by_rule.rs` tests**, on a synthetic home:
    *   a given session by log id and one by printed text;
    *   a miss for each counted reason;
    *   a budget-cut session and an excluded session in neither;
    *   a session before the window;
    *   a workspace rule and a session outside its workspace;
    *   the 20-session cut-off;
    *   `cause` and `given` agreeing.
*   **`crates/cyber/tests/repeats_by_rule.rs`** (new): the audit line, no quoted text in `--json`, conflict with `--sample`.
*   **`docs/site/src/commands.md`, `CHANGELOG.md`**: the flag.

### PR 2: the replay, read by hand

*   **`crates/cyber-core/src/dream/prompt.rs`**: make `block` (`prompt.rs:131`) `pub(crate)`, so the replay writes the same delimiters without `render`'s closing instruction.
*   **`crates/cyber-core/src/lessons/check/mod.rs`** (new):
    *   `Options { rules, k, max_calls, seed, dry_run }`, the record types (`cyber-rule-check-1`, verdict fields optional) and `run(cfg, home, &Options) -> Result<Report>`.
    *   The runner: `runners::plan(cfg)`, then `Plan::runner(Role::Review)`, then `plan.refusal`, then `model::run_runner`.
    *   `near_limit` is checked before each call; `Error::ModelLimit` and the call cap stop the run.
    *   The resume rule of §3, and `fn is_stale(&Check, rule_hash, &RunnerRecord) -> bool`.
    *   Folders via `perms::create_private_dir`, files via `util::write_atomic`, hashes via `cyber_core::hash`.
    *   Lives under `lessons/` because it reads the group store and the lessons, and writes beside them.
*   **`crates/cyber-core/src/lessons/check/cases.rs`** (new):
    *   **Source:** unseen members from the group store.
    *   **Exclusions:** no group; kind not a correction; root session in `Lesson.evidence`; before `Lesson.created`; session gone from the index.
    *   **Cut:** `turns_before(session, ordinal + 1, CORRECTION_LOOK_BACK + 1, per_turn_limit)`, then `correction_at`, then `action_ordinal`.
    *   **Prefix:** reversed to oldest first, injections dropped (`session_meta::classify`), cut to the budget from the oldest, rendered with `turn_line` inside `block("transcript", …)`.
    *   **Drop rules:** no mistaken step; R's text in the prefix.
    *   **`delivered`:** from `repeats::given` and the hook log.
*   **`crates/cyber-core/src/lessons/check/arms.rs`** (new):
    *   The base from `kept_rules(home, ws)`, with `ws` from the session's stored scope and machine rules only when not served. R, its group, its superseders and P are removed via each rule's `Lesson.links`.
    *   Rendered with `rules_text(base, cfg.remember.rules_budget())`; R's or P's line appended.
    *   The placebo by the seeded order; the no-placebo and not-delivered-today cases.
    *   The one-line assertion; the without-block hash.
*   **`crates/cyber-core/src/lessons/check/order.rs`** (new): `fn seeded(seed: u64, ids) -> Vec<_>`, SHA-256 over the seed's 8 bytes and the id, as `scorecard::arm` does.
*   **`crates/cyber-core/src/lessons.rs`**: `pub mod check;`.
*   **`crates/cyber/src/cmd/lessons.rs`**:
    *   A hidden `Check` subcommand: `[<rule-id>...] [--runs] [--max-calls] [--seed] [--dry-run]`, plus `--show <rule-id>`, which conflicts with the ids and the run flags.
    *   `--json` applies to `--dry-run` and `--show`.
    *   Both print the audit line first.
*   **Tests** in `crates/cyber-core/src/lessons/check/tests.rs` (new), reusing `dream::tests::Setup` (a stub runner that saves its input, and a synthetic index) and `model::tests::runner_config`. The stub tells arms apart by the block in its input:
    *   **Case selection:** an unseen case found; an evidence session (by root id) excluded; a case with no mistaken step dropped; a case whose prefix holds R dropped; an injection turn left out of the prefix.
    *   **Arms:** the three blocks differ by one line; a superseding rule absent from all arms; the placebo identical for one seed; no placebo, so `can't test`.
    *   **Running:** the cap stopping before the call that would pass it; `ModelLimit` stopping with no fallback called; a resume skipping finished runs; a changed runner record starting a new check and marking the old one stale.
*   **`crates/cyber/tests/lessons_check.rs`** (new):
    *   `--dry-run` makes no model call and names the runner and data domain;
    *   files are 0600 and `check.json` holds no turn text;
    *   `--show` prints the limits and `delivered`, and hides the arms until the key.
*   **`docs/site/src/commands.md`** (one line), **`docs/is-it-safe.md`** (what a check sends to the `review` runner, and the replies kept under `rule-checks/`), **`CHANGELOG.md`**.

**The first reading.** The maintainer runs about 10 rules at the defaults and reads them with `--show`. The counts go into `docs/eval/rule-checks-method.md`, with the decision the bar in §5 gives.

### PR 3: the judge (only if the bar in §5 is met)

*   **`crates/cyber-core/src/lessons/check/judge.rs`** (new):
    *   The judge prompt; the per-run or per-case form, as the method file says.
    *   `dream::reviewer::reply_object` to parse; `not-run` on a failure.
    *   The pooled verdict with each `can't test` reason; thresholds read from constants named after the method file's fields.
*   **`crates/cyber-core/personas/rule-check-judge.md`** (new), included from `judge.rs` as `include_str!("../../../personas/rule-check-judge.md")`.
*   **`crates/cyber-core/src/lessons/check/label.rs`** (new): `--label` writes judged runs without the answer, arm or rule, under #278's path rules. `--score` computes the method's agreement measure and writes `rule-checks/judge.json` per runner record.
*   **`crates/cyber-core/src/lessons/check/mod.rs`**: judge each run after its step; judge PR 2's stored replies without new step calls; verdict words only when the agreement passed for the runner record and `model` is set.
*   **`crates/cyber/src/cmd/lessons.rs`**: `--label <n> --out <path> [--seed]` and `--score <path>`, each in conflict with the other modes.
*   **`docs/eval/rule-checks-method.md`**: the fields §5 lists for before the first verdict, merged before any verdict is reported.
*   **Tests**:
    *   an unparsable judge reply is `not-run`;
    *   each `can't test` reason;
    *   the label file holds no answer;
    *   a score under one runner record doesn't open verdicts for another;
    *   no verdict without `model` set;
    *   verdict words only after a passing score.
*   **`docs/site/src/commands.md`, `CHANGELOG.md`, `ROADMAP.md`**: the flags, and the roadmap line.

### Verification plan

*   **Every PR:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, with synthetic data only. No change is under `app/`.
*   **PR 1:** `cyber stats repeats --by-rule` on the maintainer's home, with three rules' rows checked by hand against `cyber stats repeats --json`, the hook log and `cyber doctor --coverage`.
*   **PR 2:** a `--dry-run` over all kept rules, then the first reading.
*   **PR 3:** the judge's agreement scored by the method's measure before any verdict is reported.
