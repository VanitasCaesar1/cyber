# The Scorecard: whether chips cut corrections

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft, revised after its second fresh-context review
*   **Date:** 2026-12-10
*   **Written against:** `main` at e19b9d3, with chips.md's PRs 1 to 4 merged, and chips.md as [#234](https://github.com/VanitasCaesar1/hippo/pull/234) amends it (writing a chip)
*   **Merge order:** after #234, on which this pull request is stacked; before [#228](https://github.com/VanitasCaesar1/hippo/pull/228) (desktop.md), which uses its words. [#236](https://github.com/VanitasCaesar1/hippo/pull/236) (skill-toggles.md) doesn't depend on it.
*   **Parent:** [hippo 1.0](hippo-1.0.md) (to be renamed Cyber) and [chips.md](chips.md), which records the fields this design reads. This design also amends chips.md: it adds the default chip ([chips.md](chips.md#the-default-chip)).
*   **Release:** the method, the default chip and the holdout are in 1.0. The counts by arm and by chip may follow in 1.0.x, merged before the window opens ([The cut line](#the-cut-line)). The verdict is read after the tag, from data gathered then ([In 1.x](#in-1x-the-verdict)).
*   **Terms:** [below](#terms)

--------------------------------------------------------------------------------

## Overview

[Chips](chips.md) split a person's instruction file into a short base and one chip per kind of work. A test on eight small tasks found base plus the right chip about as good as the full file, at lower cost. Whether chips cut corrections in real work, over weeks, nobody knows.

The Scorecard measures it on one person's sessions, the maintainer's, and its verdict decides whether hippo keeps chip delivery for everyone.

*   **A default chip.** chips.md gains a standing default: a chip set for a Claude Code profile, for Codex, or for a project folder. A session whose first prompt names no chip gets its scope's default. A launcher that sets the agent's environment can set the default for what it starts with `CYBER_CHIP`.
*   **A holdout.** While the person turns it on, every Claude Code or Codex session that gets a default chip is put, by a hash of its id, in one of two arms. The chip arm gets the chip. The holdout arm gets the base and a one-line note instead. A chip the person names with a `chip:` line is never held out.
*   **The comparison.** Every session with an arm that the session rollup counts as a person's top-level session, whether or not anyone typed in it and whatever happened after the draw: corrections per session, counting at most 3 in one session, chip over holdout.
*   **The rule, read after the tag.** Chips stay if chip sessions have at least 20% fewer corrections on that capped count (about 27% fewer counted one by one), once there are enough sessions, the holdout held and a labelled sample shows the counts are real. With too few sessions there is no verdict: data that doesn't exist never counts as chips failing.

1.0 builds the default chip, the arms, the holdout note and their logging. `hippo stats scorecard` (counts by arm and by chip, never a ratio while the window runs) and the arm in `hippo xray` follow, in 1.0 or 1.0.x, before the window opens. The verdict and its tools come after the tag.

## The problem

*   **The only measurement so far is a small test.** chips.md's eval reruns eight tasks, three times each, scored by a model judge. It checks that delivery works and that base plus chip is no worse than the full file. It can't say whether chips cut the corrections a person makes over weeks of their own work.
*   **A before-and-after comparison can't answer it.** The repeats rate on the maintainer's main home moved between 3.6 and 36.7 per 100 typed sessions from one week to the next over the seven full weeks before this design (2026-W43 to W49, `hippo stats repeats`), with nothing new installed. Releases, agent versions and the person's own edits to the base all land in the same weeks as chips. A change from chips would be lost in that.
*   **A concurrent holdout can.** Sessions are split by chance in the same weeks. Whatever else changes reaches both arms at once, so the difference between them is the chip.
*   **Withholding needs a pick the person didn't make for this session.** A `chip:` line is the person saying what this session's work needs, and the experiment must not overrule it. A default is chosen once for a scope, not for the session's work, so it can be withheld.
*   **The counters exist, unsplit.** `detect::corrections` finds corrections and `stats repeats` counts them. Nothing splits them by chip, and nothing records which sessions were held out.

## Terms

| Term | Meaning |
|---|---|
| **Base, chip, chip menu, launcher** | As in [chips.md](chips.md#overview). |
| **Home** | hippo's folder, `$HIPPO_HOME` (`~/.hippo` by default): its config, logs, index and state. The maintainer's **main home** is the one their Claude Code profiles and Codex share. |
| **Home merge** | 1.x's move of several homes into one ([plan-1.0.md](../plan-1.0.md), Stage 3). Not in 1.0. |
| **Profile** | A Claude Code configuration folder: `default` for `~/.claude`, `<name>` for `~/.claude-<name>`, as the hook log and the rollup name it. Codex is one profile, `codex`. |
| **Project** | A folder, and everything inside it, given as an absolute path. |
| **Default chip** | A chip set for a profile or a project in `chip_defaults`, or by `CYBER_CHIP` in the agent's environment ([chips.md](chips.md#the-default-chip)). |
| **Named pick** | A chip named by a `chip:` line ([chips.md](chips.md#naming-a-chip-in-a-prompt)). Never held out. |
| **Default pick** | A session that gets its default chip because its first prompt names none. The only picks the holdout touches. |
| **Arm** | `chip` or `holdout`, drawn for a default pick at its first prompt ([Who gets an arm](#who-gets-an-arm)). |
| **Holdout** | The setting `scorecard_holdout`, on or off; off by default. While on, one default pick in two on Claude Code and Codex is held out. |
| **Rollup** | `rollup.sqlite` in the home: one row per session, with its agent, its parent session if any, and whether a program started it (`automated`). |
| **Eligible session** | A session the rollup counts as a person's top-level session: no parent, not automated, and an id without `-agent-`. The sessions `detect::corrections` reads (`people_sessions` in `lessons/detect.rs`). |
| **Compared session** | An eligible session with an arm ([Who is compared](#who-is-compared)). |
| **Crossover** | A held-out session that loaded a chip anyway: a later `chip:` line, or the agent asked. |
| **Correction** | A turn `detect::corrections` returns: the person correcting the agent. |
| **Outcome** | Corrections per compared session, counting at most 3 in one session; 0 for a session with none. |
| **Window** | The days the verdict counts: from the day the person turns the holdout on until the verdict is due ([The rule](#the-rule)). Not the app's window. |
| **One-profile week** | chips.md's first week of chips on one Claude Code profile, before the others move ([chips.md](chips.md#turning-chips-on-the-maintainers-machine-not-code)). |
| **Stage 2** | plan-1.0's repeats audit: a hand-labelled check that `stats repeats` counts real corrections ([plan-1.0.md](../plan-1.0.md#stage-2-the-repeats-audit)). |
| **The claim** | chips.md's guard against two copies of a hook answering one prompt ([chips.md](chips.md#the-prompt-hook)). |

## Goals

In 1.0:

1.  **A default chip per profile or project, and `CYBER_CHIP`,** delivered at a session's first prompt when it names no chip, as amended chips.md specifies.
2.  **Every default pick on Claude Code or Codex gets an arm while the holdout is on,** recorded in the session's chip state and the hook log.
3.  **The arms differ only in what this design lists:** the chip's text, the holdout note in its place, and the notes that give way to the chip at a prompt ([The arms share the same base](#the-arms-share-the-same-base)).
4.  **A named chip always arrives,** in either arm.
5.  **Inert when off.** With no default set and no `CYBER_CHIP`, or no chips folder, every hook prints, logs and stores what chips.md says today. With the holdout off, a default pick gets its chip and no arm.

In 1.0, or in 1.0.x before the window opens:

6.  **Counts by arm and by chip,** from `hippo stats scorecard`, with no ratio between the arms while the window runs, and each session's arm in `hippo xray`.

After the tag:

7.  **A verdict fixed before the data.** The rule, the checks, the labelling and the counting commit are written into `docs/eval/scorecard-method.md`, merged in 1.0, before the holdout is first turned on ([PR 1](#pr-1-eval-the-scorecards-method-before-any-window)).

## Non-Goals

*   **A verdict per chip.** The rule is about chips as a whole. Per-chip counts are shown, not judged.
*   **Measuring the shorter base.** The Scorecard compares the base with a chip against the same base without one. Whether base plus chips beats the old full file is chips.md's eval.
*   **A model that labels corrections** ([why](#a-model-labels-the-sample)).
*   **Holding out named picks** ([why](#hold-out-named-picks-too)).
*   **A launcher entry per chip.** `CYBER_CHIP` sets one default for everything a launcher starts. Choosing a chip for a session's work is a `chip:` line's job ([why](#the-launchers-variable-picks-the-chip-per-session)).
*   **Agents where the holdout isn't compared:** Gemini CLI, OpenCode, Cursor, dsh, and Claude Code profiles without hippo's prompt hook ([Who gets an arm](#who-gets-an-arm)).
*   **More than one person, or a hub.** 1.0 is local only.
*   **A significance claim beyond the rule.** The rule is a fixed bar, not a test chosen after the data.
*   **In 1.0: the verdict, the labelled sample, skills per chip, and a verdict on the desktop app's Home.** All are in [In 1.x](#in-1x-the-verdict).

## Open Questions

*   **Does `CYBER_CHIP` reach the hook?** Claude Code and Codex run hooks as child processes. Whether they pass the agent's environment through is checked first, by PR 2's setup-e2e case. An agent whose hooks don't see it still gets the defaults in `chip_defaults`, which the hook reads from the config, and the docs say the variable doesn't reach it.
*   **What does a Codex fork's start report?** A fork copies a session's history into a new id. PR 2's setup-e2e case records the start's `source` ([Who gets an arm](#who-gets-an-arm) says what follows from each answer).
*   **How many default picks a week?** At most the eligible Claude Code and Codex sessions: about 182 a week before this design. How many get a default depends on how many profiles and projects the maintainer gives one, and how often a first prompt names a chip instead. It is measured for a week before the window opens, and the window doesn't open below 86 a week ([How many sessions](#how-many-sessions-and-where-the-number-comes-from)).

--------------------------------------------------------------------------------

## Technical Plan

### What changes, in one picture

```text
prompt hook, chip step (chips.md), at a session's first prompt (no chip state):
   first line names a chip          -> chips.md's named row (never held out); the state settles
   else the default: CYBER_CHIP, else the longest project match, else the profile's
   no default                       -> today's output; state {via: none} while any default is set
   take the claim
   the default misses               -> miss line once; state {via: <miss>}; no arm
   holdout off, or not Claude Code or Codex
                                    -> deliver X      chip_via: default
   holdout on, arm(session) = chip  -> deliver X      chip_via: default    arm: chip
   holdout on, arm(session) = holdout
                                    -> holdout note   chip_via: held-out   arm: holdout
   state hook-state/chips/<id>.json  {chip?, held_out?, at, via, from?, arm?}

a start with source resume, no state -> state {via: resumed}: no default, no arm
a later chip line: chips.md's rows (a crossover when it loads a chip in the holdout arm)
compaction or resume: the chip restored, or the holdout note restored, with the arm

hippo stats scorecard
   hook log (arm, chip, chip_via) + rollup (eligibility)
   + detect::corrections (index and rollup) + index::chip_asks (chips.md's PR 6)
   -> counts by arm and by chip; whether there are enough sessions
```

### The default chip

The route is specified in [chips.md](chips.md#the-default-chip), amended by this pull request. In short:

*   **Where it is set.** `chip_defaults` in `config.toml`, a list of `profile:<profile>=<chip>` and `project:<folder>=<chip>` entries, changed with `hippo config add|remove chip_defaults <entry> --yes`. It is a person-only key. `CYBER_CHIP=<chip>` in the agent's environment sets the default for every session a launcher starts (a profile's shell alias, a scheduled job); it is named for Cyber from the start, as the rename's design lists it ([#235](https://github.com/VanitasCaesar1/hippo/pull/235)): no release ships `HIPPO_CHIP`, so there is no old name to read.
*   **Which one applies.** A `chip:` line in the first prompt, then `CYBER_CHIP`, then the project entry whose folder holds the session's folder (the longest wins), then the profile's entry.
*   **When.** Only at a session's first prompt. While any default is set, the first prompt settles the session's chip state whatever happens (a named chip, a named miss, a default, a default miss, or no default), so a default never applies at a later prompt, and a `chip:` line in the first prompt always wins, even when the chip it names misses.
*   **Logged** `chip_via: default`, with `chip`. The state also records where the default came from (`from`: `env`, `project` or `profile`).
*   **Trust:** a `chip:` line's. Whoever sets it can pick one of the person's chips, never text of their own.

### Who gets an arm

At a session's first prompt, the chip step draws an arm when all of these hold, each known before the draw:

1.  **The holdout is on.**
2.  **A default applies:** the first prompt names no chip, and the session has a default.
3.  **The default's chip would be delivered:** it exists, fits the cap and can be read.
4.  **The agent is Claude Code (a profile with hippo's prompt hook) or Codex.** Gemini CLI shares Codex's path but isn't compared until its adapter is checked on real sessions, so its default picks get the chip and no arm.
5.  **The session is new.** It has a real session id and no chip state. A start with `source` `resume` that finds no state for its id (a resumed session from before the default, or a Claude Code `--fork-session`) settles the state as `resumed`, so it gets no default and no arm. If PR 2's case shows a Codex fork starts with `source` `startup`, a Codex fork can't be told from a new session at the hook: it gets an arm of its own while its copied history holds its parent's chip or note. The method file then records that, and the report counts Codex default picks whose index shows replayed turns, in each arm.
6.  **It isn't a program's run, where the hook can tell.** hippo's own runs (`HIPPO_RUNNER`) and sub-agents get nothing, as chips.md says. A Claude Code session whose `CLAUDE_CODE_ENTRYPOINT` starts with `sdk-` (`claude -p` and the Agent SDK) gets its default and no arm; PR 3's e2e case checks that the variable reaches the hook, and if it doesn't, the hook drops this check. A `codex exec` run can't be told at the hook. Runs the hook can't tell get an arm and are left out of the comparison by the rollup ([Who is compared](#who-is-compared), rule 2), so a held-out one loses its chip for nothing.

| Agent and path | Default | Arm |
|---|---|---|
| Claude Code, a profile with hippo's prompt hook | yes | yes |
| Claude Code, a profile with only the plugin or `--rules-only` hook | no prompt hook | no |
| Codex | yes | yes |
| Gemini CLI (shares Codex's path) | yes, unchecked | no |
| OpenCode | no: the plugin calls hippo at a prompt only for a chip line | no |
| Cursor, dsh | no prompt hook | no |
| A sub-agent, or a run hippo started (`HIPPO_RUNNER`) | no | no |

### Who is compared

A session is **compared** when both hold:

1.  **It has an arm:** a hook-log line for the session carries `arm`, and its time is in the window.
2.  **It is eligible:** the rollup has it with no parent, not automated, and an id without `-agent-`: the filter `detect::corrections` applies (`lessons/detect.rs`, `people_sessions`).

Both are fixed when the session starts, before the arm can matter. Nothing that happens after the draw removes a session: not what the person types, not whether anyone typed in it at all, not whether the chip arrived, and not a crossover. Each compared session's outcome is its corrections, at most 3, and 0 when it has none.

**Sessions nobody typed in count, as zeros.** Of the 1,277 eligible Claude Code and Codex sessions in the seven weeks before this design, 358 had a turn the counter reads as the person's. The rest have none: most open with a long written brief or a prompt another agent wrote, and the person never steps in. Such sessions are drawn into both arms alike. They lower both arms' means by the same factor, so they don't move the ratio; they raise the number of sessions needed, which [How many sessions](#how-many-sessions-and-where-the-number-comes-from) counts.

**Why not count only the sessions someone typed in.** Whether a session is typed depends on what happens after the draw. `detect::person_sessions` keeps a session only if some turn is short, plain and the person's own (`person_text` refuses a turn over 400 characters, with a backtick or `**`, or that reads as relayed). A session that opens with a long brief becomes typed only when the person later steps in, and stepping in is what the outcome counts. Keeping only typed sessions would keep, in both arms, mostly the sessions that went wrong.

**Crossovers stay in.** The ratio that decides is over every compared session, crossovers included. A crossover can only pull the ratio toward 1, against chips. The ratio with crossovers left out is reported beside it and decides nothing. Above 20% crossovers there is no verdict ([The rule](#the-rule)).

### Assignment

*   **When:** in the chip step, at the first prompt, after the claim, when [Who gets an arm](#who-gets-an-arm) holds.
*   **How:** `holdout` when the first 8 bytes of `SHA-256("hippo-scorecard-1" ‖ session id)`, read as a big-endian number, are even; `chip` otherwise. The session id is the one the hook log records. `sha2` is already a dependency of `hippo-core`.
*   **Why a hash, not a random draw:** two hook copies on one prompt compute the same arm, and anyone can recompute every arm from the log to check it.
*   **Why not a secret key:** nobody knows a session's id before the session exists, so nobody can steer a session into an arm by choosing its id. The salt is published, here and in the method file.
*   **One in two, fixed.** An even split needs the fewest sessions for a given certainty ([A holdout of 1 in 5](#a-holdout-of-1-in-5-or-a-standing-holdout-after-the-verdict)). The setting is a switch, not a rate, so there is no rate to change in the middle of a window.

### What each arm gets

For a default pick with an arm:

| | Chip arm | Holdout arm |
|---|---|---|
| The first prompt | the chip X, as chips.md delivers it (`default`) | the holdout note; no chip (`held-out`, `chip: X`) |
| A later prompt names a chip | refused if it names another chip, as chips.md does | delivered (`named`); a crossover |
| The agent asks with `hippo_chip` or `hippo chip show` | answered | answered; a crossover |
| Compaction or resume | the chip restored (`restored`, `arm: chip`) | the holdout note restored (`held-out`, `chip: X`, `arm: holdout`), or, after a crossover, the chip loaded then |

**The holdout note,** for the model only (Claude Code's `additionalContext`, with no `systemMessage`; Codex's `additionalContext`):

`hippo: this session runs on the base instructions without a chip. Don't call hippo_chip or hippo chip show, and don't mention this note.`

The note asks the agent not to mention it so the person isn't prompted to restart the session for a chip, which would trade a held-out session for a new one with a fresh arm. Before the window opens, chips.md's eval harness runs its tasks once more in a `held-out` arm, the base with this note added, and reports how often the agent asks anyway (PR 3 adds the arm); the method file records that rate.

**Why a named chip is still delivered in the holdout.** The person's own words outrank the experiment. The session counts as a crossover and stays in the comparison.

**Why `hippo_chip` still answers.** The MCP server doesn't know which session calls it ([chips.md](chips.md#asking-for-a-chip)). Asks are counted from the session index after ingest.

### The outcome

**Corrections per compared session, counting at most 3 in one session.** The rule compares the two arms' means, chip over holdout.

**The data.** Over the seven full weeks before this design (2026-W43 to W49), the maintainer's main home had 1,277 eligible Claude Code and Codex sessions, about 182 a week (from 90 to 245 in a week). They held 346 corrections, counted with `detect::corrections`, the counter `stats repeats` uses. The figures below were counted with a throwaway read-only program over the index and the rollup; PR 4's `stats scorecard --baseline` reproduces them. Three ways of counting were weighed:

| Measure | Mean per session | Variance over mean | Sessions needed per arm, equal arms |
|---|---|---|---|
| Sessions with any correction | 0.110 | 0.89 | 536 |
| Corrections, at most 3 in one session | 0.190 | 1.97 | 686 |
| Corrections, all | 0.271 | 5.49 | 1,338 |

*   **All corrections** need the most sessions. Corrections bunch up (the most in one session was 20), so one long argument could decide the verdict.
*   **The share of sessions with any correction** needs the fewest, but it answers a different question. Prevented one at a time, a 20% cut in corrections moves the share only about 12%. A 20% bar on the share would ask for about 32% fewer corrections.
*   **Counting at most 3** stops one session from deciding the rule. It shrinks effects too, less than the share does ([below](#why-the-bar-is-20-and-what-it-asks)). The share and the uncapped count are reported beside it.

**Where the counts come from.** `detect::corrections` over the window gives each correction with its session; the rollup gives the eligible sessions. Both read the index and the rollup, with no model call. A day counts once an ingest has run after it ends; `stats scorecard` names the days still pending. The lessons pass's `groups.json` is not used: it depends on a model, caps its calls, and runs a day behind.

**The counter is pinned.** Counts are recomputed whenever they are read, so a change to `detect::corrections` would change earlier days too. The counting commit is the `main` commit of the build installed on the day the window opens, recorded in `docs/eval/installs.md`. The verdict is computed with a build of that commit, installed beside the everyday one. A later counter may recount the whole window only in the one case [Labelling](#labelling) allows, and the report names both commits.

### Why the bar is 20%, and what it asks

*   **The basis.** A chip must cut corrections by a fifth to be worth what it costs. Chips are a second place for instructions, a menu to keep current, notes that give way at each prompt, and a dependence on hippo's delivery in every session. A smaller effect, even a real one, doesn't pay for that; a text file is simpler. The bar is a decision rule, not an estimate of what chips do.
*   **The bar is on the capped scale.** The rule's 0.80 is the ratio of means with each session counted at most 3. Counting at most 3 discards the corrections a chip prevents in sessions that keep 3 or more. If a chip prevents each correction with the same chance, independently, then on the seven weeks' sessions:

    | Fewer corrections, counted one by one | Ratio on the capped scale | Passes the rule |
    |---|---|---|
    | none | 1.00 | about 10% |
    | 20% | 0.85 | about 36% |
    | 27% | 0.80 | about 50% |
    | a third | 0.74 | about 66% |
    | 40% | 0.69 | about 81% |

    So 0.80 on the capped scale is about 27% fewer corrections counted one by one. The chances are at the bar's precision (an SE of 0.1741, [below](#how-many-sessions-and-where-the-number-comes-from)). Corrections bunch more than independent chances allow, so the capped ratio shrinks an effect somewhat more than the table shows. The bar stays 20% on the capped scale; the report gives the uncapped ratio beside it.
*   **The 16% finding.** In chips.md's history, 34 of about 213 corrections (16%) concerned a standing rule the agent broke while the rule was in its file. If a chip could prevent only those, no chip could reach 20%, and the verdict would be settled before the window opened.
*   **Why 16% doesn't cap this comparison.** That history had the full file loaded: every rule was present, and 16% is the share broken anyway. Here the holdout runs on the base alone, without the chip's rules at all. A chip can prevent, in the holdout, every correction about a rule it carries that the base no longer has, which includes the 16% and goes beyond it. chips.md's split test shows the rest: base alone broke the copy rules in all 3 UI runs and missed the design skills in all 3 design runs, where base plus the chip didn't.
*   **What is still unknown:** how many of the holdout's corrections concern a rule the chip carries. The labelled sample measures it ([Labelling](#labelling)), and the report publishes it beside the verdict. It doesn't change the rule. If that share is near or below 27%, the report says the bar asked a chip to prevent nearly every correction it could.

### How many sessions, and where the number comes from

**The bar on noise.** Chips that change nothing should pass at most 1 time in 10. The log of the ratio of two means is close to normal, so passing by chance at most 10% of the time needs ln(0.80)/SE ≤ −1.2816, that is **SE ≤ 0.1741**.

**The SE is computed from the window itself, never from the ratio.** At each weekly check, `stats scorecard` pools both arms' compared sessions, computes the outcome's mean μ and variance σ² over the pool, then SE = √(σ²/μ² × (1/n₁ + 1/n₀)), where n₁ and n₀ are the compared sessions in the chip and holdout arms. Pooling hides which arm is ahead. When SE ≤ 0.1741, there are enough sessions. So no number has to be measured before the window and fixed in advance, and a change in the correction rate during the window (a new base, new agent versions) moves the number needed with it.

**The estimate, for planning.** With the seven weeks above (μ = 0.190, σ²/μ = 1.97), equal arms need about 686 compared sessions each, about 1,372 in all:

*   σ²/μ² = 1.97/0.190 = 10.38, and 10.38 × (2/n) ≤ 0.1741² = 0.0303 gives n ≥ 10.38 × 2 × 32.99 ≈ 686.
*   If every one of the 182 eligible Claude Code and Codex sessions a week got an arm, 1,372 would take about 7.5 weeks. To reach it within the window's 16 weeks, at least 86 a week must, which is 47% of them.

**Measured before the window opens.** After chips.md's rollout has moved every profile and Codex to the base, and the maintainer has set the defaults, one week runs with the holdout off. `stats scorecard` counts that week's default picks on Claude Code and Codex that are eligible (`no_arm`). The window opens only if there are at least 86. With fewer, it doesn't open, the week's counts are published, and the next step is wider defaults or a new design, not a longer window.

`hippo stats scorecard --baseline --since <date> --until <date>` recomputes the table in [The outcome](#the-outcome) for a past range, over every eligible Claude Code and Codex session, so the estimate can be checked. It refuses a range that reaches into an open window ([`hippo stats scorecard`](#hippo-stats-scorecard)).

### The rule

Fixed now, copied word for word into `docs/eval/scorecard-method.md` before the holdout is first turned on.

1.  **The window opens** on the day the maintainer turns the holdout on (`hippo config set scorecard_holdout on --yes`). That is after the rename's build is installed (it doesn't move the home), after chips.md's rollout has every profile and Codex on the base, and after the week with at least 86 eligible default picks ([above](#how-many-sessions-and-where-the-number-comes-from)). The day and the counting commit are recorded in `docs/eval/installs.md`.
2.  **Weekly checks,** every seven days from the opening, look only at counts and the pooled SE ([How many sessions](#how-many-sessions-and-where-the-number-comes-from)). No ratio between the arms is computed before the verdict is due.
3.  **The verdict is due** at the first weekly check at or after day 28 where the pooled SE is at most 0.1741.
4.  **Not decided,** and chips stay as they are, when any of these holds:
    *   112 days (16 weeks) pass without the verdict falling due. At 86 compared sessions a week that is about 1,372; with fewer, the data doesn't exist, and missing data never counts as chips failing.
    *   More than 20% of the holdout arm's compared sessions are crossovers: the holdout didn't hold.
    *   The labelled sample fails ([Labelling](#labelling)).
    *   The holdout was turned off and on again inside the window more than once, or once without a stated technical reason.
    *   A build installed during the window changed the counter (`crates/hippo-core/src/lessons/detect.rs`) or where the home lives (1.x's home merge). Both wait for the verdict; one that can't is installed only after the window is closed and reported.

    Every window, abandoned or not, is reported. A "not decided" can be run again once, with a new window.
5.  **Chips stay** when the verdict is due, none of item 4 holds, and the outcome's ratio over every compared session, crossovers included, chip over holdout, is 0.80 or less.
6.  **Otherwise chips go back to a text file.** The maintainer folds the chips back into the instruction file and removes the chips folder, which turns every chip path off ([chips.md](chips.md#rollout-and-rollback)). The next minor release removes chip delivery, the Loadout and the Scorecard, unless a new design with new evidence argues for them. The result says chips delivered as defaults didn't earn their place over the base. It doesn't show that the full file beats the base, which this comparison never measures, and it says nothing separate about named or asked chips, which were never withheld.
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

### Labelling

`detect::corrections` finds corrections by rules, and can miss some or count turns that aren't corrections. If it errs the same way in both arms, the ratio survives; if it errs more in one, the verdict is wrong. So, once the verdict is due and before the ratio is computed, the maintainer labels a sample drawn with the method file's seed. This is the maintainer's job, not a model's ([why](#a-model-labels-the-sample)).

*   **Two parts per arm.**
    *   **Counted:** compared sessions with at least one counted correction, drawn one at a time until the arm's part holds at least 60 counted corrections. Each counted correction is labelled real or not. This measures precision.
    *   **Not counted:** 40 compared sessions with no counted correction and at least one turn on the person's side of the session. Every such turn is labelled: a correction or not. This finds misses, including corrections in a long first message, which the counter never reads.
*   **For each real correction,** whether it concerns a rule in the chip that session had or would have had (the state's `chip` or `held_out`).
*   **The files** hold no session ids. Sessions are numbered within the sample, and the arm and the session id of each number are kept in a second file the maintainer doesn't open until the labels are done. Both go outside the repository; they hold the person's own words.
*   **The sample passes** when both hold:
    *   **Precision:** in each arm, at least 70% of counted corrections are real (Stage 2's bar for `stats repeats`).
    *   **Balance:** the arms' precision, and their shares of not-counted sessions holding a missed correction, are each compared with a 97.5% interval of the difference between the arms, resampled by session with the method file's seed. The balance fails only when an interval lies wholly on one side of zero and the gap is over 10 percentage points.
*   **What that asks.** A counter that errs the same way in both arms fails the two balance checks together at most about 1 time in 20. With precision near 80%, it falls below the 70% floor in one arm about 1 time in 40. At 60 corrections an arm, the balance check catches a gap of about 16 points or more. A smaller gap is reported, with the ratio adjusted by each arm's precision and misses, and doesn't decide.
*   **If it fails,** the verdict is "not decided" (item 4). The counter may then be fixed once, with a test per kind of miscount, and the whole window recounted with the fixed counter and a fresh sample; never during the window.
*   **Published:** only the shares and counts, never the text.

### The arms share the same base

The comparison is between the base with a chip and the same base without one, in the same weeks.

*   **Why it holds.** Arms are drawn per session, by a hash, in the same days. A change that reaches every session at once reaches both arms at once: a shorter base the person adopts, a hippo release, rules kept or undone, new agent versions.
*   **What differs:** the chip's text; the holdout note in its place; and at a prompt that delivers a chip, the notes that give way to it ([chips.md](chips.md#the-prompt-hook)). The last is part of what a chip costs, and stays in the comparison.
*   **What it means.** The Scorecard can't credit a chip with cutting the base, because held-out sessions have the cut base too.
*   **What breaks it:**
    *   **A change that reaches one arm and not the other,** such as chips on in some profiles and not others. That is why the window opens only once chips.md's rollout is complete, and compares only Claude Code and Codex.
    *   **A change to where the home lives.** The rename's build doesn't move the home and is installed before the window opens. 1.x's home merge moves the hook log, the chip state and the config, so it waits for the verdict (item 4).
    *   **Someone who can tell the arms apart and acts on it.** The agent sees the note and could ask anyway, which is a crossover. The person can see an arm by looking ([Blinding](#blinding)).
    *   **Base edits that depend on the chip,** such as moving a rule from a chip into the base partway through. The comparison still holds, but it then measures a smaller chip. The report lists base edits by date, from the files' history if the person keeps one.

### Blinding

The person is also the labeller, so the result must not be visible before the verdict is due.

*   **Held back by the code:** `stats scorecard` shows no mean, correction count or ratio per arm while the window runs; `--baseline` refuses a range that reaches into an open window; the labelling file holds no session ids.
*   **Not held back:** each session's arm is in its chip state, its hook-log lines, `hippo xray` and the desktop app's search results, and the person can read their own sessions. Hiding those would hide what chips.md shows about every session.
*   **So the rest rests on the maintainer's restraint:** not reading arms against corrections during the window, and not looking up a labelled session. The method file says so, and the report states that it held, or what was seen.

### `hippo stats scorecard`

`hippo stats scorecard [--since <date>] [--until <date>] [--baseline] [--json]`, read-only, beside `stats repeats` and `stats chips`. By default the range starts at the first hook-log line that carries `arm`, in the months the log keeps, and ends now.

*   **The holdout:** on or off, and the first and last day with an arm in the range.
*   **Per arm:** sessions with an arm; compared sessions among them; crossovers, by kind (a later `chip:` line, an ask); in the chip arm, sessions where the chip didn't arrive (only a hook failure after the draw does that).
*   **Left out:** sessions with an arm that aren't eligible.
*   **No arm:** eligible default picks on Claude Code and Codex with no arm (the holdout off), the count the week before the window reads.
*   **By chip:** for each chip, its default picks in each arm, and its named picks, which are never held out.
*   **Enough sessions:** the pooled mean of the outcome, the pooled SE and whether it is at most 0.1741, the compared sessions needed in each arm for that, and the days pending ingest. The number needed is 2 × (σ²/μ²) / 0.1741², rounded up, from the same pooled μ and σ²; it moves as sessions come in, and with fewer than 20 compared sessions in all it is null. Never a mean, a correction count or a ratio per arm.
*   **The counter:** the hippo version and commit it was built from, so a reading can be matched to the counting commit.
*   **`--baseline`:** the table in [The outcome](#the-outcome) for a past range, over every eligible Claude Code and Codex session. While the holdout is on, a range that ends after the window's first `arm` line is refused: `scorecard: --baseline can't read inside an open window (open since 2027-01-04).`
*   **Off:** with the holdout off and no arm ever logged, one line: `scorecard: the holdout is off; hippo config set scorecard_holdout on --yes starts it.`, then the `no_arm` count.

**JSON**, defined here and nowhere else: `{"holdout": bool, "since", "until", "arms": {"chip": {"sessions", "compared", "not_arrived"}, "holdout": {"sessions", "compared", "crossovers": {"named", "asked"}}}, "no_arm", "left_out", "by_chip": {"<chip>": {"chip", "holdout", "named"}}, "pooled": {"sessions", "mean", "se", "enough": bool, "needed_per_arm"}, "pending_days": [...], "counter": {"version", "commit"}}`. The desktop app reads the same model, `hippo_core::scorecard`.

### `hippo xray`

`hippo xray <session>` adds, after chips.md's chip line, one line when the session has an arm: `scorecard: chip arm (craft)` or `scorecard: holdout (craft held out)`. The held-out chip's name comes from the state's `held_out`, or from the hook log once the state is swept. In JSON, `"arm": "chip"` or `"holdout"`, left out when there is none.

### What is logged, and what is never logged

*   **The hook log** gains one optional field, `arm` (`chip` or `holdout`), on the line where the arm is drawn and on every restore line of a session with one; and two values of chips.md's `chip_via`: `default` and `held-out`. A held-out line carries `chip: X`, the chip withheld. They are added without raising the log's version, as chips.md's fields are ([coverage.md](coverage.md#the-hook-log)). `chip_via` is an open enum, so an older reader keeps an unknown value as it is.
*   **Never logged:** chip text, prompt text, a `chip_defaults` entry or a `CYBER_CHIP` value that names no existing chip, a project's folder, or where the default came from.

### Formats this touches

*   **New:** `chip_defaults` and `scorecard_holdout` in `config.toml`; the variable `CYBER_CHIP`; `arm` in the hook log.
*   **Amended in chips.md, by this pull request:** the default chip; the chip state's optional `via`, `from`, `held_out` and `arm`, with `chip` optional; the chip step's and the restore's new rows, and a named miss that settles the state while a default is set; `default` and `held-out` in `chip_via`; Goal 3, Performance, the claim's risk row and the coverage.md amendment, which held only while no default existed; and two alternatives, "The launcher passes the chip outside the prompt" and "Chips per repository".
*   **Amended in coverage.md, by PR 2:** the hook log's `chip_via` values, and the prompt claim, now taken for a first prompt where a default applies too.
*   **Unchanged:** `HIPPO_V1` records, session records, packs and the registry.

## Non-Functional Requirements

### Performance

*   **No default set and no `CYBER_CHIP`:** chips.md's one `stat`, plus one environment read. `chip_defaults` comes from the config the hook has already loaded.
*   **A default set:** one read of the session's chip state at every prompt. At the first prompt, the claim, the chip's read and a state write, as for a named chip.
*   **Assignment:** one SHA-256 of a short string, in a prompt that already takes the claim and writes the state.
*   **`stats scorecard`** reads the hook log, the index and the rollup for the range; it runs on demand, never in a hook.

### Security and privacy

*   **A default only names a chip.** It can't carry text into a session; its trust is a `chip:` line's. A process that starts an agent with `CYBER_CHIP` set can pick one of the person's chips, as one that writes a prompt can.
*   **The holdout and the defaults are the person's.** `scorecard_holdout` and `chip_defaults` join `settings::PERSON_KEYS`, so the guard's self-protection refuses an agent's call where the guard is installed. `hippo config set|add|remove` on either, with `--yes`, also runs `person_refusal` in both directions. That is new: today `cmd/settings.rs` runs it only for `share_lessons`, and only when it is turned on. An agent that turned the holdout on would withhold chips; one that turned it off, or changed a default, would end or change the window.
*   **The labelling files hold the person's own words** and are written outside the repository, as Stage 2's sample is.

### Rollout and rollback

*   **Off by default.** With no default set, chips.md's behaviour is unchanged. With the holdout off, a default pick gets its chip (`default`) and no arm.
*   **Turning it on:** `hippo config set scorecard_holdout on --yes`, in a terminal, the day the window opens.
*   **Turning it off:** `off`. Sessions that have an arm keep it in their state, so a held-out session keeps its note at restore; no new session gets one.
*   **Removing a default:** `hippo config remove chip_defaults <entry> --yes`. Sessions already started keep what their first prompt settled.
*   **An older hippo** ignores `chip_defaults`, `arm` and the new `chip_via` values, and reads a chip state without `chip` as no state, which delivers a later named chip as before.

## Alternatives Considered

### Hold out named picks too

*   **For it:** many more sessions to compare.
*   **Why it lost:** a person who names a chip has said what the work needs; withholding it would make the experiment overrule the person's own words.

### Hold out asked chips

*   **For it:** asking is chips.md's main route for sessions that name nothing.
*   **Why it lost:** the MCP server can't tell which session asks, so hippo can't withhold an answer from held-out sessions only. Asks in held-out sessions are counted as crossovers instead.

### The launcher's variable picks the chip per session

*   **The idea.** The previous revision of this design: one launcher entry per chip, each setting `CYBER_CHIP`, and only those picks held out.
*   **Why it lost:** choosing an entry per chip is the person choosing the chip for the session's work, as a `chip:` line is, and a person who notices the chip missing types one, which is a crossover. Nothing showed such sessions exist: T3 Code documents no environment per provider instance. The variable stays, as one way to set a standing default.

### Compare only sessions whose chip arrived, against held-out sessions that stayed without one

*   **For it:** it compares sessions that got a chip with sessions that didn't.
*   **Why it lost:** dropping crossovers selects after the draw, and the bias can go either way: agents may ask for the chip mostly in short routine sessions, so dropping them would raise the holdout's mean and favour chips. The chip arm already holds only sessions whose chip would be delivered, since an arm is drawn only then. Keeping crossovers can only pull the ratio toward 1. The ratio without them is reported beside it.

### Count only the sessions the person typed in

*   **For it:** fewer zeros, so fewer sessions needed.
*   **Why it lost:** whether a session is typed depends on what happens after the draw ([Who is compared](#who-is-compared)).

### Measure the share of sessions with any correction

*   **For it:** it needs the fewest sessions (536 per arm).
*   **Why it lost:** on the share, a 20% bar asks for about 32% fewer corrections ([The outcome](#the-outcome)). It is reported beside the outcome.

### Adjust the ratio by the labelled precision instead of a balance check

*   **For it:** no false fails from a small sample.
*   **Why it lost:** the adjustment needs each arm's misses as well as its precision, measured on a sample of mostly empty sessions, and it would put one more formula under the rule. The adjusted ratio is reported beside the verdict.

### Fix the number of sessions needed before the window

*   **For it:** one number, written down in advance.
*   **Why it lost:** it rests on a correction rate measured before the window, which the window's own changes move. The pooled SE is fixed in advance as a bar, uses the window's own counts, and never looks at the ratio.

### A keyed hash, with the key in hippo's home

*   **For it:** nobody could compute a future session's arm.
*   **Why it lost:** nobody knows a session's id before the session exists, so a key protects nothing, and it adds a secret, a state file and a migration item.

### A holdout of 1 in 5, or a standing holdout after the verdict

*   **For it:** fewer sessions without their chip.
*   **Why it lost:** at 1 in 5 the same certainty needs 2,141 compared sessions rather than 1,372, about 56% more. Within 16 weeks that is 134 a week, 73% of the eligible sessions. A standing holdout withholds chips with no decision attached.

### Compare before and after chips

*   **For it:** no session goes without its chip.
*   **Why it lost:** other changes land in the same weeks, and the weekly rate swings by a factor of ten on its own ([The problem](#the-problem)).

### A model labels the sample

*   **For it:** no hours of the maintainer's time.
*   **Why it lost:** the verdict would rest on a model's judgement of whether the person corrected a model. The person is the one who knows whether they were correcting. Stage 2's labels are the maintainer's for the same reason.

## Risks and Mitigations

| Risk | Impact | Mitigation | Owner |
|---|---|---|---|
| Too few default picks | No verdict for months | The week before the window must show 86; then the window runs until the pooled SE holds, up to 16 weeks, then "not decided" and chips stay as they are | The method, the maintainer |
| `CYBER_CHIP` never reaches the hook | No variable route | PR 2's setup-e2e case first; `chip_defaults` doesn't depend on it, and the docs say so | PR 2 |
| Agents ignore the note and ask | Crossovers pull the ratio toward 1 | The eval harness's `held-out` arm measures it first; counted from the index; above 20%, no verdict | PR 3, PR 4 |
| `detect::corrections` miscounts one arm more | A wrong verdict | The blind labelled sample, per arm, before the ratio | 1.x |
| A counter change during the window | Earlier counts change | The counting commit is pinned; a build that changes `detect.rs` waits for the verdict | The method |
| The person watches the result and restarts the window | A false pass, chosen after the data | No per-arm numbers until the verdict is due; `--baseline` refused inside a window; at most one restart; every window reported | PR 4, the method |
| A held-out session is restarted to get the chip | A held-out session replaced by a new draw | The note asks the agent not to mention it | PR 3 |
| A Codex fork starts as `startup` | Its copied history holds its parent's chip or note | PR 2 checks; if so, recorded in the method file and counted in the report | PR 2, the method |
| The home moves during the window | State and logs split across homes | 1.x's home merge waits for the verdict; the rename doesn't move the home | The method |
| An agent changes the holdout or a default | Chips withheld, or the window changed | Person-only keys, refused under an agent marker and by the guard | PR 2, PR 3 |

## Detailed Implementation Plan

Every pull request passes `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo deny check` and `gitleaks`, and builds on its own. PRs 2 and 3 change the hook path, so they also run `scripts/setup-e2e/run.sh` with the real Claude Code and Codex CLIs, and each proves that with no default set, no chips folder or the holdout off, every hook's output, log and state are byte for byte what chips.md's are (with the holdout off, a default pick is delivered with no arm).

### The cut line

*   **In 1.0, by the tag:** PR 1 (the method), PR 2 (the default chip) and PR 3 (the holdout), in that order. PRs 2 and 3 build on chips.md's PR 4, which is merged.
*   **In 1.0 or 1.0.x:** PR 4 (`stats scorecard` and the arm in `xray`) and the desktop app's Scorecard counts, which read it. PR 4 is stacked on chips.md's PR 6 (`index::chip_asks`, the `xray` chip line). Both must merge before the window opens, which [step 1](#the-window-the-maintainers-machine-not-code) requires; no data depends on the tag.
*   **After the tag:** the verdict's tools ([In 1.x](#in-1x-the-verdict)).

### In 1.0

#### PR 1: `eval: the scorecard's method, before any window`

| File | Create or modify |
|---|---|
| `docs/eval/scorecard-method.md` | Create. The rule word for word; the salt; the outcome and the compared sessions; the weekly checks and the SE bar; the week of at least 86 default picks before the window; the labelling, its two parts and its seed; that the counting commit is the one `installs.md` records on the opening day; what the report publishes; that blinding rests partly on restraint. Merged before the holdout is first turned on. |

#### PR 2: `hook, config: the default chip`

| File | Create or modify |
|---|---|
| `scripts/setup-e2e/run.sh` | Modify, first. For Claude Code and Codex: the agent process gets `CYBER_CHIP=e2e`, and the check passes when the stub model's first request carries the fixture chip's marker and the log line has `chip_via: "default"`; the same with `chip_defaults` naming the run's profile instead; a first prompt `chip: missing` with a default set gets the miss line and no default at the second prompt; a resumed session gets no default. It records the `source` of a Codex fork's start. |
| `crates/hippo-core/src/chips.rs` | Modify. `State`'s `chip` becomes `Option<String>`, and it gains `via: Option<Via>` and `from: Option<From>` (`skip_serializing_if`). `Via` is `named`, `default`, one of the misses, `none` or `resumed`; `From` is `env`, `project` or `profile`. `default_for(defaults, profile, folder, env) -> Option<(String, From)>` applies the order in [chips.md](chips.md#the-default-chip). |
| `crates/hippo-core/src/config.rs` | Modify. `chip_defaults: Vec<String>`, `#[serde(default)]`, parsed into entries; an entry that doesn't parse is skipped, and `hippo doctor` names it. |
| `crates/hippo-core/src/settings.rs` | Modify. `("chip_defaults", File::Config, Shape::ChipDefault)` in `KEYS`: a list whose items are `profile:<profile>=<chip>` or `project:<absolute folder>=<chip>`, with the chip-name pattern. The key joins `PERSON_KEYS`. `plan_text` treats `Shape::ChipDefault` as a list: its match today refuses `Op::Add` and `Op::Remove` for every shape but `Shape::List` ("is not a list: use hippo config set") and refuses `Op::Set` only for `Shape::List`, so both arms also take `Shape::ChipDefault`, and an added entry is checked against the pattern before it is stored. Tests: `add` and `remove` of `profile:default=craft` change the list; `set chip_defaults` is refused as for any list; an entry with another prefix, a relative folder or a bad chip name is refused. |
| `crates/hippo/src/cmd/settings.rs` | Modify. `hippo config add|remove|set|unset chip_defaults … --yes` runs `person_refusal`, in both directions. |
| `crates/hippo/src/cmd/hook.rs` | Modify. The chip step's new rows ([chips.md](chips.md#the-default-chip)): the default read at a first prompt with no chip line; the claim; delivery with `default`; a miss given once, with its state; the state settled at the first prompt while any default is set, a named miss included; `resumed` at a resume start with no state; restore of a `default` chip. |
| `crates/hippo-core/src/hook_log.rs` | Modify. `ChipVia::Default = "default"`. |
| `crates/hippo/tests/hook_chips.rs` | Modify. A chip line beats every default; `CYBER_CHIP` beats a project, a project beats a profile, the longest project wins; a named miss in the first prompt settles the state, and a later prompt gets no default; a default miss given once; no default after the first prompt; a generated id gets nothing; two hook copies deliver once; restore after compaction; with no default set, every chips.md test passes unedited and no new state file appears. |
| `crates/hippo-core/src/guard/tests.rs` | Modify. An agent's `hippo config add chip_defaults profile:x=craft --yes` is refused. |
| `docs/designs/coverage.md` | Modify. The `chip_via` row gains `default`; the claim amendment covers a first prompt where a default applies. |
| `docs/is-it-safe.md`, `docs/site/src/concepts.md`, `docs/site/src/configuration.md` | Modify. The default chip, `chip_defaults` and `CYBER_CHIP`. |
| `CHANGELOG.md` | *Added*: default chips. |

#### PR 3: `hook, config: the holdout and its arms`

| File | Create or modify |
|---|---|
| `crates/hippo-core/src/scorecard.rs` | Create. `Arm` and `arm(session) -> Arm`, the hash with its salt, and its tests (a fixed id gives a fixed arm; about half of 10,000 ids are held out). |
| `crates/hippo-core/src/lib.rs` | Modify. `pub mod scorecard;` and a line in the module list. |
| `crates/hippo-core/src/chips.rs` | Modify. `State` gains `held_out: Option<String>` and `arm: Option<Arm>` (`skip_serializing_if`); `Via` gains `held-out`. |
| `crates/hippo-core/src/settings.rs` | Modify. `("scorecard_holdout", File::Config, Shape::Switch)` in `KEYS`, and the key in `PERSON_KEYS`. |
| `crates/hippo-core/src/config.rs` | Modify. `scorecard_holdout: bool`, `#[serde(default)]`. |
| `crates/hippo/src/cmd/settings.rs` | Modify. `hippo config set scorecard_holdout … --yes` runs `person_refusal` in both directions. |
| `crates/hippo/src/cmd/hook.rs` | Modify. When [Who gets an arm](#who-gets-an-arm) holds: the arm; the note in place of the chip for `holdout`; `arm` and `held_out` in the state; `arm` on the log line; `held-out` with `chip: X`; the note restored at compaction or resume, and `arm` on every restore line; no arm for Gemini CLI or a Claude Code session whose `CLAUDE_CODE_ENTRYPOINT` starts with `sdk-`. |
| `crates/hippo-core/src/hook_log.rs` | Modify. `arm`, an `open_enum!` with `skip_serializing_if`; `ChipVia::HeldOut = "held-out"`. |
| `crates/hippo/tests/hook_chips.rs` | Modify. Every row of [What each arm gets](#what-each-arm-gets), on Claude Code's and Codex's output; two hook copies agree on the arm; a named chip in a held-out session; no arm for Gemini CLI, a `resumed` session or an `sdk-` entrypoint; nothing new with the holdout off. |
| `crates/hippo-core/src/guard/tests.rs` | Modify. An agent's `hippo config set scorecard_holdout on --yes` is refused. |
| `scripts/setup-e2e/run.sh` | Modify. With the holdout on and an id that hashes to the holdout arm: the first request carries the note and not the chip's marker; the log line has `arm: "holdout"`, `chip_via: "held-out"` and `chip: "e2e"`. A `claude -p` run checks whether `CLAUDE_CODE_ENTRYPOINT` reaches the hook. |
| `scripts/eval-chips/run.mjs`, `docs/eval/chips-method.md` | Modify. A `held-out` arm: the base with the holdout note added and no chip, run on every task that needs a chip; asks are counted as in `asked-only`. It is not one of chips.md's bars. |
| `docs/site/src/configuration.md`, `docs/is-it-safe.md` | Modify. The setting, the note, `arm`. |
| `CHANGELOG.md` | *Added*: the Scorecard's holdout. |

#### PR 4: `stats, xray: the scorecard's counts by arm and by chip`

Stacked on chips.md's PR 6. In 1.0 or 1.0.x ([The cut line](#the-cut-line)).

| File | Create or modify |
|---|---|
| `crates/hippo-core/src/scorecard.rs` | Modify. The model: compared sessions by [Who is compared](#who-is-compared); counts by arm and by chip; crossovers from the log and `index::chip_asks`; the outcome from `detect::corrections` over the rollup's eligible sessions, zeros included; the pooled mean and SE; `no_arm`; pending days; `--baseline`, refused inside an open window; the counter's version and commit. A pure function over its inputs, so the app reads the same model. |
| `crates/hippo/src/cmd/stats.rs` | Modify. `hippo stats scorecard [--since] [--until] [--baseline] [--json]`. |
| `crates/hippo-core/src/xray.rs`, `crates/hippo/src/cmd/xray.rs` | Modify. `Xray.arm`, its text line (with the held-out chip's name) and JSON. |
| `crates/hippo/tests/cli.rs` | Modify. On a synthetic log, index and rollup: a session with an arm that isn't eligible is left out; a session nobody typed in counts 0; a crossover by a later `chip:` line and by an ask stays compared; many corrections in one session count 3; the pooled SE against a hand computation; no per-arm mean in any output; `--baseline`, and its refusal inside an open window; `no_arm`; `xray` with each arm, in text and JSON. |
| `docs/site/src/commands.md` | Modify. `stats scorecard` and the `xray` line. |
| `CHANGELOG.md` | *Added*: `stats scorecard`. |

### In 1.x: the verdict

After the tag, before the first verdict falls due:

*   **`stats scorecard --verdict`,** which computes the ratio and the report's numbers only once the verdict is due, and **`--sample` and `--labels`** for [Labelling](#labelling), reusing Stage 2.1's sampler with an arm filter and the two parts.
*   **Skills by chip,** if the report wants them. The index already knows some: OpenCode's `skill` tool is mapped to `Skill` (`adapters/opencode.rs`), and a skill the person invokes is classed as `Injection::Skill` (`session_meta.rs`). They would be counted through `stats chips`, not a second counter.
*   **The verdict on the desktop app's Home,** once a verdict exists. In 1.0 the app shows the counts above and nothing more ([desktop.md](desktop.md)).

### The window (the maintainer's machine, not code)

1.  Merge PRs 1 to 4, and chips.md's PRs 5 to 7; pass chips.md's eval, and run its `held-out` arm once. Install a build with the rename.
2.  Run chips.md's rollout with the holdout off: the one-profile week, then every profile and Codex on the base.
3.  Set the defaults: `hippo config add chip_defaults profile:<profile>=<chip> --yes` for each profile and for `codex`, and `project:<folder>=<chip>` where a project's work differs. No launcher entry per chip.
4.  Run one week with the holdout off. If `hippo stats scorecard` shows fewer than 86 eligible default picks (`no_arm`), stop and publish the counts.
5.  Record the day and the counting commit in `docs/eval/installs.md`; turn the holdout on. The window opens.
6.  Each week, read `hippo stats scorecard`: counts, and whether there are enough sessions.
7.  When the verdict is due: label the sample, compute the verdict with a build of the counting commit, apply the rule, publish the report.
8.  Turn the holdout off.
