# The Scorecard's method

This file fixes how the [Scorecard](../designs/scorecard.md) is judged: who is compared, what is counted, the rule, the labelling and the checks. It is merged before the holdout is first turned on and before any data exists, so the verdict is read against rules written first. Every number and rule here is copied from the design, which says why each is what it is, except the settings the design leaves open; those are listed together in [Settings the design leaves open](#settings-the-design-leaves-open).

The question: do chips cut the corrections a person makes? The measurement is concurrent: while `scorecard_holdout` is on, one default pick in two on Claude Code and Codex is given the base and a one-line note instead of its chip, and the two arms are compared over the same weeks.

## What is compared

### Who gets an arm

At a session's first prompt, an arm is drawn only when all of these hold, each known before the draw:

1.  The holdout is on.
2.  A default applies: the first prompt names no chip, and the session has a default.
3.  The default's chip would be delivered: it exists, fits the cap and can be read.
4.  The agent is Claude Code (a profile with hippo's prompt hook) or Codex. Gemini CLI's default picks get the chip and no arm.
5.  The session is new: it has a real session id and no chip state. A resumed session that finds no state settles as `resumed` and gets no arm.
6.  It isn't a program's run, where the hook can tell: hippo's own runs, sub-agents, and a Claude Code session whose `CLAUDE_CODE_ENTRYPOINT` starts with `sdk-` get no arm. Runs the hook can't tell get an arm and are left out of the comparison by the rollup (below).

A chip the person names with a `chip:` line is never held out.

### The assignment

*   **The arm:** `holdout` when the first 8 bytes of `SHA-256("hippo-scorecard-1" ‖ session id)`, read as a big-endian number, are even; `chip` otherwise. The session id is the one the hook log records.
*   **The salt** is the string `hippo-scorecard-1`. It is public, and so is every arm: anyone can recompute each one from the hook log.
*   **One in two, fixed.** The setting is a switch, not a rate.

### Who is compared

A session is **compared** when both hold:

1.  **It has an arm:** a hook-log line for the session carries `arm`, and its time is in the window.
2.  **It is eligible:** the rollup has it with no parent, not automated, and an id without `-agent-`: the filter `detect::corrections` applies (`lessons/detect.rs`, `people_sessions`).

Both are fixed when the session starts, before the arm can matter. Nothing that happens after the draw removes a session: not what the person types, not whether anyone typed in it at all, not whether the chip arrived, and not a crossover.

**Sessions nobody typed in count, as zeros.** They are drawn into both arms alike. They lower both arms' means by the same factor, so they don't move the ratio; they raise the number of sessions needed. Counting only the sessions someone typed in would select on what happens after the draw, so it isn't done.

**Crossovers stay in.** A crossover is a held-out session that loaded a chip anyway: a later `chip:` line, or the agent asked. The ratio that decides is over every compared session, crossovers included. The ratio with crossovers left out is reported beside it and decides nothing.

### The outcome

**Corrections per compared session, counting at most 3 in one session, and 0 for a session with none.** A correction is a turn `detect::corrections` returns. The rule compares the two arms' means, chip over holdout.

The counts come from `detect::corrections` over the window and the rollup's eligible sessions, from the index and the rollup, with no model call. A day counts once an ingest has run after it ends. The lessons pass's `groups.json` is not used.

### The counting commit

Counts are recomputed whenever they are read, so a change to `detect::corrections` would change earlier days too. The **counting commit** is the `main` commit of the build installed on the day the window opens, recorded in [`installs.md`](installs.md) (row W). The verdict is computed with a build of that commit, installed beside the everyday one. A later counter may recount the whole window only in the one case [Labelling](#labelling) allows, and the report names both commits.

## How many sessions

**The bar on noise.** Chips that change nothing should pass at most 1 time in 10. The log of the ratio of two means is close to normal, so passing by chance at most 10% of the time needs ln(0.80)/SE ≤ −1.2816, that is **SE ≤ 0.1741**.

**The SE is computed from the window itself, never from the ratio.** At each weekly check, `stats scorecard` pools both arms' compared sessions, computes the outcome's mean μ and variance σ² over the pool, then SE = √(σ²/μ² × (1/n₁ + 1/n₀)), where n₁ and n₀ are the compared sessions in the chip and holdout arms. Pooling hides which arm is ahead. When SE ≤ 0.1741, there are enough sessions. No number is fixed in advance, and a change in the correction rate during the window moves the number needed with it.

**Planning numbers, for planning only.** They decide nothing. Over the seven full weeks 2026-W43 to W49, the maintainer's main home had 1,277 eligible Claude Code and Codex sessions, about 182 a week (from 90 to 245 in a week), holding 346 corrections:

| Measure | Mean per session | Variance over mean | Sessions needed per arm, equal arms |
|---|---|---|---|
| Sessions with any correction | 0.110 | 0.89 | 536 |
| Corrections, at most 3 in one session | 0.190 | 1.97 | 686 |
| Corrections, all | 0.271 | 5.49 | 1,338 |

The outcome is the second row. With μ = 0.190 and σ²/μ = 1.97, σ²/μ² = 1.97/0.190 = 10.38, and 10.38 × (2/n) ≤ 0.1741² = 0.0303 gives n ≥ 10.38 × 2 × 32.99 ≈ **686 compared sessions per arm**, about 1,372 in all. If every one of the 182 eligible sessions a week got an arm, that would take about 7.5 weeks. To reach 1,372 within the window's 16 weeks, at least 86 a week must, which is 47% of them.

These figures were counted over the maintainer's own index with a throwaway read-only program; `hippo stats scorecard --baseline` reproduces them for a past range, and refuses a range that reaches into an open window.

## Before the window opens

After chips.md's rollout has moved every profile and Codex to the base, and the maintainer has set the defaults, **one week runs with the holdout off.** `stats scorecard` counts that week's default picks on Claude Code and Codex that are eligible (`no_arm`). The window opens only if there are **at least 86**. With fewer, it doesn't open, the week's counts are published, and the next step is wider defaults or a new design, not a longer window.

The window also opens only after the rename's build is installed (it doesn't move the home) and after chips.md's rollout has every profile and Codex on the base, so that nothing reaches one arm and not the other.

## The rule

Fixed now, copied word for word from [scorecard.md](../designs/scorecard.md#the-rule).

1.  **The window opens** on the day the maintainer turns the holdout on (`hippo config set scorecard_holdout on --yes`). That is after the rename's build is installed (it doesn't move the home), after chips.md's rollout has every profile and Codex on the base, and after the week with at least 86 eligible default picks ([above](#before-the-window-opens)). The day and the counting commit are recorded in `docs/eval/installs.md`.
2.  **Weekly checks,** every seven days from the opening, look only at counts and the pooled SE ([How many sessions](#how-many-sessions)). No ratio between the arms is computed before the verdict is due.
3.  **The verdict is due** at the first weekly check at or after day 28 where the pooled SE is at most 0.1741.
4.  **Not decided,** and chips stay as they are, when any of these holds:
    *   112 days (16 weeks) pass without the verdict falling due. At 86 compared sessions a week that is about 1,372; with fewer, the data doesn't exist, and missing data never counts as chips failing.
    *   More than 20% of the holdout arm's compared sessions are crossovers: the holdout didn't hold.
    *   The labelled sample fails ([Labelling](#labelling)).
    *   The holdout was turned off and on again inside the window more than once, or once without a stated technical reason.
    *   A build installed during the window changed the counter (`crates/hippo-core/src/lessons/detect.rs`) or where the home lives (1.x's home merge). Both wait for the verdict; one that can't is installed only after the window is closed and reported.

    Every window, abandoned or not, is reported. A "not decided" can be run again once, with a new window.
5.  **Chips stay** when the verdict is due, none of item 4 holds, and the outcome's ratio over every compared session, crossovers included, chip over holdout, is 0.80 or less.
6.  **Otherwise chips go back to a text file.** The maintainer folds the chips back into the instruction file and removes the chips folder, which turns every chip path off ([chips.md](../designs/chips.md#rollout-and-rollback)). The next minor release removes chip delivery, the Loadout and the Scorecard, unless a new design with new evidence argues for them. The result says chips delivered as defaults didn't earn their place over the base. It doesn't show that the full file beats the base, which this comparison never measures, and it says nothing separate about named or asked chips, which were never withheld.
7.  **After the verdict** the holdout is turned off. No standing holdout runs without a decision attached.
8.  **Published either way** as a 1.0.x report, `docs/eval/scorecard-<date>.md`. It gives:
    *   the counts in each arm;
    *   the ratio with its 80% two-sided interval (at the bar's SE, an 80% interval around a ratio of 1 reaches down to 0.80);
    *   the ratio with crossovers left out;
    *   the uncapped ratio, and the share of sessions with any correction;
    *   crossovers by kind;
    *   the labelled shares, and the ratio adjusted by them;
    *   the share of the holdout's corrections a chip could have prevented;
    *   the agent's ask rate under the note, from the harness's `held-out` arm;
    *   every window, what landed inside it, and the counting commit.

    Only shapes and counts, never session text.

**What the rule doesn't look at:** the per-chip counts, repeats, cost, or how the person feels about chips. Those go in the report beside the verdict.

**The 20% is on the capped scale.** The rule's 0.80 is the ratio of means with each session counted at most 3. On the seven weeks' sessions, 0.80 on the capped scale is about 27% fewer corrections counted one by one (the design's [table](../designs/scorecard.md#why-the-bar-is-20-and-what-it-asks) gives the chances at other effects). The bar is a decision rule, not an estimate of what chips do. The report gives the uncapped ratio beside it.

## Labelling

`detect::corrections` finds corrections by rules, and can miss some or count turns that aren't corrections. If it errs the same way in both arms, the ratio survives; if it errs more in one, the verdict is wrong. So, once the verdict is due and before the ratio is computed, the maintainer labels a sample drawn with the seed below. This is the maintainer's job, not a model's.

*   **Two parts per arm.**
    *   **Counted:** compared sessions with at least one counted correction, drawn one at a time until the arm's part holds at least 60 counted corrections. Each counted correction is labelled real or not. This measures precision.
    *   **Not counted:** 40 compared sessions with no counted correction and at least one turn on the person's side of the session. Every such turn is labelled: a correction or not. This finds misses, including corrections in a long first message, which the counter never reads.
*   **For each real correction,** whether it concerns a rule in the chip that session had or would have had (the state's `chip` or `held_out`).
*   **The files** hold no session ids. Sessions are numbered within the sample, and the arm and the session id of each number are kept in a second file the maintainer doesn't open until the labels are done. Both go outside the repository; they hold the person's own words.
*   **The sample passes** when both hold:
    *   **Precision:** in each arm, at least 70% of counted corrections are real (Stage 2's bar for `stats repeats`).
    *   **Balance:** the arms' precision, and their shares of not-counted sessions holding a missed correction, are each compared with a 97.5% interval of the difference between the arms, resampled by session with the seed below. The balance fails only when an interval lies wholly on one side of zero and the gap is over 10 percentage points.
*   **What that asks.** A counter that errs the same way in both arms fails the two balance checks together at most about 1 time in 20. With precision near 80%, it falls below the 70% floor in one arm about 1 time in 40. At 60 corrections an arm, the balance check catches a gap of about 16 points or more. A smaller gap is reported, with the ratio adjusted by each arm's precision and misses, and doesn't decide.
*   **If it fails,** the verdict is "not decided" (rule, item 4). The counter may then be fixed once, with a test per kind of miscount, and the whole window recounted with the fixed counter and a fresh sample; never during the window.
*   **Published:** only the shares and counts, never the text.

**The seed, the drawing and the resampling** are in [Settings the design leaves open](#settings-the-design-leaves-open). The sample is the same for the same seed.

## Settings the design leaves open

The maintainer can change any of these until the window opens, which is when this file is fixed.

1.  **The labelling seed** is **20261210**. It seeds both the drawing of the sample and the resampling of the balance check.
2.  **Drawing the sample.** Per arm, sessions are drawn uniformly at random without replacement, with the seed, from the compared sessions with at least one counted correction. All of a drawn session's counted corrections are labelled. Drawing stops when the arm reaches at least 60 counted corrections. Then 40 sessions with no counted correction (and at least one turn on the person's side of the session) are drawn the same way.
3.  **Resampling.** The balance check uses 10,000 bootstrap resamples by session, within each arm, with the seed. The 97.5% interval is the 1.25th to the 98.75th percentile of the resampled differences.
4.  **The pooled SE** is the design's: SE = √(σ²/μ² × (1/n₁ + 1/n₀)), with μ and σ² the mean and the sample variance (denominator n − 1) of the outcome over the pooled compared sessions of both arms, and n₁ and n₀ the compared sessions in the chip and holdout arms. It uses no per-arm mean or variance, so the weekly checks show no number that reveals which arm is ahead ([Blinding](#blinding)). With equal arms, 1/n₁ + 1/n₀ = 2/n, which is the planning arithmetic above (σ²/μ² × 2/n). The SE is the same at the weekly checks and in the report.
5.  **The 80% interval** of the ratio is exp(ln ratio ± 1.2816 × SE), with that SE. At SE = 0.1741 around a ratio of 1 it reaches down to exp(−0.2231) = 0.80, as the rule says. **The precision-adjusted ratio**, reported only and deciding nothing, is (m_c × p_c) / (m_h × p_h), where m is each arm's mean outcome and p is each arm's labelled precision (the share of its counted corrections labelled real).
6.  **A stated technical reason** (rule, item 4) for turning the holdout off and on again is a hippo defect or a data-loss fix, recorded in [`installs.md`](installs.md) with a link to its issue or pull request. It is never a reason drawn from the arms' results.
7.  **Days and weeks.** Days are UTC days. Weeks are ISO weeks, Monday 00:00 UTC to Sunday 24:00 UTC.
8.  **Amendment.** Once a window opens, this file is never edited. A re-run window ([the rule](#the-rule), item 4) gets a new file, `scorecard-method-2.md`, merged before that window opens.

## Blinding

The person is also the labeller, so the result must not be visible before the verdict is due.

*   **Held back by the code:** `stats scorecard` shows no mean, correction count or ratio per arm while the window runs; `--baseline` refuses a range that reaches into an open window; the labelling file holds no session ids.
*   **Not held back:** each session's arm is in its chip state, its hook-log lines, `hippo xray` and the desktop app's search results, and the person can read their own sessions. Hiding those would hide what chips.md shows about every session.
*   **So the rest rests on the maintainer's restraint:** not reading arms against corrections during the window, and not looking up a labelled session. The report states that it held, or what was seen.

## Recorded before the window opens

These are measurements the design says this file records. Each is filled in by the pull request that produces it, or by the maintainer, before the holdout is first turned on. None changes the rule above.

| What | Where it comes from | Recorded |
|---|---|---|
| Whether `CYBER_CHIP` reaches the hook, per agent | Scorecard PR 2's setup-e2e case | |
| The `source` of a Codex fork's start, and, if it is `startup`, that a Codex fork can't be told from a new session at the hook, so the report counts Codex default picks whose index shows replayed turns, in each arm | Scorecard PR 2's setup-e2e case | |
| Whether `CLAUDE_CODE_ENTRYPOINT` reaches the hook | Scorecard PR 3's setup-e2e case | |
| How often the agent asks for a chip anyway under the holdout note | chips.md's eval harness, `held-out` arm (Scorecard PR 3 adds it) | |
| The week's eligible default picks with the holdout off (`no_arm`), at least 86 to open | `hippo stats scorecard` | |
| The window's opening day and the counting commit | [`installs.md`](installs.md), row W | |
