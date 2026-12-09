# The Scorecard: whether chips cut corrections

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft
*   **Date:** 2026-12-10
*   **Written against:** `main` at d275ffb, with [chips.md](chips.md) as it stands in its open pull request (#220)
*   **Parent:** [hippo 1.0](hippo-1.0.md) (to be renamed Cyber), Stage 2 (the repeats audit) and the chips stage; [chips.md](chips.md) records the fields this design reads
*   **Terms:** as in [hippo 1.0's Terms](hippo-1.0.md#terms) and [chips.md](chips.md#overview) (*base*, *chip*, *chip menu*, *launcher*), plus the terms [below](#terms)

--------------------------------------------------------------------------------

## Overview

[Chips](chips.md) split a person's instruction file into a short base and one chip per kind of work. A test on eight small tasks found base plus the right chip about as good as the full file, at lower cost. Whether chips help in real work, over weeks, nobody knows.

The Scorecard answers that. It is the 1.0 repeats audit (Stage 2) split by chip, with two additions:

*   **A holdout.** While it runs, 1 in N sessions that would have got a chip by default get the base only. A session where the person named a chip always gets it. The hook log records every session's arm.
*   **A kill rule, fixed before the start.** If chip sessions don't show at least 20% fewer corrections than held-out sessions after 4 weeks, chips go back to being a text file.

It reads what hippo already records:

*   corrections, as `hippo lessons` finds them;
*   repeats, as `hippo stats repeats` counts them;
*   each session's chip and how it came, from the hook log's `chip` and `chip_via` fields ([chips.md](chips.md#what-is-logged-and-what-is-never-logged));
*   the skills a session used, which `hippo xray` gains here ([Skills](#skills)).

`hippo stats scorecard` prints it. The desktop app shows the same model on Home, by chip ([desktop.md](desktop.md)).

## The problem

*   **The only measurement so far is a small test.** chips.md's eval reruns eight tasks, three times each, scored by a model judge. It checks that delivery works and that base plus chip is no worse than the full file. It can't say whether chips reduce the corrections a person makes over weeks of their own work.
*   **A before-and-after comparison can't answer it.** In the weeks chips turn on, one memory, the rename and the lesson gates land too ([plan-1.0.md](../plan-1.0.md)). The repeats rate on the maintainer's main home moved between 3.6 and 36.7 per 100 typed sessions from one week to the next over the last eight weeks, with nothing new installed. A change from chips would be lost in that.
*   **A concurrent holdout can.** Sessions are split by chance in the same weeks. Whatever else changes reaches both groups at once, so the difference between them is the chip.
*   **The counters exist, unsplit.** `lessons` finds corrections and `stats repeats` counts repeats, and Stage 2's labelled sample checks the second. Nothing splits either by chip, and nothing records which sessions were held out.

## Terms

| Term | Meaning |
|---|---|
| **Named pick** | A chip named on the first line of the session's first prompt (`chip: craft`), by the person or a launcher that writes the prompt ([chips.md](chips.md#naming-a-chip-in-a-prompt)). |
| **Default pick** | Any other way a chip would reach the session: from the launcher's environment ([below](#the-environment-variable-route)) or asked for by the agent from the chip menu. |
| **Eligible session** | A session the comparison counts ([Who is counted](#who-is-counted)). |
| **Arm** | `chip` or `holdout`, fixed for an eligible session when it starts. |
| **Holdout rate** | N in "1 in N": the setting `scorecard.holdout_every`. 0 turns the holdout off. |
| **Crossover** | A held-out session that loaded a chip anyway: the agent asked, or a later prompt named one. |
| **Correction rate** | The share of eligible sessions in which `lessons` found at least one correction ([The outcome](#the-outcome)). |
| **Window** | The days the verdict counts: from the day the holdout starts at the window's rate, 28 days, extended only as [the kill rule](#the-kill-rule) says. |

## Goals

1.  **A verdict fixed before the data.** The outcome, the window, the rate, the sample check and the kill rule are written into `docs/eval/scorecard-method.md` and merged before the window opens. Nothing in them changes afterwards; a change restarts the window.
2.  **The arms differ in the chip alone.** Same base, same weeks, same hooks, same rules. Arms are assigned by a keyed hash of the session id, so neither the person nor the agent picks them.
3.  **Every eligible session has a recorded arm.** The hook log's start line carries it, and `hippo xray` shows it.
4.  **A named chip always arrives.** The holdout never withholds a chip the person named.
5.  **Counts the maintainer checked by hand.** The verdict uses `lessons`' corrections only after a labelled sample shows they are real equally in both arms ([Labelling](#labelling)).
6.  **A by-chip view.** Each chip's sessions, correction rate and skills used, against the holdout, with its counts, marked "too few" below a floor. It informs; it doesn't decide.
7.  **Inert when off.** With `scorecard.holdout_every = 0` (the default) or no chips folder, every hook prints and logs what it does under chips.md.

## Non-Goals

*   **A verdict per chip.** The kill rule is about chips as a whole. Per-chip numbers are shown with their counts; four weeks of one person's sessions can't settle each chip.
*   **Measuring the shorter base.** The Scorecard compares the base with a chip against the same base without one. Whether the base plus chips beats the old full file is chips.md's eval ([PR 7](chips.md#pr-7-eval-method-and-harness-for-chips-against-the-full-instruction-file)).
*   **A model that labels corrections** ([why](#a-model-labels-the-sample)).
*   **Holding out named picks** ([why](#hold-out-named-picks-too)).
*   **Agents without hippo's prompt hook.** Cursor, dsh and Claude Code profiles with only the plugin or `--rules-only` hook get chips by asking only, so a holdout there would rest on the agent obeying a note alone. They are counted on their own line and left out of the comparison.
*   **More than one person, or a hub.** 1.0 is local only.
*   **A significance claim beyond the rule.** The report gives counts, the rate ratio and an interval. The rule is a fixed bar, not a test chosen after the data.

## Open Questions

*   **Does a launcher's environment variable reach the hook?** Claude Code and Codex run hooks as child processes; whether they pass the agent's environment through unchanged is checked in the route's pull request ([below](#the-environment-variable-route)). An agent that doesn't gets no environment route.
*   **Where Codex's 4 000-byte limit applies.** The maintainer's notes give Codex a 4 000-byte limit per context entry. [codex-hooks.md](codex-hooks.md) records the hook path's limit as 2 500 tokens by default, which hippo turns off. The Loadout shows the limit for each way a chip arrives ([desktop.md](desktop.md)); this design only needs the number cited before the app shows it.
*   **How many eligible sessions four weeks hold after one memory.** Today's numbers are from the main home alone ([Sample size](#sample-size)); after the merge, every profile feeds one home.

--------------------------------------------------------------------------------

## Technical Plan

### What changes, in one picture

```text
start hook (startup or clear, chips on, holdout_every = N > 0)
   arm = holdout if HMAC(key, session) mod N == 0, else chip
   state hook-state/chips/<session>.json  {"arm": ...}
   log line: arm
   holdout: one line for the model, "work without a chip"

prompt hook, chip step (chips.md), two new rows
   no chip line, no chip yet, HIPPO_CHIP=X set:
     chip arm     -> deliver X          chip_via: env
     holdout arm  -> deliver nothing    chip: X, chip_via: held-out
   a chip line: delivered in either arm (named)

hippo stats scorecard
   hook log (arm, chip, chip_via) + rollup (typed, automated, agent)
   + lessons' corrections (groups.json) + stats repeats
   + index (asks, skills)  ->  arms, rate ratio, verdict, by chip
```

### Who is counted

A session is eligible when all of these hold:

*   **It started fresh** (`source` `startup` or `clear`) while the chips folder existed and `holdout_every` was above 0, so its start hook assigned an arm. A session whose start hook didn't run has no arm and is counted on a line of its own; coverage already reports why ([coverage.md](coverage.md)).
*   **It is top-level and typed:** the person typed in it, as `hippo stats repeats` counts "sessions you typed in". Automated sessions, sub-agents and hippo's own model runs are out, as in coverage.
*   **Its agent has hippo's prompt hook:** Claude Code with the full hooks, Codex, and OpenCode with the plugin's `prompt` hook ([chips.md's table](chips.md#chips-per-agent)).
*   **Its first prompt didn't name a chip.** A named pick is never held out, so it can't be compared, and it leaves the count in both arms alike.

Every rule above is decided by what happened before the arm could matter, or by the first line the person typed without seeing the arm. So dropping a session removes it from either arm with the same chance, and the arms stay comparable.

Sessions that resume or compact keep the arm in their state; a Codex fork has a new id and gets a new arm.

### Assignment

*   **When:** at the start hook, `source` `startup` or `clear`, for a top-level session with a session id, while the chips folder exists and `holdout_every` is N > 0.
*   **How:** `holdout` if `HMAC-SHA-256(key, session id)` read as a number is 0 modulo N; `chip` otherwise. The key is 32 random bytes in `state/scorecard.json`, made the first time an arm is assigned.
*   **Why keyed:** neither the person nor the agent can work out the arm from the id beforehand, so neither can steer sessions into an arm.
*   **Why a hash, not a random draw:** two copies of the hook on one start (a project copy beside the user-level one) compute the same arm, and the claim decides which prints ([coverage.md](coverage.md)).
*   **Recorded:** `"arm"` in the session's chip state (`hook-state/chips/<id>.json`, which chips.md creates; it now exists for every assigned session, not only once a chip arrived), and `arm` on the start hook's log line.
*   **The window is recorded too.** `state/scorecard.json` holds the key, the holdout rate in force and the time it took effect. When `holdout_every` changes, the next assignment records the new rate and time, and `stats scorecard` starts a new window from it.

### What each arm gets

| | Chip arm | Holdout arm |
|---|---|---|
| Start block | as today | as today, plus one line for the model |
| First prompt names a chip | delivered (`named`); the session isn't eligible | delivered (`named`); the session isn't eligible |
| No chip line, `HIPPO_CHIP` set | delivered at the first prompt (`env`) | not delivered; logged `chip: X`, `chip_via: held-out` |
| The agent follows the chip menu and asks | `hippo_chip` answers | `hippo_chip` answers; counted as a crossover |
| A later prompt names a chip | delivered (`named`) | delivered (`named`); counted as a crossover |
| Compaction or resume | the chip restored (chips.md) | the holdout line restored |

**The holdout line,** for the model only (Claude Code's `additionalContext`, Codex's, the OpenCode plugin's system part), never shown to the person:

`hippo: this session runs on your base instructions without a chip. Don't load one unless the person names it.`

The person isn't told the arm before they type, so their first prompt can't depend on it. `hippo xray` shows the arm afterwards.

**Why a named chip is delivered even in the holdout.** The person's own words outrank the experiment, as they outrank a chip ([chips.md](chips.md)). The session stays in the holdout arm for the comparison and counts as a crossover. Moving it to the chip arm would let the person's choice, made after the arm, decide the arm.

**Why `hippo_chip` still answers.** The MCP server doesn't know which session calls it ([chips.md](chips.md#asking-for-a-chip)). The holdout line asks the agent not to ask; asks that happen anyway are counted from the session index and reported as crossovers. They make the two arms more alike, so they can only hide an effect, never invent one.

### The environment-variable route

This section settles how a pick set by a launcher's environment counts, and adds the route.

**The case.** A launcher can start an agent with a variable in its environment. T3 Code, for one, lets a person set up several provider instances with their own environment, such as an instance "Claude, craft" that sets `HIPPO_CHIP=craft`, and passes that environment to the agent process. Picking the instance then picks the chip, with no `chip:` line.

**How it counts: a default pick.** It can be held out.
*   **If it counted as named,** it would never be held out. A person who picks chips through the launcher would leave almost no session to compare, and the Scorecard would have no holdout.
*   **The variable can't tell a deliberate pick from a leftover one.** A provider instance stays selected from one thread to the next; the person chose it once, not for this session's work.
*   **The person keeps an override that is never held out:** a `chip:` line in the first prompt.
*   **The cost:** while the window runs at 1 in 2, half of the sessions started from a chip's instance run without that chip. The person accepts this for the window; after it, the rate drops ([The rates](#the-rates)).

**The route.**
*   **The variable:** `HIPPO_CHIP`, holding a chip name. The rename makes it `CYBER_CHIP` and reads `HIPPO_CHIP` as a fallback for one release, as it does `HIPPO_HOME` (`rename.md`).
*   **Where it is read:** in the prompt hook's chip step, from the hook's own environment, which it inherits from the agent process.
*   **When it applies:** at a prompt whose first line isn't a chip line, in a session that has no chip yet. So a chip named in the first prompt wins over the variable, and the variable's chip arrives with the first prompt that names none.
*   **Logged:** `chip_via: env` when delivered, `held-out` when the holdout withholds it. Both carry `chip: X`, so the by-chip view knows which chip a held-out session would have had.
*   **Misses:** as chips.md's: an invalid name, a missing chip, one over the cap or unreadable each give the miss line once, with `chip` absent unless the chip exists.
*   **Restore:** a chip that came by `env` is restored after compaction like a named one.
*   **Agents:** Claude Code and Codex, through their prompt hooks. OpenCode's plugin calls hippo at a prompt only for a chip line, so the route waits for a plugin change that reads the variable itself; until then OpenCode has no environment route, and its sessions pick by `chip:` line or by asking.
*   **To check first:** the route's pull request starts with a setup-e2e case that sets the variable on the agent process and checks the hook sees it, for Claude Code and for Codex. An agent whose hooks don't see it gets no route, and the docs say so.
*   **Trust:** the same as a `chip:` line. Whoever sets the launcher's environment can pick any of the person's chips, never text of their own.

**The launcher's settings.** The desktop app's Settings prints, for each chip, the variable and a suggested instance name for a launcher that takes an environment per instance ([desktop.md](desktop.md)). hippo writes no launcher's settings.

### The outcome

**The kill rule's measure is the correction rate:** the share of eligible sessions in which `lessons` found at least one correction. Each arm has one; the rule compares their ratio, chip over holdout.

**Why the share, not the number of corrections.** On the maintainer's main home, over the seven full weeks before this design (376 typed sessions):

| Measure | Mean per session | Variance over mean |
|---|---|---|
| Sessions with any correction | 0.38 | 0.62 |
| Corrections, at most 3 counted per session | 0.65 | 1.49 |
| Corrections | 0.93 | 4.79 |

Corrections bunch up: a few sessions hold many of them (the most in one session was 20). Counted one by one, a single long argument in one arm can decide the verdict, and four weeks would need about 680 eligible sessions to keep the rule from passing on noise ([Sample size](#sample-size)). The share needs about 216. It also measures what a chip is for: a session that goes right without the person stepping in.

**Reported beside it, not deciding:** corrections per session, counting at most 3 per session; repeats per 100 sessions, as `stats repeats` counts them; crossovers; and the share of chip-arm sessions where no chip arrived (the agent didn't ask and no variable was set).

**Where the counts come from.** A correction is a member of a group in `groups.json`, the corrections the lessons pass found, counted once per session and turn. The lessons pass runs nightly, so a day's sessions are counted the next morning.

### Labelling

`lessons` finds corrections by rules, and can count turns that aren't corrections. If it miscounts the same way in both arms, the ratio survives; if it miscounts one arm more, the verdict is wrong. So, before the verdict:

*   **`hippo stats scorecard --sample 100 --out <file>`** writes 100 counted corrections from the window, 50 from each arm, in random order, with the arm hidden. The file goes outside the repository; it holds the person's own words. The arms are kept in a second file the labeller doesn't open.
*   **The maintainer labels each one** real correction or not, in the same file. This is the maintainer's job, not a model's ([why](#a-model-labels-the-sample)), as Stage 2's labels are ([plan-1.0.md](../plan-1.0.md)).
*   **`hippo stats scorecard --labels <file>`** reads the labels back and reports the share real in each arm.
*   **The sample passes** when at least 70% are real in each arm (Goal 8's bar for `stats repeats`) and the two shares differ by at most 10 percentage points.
*   **If it fails,** the counter is fixed, with a test per kind of miscount, and the window is recounted with the fixed counter. The window, the arms and the rule don't change; a recount is not a restart.
*   **Published:** only the shares and counts, never the text.

### Sample size

How many sessions does the comparison need before a 20% difference in correction rate means something?

**The bar.** Chips are kept when the ratio of correction rates, chip over holdout, is 0.80 or less. The noise in that ratio decides how often chips that do nothing would still pass. The design sets it at 1 time in 10: if chips change nothing, the ratio falls to 0.80 or below by chance at most 10% of the time.

**The arithmetic.**

*   Write p for the correction rate, H for the number of held-out sessions, and N for the holdout rate, so the chip arm has H(N−1) sessions.
*   The logarithm of the ratio of two shares is close to normal, with variance (1−p₁)/(p₁n₁) + (1−p₀)/(p₀n₀). With no effect, p₁ = p₀ = p, and this is (1−p)/p × N/((N−1)H).
*   Passing by chance at most 10% of the time needs ln(0.80)/SE ≤ −1.2816, that is SE ≤ 0.2231/1.2816 = 0.1741, so the variance must be at most 0.0303.
*   So H ≥ (1−p)/p × N/(N−1) × 32.98.
*   With p = 0.38, measured above, (1−p)/p = 1.63:

| Holdout rate | Held-out sessions needed | Eligible sessions needed |
|---|---|---|
| 1 in 2 | 108 | 216 |
| 1 in 3 | 81 | 243 |
| 1 in 4 | 72 | 288 |
| 1 in 5 | 68 | 340 |
| 1 in 10 | 60 | 600 |

*   **For comparison:** counting corrections one by one, with variance 4.79 times the mean of 0.93, the same bar needs H ≥ 4.79 × 2 × 32.98 / 0.93 ≈ 340 held-out sessions at 1 in 2, so about 680 in all.

**How many sessions four weeks hold.** The maintainer's main home had about 54 typed sessions a week over the seven full weeks (from 37 to 93), so about 215 in four weeks, before the sessions that name a chip in the first prompt or run in an agent without the prompt hook are left out. After one memory, every profile's sessions reach one home, which adds an amount not yet measured.

**The choice: 1 in 2 for the window.** It is the only rate whose need (216) is near what four weeks hold. 1 in 5 would need 340, more than six weeks at today's rate.

**What the bar means, both ways,** at 1 in 2 with 108 held-out sessions:

*   chips that change nothing pass about 10% of the time;
*   chips that truly cut the rate by a third (0.38 to 0.25) fail about 19% of the time;
*   chips that cut it by exactly 20% pass half the time: the bar is the point estimate, so an effect near 20% is a coin toss. The rule is about effects clearly beyond it.

**Fixed again before the start.** `scorecard-method.md` repeats this arithmetic with p measured over the four weeks before the window, and writes the resulting H into the rule. The table above is the design's estimate.

### The rates

*   **During the window: 1 in 2.**
*   **After the verdict,** if chips are kept: 1 in 5, so the by-chip view keeps comparing with a smaller cost to the person's sessions. 0 turns it off.
*   **Changing the rate during the window restarts it.** Sessions from two rates mixed in one window would weigh the arms by different stretches of time. `stats scorecard` shows each restart.
*   **The default is 0.** A person who turns chips on is not put into an experiment without choosing it. The maintainer sets 2 when the window opens ([plan-1.0.md](../plan-1.0.md)).

### The kill rule

Fixed now, copied into `docs/eval/scorecard-method.md` before the window opens:

1.  **The window** opens on the day every agent the Scorecard counts runs on the base with chips, with `holdout_every = 2`: the end of chips.md's rollout ([Turning chips on](chips.md#turning-chips-on-the-maintainers-machine-not-code)), whose one-profile trial week runs with the holdout off.
2.  **At 28 days,** count the eligible sessions in each arm and those with at least one correction.
3.  **If the holdout arm has fewer than the H the method file fixed,** the window grows by whole weeks until it has, and stops at 56 days. This is the only way the window grows.
4.  **Chips stay** only when all three hold at the end of the window:
    *   the ratio of correction rates, chip over holdout, is 0.80 or less;
    *   the holdout arm has at least H sessions;
    *   the labelled sample passed ([Labelling](#labelling)).
5.  **Otherwise chips go back to being a text file.** The maintainer folds the chips back into the instruction file, removes the chips folder (which turns every chip path off, [chips.md](chips.md#rollout-and-rollback)), and the next minor release removes chip delivery, the Loadout and the Scorecard, unless a new design with new evidence argues for them.
6.  **Published either way** as a 1.0.x report, `docs/eval/scorecard-<date>.md`: the counts in each arm, the ratio with its 90% interval, crossovers, the labelled shares, the restarts and what landed inside the window. Only shapes and counts, never session text.

**What the rule does not look at:** the per-chip view, repeats, cost, or how the person feels about chips. Those go in the report beside the verdict.

### The arms share the same base

The comparison is between the base with a chip and the same base without one, in the same weeks.

*   **Why it holds.** Arms are drawn per session, at random, in the same days. A change that reaches every session at once reaches both arms at once. So:
    *   a shorter base the person adopts applies to both arms;
    *   so do the home merge and the rename at the 1.0 release candidate, rules kept or undone, and new agent versions.

    The difference left between the arms is the chip, plus the holdout line.
*   **What it means.** The Scorecard can't give a chip the credit for cutting the base, because the held-out sessions have the cut base too. Whether the cut base with chips beats the old full file is chips.md's eval.
*   **What breaks it:**
    *   **A change that reaches one arm and not the other.** For example, chips turned on in some profiles and not others while the holdout runs. That is why the window opens only once chips.md's one-profile trial is over, and why it counts only agents with the prompt hook.
    *   **Someone who can tell the arms apart and acts on it.** The person sees no arm before typing; the agent sees the holdout line and could ask anyway, which counts as a crossover. More than 20% of held-out sessions crossing over is reported as a broken holdout, and the verdict says so.
    *   **A rate change in the window.** It restarts the window ([The rates](#the-rates)).
    *   **Base edits that depend on the chip in use.** If the person moves a rule from a chip into the base partway through, the chip arm loses that rule's effect from then on. The comparison still holds, but it now measures a smaller chip. The report lists base edits by date, from the files' history if the person keeps one.
    *   **The start block itself differs a little.** A chip's bytes come off the notes budget at a prompt ([chips.md](chips.md#the-prompt-hook)), so chip-arm sessions may get fewer notes. That is part of what a chip costs, and it stays in the comparison.

### Skills

A chip may tell the agent to use a skill, such as a design skill for UI work. The Loadout shows which skills each chip expects ([desktop.md](desktop.md)); the Scorecard shows whether chip sessions used them.

*   **`hippo xray` gains a `skills` part:** the skills a session loaded, by name, from the index's tool turns. Claude Code records a skill load as a call to its `Skill` tool with the skill's name, so it is found. Other agents that load a skill by reading its file leave no such call; their sessions say "skills: not recorded".
*   **The by-chip view** gives, for each chip, the share of its sessions that loaded each skill the chip names, against the same share in held-out sessions that would have had that chip (`held-out` with `chip: X`).

### `hippo stats scorecard`

`hippo stats scorecard [--json]`, read-only, beside `stats repeats` and `stats chips`:

*   **The window:** its start, its rate, days run, restarts, and whether the verdict is due.
*   **Counts:** eligible sessions per arm; sessions left out, by reason (no arm, named in the first prompt, an agent without the prompt hook, automated); crossovers; chip-arm sessions where no chip arrived.
*   **The comparison:** the correction rate in each arm, their ratio with its 90% interval, H and whether it is reached.
*   **The verdict,** once due: `chips stay`, `chips go back to a text file`, or `not due` with the days left.
*   **By chip:** for each chip, sessions, how its chip arrived (`env`, `asked`, `named`), its correction rate, the skills its sessions used. Against the holdout arm as a whole, and for `env` picks against the held-out sessions that would have had that chip. A chip with fewer than 30 sessions in either column says "too few sessions" instead of a ratio.
*   **Secondary:** corrections per session, at most 3 each, and repeats per 100 sessions, per arm.
*   `--sample` and `--labels`, as in [Labelling](#labelling).
*   **Off:** with `holdout_every = 0` and no window ever run, it prints one line saying so and how to start one.

The model behind it, `hippo_core::scorecard`, is the one the app's Home reads, so the two can't disagree ([desktop.md](desktop.md)).

### What is logged, and what is never logged

*   **The hook log** gains one optional field, `arm` (`chip` or `holdout`), on the start line of an assigned session, and two values of chips.md's `chip_via`: `env` and `held-out`. New fields and values are added without raising the log's version, as chips.md's are ([coverage.md](coverage.md#the-hook-log)); `chip_via` is an open enum, so an older reader keeps an unknown value as it is.
*   **Never logged:** chip text, prompt text, the variable's value when it names no existing chip, or the key.

### Formats this touches

*   **New:** `state/scorecard.json` (the key, the rate in force and its time; per-person, kept with `state/`); the `scorecard.holdout_every` setting in `config.toml` (default 0); the variable `HIPPO_CHIP`.
*   **Amended in chips.md:** the chip state gains `"arm"` and is written for every assigned session; the hook log gains `arm` and two `chip_via` values; the prompt hook's chip-step table gains the two rows above. This design states them; the pull requests that build them update chips.md.
*   **Unchanged:** `HIPPO_V1` records, session records, packs and the registry.

## Non-Functional Requirements

### Performance

*   **Assignment** is one HMAC and one small state write at a start that already writes a claim. A prompt with no chip line and no variable costs what chips.md says: one `stat`.
*   **The variable** is one environment read in the chip step.
*   **`stats scorecard`** reads the hook log, the rollup, `groups.json` and the index's tool turns for the window; it runs on demand, never on a hook.

### Security and privacy

*   **The key never leaves `state/scorecard.json`.** Without it, the arm of a future session can't be computed.
*   **The labelling file holds the person's own words** and is written outside the repository, as Stage 2's sample is.
*   **The variable only names a chip.** It can't carry text into a session.
*   **Anyone who can change `config.toml` can stop the holdout.** An agent that turns it off changes the window's rate, which restarts the window and shows in the report.

### Rollout and rollback

*   **Off by default:** `holdout_every = 0`.
*   **Turning it on:** the maintainer sets 2 on the day the window opens.
*   **Turning it off:** 0. Sessions that already have an arm keep it in their state; no new session gets one.
*   **An older hippo** ignores `state/scorecard.json`, the `arm` field and the new values.

## Alternatives Considered

### Hold out named picks too

*   **For it:** more sessions to compare.
*   **Why it lost:** a person who names a chip has said what the work needs; withholding it would make the experiment overrule the person's own words, which hippo's design never does.

### Count a launcher's variable as a named pick

*   **For it:** a person who picked "Claude, craft" in the launcher picked a chip.
*   **Why it lost:** the launcher would become the main way to pick, and the holdout would be nearly empty ([The environment-variable route](#the-environment-variable-route)). The person keeps a never-held-out override in the `chip:` line.

### Compare before and after chips

*   **For it:** no holdout, so no session goes without its chip.
*   **Why it lost:** the weeks chips arrive also bring one memory, the rename and the lesson gates, and the weekly rate swings by a factor of ten on its own ([The problem](#the-problem)).

### A model labels the sample

*   **For it:** no hour of the maintainer's time.
*   **Why it lost:** the verdict would rest on a model's judgement of whether the person corrected a model. Corrections are the person's own words in the person's own history, and the person is the one who knows whether they were correcting. Stage 2's labels are the maintainer's for the same reason.

### Count corrections one by one

*   **For it:** closer to the words "fewer corrections".
*   **Why it lost:** on the maintainer's history it needs about three times the sessions for the same bar ([Sample size](#sample-size)), and a single long session could decide it. It is reported beside the share.

### Assign arms with a plain random draw

*   **For it:** simpler than a keyed hash.
*   **Why it lost:** two hook copies on one start could draw differently, and a draw can't be recomputed later to check the log.

### A holdout of 1 in 5 from the start

*   **For it:** fewer sessions without their chip.
*   **Why it lost:** it needs about 340 eligible sessions, more than six weeks at today's rate ([Sample size](#sample-size)).

## Risks and Mitigations

| Risk | Impact | Mitigation | Owner |
|---|---|---|---|
| Too few sessions in four weeks | The verdict rests on noise | The holdout rate is 1 in 2; H is fixed before the start; the window grows to at most 56 days; below H at 56 days, chips go back | PR 1 (method) |
| Agents ignore the holdout line and ask | The arms look alike and an effect is hidden | Crossovers counted from the index; above 20% the report calls the holdout broken | PR 4 |
| `lessons` miscounts one arm more | A wrong verdict | The blind labelled sample, 70% per arm, within 10 points; fix and recount | PR 3 |
| The variable never reaches the hook | No environment route | Checked first in setup-e2e; that agent picks by `chip:` line or by asking | PR 2 |
| The person is annoyed by missing chips | Chips picked by `chip:` line every time, which empties the holdout | Named picks are reported by week; the window's cost is stated before it starts; the rate drops to 1 in 5 after it | Maintainer |
| A change lands in only one arm | A biased comparison | [The arms share the same base](#the-arms-share-the-same-base); the report lists what landed in the window | PR 4 |

## Detailed Implementation Plan

Every pull request passes `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` and `cargo deny check`. PRs 2 and 4 change the hook path, so they run `scripts/setup-e2e/run.sh` with the real Claude Code and Codex CLIs. PRs 2 to 5 are stacked on chips.md's PR 4, which adds the chip step, the chip state and the log fields this design extends.

### PR 1: `eval: scorecard method, before any window`

| File | Change |
|---|---|
| `docs/eval/scorecard-method.md` | The outcome, the eligible sessions, the rate, the arithmetic with p measured over the four weeks before the window, the resulting H, the kill rule word for word, the labelling, what the report publishes. Merged before `holdout_every` is set. |

### PR 2: `hook: the HIPPO_CHIP variable`

| File | Change |
|---|---|
| `scripts/setup-e2e/run.sh` | First: the agent process gets `HIPPO_CHIP=e2e`; the check passes when the stub model's first request carries the fixture chip's marker, for Claude Code and for Codex. |
| `crates/hippo/src/cmd/hook.rs` | The chip step reads `HIPPO_CHIP` when the prompt has no chip line and the session has no chip; delivers with `chip_via: env`; restores it like a named chip. |
| `crates/hippo-core/src/hook_log.rs` | `ChipVia::Env`. |
| `crates/hippo/tests/delivery.rs` | A chip line beats the variable; the variable's chip on the first prompt with none; an invalid or missing name gives the miss line once; restore after compaction. |
| `docs/designs/chips.md` | The new row, the new value. |

### PR 3: `core, stats: the scorecard model and stats scorecard`

| File | Change |
|---|---|
| `crates/hippo-core/src/scorecard.rs` | Eligible sessions, arms, counts from `groups.json`, the ratio and its interval, H, the verdict, by chip, `--sample` and `--labels`. A pure function over its inputs, so the app reads the same model. |
| `crates/hippo/src/cmd/stats.rs` | `hippo stats scorecard [--json] [--sample N --out <file>] [--labels <file>]`. |
| `crates/hippo/tests/cli.rs` | A fixture log and groups: each reason a session is left out; a crossover by ask and by a later named chip; a restart; the verdict at 28 days, after an extension, and at 56 days below H; a failed and a passed sample. |
| `docs/site/src/commands.md` | The command. |

### PR 4: `hook: assign arms and hold out default picks`

| File | Change |
|---|---|
| `crates/hippo/src/cmd/hook.rs` | Assignment at a `startup` or `clear` start; the holdout line; `held-out` at the prompt when the variable's chip is withheld; the line restored after compaction. |
| `crates/hippo-core/src/scorecard.rs` | The key and `state/scorecard.json`, written atomically. |
| `crates/hippo-core/src/hook_log.rs` | `arm`, `ChipVia::HeldOut`. |
| `crates/hippo-core/src/config.rs` | `scorecard.holdout_every`, default 0. |
| `plugins/opencode/src/start-block.ts` | The holdout line from the start call joins the session's system part, as the start block does. |
| `crates/hippo/tests/delivery.rs` | Every row of [What each arm gets](#what-each-arm-gets); two hook copies agree on the arm; nothing changes with the rate at 0 or no chips folder (byte for byte, as chips.md's inert test). |
| `docs/designs/chips.md`, `docs/is-it-safe.md` | The state's `arm`, the log's `arm` and `held-out`, `state/scorecard.json`. |

### PR 5: `xray: skills a session loaded`

| File | Change |
|---|---|
| `crates/hippo-core/src/xray.rs`, `crates/hippo/src/cmd/xray.rs` | A `skills` part from tool turns named `Skill` (Claude Code), with a recorded fixture; "not recorded" otherwise. |
| `crates/hippo-core/src/scorecard.rs` | Skills per chip in the by-chip view. |

### The window (the maintainer's machine, not code)

1.  Merge PRs 1 to 4 and chips.md's PRs 4 to 7; pass chips.md's eval.
2.  Run chips.md's one-profile week with the holdout off.
3.  Measure p over the four weeks before, fix H in the method file, merge it.
4.  Move every profile and agent to the base, and set `holdout_every = 2`. The window opens.
5.  After 21 days, write and label the sample.
6.  At the end of the window, publish the report and apply the rule.

