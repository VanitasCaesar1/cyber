# Rule order: corrections before tool failures

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Approved
*   **Date:** 2026-12-22
*   **Parent:** [cyber 1.0](cyber-1.0.md)
*   **Amends:**
    *   [remember.md, Delivery](remember.md#delivery): the order of the Rules section.
    *   [one-memory.md](one-memory.md#rules-asks-and-guard-rules-by-scope), its decision C6 (repository rules first): a repository's correction rules still come before every other rule, but its failure rules now come after general correction rules.
    *   [cyber-1.0.md, Finding memory](cyber-1.0.md#finding-memory), **Ranking**: rules are no longer ranked by session count alone.
*   **Terms:** as in [cyber 1.0's Terms](cyber-1.0.md#terms). The ones used here are repeated under [Terms](#terms).

--------------------------------------------------------------------------------

## Overview

Cyber drafts **lessons** from what goes wrong in a person's sessions with coding agents. Each lesson is kept or dismissed, and a kept lesson is a **rule**. At the start of each session, Cyber lists the rules that apply for the agent. They share a small space, 2,000 bytes by default, which holds about nine rules. Rules that don't fit are only counted, in a last line: `(+N more: cyber lessons --all)`.

Rules are of two kinds. **Correction rules** mostly come from something the person said. **Failure rules** come from tool errors Cyber counted. Today both are ranked together by how many sessions they came up in. This design ranks correction rules ahead of failure rules, and sets aside up to two places for failure rules.

## Terms

| Term | Meaning |
|---|---|
| **Correction rule** | Any rule whose lesson has a `kind` other than `failure`. Most come from something the person said, such as "ask before you post anything". A few come from a question the person asked Cyber about their past sessions, or from a search that found nothing. |
| **Failure rule** | A rule drafted from a tool error seen in many sessions, such as "this shell stops when a file pattern matches nothing". Its lesson's `kind` is `failure`. |
| **Failure places** | The up to two places this design sets aside for failure rules. |
| **Start block**, **Rules section** | The start block is the text Cyber's start hook gives a session before its first prompt. The Rules section is the part of it that lists rules. |
| **Workspace** | A notes folder set up with `cyber init`. It **serves** a session that runs in a folder under the workspace's own, or in a repository whose main checkout is there. |
| **Scope** | Where a rule applies. A *person* rule applies in every session, a *workspace* rule (stored in one of the workspace's notes) in sessions that workspace serves, and a *repository* rule in one repository. **General** rules, on this page, are the person and workspace rules. |
| **Guard** | Cyber's hook that checks an agent's commands before they run. A rule the guard already enforces is left out of the Rules section. |
| **Fleet lesson** | A lesson that reaches this machine from a group of machines it belongs to ([fleet.md](fleet.md)). It isn't a kept rule. |

## The Problem

**The count means different things for the two kinds.** Both counts are numbers of sessions. A failure is counted in every session a person started in which the command fails, without anyone noticing it. A correction is counted only in sessions where the person notices the mistake and says so. So failure rules collect far larger counts, and a ranking by count puts them first.

**Correction rules are cut.** On the maintainer's machine, on 22 December 2026, with 48 rules (36 correction, 12 failure) and the default space, after two newly kept failure rules had been taken back (next paragraph):

| Session | Rules that apply | Rules listed | Of those, correction rules |
|---|---|---|---|
| In the workspace | 48 (19 person rules, 29 workspace rules) | 9 | 3 |
| Outside it | 19 (the person rules) | 9 | 7 |

In the workspace, 33 of the 36 correction rules are not in the Rules section.

**Keeping more rules makes it worse.** The same day the maintainer kept 13 more rules. Two were failure rules, seen in 42 and 28 sessions. They went straight into the Rules section, and took a place from one correction rule in the workspace and from two outside it. The maintainer had to take them back. The other 11 were correction rules, and none of them is in the Rules section of a session in the workspace.

**A newly kept rule ranks near the bottom.** A rule kept through "remember this" starts with a count of 1, and one read from an agent's memory file with 0. This design moves such a rule above failure rules, but not above correction rules with a higher count ([What this leaves unsolved](#what-this-leaves-unsolved)).

**What this does not show.** These numbers say which rules a session gets, not whether getting them stops the mistake. `cyber stats repeats` counts 47 repeated corrections in the 30 days before. For 6 of them the cause is "learned, not delivered": a rule had been kept, and the session didn't get it. Traced one by one in the hook log, none of the six was a rule cut for space. In all six, no start block is logged before the correction. That is a gap in [coverage](coverage.md), not in how rules are ranked. (The counter itself still waits for [its audit](../eval/repeats-2026-12-10.md).) So this design claims no drop in repeats. The case for it is narrower: the change is small, and without it a correction rule the person kept is left out in favour of tool errors.

## Goals

1.  **Failure rules take space from correction rules only for the failure places.**
2.  **The failure places are at most two, and at most a quarter of the space.** Failure rules get more only when every correction rule fits, or when none does. The first correction rule is always placed before them.
3.  **Correction rules come before failure rules everywhere the Rules section is printed:** the start hook, `cyber context`, the MCP server, the first-run preview and `cyber eval`.
4.  **No new cost:** the same 2,000 bytes, no change to a lesson's record, and no extra file read in the start hook.

## Non-Goals

*   Raising `rules_budget_bytes`. At 3,600 bytes, today's order still lists 11 failure rules and 5 correction rules in the workspace, so space alone doesn't fix it.
*   Choosing rules by what the session is about. The start block comes before the first prompt, so that would be the prompt hook's work ([Future Improvements](#future-improvements)).
*   Turning failure rules into guard rules, or no longer drafting them.
*   Removing rules that say the same thing.
*   The short rules list in `cyber brief`, which has its own order (newest first, at most five) and doesn't use the Rules section.
*   Changing when fleet lessons are listed: after the rules, and only when every rule fits, as today.
*   Fixing sessions that get no start block. That is [coverage.md](coverage.md).

## Critical User Journeys (CUJs)

### CUJ 1: Correction rules come before failure rules

*   **Given**: 12 correction rules, the most repeated seen in 11 sessions, and 5 failure rules, the most seen in 68. They don't all fit. The two most seen failure rules together take less than a quarter of the space.
*   **When**: a new session starts.
*   **Then**: the Rules section lists correction rules from the most repeated down, then the two most seen failure rules, then `(+N more: cyber lessons --all)`. N counts the rules of both kinds that apply here and aren't listed.

### CUJ 2: A new failure rule can't take more than the failure places

*   **Given**: the section of CUJ 1.
*   **When**: the person keeps a failure rule seen in 40 sessions, which makes it the second most seen.
*   **Then**: it replaces the second failure rule. If it is longer than that one, one or more of the lowest-ranked correction rules listed can be cut to make room. If it is so long that the two would pass a quarter of the space, only the first failure rule is listed.

### CUJ 3: A repository's own rules

*   **Given**: a repository with one correction rule and one short failure rule of its own, each seen in 2 sessions.
*   **When**: a session starts in that repository, and not every rule fits.
*   **Then**: its correction rule is listed first, then general correction rules. Its failure rule takes the first failure place, ahead of general failure rules with larger counts.

### CUJ 4: A rule that didn't fit

*   **Given**: a rule the start block left out, in a session a workspace serves, in an agent with a prompt hook.
*   **When**: the topic changes and a prompt shares a key word with the rule.
*   **Then**: as today, the prompt hook can list it, at most three rules at a time. New: correction rules come first.

## Technical Plan (Architecture)

What changes is how the Rules section is filled from the list of rules. The list itself keeps its order. The rules listed [on a topic change](#the-topic-change) follow the same idea.

```text
lessons/*.json -> RulesView::build      as today: sessions, newest kept, id
                  (cache/rules.json)          + each rule's kind
               -> RulesView::rules      as today: this session's rules, repository rules first
               -> guard filter          as today: drops rules the guard enforces
               -> rules_text_with       splits the list by kind and fills the section
```

### The order

Inside each kind the list's order stands: the session's repository rules first, then the rest; in each of those, most sessions first, then newest kept, then id. So the section reads:

1.  the repository's correction rules;
2.  general correction rules;
3.  the repository's failure rules;
4.  general failure rules;
5.  fleet lessons.

**Among correction rules the order stays "most repeated first",** and not "newest kept first" or an alternation of the two ([Alternatives A and B](#alternatives-considered)). A correction made many times is the strongest evidence there is that the rule is needed. The cost is under [What this leaves unsolved](#what-this-leaves-unsolved).

### Filling the section

`rules_text_with(rules, fleet, budget)` keeps its signature and its return value. Below, *the list* is the rules it is given: those that apply to this session, without the ones the guard enforces. *B* is the budget it is given. A rule **fits** when the heading, the lines chosen so far and its own line are at most *B* bytes together, plus the closing `(+N more …)` line if any rule of the list would still be left out. Each step takes rules in list order and stops at the first that doesn't fit, as today, so a lower-ranked rule is never listed while a higher-ranked one of its kind is missing.

1.  **Take the first correction rule,** if the list has one and it fits.
2.  **Fill the failure places** beside it. Take failure rules while they fit, at most two, and at most a quarter of *B* (500 bytes of 2,000) for their lines.
3.  **Fill with the other correction rules,** then use what is left. If the first correction rule was taken, go on taking correction rules while they fit. If every correction rule was taken, or not even the first fits, go on taking failure rules while they fit.
4.  **Fleet lessons** follow when every rule of the list was taken, inside the same budget, newest dropped first, as today.
5.  **Print** the heading, the correction rules, the failure rules, then the fleet lessons or the closing line. N is the number of rules of the list not printed. When nothing was taken, the section is empty, as today.
6.  **Return** the ids printed, in print order. The hook log and the topic state use them, as today.

A list with rules of only one kind gives the same bytes as today.

**When no correction rule fits.** *B* can be much smaller than 2,000 when a workspace's required notes fill the start block. A long first correction rule may then not fit at all. Failure rules are listed in that case, because they take nothing from a correction rule.

**Why two places, and why a quarter as well.** Two is a starting value, not a measured one: it keeps the most frequent tool errors listed at the cost of about two correction rules. The quarter guards against long rules and small budgets. A rule can be 400 characters long, so two could take 40% of the default budget, and nearly all of a small one. On the maintainer's rules the two take 305 bytes in the workspace and 408 outside it.

**Why not in `RulesView::rules`.** The hook removes rules the guard already enforces after that call. Choosing earlier could spend a place on a rule that is then removed.

### Every place that prints the section

The start hook, `cyber context`, the MCP server's `cyber_context`, the first-run preview and `cyber eval` all call `rules_text_with`, directly or through `Compiled::add_rules_with`. None needs its own change. `cyber onboard preview --rules <ids>`, which previews a chosen set of rules, takes them in the order given; it now prints correction rules first and then failure rules, each in that order.

### The topic change

Cyber's prompt hook lists rules again when the person moves to a new subject ([remember.md, Delivery](remember.md#delivery), "Topic change", has the test it uses). It does this only in sessions a workspace serves. Short sessions and sessions that stay on one subject never reach it.

On a new topic, `context/topic.rs` takes the first three rules from the same list that share a key word with the prompt and that the session hasn't had yet. It now moves failure rules behind correction rules before it takes three, keeping the order inside each kind. It sets no place aside for failure rules and no limit on them, because every rule listed shares a word with the prompt.

### The result on the maintainer's rules

Computed from the 48 rules of 22 December 2026 with the steps above:

| Session | Today: correction + failure | This design |
|---|---|---|
| In the workspace | 3 + 6 | 7 + 2 |
| Outside it | 7 + 2 | 7 + 2 |

The table leaves out one line that current `main` adds in a workspace, for Claude Code and Codex: 116 bytes that tell the agent how to save a rule when the person says "remember this". It comes out of the same budget and leaves 1,884 bytes. The counts in the first row stay the same.

The gain is in the workspace. Outside it, taking back the two failure rules had already given two places back to correction rules; there the design keeps that from happening again.

### What this leaves unsolved

*   **Most correction rules still don't fit.** In the workspace, 29 of 36 stay out of the Rules section, against 33 today.
*   **A newly kept rule can stay out.** 17 of the 36 correction rules have a count of 0 or 1 and rank below the rest. Such a rule is listed at the start only if there is room. In a session a workspace serves, it can also be listed on a topic change. Repeating it once doesn't ensure a place either: 19 correction rules have a count of 2 or more, and 7 fit. A person who says "remember this" may fairly expect more.
*   **When to look again.** The order among correction rules should be reopened when a repeat is traced to a session whose start block was delivered and left that rule out. `cyber stats repeats` doesn't separate that case from a session with no start block, so the maintainer checks it by hand: for each "learned, not delivered" repeat, look for a delivered start line of that session in the hook log. None of the six above has one before the correction.

## Alternatives Considered

### Alternative A: Newest kept first, among correction rules

*   **Pros**: A rule kept today is in the next session.
*   **Cons**: Keeping many rules in one sitting pushes out the most repeated ones.
*   **Reason for Rejection**: On the maintainer's rules it drops the three most repeated correction rules, seen in 11, 8 and 8 sessions, for rules seen in 0 to 4. The author decided that the most repeated corrections must always be listed.

### Alternative B: Alternate most repeated and newest

*   **Pros**: Both often-repeated and new rules are listed.
*   **Cons**: Harder to explain. Rules in the middle, neither often repeated nor new, are listed least.
*   **Reason for Rejection**: Half the places go to new rules, so about half of the most repeated ones that fit today are cut.

### Alternative C: Weigh the counts

*   **Pros**: One list and one sort: a failure rule's count is divided by some number, and the two kinds share one ranking.
*   **Cons**: The number has no basis. A failure rule seen in 68 sessions needs dividing by 7 to fall below a correction rule seen in 11, and next month's counts may need another number.
*   **Reason for Rejection**: It can't promise goal 1.

### Alternative D: No failure rules in the start block

*   **Pros**: Simplest, and frees up to a quarter of the space.
*   **Cons**: Drops every failure rule, though they were kept, and some describe errors seen in dozens of sessions.
*   **Reason for Rejection**: On the maintainer's rules it would list about two more of the 29 correction rules left out, and lose the two most frequent tool errors.

### Alternative E: Never more than two failure rules

*   **Pros**: One fixed number. A shorter section when there are few correction rules.
*   **Cons**: A person with 3 correction rules and 8 failure rules would go from about 9 rules to 5, with the space left empty or used for fleet lessons.
*   **Reason for Rejection**: The harm is failure rules pushing out correction rules. When every correction rule is listed there is none.

### Alternative F: A larger budget

*   **Pros**: One line in `config.toml` today.
*   **Cons**: Every session pays for the extra text.
*   **Reason for Rejection**: It leaves the order wrong: at 3,600 bytes, 5 correction and 11 failure rules in the workspace.

### Alternative G: One place set aside for the newest correction rule

*   **Pros**: A rule kept in the last days reaches the next session, for the price of the lowest-ranked correction rule that fits.
*   **Cons**: The section changes when a rule leaves the window.
*   **Reason for Rejection**: It needs a window in days that nothing yet helps to choose, and after a sitting that keeps many rules only one of them gains. It is the first thing to try if the order is reopened.

## Risks and Mitigations

| Risk | Mitigation |
|---|---|
| A newly kept correction rule isn't listed | Accepted, with a condition for looking again ([What this leaves unsolved](#what-this-leaves-unsolved)) |
| A small budget is spent on failure rules | The quarter limit; the first correction rule is placed before any failure rule |
| A long failure rule pushes out several short correction rules | The quarter limit bounds the loss |
| On a topic change, three matching correction rules leave out a failure rule that matches better | Accepted: matching is by shared words, with no score to compare |

## Non-Functional Requirements

*   **Performance.** No extra file read. Filling the section goes over the list a fixed number of times. The start hook's budget (p50 20 ms, p99 80 ms) is unchanged.
*   **Records.** No change to a `CYBER_V1` record: `kind` is already in every lesson. The cached rule in `cache/rules.json` gains `kind`; that file is derived, and each build of Cyber already rebuilds one another build wrote.
*   **Security.** No new input, writer or command. The section carries only kept rules and fleet lessons, as today.
*   **Rollback.** Revert the change.

## Future Improvements

*   **Rules on the first prompt.** The prompt hook already picks notes by the first prompt, but lists rules only when the topic changes later. So a rule that was cut and matches the opening task isn't listed then. Listing matching rules on the first prompt could reach some of the 29 that no order can fit. It adds a rules read and a guard check to that hook, so it needs its own design and timing.

--------------------------------------------------------------------------------

## Detailed Implementation Plan

One pull request.

### Target Files to Create/Modify

#### 1. `crates/cyber-core/src/lessons.rs` (Modify)

*   **Proposed Changes**: `Rule` gains `kind: Kind`, set in `rule_of`. A method `Rule::is_failure()`, true when `kind` is `Failure`, is the only place that separates failure rules from correction rules.

#### 2. `crates/cyber-core/src/lessons/rules_cache.rs` (Modify)

*   **Proposed Changes**: `FORMAT` goes from 4 to 5, because the cached `Rule` gains a field. The sort and `RulesView::rules` stay as they are.

#### 3. `crates/cyber-core/src/context.rs` (Modify)

*   **Proposed Changes**: `rules_text_with` follows [Filling the section](#filling-the-section), with two constants for the failure places: at most 2 rules, and at most a quarter of the budget for their lines. The `Rule` literal in the tests gains `kind`. New tests, next to the existing ones:
    *   correction rules print before failure rules, whatever order the list has, and each kind keeps the list's order;
    *   with a correction rule cut and failure rules short enough for the quarter, two failure rules print, and a third is counted in N;
    *   with every correction rule printed, more than two failure rules print while they fit;
    *   with a correction rule cut, a second failure rule that would take the two over a quarter of the budget is left out, and no later one takes its place;
    *   the first correction rule prints whenever it fits with the heading and any closing line, even when that leaves no room for a failure rule;
    *   when the first correction rule doesn't fit, failure rules print while they fit, wherever that correction rule is in the list, and N counts the correction rules;
    *   for every budget from 0 to 3,000 bytes over a mixed list, the text is never longer than the budget, and N (0 when there is no closing line) plus the number of ids returned is the number of rules in the list, unless the section is empty;
    *   a fleet lesson prints only when every rule of the list did;
    *   a list of only correction rules, and a list of only failure rules, each give the same text as before the change, checked against fixed expected texts at three budgets: every rule fits, some are cut, none fits. (Compare the old and new functions once at every budget from 0 to 3,000 while developing; don't commit the old one.)

#### 4. `crates/cyber-core/src/context/topic.rs` (Modify)

*   **Proposed Changes**: a stable sort of the matching rules by `is_failure()` before `take(3)`. Test, on the `dream::tests::Setup` fixture that `rules_cache/tests.rs` uses: of four matching rules, a repository failure rule first in the list and three general correction rules, the three correction rules are listed.

#### 5. `crates/cyber-core/src/lessons/rules_cache/tests.rs` (Modify)

*   **Proposed Changes**: a rule read back from the cache has its kind. The existing test that a cache with the previous format number is rebuilt needs no change.

#### 6. `crates/cyber-core/src/lessons/tests.rs` and `crates/cyber-core/src/fleet/managed/entry_tests.rs` (Modify)

*   **Proposed Changes**: each builds a `Rule` by hand; add `kind` to it.

#### 7. `crates/cyber/tests/one_memory.rs` (Modify)

*   **Proposed Changes**: a test for CUJ 3 through the real start hook. Its budget is at least four times the length of the failure rule's line, so the quarter limit doesn't hide the order. `repository_rules_come_first_in_the_budget_and_the_rest_keeps_its_order` must pass unchanged.

#### 8. `crates/cyber/tests/onboard_preview.rs` (Modify)

*   **Proposed Changes**: `preview --rules` given a failure rule and then a correction rule prints the correction rule first.

#### 9. Documentation (Modify)

*   `docs/designs/remember.md`, Delivery: the ranking sentence and the "Topic change" paragraph, each with a link here.
*   `docs/designs/one-memory.md`: decision C6, in "Delivery" and in the "Calls to check" table. A repository's failure rules come after general correction rules, with a link here.
*   `docs/designs/cyber-1.0.md`, "Finding memory", **Ranking**: in part 1 of the start block (the rules), correction rules come before failure rules, with a link here.
*   `docs/designs/README.md`: this design's status. The entry itself is added with this document.
*   `docs/site/src/concepts.md`:
    *   "Rule scopes" says that repository rules come first in the budget, "then the other rules in the usual order". Replace that with the order under [The order](#the-order).
    *   "The context budget", the paragraph on kept rules: add that up to two places are set aside for rules drafted from tool errors.
*   `docs/site/src/limits.md`, the Rules section entry: a newly kept rule can stay out of the start block. It can be listed later only in a session a workspace serves, when the topic changes and the prompt shares a key word with it.
*   `docs/site/src/configuration.md`, `rules_budget_bytes`: at most two failure rules, in at most a quarter of the budget, are listed while correction rules are left out. The sentence that a long session can get the rest gains the same condition as in `limits.md`.
*   `docs/site/src/commands.md`, `preview --rules`: correction rules print before failure rules, each in the order given.
*   `CHANGELOG.md`: an entry under Changed. The unreleased entry "A rule can belong to one repository" says that start blocks put repository rules first; it changes to match, because both ship in the same release.

### Verification Plan

*   **Static checks**: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`.
*   **Tests**: `cargo test --workspace --locked`.
*   **Eval**: `cyber eval fixtures/eval` before and after. Its remember suite plants rules in invented sessions and [counts](../site/src/eval.md) how many reach the sessions that need them. The suite has no failure rules, so its section must be the same before and after. This checks that the delivery of correction rules hasn't changed on this fixture; the unit tests and the next step check the order.
*   **On real rules**: `cyber onboard preview` prints a new session's start block with the ids of its rules, and writes nothing. It doesn't apply the guard filter.
    1.  Copy a home that has more rules than fit, and point `CYBER_HOME` at the copy.
    2.  Run the parent commit's build and this one's. Then remove the workspace from the copy's `config.toml` and run both again, for a session outside it (`preview` takes the workspace from the config, not from the current folder).
    3.  Look up each id's `kind` in the copy's `lessons/<id>.json`, and count.
    4.  In this build's two runs, if some correction rules are listed and some are cut, at most two failure rules may be listed. The parent build's runs are for comparison.
*   **Timing**: `cyber-bench` measures the start hook in a home with no rules, so it never runs the changed code. Instead, with `CYBER_HOME` pointing at the same copy, run `cyber hook session-start` 50 times with each build, from a folder no workspace serves and with a new session id each time. Compare the median `ms` in the copy's hook log. This build's may be at most 1 ms higher.

--------------------------------------------------------------------------------

*Drafted with EGM*
