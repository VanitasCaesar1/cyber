# The Scorecard: whether chips cut corrections

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft, revised after its first fresh-context review
*   **Date:** 2026-12-10
*   **Written against:** `main` at 3ff2163, with chips.md's PRs 1 to 4 merged
*   **Parent:** [hippo 1.0](hippo-1.0.md) (to be renamed Cyber) and [chips.md](chips.md), which records the fields this design reads. This design also amends chips.md: it adds the launcher's variable ([chips.md](chips.md#the-launchers-variable)).
*   **Release:** 1.0 builds the holdout, its logging and the counts by arm and by chip ([In 1.0](#in-10)). The verdict is read after the tag, from data gathered then ([In 1.x](#in-1x-the-verdict)).
*   **Terms:** [below](#terms)

--------------------------------------------------------------------------------

## Overview

[Chips](chips.md) split a person's instruction file into a short base and one chip per kind of work. A test on eight small tasks found base plus the right chip about as good as the full file, at lower cost. Whether chips cut corrections in real work, over weeks, nobody knows.

The Scorecard measures it on one person's sessions, the maintainer's, and its verdict decides whether hippo keeps chip delivery for everyone.

*   **A holdout.** While the person turns it on, every session whose chip would come from the launcher's variable (`HIPPO_CHIP`) is put, by a hash of its id, in one of two arms. The chip arm gets the chip. The holdout arm gets the base and a one-line note instead. A chip the person names with a `chip:` line is never held out.
*   **The comparison.** Sessions in which the chip arrived, against held-out sessions that stayed without one: corrections per session, counting at most 3 in one session, chip over holdout.
*   **The rule, read after the tag.** Chips stay if chip sessions have at least 20% fewer corrections, once there are enough sessions, the holdout held and a labelled sample shows the counts are real. With too few sessions there is no verdict and the window goes on: data that doesn't exist never counts as chips failing.

1.0 builds the variable, the arms, the holdout note, their logging, `hippo stats scorecard` (counts by arm and by chip, never a ratio while the window runs) and the arm in `hippo xray`. The verdict and its tools come after the tag.

## The problem

*   **The only measurement so far is a small test.** chips.md's eval reruns eight tasks, three times each, scored by a model judge. It checks that delivery works and that base plus chip is no worse than the full file. It can't say whether chips cut the corrections a person makes over weeks of their own work.
*   **A before-and-after comparison can't answer it.** The repeats rate on the maintainer's main home moved between 3.6 and 36.7 per 100 typed sessions from one week to the next over the seven full weeks before this design (2026-W43 to W49, `hippo stats repeats`), with nothing new installed. Releases, agent versions and the person's own edits to the base all land in the same weeks as chips. A change from chips would be lost in that.
*   **A concurrent holdout can.** Sessions are split by chance in the same weeks. Whatever else changes reaches both arms at once, so the difference between them is the chip.
*   **The counters exist, unsplit.** `detect::corrections` finds corrections and `stats repeats` counts them. Nothing splits them by chip, and nothing records which sessions were held out.

## Terms

| Term | Meaning |
|---|---|
| **Base, chip, chip menu, launcher** | As in [chips.md](chips.md#overview). |
| **Named pick** | A chip named by a `chip:` line ([chips.md](chips.md#naming-a-chip-in-a-prompt)). Never held out. |
| **Variable pick** | A chip picked by `HIPPO_CHIP` in the agent's environment ([chips.md](chips.md#the-launchers-variable)). The only picks the holdout touches. |
| **Arm** | `chip` or `holdout`, fixed for a session the first time the variable applies to it. |
| **Holdout** | The setting `scorecard_holdout`, on or off; off by default. While on, one variable pick in two is held out. |
| **Typed session** | A top-level session with at least one turn the person typed, as `detect::person_sessions` finds them (the denominator of `stats repeats`). |
| **Compared session** | A typed session with an arm that the rule compares: in the chip arm, one whose chip arrived; in the holdout arm, one that stayed without a chip ([Who is counted](#who-is-counted)). |
| **Crossover** | A held-out session that loaded a chip anyway: a later `chip:` line, or the agent asked. |
| **Correction** | A turn `detect::corrections` returns: the person correcting the agent. |
| **Outcome** | Corrections per compared session, counting at most 3 in one session. |
| **Window** | The days the verdict counts: from the day the person turns the holdout on until the verdict is due ([The rule](#the-rule)). Not the app's window. |
| **The claim** | chips.md's guard against two copies of a hook answering one prompt ([chips.md](chips.md#the-prompt-hook)). |

## Goals

In 1.0:

1.  **Every variable pick gets an arm while the holdout is on,** recorded in the session's chip state and the hook log, and shown by `hippo xray`.
2.  **The arms differ only in what this design lists:** the chip's text, the holdout note in its place, and the notes that give way to the chip at a prompt ([The arms share the same base](#the-arms-share-the-same-base)).
3.  **A named chip always arrives,** in either arm.
4.  **Counts by arm and by chip,** from `hippo stats scorecard`, with no ratio between the arms while the window runs.
5.  **Inert when off.** With the holdout off (the default), no chips folder, or no `HIPPO_CHIP`, every hook prints and logs what chips.md says.

After the tag:

6.  **A verdict fixed before the data.** The rule, the checks and the labelling are written into `docs/eval/scorecard-method.md` and merged before the holdout is first turned on ([PR 1](#pr-1-eval-the-scorecards-method-before-any-window)).

## Non-Goals

*   **A verdict per chip.** The rule is about chips as a whole. Per-chip counts are shown, not judged.
*   **Measuring the shorter base.** The Scorecard compares the base with a chip against the same base without one. Whether base plus chips beats the old full file is chips.md's eval.
*   **A model that labels corrections** ([why](#a-model-labels-the-sample)).
*   **Holding out named picks** ([why](#hold-out-named-picks-too)).
*   **Agents where the holdout can't be applied:** OpenCode, Cursor, dsh and Claude Code profiles without hippo's prompt hook ([Who is counted](#who-is-counted)).
*   **More than one person, or a hub.** 1.0 is local only.
*   **A significance claim beyond the rule.** The rule is a fixed bar, not a test chosen after the data.
*   **In 1.0: the verdict, the labelled sample, skills per chip, and a verdict on the desktop app's Home.** All are in [In 1.x](#in-1x-the-verdict).

## Open Questions

*   **Does the variable reach the hook?** Claude Code and Codex run hooks as child processes. Whether they pass the agent's environment through is checked first, by PR 2's setup-e2e case. An agent whose hooks don't see it gets no variable route, and the docs say so.
*   **How many variable picks a week?** It depends on how many of the maintainer's sessions start from a launcher entry that sets the variable. The first week of `stats scorecard` shows it; the window runs until there are enough ([The rule](#the-rule)).

--------------------------------------------------------------------------------

## Technical Plan

### What changes, in one picture

```text
prompt hook, chip step (chips.md), no chip line, no chip state, HIPPO_CHIP=X:
   take the claim
   X misses (none, over cap, unreadable)  -> miss line once; no arm
   holdout off                            -> deliver X       chip_via: env
   holdout on, arm(session) = chip        -> deliver X       chip_via: env       arm: chip
   holdout on, arm(session) = holdout     -> holdout note    chip_via: held-out  arm: holdout
   state hook-state/chips/<id>.json  {chip?, at, via, arm?}

a chip line: named, delivered in either arm (chips.md)
compaction or resume: the chip restored, or the holdout note restored

hippo stats scorecard
   hook log (arm, chip, chip_via)
   + detect::person_sessions, detect::corrections (index and rollup)
   + index::chip_asks (asks, from chips.md's PR 6)
   -> counts by arm and by chip; whether there are enough sessions
```

### The launcher's variable

chips.md first rejected this route because the launchers in use set no environment per thread. It is added now because the holdout needs picks it can withhold without overruling the person. The route is specified in [chips.md](chips.md#the-launchers-variable), amended by this pull request. In short:

*   **When:** at a prompt whose first non-empty line isn't a chip line, in a session with a real session id and no chip state. A `chip:` line in the first prompt always wins, and the variable applies at most once per session. A session with a generated id gets no variable route.
*   **The claim** is taken as for a chip line, so two hook copies deliver once and assign one arm.
*   **State:** the chip state gains `via` and `arm`, and `chip` becomes optional: `{"chip": "craft", "at": "…", "via": "env", "arm": "chip"}`, or `{"at": "…", "via": "held-out", "arm": "holdout"}`. A miss writes `{"at": "…", "via": "no-such-chip"}`, so it is given once, not at every prompt.
*   **Logged:** `chip_via: env` or `held-out`, with `chip: X` when X exists (so the counts by chip know which chip a held-out session would have had), and `arm` when one was assigned.
*   **Child processes:** an agent that starts another agent passes its environment on, so the child gets the same chip and an arm. A child started by an agent has no turn the person typed, so it is never a typed session and never compared.
*   **Who sets it:** the person, in a launcher entry's environment, for example one entry per chip. hippo writes no launcher's settings.

### Who is counted

| Agent and path | Variable read | Arm | Compared |
|---|---|---|---|
| Claude Code, a profile with hippo's prompt hook | yes | yes | yes |
| Claude Code, a profile with only the plugin or `--rules-only` hook | no prompt hook | no | no |
| Codex | yes | yes | yes |
| Gemini CLI (shares Codex's path) | yes, unchecked | yes | no, until its adapter is checked on real sessions |
| OpenCode | no: the plugin calls hippo at a prompt only for a chip line | no | no |
| Cursor, dsh | no prompt hook | no | no |
| A sub-agent, or a run hippo started (`HIPPO_RUNNER`) | no | no | no |

A session is **compared** when all of these hold, each read from a source named here:

1.  **It has an arm:** a hook-log line for the session carries `arm`, and its time is in the window.
2.  **Its agent is Claude Code or Codex:** that line's `agent`.
3.  **It is a typed session:** its id is in `detect::person_sessions` for the window.
4.  **In the chip arm, the chip arrived:** that line has `chip_via: env`. A chip arm is assigned only when the chip would be delivered, so this fails only if the hook failed in between.
5.  **In the holdout arm, it stayed without a chip:** no line for the session has `chip_via: named`, and `index::chip_asks` finds no ask in it.

Rules 1 to 3 are settled before the arm can matter, so they drop sessions from either arm with the same chance. Rules 4 and 5 follow the maintainer's decision of 2026-12-10 that the comparison is between sessions that got a chip and sessions that didn't. Rule 5 is the one that can bias: it removes crossovers, which are likely the held-out sessions whose work most needed the chip. That makes the holdout look better and works against chips, never for them. The count with every held-out session kept (rule 5 dropped) is reported beside it, and above 20% crossovers there is no verdict ([The rule](#the-rule)).

A Codex fork and a Claude Code `/clear` start new sessions with new ids, so they get new arms.

### Assignment

*   **When:** in the chip step, at the prompt where the variable applies, after the claim, only when the holdout is on and the variable's chip would be delivered.
*   **How:** `holdout` when the first 8 bytes of `SHA-256("hippo-scorecard-1" ‖ session id)`, read as a big-endian number, are even; `chip` otherwise. The session id is the one the hook log records. `sha2` is already a dependency of `hippo-core`.
*   **Why a hash, not a random draw:** two hook copies on one prompt compute the same arm, and anyone can recompute every arm from the log to check it.
*   **Why not a secret key:** nobody knows a session's id before the session exists, so nobody can steer a session into an arm by choosing its id. The salt is published, here and in the method file.
*   **One in two, fixed.** An even split needs the fewest sessions for a given certainty. The setting is a switch, not a rate, so there is no rate to change in the middle of a window.

### What each arm gets

For a session whose variable pick applies, with the holdout on:

| | Chip arm | Holdout arm |
|---|---|---|
| The prompt where the variable applies | the chip X, as chips.md delivers it (`env`) | the holdout note; no chip (`held-out`, `chip: X`) |
| A later prompt names a chip | refused if it names another chip, as chips.md does | delivered (`named`); a crossover |
| The agent asks with `hippo_chip` or `hippo chip show` | answered | answered; a crossover |
| Compaction or resume | the chip restored | the holdout note restored, logged `held-out` |

**The holdout note,** for the model only (Claude Code's `additionalContext`, with no `systemMessage`; Codex's `additionalContext`):

`hippo: this session runs on the base instructions without a chip. Don't call hippo_chip or hippo chip show, and don't mention this note.`

The note asks the agent not to mention it so the person isn't prompted to restart the session for a chip, which would trade a held-out session for a new one with a fresh arm. The person can see every session's arm afterwards in `hippo xray`.

**Why a named chip is still delivered in the holdout.** The person's own words outrank the experiment. The session counts as a crossover and leaves the comparison.

**Why `hippo_chip` still answers.** The MCP server doesn't know which session calls it ([chips.md](chips.md#asking-for-a-chip)). Asks are counted from the session index after ingest.

### The outcome

**Corrections per compared session, counting at most 3 in one session.** The rule compares the two arms' means, chip over holdout.

**Why this measure.** The maintainer's rule is about corrections: chip sessions need at least 20% fewer than held-out ones. Three ways of counting were weighed, over the seven full weeks before this design (376 typed sessions, counted with `detect::corrections`, the counter `stats repeats` uses):

| Measure | Mean per session | Variance over mean | Sessions needed per arm, equal arms |
|---|---|---|---|
| Sessions with any correction | 0.38 | 0.62 | 108 |
| Corrections, at most 3 in one session | 0.65 | 1.49 | 152 |
| Corrections, all | 0.93 | 4.79 | 340 |

*   **All corrections** need the most sessions: corrections bunch up (the most in one session was 20), so one long argument could decide the verdict.
*   **The share of sessions with any correction** needs the fewest, but it answers a different question. If a chip prevents corrections one at a time, a 20% cut in corrections moves the share only about 10%, so a 20% bar on the share would ask for about a 40% cut in corrections.
*   **Counting at most 3** keeps the rule about corrections and stops one session from deciding it. The share and the uncapped count are reported beside it.

**Where the counts come from.** `detect::corrections` over the window gives each correction with its session; `detect::person_sessions` gives the typed sessions. Both read the index and the rollup, with no model call. A day counts once an ingest has run after it ends; `stats scorecard` names the days still pending. The lessons pass's `groups.json` is not used: it depends on a model, caps its calls, and runs a day behind.

### Why the bar is 20%, and what it asks

*   **The basis.** It is the maintainer's decision, kept after review: a chip must cut corrections by a fifth to be worth what it costs. Chips are a second place for instructions, a menu to keep current, notes that give way at each prompt, and a dependence on hippo's delivery in every session. A smaller effect, even a real one, doesn't pay for that; a text file is simpler. The bar is a decision rule, not an estimate of what chips do.
*   **The 16% finding.** In chips.md's history, 34 of about 213 corrections (16%) concerned a standing rule the agent broke while the rule was in its file. If a chip could prevent only those, no chip could reach 20%, and the verdict would be settled before the window opened.
*   **Why 16% doesn't cap this comparison.** That history had the full file loaded: every rule was present, and 16% is the share broken anyway. Here the holdout runs on the base alone, without the chip's rules at all. A chip can prevent, in the holdout, every correction about a rule it carries that the base no longer has, which includes the 16% and goes beyond it. chips.md's split test shows the rest: base alone broke the copy rules in all 3 UI runs and missed the design skills in all 3 design runs, where base plus the chip didn't.
*   **What is still unknown:** how many of the holdout's corrections concern a rule the chip carries. The labelled sample measures it ([Labelling](#labelling)), and the report publishes it beside the verdict. It doesn't change the rule. If that share is near or below 20%, the report says the bar asked a chip to prevent nearly every correction it could.

### How many sessions, and where the number comes from

**The bar on noise.** Chips that change nothing should pass at most 1 time in 10. The log of the ratio of two means is close to normal, so passing by chance at most 10% of the time needs ln(0.80)/SE ≤ −1.2816, that is **SE ≤ 0.1741**.

**The SE is computed from the window itself, never from the ratio.** At each weekly check, `stats scorecard` pools both arms' compared sessions, computes the outcome's mean μ and variance σ² over the pool, then SE = √(σ²/μ² × (1/n₁ + 1/n₀)), where n₁ and n₀ are the compared sessions in the chip and holdout arms. Pooling hides which arm is ahead. When SE ≤ 0.1741, there are enough sessions. So no number has to be measured before the window and fixed in advance, and a change in the correction rate during the window (a new base, new agent versions) moves the number needed with it.

**The estimate, for planning.** With the seven weeks above (μ = 0.65, σ²/μ = 1.49), equal arms need about 152 compared sessions each, about 304 in all:

*   σ²/μ² = 1.49/0.65 = 2.29, and 2.29 × (2/n) ≤ 0.1741² = 0.0303 gives n ≥ 2.29 × 2 × 32.98 ≈ 152.
*   The maintainer's main home had about 54 typed sessions a week (from 37 to 93). If every one were a variable pick, 304 compared sessions would take about six weeks; if half were, about eleven.

**What the bar means, both ways,** at 152 compared sessions per arm: chips that change nothing pass about 10% of the time; chips that truly cut corrections by a third fail about 15% of the time; chips that cut them by exactly 20% pass half the time, since the bar is the point estimate.

`hippo stats scorecard --baseline --since <date> --until <date>` recomputes the table above for any past range, over all typed sessions, so the estimate can be checked.

### The rule

Fixed now, copied word for word into `docs/eval/scorecard-method.md` before the holdout is first turned on.

1.  **The window opens** on the day the maintainer turns the holdout on (`hippo config set scorecard_holdout on --yes`), after chips.md's one-profile week, with every profile and agent the Scorecard compares on the base. The day is recorded in `docs/eval/installs.md`.
2.  **Weekly checks,** every seven days from the opening, look only at counts and the pooled SE ([How many sessions](#how-many-sessions-and-where-the-number-comes-from)). No ratio between the arms is computed before the verdict is due.
3.  **The verdict is due** at the first weekly check at or after day 28 where the pooled SE is at most 0.1741.
4.  **Not decided,** and chips stay as they are, when any of these holds:
    *   112 days (16 weeks) pass without the verdict falling due. That is enough for about 304 compared sessions if about 35% of the maintainer's typed sessions are variable picks; with fewer, the data doesn't exist, and missing data never counts as chips failing.
    *   More than 20% of the holdout arm's typed sessions are crossovers: the holdout didn't hold.
    *   The labelled sample fails ([Labelling](#labelling)).
    *   The holdout was turned off and on again inside the window more than once, or the window spans a change to where hippo's home lives (the home merge, the rename). One restart for a stated technical reason is allowed; every window, abandoned or not, is reported.

    A "not decided" can be run again once, with a new window.
5.  **Chips stay** when the verdict is due, none of item 4 holds, and the outcome's ratio, chip over holdout, is 0.80 or less.
6.  **Otherwise chips go back to a text file.** The maintainer folds the chips back into the instruction file and removes the chips folder, which turns every chip path off ([chips.md](chips.md#rollout-and-rollback)). The next minor release removes chip delivery, the Loadout and the Scorecard, unless a new design with new evidence argues for them. The result says chips delivered this way didn't earn their place over the base; it doesn't show that the full file beats the base, which this comparison never measures.
7.  **After the verdict** the holdout is turned off. No standing holdout runs without a decision attached.
8.  **Published either way** as a 1.0.x report, `docs/eval/scorecard-<date>.md`: the counts in each arm; the ratio with its 80% two-sided interval (at the bar's SE, an 80% interval around a ratio of 1 reaches down to 0.80); the ratio with every held-out session kept; crossovers by kind; the labelled shares; the share of the holdout's corrections a chip could have prevented; the share of sessions with any correction; every window, and what landed inside it. Only shapes and counts, never session text.

**What the rule doesn't look at:** the per-chip counts, repeats, cost, or how the person feels about chips. Those go in the report beside the verdict.

### Labelling

`detect::corrections` finds corrections by rules, and can miss some or count turns that aren't corrections. If it errs the same way in both arms, the ratio survives; if it errs more in one, the verdict is wrong. So, once the verdict is due and before the ratio is computed:

*   **The sample is of sessions, not of corrections,** so it finds misses as well as false counts, and long sessions don't dominate it: 50 compared sessions from each arm, drawn with the seed in the method file, including sessions with no counted correction. The arm is hidden in the file the maintainer labels and kept in a second file they don't open. Both go outside the repository; they hold the person's own words.
*   **The maintainer labels each typed turn** a correction or not, and for each correction, whether it concerns a rule in the chip that session had or would have had. This is the maintainer's job, not a model's ([why](#a-model-labels-the-sample)).
*   **The sample passes** when, in each arm, at least 70% of counted corrections are real (Stage 2's bar for `stats repeats`, [plan-1.0.md](../plan-1.0.md#stage-2-the-repeats-audit)), and the two arms' shares of real counts, and of real corrections found, each differ by at most 10 percentage points.
*   **If it fails,** the verdict is "not decided" (item 4). The counter may be fixed once, with a test per kind of miscount, and the window recounted with a fresh sample; never during the window.
*   **Published:** only the shares and counts, never the text.

### The arms share the same base

The comparison is between the base with a chip and the same base without one, in the same weeks.

*   **Why it holds.** Arms are drawn per session, by a hash, in the same days. A change that reaches every session at once reaches both arms at once: a shorter base the person adopts, a hippo release, rules kept or undone, new agent versions.
*   **What differs:** the chip's text; the holdout note in its place; and at a prompt that delivers a chip, the notes that give way to it ([chips.md](chips.md#the-prompt-hook)). The last is part of what a chip costs, and stays in the comparison.
*   **What it means.** The Scorecard can't credit a chip with cutting the base, because held-out sessions have the cut base too.
*   **What breaks it:**
    *   **A change that reaches one arm and not the other,** such as chips on in some profiles and not others. That is why the window opens only once chips.md's one-profile week is over, and compares only Claude Code and Codex.
    *   **A change to where hippo's home lives.** The home merge and the rename move the hook log, the chip state and the config. A window must not span either; one that would is closed first and reported (item 4).
    *   **Someone who can tell the arms apart and acts on it.** The person sees no arm while working; the agent sees the note and could ask anyway, which is a crossover.
    *   **Base edits that depend on the chip,** such as moving a rule from a chip into the base partway through. The comparison still holds, but it then measures a smaller chip. The report lists base edits by date, from the files' history if the person keeps one.

### `hippo stats scorecard`

`hippo stats scorecard [--since <date>] [--until <date>] [--baseline] [--json]`, read-only, beside `stats repeats` and `stats chips`. By default the range starts at the first hook-log line that carries `arm`, in the months the log keeps, and ends now.

*   **The holdout:** on or off, and the first and last day with an arm in the range.
*   **Per arm:** sessions with an arm; typed sessions among them; compared sessions; crossovers, by kind (a later `chip:` line, an ask); in the chip arm, sessions where the chip didn't arrive.
*   **Left out,** by reason: an agent that isn't compared (Gemini CLI), not a typed session. Variable picks with no arm (the holdout off, or a miss) are counted on their own line.
*   **By chip:** for each chip, its variable picks in each arm, and its named picks, which are never held out.
*   **Enough sessions:** the pooled mean of the outcome, the pooled SE and whether it is at most 0.1741, the compared sessions needed in each arm for that, and the days pending ingest. The number needed is 2 × (σ²/μ²) / 0.1741², rounded up, from the same pooled μ and σ²; it moves as sessions come in, and with fewer than 20 compared sessions in all it is null. Never a mean, a correction count or a ratio per arm: those wait for the verdict, so the person, who is also the labeller, can't watch the result move.
*   **`--baseline`:** the table in [The outcome](#the-outcome) for a past range, over all typed sessions.
*   **Off:** with the holdout off and no arm ever logged, one line: `scorecard: the holdout is off; hippo config set scorecard_holdout on --yes starts it.`

**JSON**, defined here and nowhere else: `{"holdout": bool, "since", "until", "arms": {"chip": {"sessions", "typed", "compared", "not_arrived"}, "holdout": {"sessions", "typed", "compared", "crossovers": {"named", "asked"}}}, "no_arm", "left_out": {"agent", "not_typed"}, "by_chip": {"<chip>": {"chip", "holdout", "named"}}, "pooled": {"sessions", "mean", "se", "enough": bool, "needed_per_arm"}, "pending_days": [...]}`. The desktop app reads the same model, `hippo_core::scorecard`.

### `hippo xray`

`hippo xray <session>` adds, after chips.md's chip line, one line when the session has an arm: `scorecard: chip arm (craft)` or `scorecard: holdout (craft held out)`. In JSON, `"arm": "chip"` or `"holdout"`, left out when there is none.

### What is logged, and what is never logged

*   **The hook log** gains one optional field, `arm` (`chip` or `holdout`), on the line where the arm is assigned and on restore lines; and two values of chips.md's `chip_via`: `env` and `held-out`. They are added without raising the log's version, as chips.md's fields are ([coverage.md](coverage.md#the-hook-log)). `chip_via` is an open enum, so an older reader keeps an unknown value as it is.
*   **Never logged:** chip text, prompt text, or the variable's value when it names no existing chip.

### Formats this touches

*   **New:** the `scorecard_holdout` setting in `config.toml` (on or off, default off); the variable `HIPPO_CHIP`; `arm` in the hook log.
*   **Amended in chips.md, by this pull request:** the launcher's variable; the chip state's optional `via` and `arm`, with `chip` optional; the chip step's and the restore's new rows; `env` and `held-out` in `chip_via`; the alternative "The launcher passes the chip outside the prompt", now taken up.
*   **Unchanged:** `HIPPO_V1` records, session records, packs and the registry.

## Non-Functional Requirements

### Performance

*   **A prompt with no chip line:** chips.md's one `stat`, plus one environment read. When `HIPPO_CHIP` is set, one read of the session's chip state, which exists after the first prompt.
*   **Assignment:** one SHA-256 of a short string, in a prompt that already takes the claim and writes the state.
*   **`stats scorecard`** reads the hook log, the index and the rollup for the range; it runs on demand, never in a hook.

### Security and privacy

*   **The variable only names a chip.** It can't carry text into a session; its trust is a `chip:` line's.
*   **The holdout is the person's.** `hippo config set scorecard_holdout` runs `person_refusal` in both directions, as `share_lessons` does, and the key joins `settings::PERSON_KEYS`, so the guard's self-protection refuses an agent's call where the guard is installed. An agent that turned the holdout on would withhold chips; one that turned it off would end the window.
*   **The labelling files hold the person's own words** and are written outside the repository, as Stage 2's sample is.

### Rollout and rollback

*   **Off by default.** With the holdout off, a variable pick is delivered (`env`) and gets no arm.
*   **Turning it on:** `hippo config set scorecard_holdout on --yes`, in a terminal, the day the window opens.
*   **Turning it off:** `off`. Sessions that have an arm keep it in their state, so a held-out session keeps its note at restore; no new session gets one.
*   **An older hippo** ignores `arm` and the new `chip_via` values, and reads a chip state without `chip` as no state, which delivers a later named chip as before.

## Alternatives Considered

### Hold out named picks too

*   **For it:** many more sessions to compare.
*   **Why it lost:** a person who names a chip has said what the work needs; withholding it would make the experiment overrule the person's own words.

### Hold out asked chips

*   **For it:** asking is chips.md's main route for sessions that name nothing.
*   **Why it lost:** the MCP server can't tell which session asks, so hippo can't withhold an answer from held-out sessions only. Asks in held-out sessions are counted as crossovers instead.

### Compare every session with an arm, whether its chip arrived or not

*   **For it:** a comparison of the arms exactly as drawn, with no selection after the draw.
*   **Why it lost:** the maintainer decided the comparison is between sessions that got a chip and sessions that didn't. With arms assigned only when the chip would be delivered, the chip arm loses almost nothing; the holdout loses its crossovers, which biases against chips, never for them. The all-sessions ratio is reported beside it.

### Measure the share of sessions with any correction

*   **For it:** it needs the fewest sessions (108 per arm).
*   **Why it lost:** the rule is about corrections, and on the share a 20% bar asks for about a 40% cut in corrections ([The outcome](#the-outcome)). It is reported beside the outcome.

### Fix the number of sessions needed before the window

*   **For it:** one number, written down in advance.
*   **Why it lost:** it rests on a correction rate measured before the window, which the window's own changes move. The pooled SE is fixed in advance as a bar, uses the window's own counts, and never looks at the ratio.

### A keyed hash, with the key in hippo's home

*   **For it:** nobody could compute a future session's arm.
*   **Why it lost:** nobody knows a session's id before the session exists, so a key protects nothing, and it adds a secret, a state file and a migration item.

### A holdout of 1 in 5, or a standing holdout after the verdict

*   **For it:** fewer sessions without their chip.
*   **Why it lost:** at 1 in 5 the same certainty needs about half again as many sessions, and a standing holdout withholds chips with no decision attached.

### Compare before and after chips

*   **For it:** no session goes without its chip.
*   **Why it lost:** other changes land in the same weeks, and the weekly rate swings by a factor of ten on its own ([The problem](#the-problem)).

### A model labels the sample

*   **For it:** no hours of the maintainer's time.
*   **Why it lost:** the verdict would rest on a model's judgement of whether the person corrected a model. The person is the one who knows whether they were correcting. Stage 2's labels are the maintainer's for the same reason.

## Risks and Mitigations

| Risk | Impact | Mitigation | Owner |
|---|---|---|---|
| Too few variable picks | No verdict for months | The window runs until the pooled SE holds, up to 16 weeks, then "not decided" and chips stay as they are. The first week's counts show the rate | PR 4, the maintainer |
| The variable never reaches the hook | No variable route, no holdout | PR 2's setup-e2e case first; that agent gets no route, and the docs say so | PR 2 |
| Agents ignore the note and ask | Crossovers shrink the holdout | Counted from the index; above 20%, no verdict | PR 4 |
| `detect::corrections` miscounts one arm more | A wrong verdict | The blind labelled sample of sessions, per arm, before the ratio | 1.x |
| The person watches the result and restarts the window | A false pass, chosen after the data | No per-arm numbers until the verdict is due; at most one restart; every window reported | PR 4, the method |
| A held-out session is restarted to get the chip | A held-out session replaced by a new draw | The note asks the agent not to mention it; the arm shows only in `xray` | PR 3 |
| The window spans the home merge or the rename | State and logs split across homes | A window may not span either; one that would is closed and reported | The method |
| An agent changes the setting | Chips withheld, or the window ended | A person-only key, refused under an agent marker and by the guard | PR 3 |

## Detailed Implementation Plan

Every pull request passes `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo deny check` and `gitleaks`. PRs 2 and 3 change the hook path, so they also run `scripts/setup-e2e/run.sh` with the real Claude Code and Codex CLIs, and each proves that with the holdout off, no chips folder or no variable, every hook's output and log are byte for byte what chips.md's are.

### In 1.0

Four pull requests, in order. PRs 2 and 3 build on chips.md's PR 4, which is merged. PR 4 reads what PRs 2 and 3 write, and `index::chip_asks` and the `xray` chip line from chips.md's PR 6, so it is stacked on that.

#### PR 1: `eval: the scorecard's method, before any window`

| File | Create or modify |
|---|---|
| `docs/eval/scorecard-method.md` | Create. The rule word for word, the salt, the outcome, the compared sessions, the weekly checks and the SE bar, the labelling with its seed, what the report publishes. Merged before the holdout is first turned on. |

#### PR 2: `hook: the HIPPO_CHIP variable`

| File | Create or modify |
|---|---|
| `scripts/setup-e2e/run.sh` | Modify, first: the agent process gets `HIPPO_CHIP=e2e`; the check passes when the stub model's first request carries the fixture chip's marker and the log line has `chip_via: "env"`, for Claude Code and Codex. |
| `crates/hippo-core/src/chips.rs` | Modify. `State` gains `via: Option<Via>` and `arm: Option<Arm>` (`skip_serializing_if`), and `chip` becomes `Option<String>`. `Via` is `named`, `env`, `held-out` or a miss. |
| `crates/hippo/src/cmd/hook.rs` | Modify. The chip step's and the restore's new rows ([chips.md](chips.md#the-launchers-variable)): the variable read when the first line isn't a chip line and there is no state; the claim; delivery with `env`; a miss given once, with its state; restore of an `env` chip. |
| `crates/hippo-core/src/hook_log.rs` | Modify. `ChipVia::Env = "env"`. |
| `crates/hippo/tests/hook_chips.rs` | Modify. A chip line beats the variable; the variable's chip at the first prompt with none; a miss given once; a generated id gets nothing; two hook copies deliver once; restore after compaction. |
| `docs/is-it-safe.md`, `docs/site/src/concepts.md` | Modify. The variable, in the chips paragraph and the Chips entry. |
| `CHANGELOG.md` | *Added*: `HIPPO_CHIP`. |

#### PR 3: `hook, config: the holdout and its arms`

| File | Create or modify |
|---|---|
| `crates/hippo-core/src/scorecard.rs` | Create. `arm(session) -> Arm`, the hash with its salt, and its tests (a fixed id gives a fixed arm; about half of 10 000 ids are held out). |
| `crates/hippo-core/src/lib.rs` | Modify. `pub mod scorecard;` and a line in the module list. |
| `crates/hippo-core/src/settings.rs` | Modify. `("scorecard_holdout", File::Config, Shape::Switch)` in `KEYS`, and the key in `PERSON_KEYS`. |
| `crates/hippo-core/src/config.rs` | Modify. `scorecard_holdout: bool`, `#[serde(default)]`. |
| `crates/hippo/src/cmd/settings.rs` | Modify. `hippo config set scorecard_holdout` runs `person_refusal` in both directions. |
| `crates/hippo/src/cmd/hook.rs` | Modify. With the holdout on and the variable's chip deliverable: the arm; the note in place of the chip for `holdout`; `arm` in the state and the log line; `held-out` with `chip: X`; the note restored at compaction or resume. |
| `crates/hippo-core/src/hook_log.rs` | Modify. `arm`, an `open_enum!` with `skip_serializing_if`; `ChipVia::HeldOut = "held-out"`. |
| `crates/hippo/tests/hook_chips.rs` | Modify. Every row of [What each arm gets](#what-each-arm-gets), on Claude Code's and Codex's output; two hook copies agree on the arm; a named chip in a held-out session; nothing new with the holdout off. |
| `crates/hippo-core/src/guard/tests.rs` | Modify. An agent's `hippo config set scorecard_holdout on --yes` is refused. |
| `scripts/setup-e2e/run.sh` | Modify. With the holdout on and an id that hashes to the holdout arm: the first request carries the note and not the chip's marker; the log line has `arm: "holdout"` and `chip_via: "held-out"`. |
| `docs/site/src/configuration.md`, `docs/is-it-safe.md` | Modify. The setting, the note, `arm`. |
| `CHANGELOG.md` | *Added*: the Scorecard's holdout. |

#### PR 4: `stats, xray: the scorecard's counts by arm and by chip`

Stacked on chips.md's PR 6.

| File | Create or modify |
|---|---|
| `crates/hippo-core/src/scorecard.rs` | Modify. The model: compared sessions by [Who is counted](#who-is-counted); counts by arm and by chip; crossovers from the log and `index::chip_asks`; the outcome from `detect::corrections` and `detect::person_sessions`; the pooled mean and SE; pending days; `--baseline`. A pure function over its inputs, so the app reads the same model. |
| `crates/hippo/src/cmd/stats.rs` | Modify. `hippo stats scorecard [--since] [--until] [--baseline] [--json]`. |
| `crates/hippo-core/src/xray.rs`, `crates/hippo/src/cmd/xray.rs` | Modify. `Xray.arm`, its text line and JSON. |
| `crates/hippo/tests/cli.rs` | Modify. On a synthetic log, index and rollup: each reason a session is left out; a crossover by a later `chip:` line and by an ask; many corrections in one session count 3; a session with none counts 0; the pooled SE against a hand computation; no per-arm mean in any output; `--baseline`; `xray` with each arm, in text and JSON. |
| `docs/site/src/commands.md` | Modify. `stats scorecard` and the `xray` line. |
| `CHANGELOG.md` | *Added*: `stats scorecard`. |

### In 1.x: the verdict

After the tag, before the first verdict falls due:

*   **`stats scorecard --verdict`,** which computes the ratio and the report's numbers only once the verdict is due, and **`--sample` and `--labels`** for [Labelling](#labelling), reusing Stage 2.1's sampler with an arm filter.
*   **Skills by chip,** if the report wants them. The index already knows some: OpenCode's `skill` tool is mapped to `Skill` (`adapters/opencode.rs`), and a skill the person invokes is classed as `Injection::Skill` (`session_meta.rs`). They would be counted through `stats chips`, not a second counter.
*   **The verdict on the desktop app's Home,** once a verdict exists. In 1.0 the app shows the counts above and nothing more ([desktop.md](desktop.md)).

### The window (the maintainer's machine, not code)

1.  Merge PRs 1 to 4, and chips.md's PRs 4 to 7; pass chips.md's eval.
2.  Run chips.md's one-profile week with the holdout off.
3.  Move every profile and agent to the base; set `HIPPO_CHIP` in the launcher entries that pick chips.
4.  Turn the holdout on, and record the day in `docs/eval/installs.md`. The window opens.
5.  Each week, read `hippo stats scorecard`: counts, and whether there are enough sessions.
6.  When the verdict is due: label the sample, apply the rule, publish the report.
7.  Turn the holdout off.
