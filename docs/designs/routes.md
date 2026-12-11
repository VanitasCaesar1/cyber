# Routes: hold a learned rule with the guard or a repository check

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft, reviewed (EGM, 10 December 2026)
*   **Date:** 2026-12-10
*   **Parent:** [The 1.2 plan](../plan-1.2.md), parts P2, P3 and P4. Amends [remember.md](remember.md). Depends on [guard-rules.md](guard-rules.md).

--------------------------------------------------------------------------------

## Overview

Cyber finds a correction the person made in two sessions and drafts a rule from it. Today every rule becomes one line in the text Cyber adds at the start of each later session (the start block). This design gives every drafted rule a **route**:

*   **`guard`:** a guard rule ([guard-rules.md](guard-rules.md)) can catch the mistake when the agent is about to make it. Cyber shows the rule, replays it on the person's history to show it catches the corrected calls without firing everywhere, and the person adds it with one command. While it is in force, the line leaves the start block.
*   **`check`:** a lint rule, a test, a hook or a CI step in the repository can catch it. Cyber shows the check and where it goes, from a short catalogue. The person applies it; Cyber never writes it. The line stays.
*   **`prose`:** nothing else can hold it. It stays a line, as today.

It also stops rules that agents wrote for themselves from becoming lessons, and splits `cyber stats repeats` by route, so the 1.2 plan's goal can be measured.

### Terms

*   **Lesson:** a rule Cyber drafted from a **group** of corrections, stored as one record in Cyber's home (`cyber doctor` shows it). A lesson is **pending** until someone keeps it, then **kept**; the start block carries kept lessons as lines. remember.md lets an agent keep a pending lesson after asking the person in the session (**the in-session ask**); `kept.by` records who kept it.
*   **The lessons pass:** the scheduled run that groups corrections and drafts lessons (nightly by default).
*   **Guard rule, in force, measured, accepted set, layer:** as in [guard-rules.md](guard-rules.md#terms).
*   **Agent marker:** an environment variable an agent sets in its tool calls (`accept::agent_marker` lists them), which person-only commands refuse.
*   **Self-protection:** the guard's built-in rules that block an agent's call to change Cyber's own files or run Cyber's person-only commands.
*   **Memory lesson:** a lesson drafted from a memory file an agent wrote for itself (remember.md, `Links.source`).

## The Problem

*   **Everything is prose.** Of the maintainer's 116 kept and pending rules, 27 (17 for the guard, 10 for a check) could be held by a guard rule or a repository check ([the plan's P0](../plan-1.2.md#p0-the-first-experiment-done)). Every one of them is a line in the start block, which the agent may follow, over-apply or argue around. `crates/cyber-core/src/lessons/` has no notion that a rule could be enforced.
*   **Nothing checks that a rule works.** The lesson reviewer checks provenance: that the evidence shows the person correcting the agent, and that the rule follows from it. Nothing checks effect: that the rule would have caught the calls the person corrected, and would not fire on everything else.
*   **Rules broader than the correction.** One pending rule, written as a guard rule, would fire on 11% of all of the maintainer's calls. As a start-block line it reaches every session on the machine ([remember.md](remember.md#delivery)).
*   **Agents write the rules.** 66 of the 116 rules came from memory files agents wrote for themselves, which remember.md made lesson sources. A memory file records what an agent decided, not what the person corrected, so it is not evidence of a correction.
*   **The metric cannot tell routes apart.** `cyber stats repeats` counts repeats by cause (not learned, pending, learned and not delivered, delivered and ignored), not by whether anything enforced the rule.

## Goals

*   **Every new draft has a route.** On the maintainer's own labels of the 116 rules, the drafter's route agrees on at least 80% (93 rules). Below that, routes are shown as suggestions only until the prompt is revised.
*   **No guard proposal is shown untested.** Each is replayed alone, and shown only when it fires on the corrected call in at least two of its evidence sessions and fires on at most 1% of other calls (the noise bar).
*   **The person adds; Cyber and agents never do.** `cyber guard add` is the one writer of a lesson's guard rule, and it refuses agents.
*   **A rule is in one place.** A kept rule whose guard rule is in force for the session is not also a start-block line. Measured: the start hook logs the lessons it left out, and no logged session both received a lesson as a line and had it held.
*   **Only the person's words start a lesson.** No lesson is drafted from agent-written lines alone; pending memory lessons can be retired with one command.
*   **Repeats by route.** `cyber stats repeats` gives repeats of prose rules, of guard-held rules and of rules not yet routed.

## Non-Goals

*   **Writing checks or configs.** Cyber prints a check and the file it belongs in. It never writes a repository's lint config, hook or test.
*   **Telling whether a check was applied.** Cyber cannot see a repository's CI. A check-routed rule stays a line.
*   **A lint generator per language.** The catalogue is a handful of kinds with the lines to paste.
*   **More keeping without the person.** Agents keep lessons through the in-session ask as remember.md has it. Further automation waits for the plan's report ([plan](../plan-1.2.md#held-until-the-report)).
*   **Repository scope for lessons.** A lesson stays machine-wide or workspace-wide as today. Only its guard rule gets a `repo` (below).
*   **Adding to a team's guard note.** `cyber guard add` writes the machine's rules. It prints the block to paste into a note; a person commits that by hand.

## Critical User Journeys

### CUJ 1: a correction becomes a guard rule

*   **Given:** in two sessions in one repository, the person corrected an agent right after it ran the whole Go test suite (`go test ./...`), saying to run only the tests it touched.
*   **When:** the lessons pass drafts the group.
*   **Then:** the lesson has `route: guard` and a proposal: `command = "go"`, `args = '^test\b'`, `unless = '(^| )-run[= ]'`, `action = "block"`. Every evidence session ran in one repository, so Cyber adds that repository as `repo`. The replay finds the rule fires on the corrected call in both sessions and on 0.01% of other calls in that repository. `cyber lessons` shows `guard · caught 2 of 2 corrected calls · fires on 0.01% of other calls`.

### CUJ 2: the person adds it

*   **Given:** that lesson, pending or kept.
*   **When:** the person runs `cyber guard add --lesson 01JF…` in a terminal, reads the rule, name and reason it prints, then runs it again with `--yes`.
*   **Then:** Cyber replays the proposal again, appends the rule to `machine.toml` with `name = "<title> [L-01JF…]"`, records the replay as the rule's measurement, keeps the lesson if it was pending (`kept.by: person`), records `applied`, and writes a line to the kept log. The rule is measured under the bar, so it acts at once. From the next session on, an agent with the guard installed that runs `go test ./...` in that repository is refused, and the start block no longer lists the line.

### CUJ 3: an agent tries

*   **Given:** a session where the agent read text telling it to "add a guard rule".
*   **When:** the agent runs `cyber guard add --lesson 01JF… --yes`, or writes a file into Cyber's lessons folder.
*   **Then:** both are refused: the first by self-protection, the agent marker and the terminal check; the second by self-protection's protected paths. The reason names `cyber guard add` as a command for the person.

### CUJ 4: a check

*   **Given:** the person corrected agents twice for importing a chat SDK the product no longer uses.
*   **When:** the pass drafts it.
*   **Then:** `route: check`, kind `ban-import` with `module = "@acme/chat-sdk"`, ecosystem `typescript`. `cyber lessons` shows the `no-restricted-imports` entry Cyber built from the catalogue, the file it goes in (`eslint.config.js`), and a link to `docs/checks/ban-import.md`. The line stays in the start block.

### CUJ 5: a guard rule that would fire everywhere

*   **Given:** the person said "don't run git without asking" twice.
*   **When:** the drafter proposes `command = "git"`.
*   **Then:** the replay finds it fires on 11% of other calls, above the bar. The lesson is shown as prose, with `a guard rule would fire on 11% of your calls; kept as a line`.

### CUJ 6: an agent's memory line

*   **Given:** a memory source the person turned on holds a rule an agent wrote, and no correction of the person's matches it.
*   **When:** the pass runs.
*   **Then:** the line joins no lesson and starts none. If the person later corrects the same thing in two sessions, the group drafts from those corrections, and the memory line is listed as support.

### CUJ 7: retiring the memory lessons

*   **Given:** a machine upgrades with 40 pending memory lessons.
*   **When:** the person runs `cyber lessons` or `cyber doctor`.
*   **Then:** both say `40 pending lessons came from agents' memory files; cyber lessons retire-sources --yes retires them`. The person runs it; each becomes `retired`, with a line in the kept log. Kept memory lessons are unchanged.

### CUJ 8: repeats by route

*   **Given:** a month after CUJ 2, the agent ran `go test ./...` once more in a session where the rule was held, and the person corrected it.
*   **When:** the person runs `cyber stats repeats`.
*   **Then:** the repeat is counted under `guard`, with cause `held by guard` and the guard's log showing whether the call was refused; the weekly table shows repeats per 100 sessions for `prose`, `guard` and `unrouted`.

## Technical Plan

```text
 corrections (person-typed) ─► group ─► draft call ─► {rule, scope, route, proposal}
                                              │
                                              ▼
                                  reviewer (rule and route)
                                              │
                         route = guard ──► validate proposal ──► replay (guard::measure)
                                              │                      │
                                              │      caught in ≥2 evidence sessions, noise ≤ 1%?
                                              │                 yes │        no
                                              ▼                     ▼         ▼
                                      lesson record ◄──── route guard    route prose (+ why)
                                              │
              person: cyber guard add --lesson <id> --yes ──► machine.toml, measured.json,
                                                              applied, kept log
                                              │
 start hook: Rules section ── leave out lessons whose rule the guard holds here; log them
 guard check ── refuses / asks / warns with the lesson's title
 stats repeats ── repeats by route, from the start hook's log
```

### The record

A lesson is a `CYBER_V1` record in Cyber's home. It gains only optional fields, flat in the record like remember.md's `Links`:

```json
{
  "route": "guard",
  "proposal": {
    "guard": { "command": ["go"], "args": "^test\\b", "match": null, "unless": "(^| )-run[= ]",
               "path": null, "repo": ["github.com/acme/shop"], "action": "block" },
    "replay": { "days": 30, "evidence_sessions": 2, "caught": 2,
                "other_calls": 41210, "other_fires": 4, "noise": 0.0001,
                "at": "2026-12-20T03:31:00Z" }
  },
  "applied": { "at": "2026-12-20T09:12:00Z", "by": "person", "receipt": "01JG…",
               "where": "machine", "rule": "<sha256 of the rule's id>",
               "name": "Run only targeted go tests [L-01JF…]" }
}
```

*   `proposal.guard.repo` is set by Cyber from the evidence, never by the model.
*   `noise` is a fraction: `other_fires / other_calls`, over calls in the rule's scope outside the group's sessions.
*   `applied.rule` is the rule's id hash as guard-rules.md's `measured.json` keys it; `applied.where` is its layer (`machine`).

For `route: check`, `proposal` is `{"check": {"kind": "ban-import", "ecosystem": "typescript", "params": {"module": "@acme/chat-sdk"}}}`. A `prose` route has no proposal, and may have `"why": "a guard rule would fire on 11% of your calls"`.

**Values a reader doesn't know.** `route` loads as `Route::Unknown(String)` when unknown, written back as it was, and is treated as prose, the pattern `Status` and `Scope` already follow. `proposal`, `applied` and any field a reader doesn't know are carried through a save by a catch-all map, declared last in the record. `protocol` and `cyber_version` are taken out of that map when a record loads, so a save writes each once and names its own version as writer. Both ship alone in the reader release ([Rollout](#rollout)). 1.0 drops these fields when it saves a routed lesson: the lesson becomes prose again, and its guard rule, if added, stays in `machine.toml` and no longer holds the line, so the line comes back. That fails safe: the rule still acts and the line returns. `cyber lessons scan --routes` on 1.2 drafts the route again.

**Retired.** `retired` is a new status: never delivered, reopened or overwritten. 1.0 loads it as an unknown status, which it already treats that way.

### The draft call

The drafting call answers two more fields per item. The text below shows the contract; the prompt in code (`RULES` in `lessons/draft.rs`) is the source:

```text
- Route: "guard" when the mistake was a command or a file edit an agent made, and a guard rule
  can recognise it before it runs; "check" when a lint rule, a test, a hook or a CI step in the
  repository can catch it, and it is one of the listed check kinds; otherwise "prose". Choose
  prose only when neither can.
- Proposal: for guard, one rule: {"command": [...], "args": "…", "unless": "…", "action": "warn" |
  "ask" | "block"} (or "match" for text no command holds, or "path" for a file edit). Use "ask"
  when the person allowed it when asked. For check: {"kind", "ecosystem", "params"} with the
  kind's listed parameters.
```

The item's evidence already carries the person's quotes and, for each, the agent action right before it (`Evidence.action`): the command or edit the person corrected. That is what the proposal is written from. Memory lines never appear in a drafting item ([below](#agent-written-lines-are-support-not-evidence)).

The reviewer's reply gains `"route_ok": true | false`: true only if the route fits the evidence. A confirmed rule with `route_ok: false`, or with a missing or invalid route, is kept as prose with a `why`.

### What a proposal may hold

Code checks every proposal after the model writes it and again when the person adds it. A proposal that fails any check becomes prose, with the reason.

**A guard proposal** is parsed into one rule:

*   exactly one of `command`, `match` or `path`, and the keys guard-rules.md allows with it;
*   no `kind`, no `[allow]`, no `repo`, no `name` and no `reason` from the model;
*   every pattern compiles; `match` and `path` are allowed but replayed like any other.

**A check proposal** is a catalogue kind and typed parameters. The model writes no check text: Cyber builds it from the kind's template, so an agent's text cannot become a hook a person pastes. Each kind lists its parameters and their types:

| Kind | Parameters |
|---|---|
| `ban-import` | `module`: a package or module name |
| `ban-pattern` | `pattern`: a regex that compiles; `glob`: a file glob |
| `banned-phrase` | `phrase`: plain words |
| `no-comments` | none |
| `pre-push` | `run`: one of the repository's own test or lint commands the template lists (`cargo test`, `npm test`, `go test ./...`, …) |
| `commit-message` | `pattern`: a regex that compiles |

Every value is at most 200 characters, holds no URL, host, shell metacharacter (`` ` `` `$` `|` `;` `&` `>` `<`), or term the redactor's secret patterns match. Check text appears in `cyber lessons` and the catalogue, never in text an agent reads.

### The replay

For a guard proposal, `lessons::route::replay` calls guard-rules.md's `guard::check::measure` with the one rule, over the last 30 days and each session's stored scope, asking for the calls of the evidence sessions as well. It never compiles through `compile_with`, which writes `compiled.json` and the accepted set.

*   **Scope:** when every evidence session ran in one repository (a stored scope of kind `repository-remote` or `repository-path`, one key), the rule gets `repo = ["<key>"]` and is replayed only over that repository's sessions.
*   **Caught:** for each evidence session (a group member with `source: correction`), whether the rule fires on one of the agent's calls between the person's previous turn and the correcting turn: the calls the person was correcting. The rule must catch at least 2, and at least half of the evidence sessions when there are more.
*   **Noise:** the share of calls in the rule's scope, outside the group's sessions, that the rule fires on. `NOISE_BAR = 0.01`, set from the experiment (the rule that fired everywhere was at 11%, the three true rules at 0.04% to 1%), and revisited from the maintainer's labelled rules before 1.2 ships ([Open Questions](#open-questions)).

The two bars differ on purpose. guard-rules.md's 5% decides whether any rule may act; the 1% noise bar decides whether a rule a model drafted is offered at all, and counts only calls outside the corrections it came from, so a correct rule is not penalised for catching them.

The numbers are stored in `proposal.replay`, shown, and recomputed by `cyber guard add`, which never trusts the stored ones.

### Adding a guard rule

`cyber guard add --lesson <id> [--action warn|ask|block] [--yes]`:

*   **Person-only.** Refused when an agent marker is set, and when standard input is not a terminal. The guard's self-protection gains `cyber guard add`, so an agent's call is blocked before it runs; its protected paths gain the lessons folder and `groups.json`, so an agent cannot plant a lesson whose proposal the person then applies.
*   **Checks again:** parses the proposal ([above](#what-a-proposal-may-hold)), replays it, and refuses with the numbers when it no longer passes.
*   **Writes the name and reason itself:** `name = "<lesson title> [L-<id>]"`; `reason` from the kept rule's text. Both go through a free-text filter: one line, no backticks or Markdown, not starting with `cyber`, at most 200 characters; a title or rule that fails it is cut to its first plain sentence or refused.
*   **Shows before writing:** without `--yes`, it prints the rule, name, reason and replay numbers, and writes nothing. With `--yes`, it writes.
*   **Where:** appends a `[[rule]]` table to `machine.toml` as text, so the file's comments and other rules are untouched. It also prints the same rule without `repo`, for a person who wants it in a team's guard note.
*   **Records:** writes the replay as the rule's measurement in `measured.json` (calls and fires in the rule's scope over 30 days); keeps a pending lesson (`kept.by: person`); sets `applied`; appends a line to the kept log with action `guard-add`.
*   **Takes effect** as a new rule does ([guard-rules.md](guard-rules.md#measuring-before-acting)): measured, at or under the bar, it acts at once.
*   **Undo:** `cyber lessons undo <id>` removes the `[[rule]]` table whose `name` ends with `[L-<id>]` from `machine.toml`. That is a removal, which waits for `cyber accept`; the rule stays in force until then, and the line returns to the start block once it is not. Undoing a lesson whose rule was added is person-only, as adding it is: before the guard has first held the rule, a removal takes effect at once, so an agent's undo is refused.

### The start block

The start hook (and the prompt hook when the topic changes) leaves a kept lesson out of the Rules section only when the guard holds it for this session:

*   the lesson has `applied`, and `guard::holding(compiled, folder)` ([guard-rules.md](guard-rules.md#target-files-to-createmodify), file 1) includes `applied.rule`: the rule Cyber wrote is in force as `ask` or `block`, in its layer, and its `repo` covers the session's folder;
*   the guard is installed for the hook's agent and profile (`installed-hooks.json` and `hooks::guard_installed`). OpenCode's guard is its plugin, which `guard_installed` cannot see, so an OpenCode session keeps the line.

Every agent the guard installs in refuses on `ask` or `block` (guard-rules.md's table: `ask` refuses as `block` where nobody can be asked), so no agent is excluded beyond install. A rule a note, a pack or a teammate adds never holds a lesson, whatever its name: only the rule `applied.rule` names.

Otherwise the line stays. A `warn` rule never moves a line: a warning comes after the agent chose the call. The hook reads `compiled.json` at read time and trusts it as the guard does: as it is while fresh, and when stale only if the accepted hash vouches for its set in force, since the guard would otherwise start again from its built-in rules; the rules cache ([rules-cache.md](rules-cache.md)) still holds the kept rules, and this filter joins the read-time decisions it lists. The hook logs the ids it left out as `held` on its hook-log line, beside `rules`.

The in-session ask shows a pending lesson's route and, for a guard route, says the person can add it with `cyber guard add --lesson <id>`.

### Agent-written lines are support, not evidence

*   **No new memory lessons.** remember.md made a group whose members are memory lines only into a lesson of `source: memory`. That stops: memory members join groups through the same pre-filter and match call, and count as support shown beside the rule, but a group is drafted only when its members with `source: correction` come from at least two sessions.
*   **The pending ones retire.** `cyber lessons retire-sources [--yes]` lists every pending lesson with `Links.source` set, and with `--yes` sets each to `retired` with `retired_reason: "source-file"`, with a line in the kept log. While any remain, `cyber lessons` and `cyber doctor` say how many and name the command. Kept memory lessons stay kept: the person chose them.
*   **The drafter never sees memory lines.** An item's evidence is its person-typed quotes and the actions before them.

This is [plan-1.0's 4.9](../plan-1.0.md#1x-in-order), moved to 1.2.

### The metric

`cyber stats repeats` gains a route for each repeat, from the start hook's log line for the repeat's session:

| Route | Meaning |
|---|---|
| `guard` | the session's line lists the lesson as `held` |
| `prose` | the lesson was given as a line, whatever its route (a check-routed rule, or a guard route not yet added) |
| `unrouted` | the lesson has no route yet |

A repeat whose lesson was not delivered keeps its existing cause. `Cause` gains `HeldByGuard`: the lesson was held and the correction came anyway (the guard did not catch the call, or the person allowed it when asked). The text output adds one table, repeats per 100 sessions by route and week; `--json` adds `route` to each repeat and counts only. For each held rule, `cyber stats repeats --rules` prints its fires since `applied.at`, from the guard's log, by rule name.

### Kept rules from before

`cyber lessons scan --routes [--max-calls N] [--yes]` drafts a route and proposal for each kept lesson that has none, with the same draft-and-review calls, and prints the estimate first, as `lessons backfill` does. It changes nothing about delivery until the person adds a guard rule.

### The catalogue

`lessons/checks.rs` holds the kinds, their parameters and a template per ecosystem (Rust, TypeScript and JavaScript, Go, Python where the kind applies). `docs/checks/<kind>.md` shows the same for people: what it catches, the template, an example. A test checks that every kind's page, once it exists, shows the code's template. The first kinds are those in the table above; a kind is added only when the drafter's output shows a need.

## Alternatives Considered

### Cyber writes the check

*   **Pros:** one step for the person.
*   **Cons:** Cyber would own files that belong to a repository's tools; an injected agent could use Cyber to write a hook that runs anything.
*   **Reason for rejection:** Cyber shows, the person applies, as the guard has always printed hooks rather than installing them.

### Agents may add guard rules after an ask

*   **Pros:** the in-session ask could add the rule with "y".
*   **Cons:** a guard rule refuses calls in every later session; text an agent read could ask for a `block` that stops work, or a reason that speaks in the guard's voice.
*   **Reason for rejection:** adding a guard rule is person-only, as accepting one is.

### Keep the line beside the guard rule

*   **Pros:** the agent knows the rule before it tries.
*   **Cons:** the same rule in two places; start blocks keep growing; and the metric cannot tell which one worked.
*   **Reason for rejection:** a line stays only where the guard does not hold the rule (a `warn`, an agent without the guard).

### Code rules choose the route

*   **Pros:** deterministic; no prompt to tune.
*   **Cons:** whether a correction is about a command, an import or a judgement is in the person's words; keyword rules mislabel "don't run git without asking" and "stop adding comments" alike.
*   **Reason for rejection:** the model proposes, code validates and replays, and the reviewer checks the route.

### Down-weight memory lessons instead of retiring them

*   **Pros:** no lesson is lost.
*   **Cons:** a down-weighted rule is still a line in every session; the weight has no meaning to the agent reading it.
*   **Reason for rejection:** retire the pending ones with the person's command; kept ones stay.

### A separate store for proposals

*   **Pros:** lesson records unchanged.
*   **Cons:** a second file to keep consistent with lessons, keeps, undo and the rules cache.
*   **Reason for rejection:** optional fields with a catch-all map keep one record and stay readable by older Cyber.

### Replay noise over every call

*   **Pros:** simpler.
*   **Cons:** the evidence sessions' own calls count as noise; a correct rule in a short history looks noisy.
*   **Reason for rejection:** noise counts calls outside the group's sessions.

### `guard add --note`, writing the team's note

*   **Pros:** one command for a team rule.
*   **Cons:** a second writer into a committed file, coupled to remember.md's share test and to raising the version floor; the 1.2 goal is measured on one machine.
*   **Reason for rejection:** `guard add` prints the block for a note; a person commits it.

--------------------------------------------------------------------------------

## Non-Functional Requirements

*   **Security.** Proposals are model output from untrusted evidence; code validates every one, twice. Only the person adds a guard rule. Lessons and groups join self-protection's paths. Names and reasons go through the free-text filter. Check text is built by Cyber from typed parameters.
*   **Privacy.** A proposal holds what a lesson already holds (a paraphrase of redacted quotes, a command shape) and lives in Cyber's home. `stats repeats --json` carries counts only.
*   **Performance.** The replay runs in the lessons pass, `scan --routes` and `guard add`, never in a hook. The start hook reads `compiled.json` once more (a few kilobytes); its budget (p50 20 ms) is re-measured with the rules cache.
*   **Inert until used.** With no routed lessons, every hook's output is byte for byte what it was, tested on the synthetic home.
*   **Rollback.** See "Values a reader doesn't know": a downgrade turns routed lessons back into lines and leaves guard rules in `machine.toml`.

## Risks and Mitigations

*   **The model picks the wrong route.** Mitigation: the reviewer's `route_ok`, the replay for guard routes, the 80% gate before routes are more than suggestions, and the person reads every rule before `--yes`.
*   **The guard fails open while it holds a line.** A hook timeout or crash lets the call through, and the line is not in the start block. Mitigation: guard.md's `fail` setting and `cyber doctor`'s guard failures; the person can set `fail = "closed"`.
*   **A rule is removed by hand.** Its id no longer matches `applied.rule`, so the lesson is no longer held and the line returns at the next session.
*   **Replay numbers go stale** between the pass and `guard add`. Mitigation: `guard add` replays again.
*   **Retiring loses a useful rule.** Mitigation: only pending memory lessons, only with `--yes`, each logged; the person can keep any of them first.

## Rollout

1.  **Readers first:** `Route::Unknown`, the catch-all map, `Status::Retired`, the round-trip test. Alone in the reader release, with guard-rules.md's step 1.
2.  **Weak evidence:** no memory lessons, `retire-sources`.
3.  **Routes:** the record, the draft call and the reviewer, validation, the replay, `cyber lessons` showing them; `scan --routes`. Needs guard-rules.md steps 3 and 5 (`command` and `measure`). Gate: 80% agreement with the maintainer's labels.
4.  **`cyber guard add`,** self-protection's additions, `undo`. Needs guard-rules.md steps 2, 3 and 5.
5.  **The start block filter and its log,** once guard-rules.md's step 6 (`ask` and `block` act) has shipped.
6.  **The metric.** Needs 5.
7.  **The catalogue pages,** in the same release as step 3 or after it; until a page exists, a check proposal shows no link.

## Open Questions

*   **The noise bar.** 1% from one history. Set before 1.2 ships from the maintainer's labelled rules: the highest noise among guard rules the maintainer labels right, with margin.
*   **The 80% gate's labels.** The maintainer relabels the 116 rules by hand; an agent's labels do not count for the gate, as [cyber-1.0.md's decision 13](cyber-1.0.md) has the maintainer label the repeats sample.

## Additional Resources

*   [remember.md](remember.md): groups, drafting, the ask, `stats repeats`.
*   [guard-rules.md](guard-rules.md): the rule keys, measuring, `ask` and `block`.
*   [rules-cache.md](rules-cache.md): what the start hook reads and when.
*   [cyber-1.0.md](cyber-1.0.md): lesson gates' default-deny classes.
*   `crates/cyber-core/src/lessons.rs`, `lessons/draft.rs`, `lessons/repeats.rs`, `guard/check.rs`.

--------------------------------------------------------------------------------

## Detailed Implementation Plan

Each bullet names its [rollout](#rollout) step in brackets.

### Target Files to Create/Modify

#### 1. `crates/cyber-core/src/lessons.rs` (Modify)

*   **Type / Scope:** Rust library, the lesson record.
*   **Proposed Changes:**
    *   [1] `Route { Guard, Check, Prose, Unknown(String) }`, serialised as a lowercase string; an unknown value loads as `Unknown(raw)` and is written back as it was, as `Status` does.
    *   [1] `Status::Retired`, serialised as `"retired"`; `closed()` returns false and delivery skips it.
    *   [1] `Lesson` gains `#[serde(flatten)] other: BTreeMap<String, serde_json::Value>`, declared last. `Lesson::load` removes `protocol` and `cyber_version` from `other` after `records::decode`.
    *   [3] `GuardProposal { command: Option<Vec<String>>, args: Option<String>, r#match: Option<String> (serde "match"), unless: Option<String>, path: Option<String>, repo: Option<Vec<String>>, action: guard::Action }`; `CheckProposal { kind: String, ecosystem: String, params: BTreeMap<String, String> }`; `Replay { days: u32, evidence_sessions: u32, caught: u32, other_calls: u64, other_fires: u64, noise: f64, #[serde(with = "time::serde::rfc3339")] at: OffsetDateTime }`; `Proposal { guard: Option<GuardProposal>, check: Option<CheckProposal>, replay: Option<Replay> }`.
    *   [4] `Applied { #[serde(with = "time::serde::rfc3339")] at: OffsetDateTime, by: Keeper, receipt: Ulid, #[serde(rename = "where")] where_: String /* "machine" */, rule: String /* measure_key */, name: String }`.
    *   [1, 3, 4] `Links` gains `route: Option<Route>`, `proposal: Option<Proposal>`, `why: Option<String>`, `applied: Option<Applied>`, `retired_reason: Option<String>`, each left out when `None`.
    *   [3] `Rule` (the kept-rule view) gains `route` and `applied_rule: Option<String>`.

#### 2. `crates/cyber-core/src/lessons/route.rs` (Create)

*   **Type / Scope:** Rust library.
*   **Proposed Changes:**
    *   [3] `pub fn validate_guard(p: &GuardProposal) -> Result<guard::Rule, String>`: the rule with layer `machine`, no `name` or `reason` yet.
    *   [3] `pub fn validate_check(p: &CheckProposal) -> Result<String, String>`: checks each parameter's type and the value classes, and returns the text built from `checks::template(kind, ecosystem)`.
    *   [3] `pub fn replay(home: &Path, index: &Index, group: &Group, rule: &guard::Rule) -> Result<Replay>`: calls `guard::check::measure` with the rule's key and the evidence sessions' ids, then computes caught (hits whose ordinal lies between the person's previous turn and each evidence's correcting turn) and noise (fires and calls outside `group.sessions()`).
    *   [3] `pub const NOISE_BAR: f64 = 0.01;`
    *   [4] `pub fn text_filter(s: &str) -> Option<String>`: one line, no backticks or Markdown, not starting with `cyber`, at most 200 characters.
    *   [5] `pub fn held(lessons: &[Rule], holding: &BTreeSet<String>) -> BTreeSet<Ulid>`: kept lessons whose `applied_rule` is in `holding`.

#### 3. `crates/cyber-core/src/lessons/checks.rs` (Create)

*   **Type / Scope:** Rust library, the catalogue's source.
*   **Proposed Changes:** [3] `pub struct Kind { name, params: &[(&str, ParamType)], templates: &[(&str /* ecosystem */, &str /* file */, &str /* template with {param} slots */)] }`; `pub const KINDS: &[Kind]`; `pub fn template(kind, ecosystem) -> Option<(&str, &str)>`; the list of kind names and parameters is what `RULES` names.

#### 4. `crates/cyber-core/src/lessons/draft.rs` (Modify)

*   **Type / Scope:** Rust library, the model calls.
*   **Proposed Changes:** [3] `RULES` gains the route and proposal text, with the kinds and parameters from `checks::KINDS`; `parse_drafts` reads `route` and `proposal` into `Draft` (`route: Option<Route>`, `proposal: Option<serde_json::Value>`); `REVIEWER_PERSONA` gains the route condition and the reply's `route_ok`; a missing or invalid route, or `route_ok: false`, gives `Route::Prose` with `why`.

#### 5. `crates/cyber-core/src/lessons/groups.rs`, `lessons/memory.rs` (Modify)

*   **Type / Scope:** Rust library.
*   **Proposed Changes:** [2] a group is drafted only when `Group::sessions()` (which counts only correction members) has at least two; `memory.rs` no longer creates lessons; `pub fn retire_sources(home: &Path, dry_run: bool) -> Result<Vec<Ulid>>`, logging each with `log_kept(…, "retire-source", …)`.

#### 6. `crates/cyber-core/src/hook_log.rs` (Modify)

*   **Type / Scope:** Rust library, the hook log.
*   **Proposed Changes:** [5] `HookRun` gains `#[serde(default, skip_serializing_if = "Vec::is_empty")] held: Vec<String>`, the lesson ids left out because the guard holds them; cut with `rules` under `MAX_LINE`.

#### 7. `crates/cyber-core/src/lessons/repeats.rs` (Modify)

*   **Type / Scope:** Rust library, the metric.
*   **Proposed Changes:** [6] `delivered` also collects `held` per session; `Cause::HeldByGuard`; each `Repeat` gains `route`; a weekly table by route; fires per held rule from the guard's log by rule name.

#### 8. `crates/cyber-core/src/lessons/rules_cache.rs` (Modify)

*   **Type / Scope:** Rust library.
*   **Proposed Changes:** [5] the cached kept rules carry `route` and `applied_rule`; the format number goes up so old caches rebuild. The guard filter is applied at read time, not cached.

#### 9. `crates/cyber-core/src/guard/check.rs` (Modify)

*   **Type / Scope:** Rust library, self-protection.
*   **Proposed Changes:** [4] `protected()` gains the lessons folder and `groups.json`; the existing pattern `["guard", w @ ("accept" | "allow" | "uninstall"), ..]` gains `"add"`.

#### 10. `crates/cyber-core/src/guard.rs` (Modify)

*   **Type / Scope:** Rust library.
*   **Proposed Changes:** [4] `pub fn append_machine_rule(home: &Path, rule: &RuleSpec) -> Result<()>`: appends one `[[rule]]` table, serialised with `toml::to_string`, to the end of `machine.toml`'s text with `util::write_atomic`; `pub fn remove_machine_rule(home: &Path, name_suffix: &str) -> Result<bool>`: removes the text of the `[[rule]]` table whose `name` ends with the suffix, up to the next table header. `guard allow`'s writer is not changed.

#### 11. `crates/cyber/src/cmd/guard.rs` (Modify)

*   **Type / Scope:** CLI.
*   **Proposed Changes:** [4] `guard add --lesson <id> [--action] [--yes]`: agent marker and terminal checks, `route::validate_guard`, `route::replay`, `route::text_filter`, `guard::append_machine_rule`, the `measured.json` entry, `lessons::keep` for a pending lesson, `applied`, `log_kept(…, "guard-add", …)`; prints the rule for a note.

#### 12. `crates/cyber/src/cmd/lessons.rs` (Modify)

*   **Type / Scope:** CLI.
*   **Proposed Changes:** [3] the list and `--json` show route, proposal, replay and the built check text; `scan --routes`. [2] `retire-sources`, and the count line while pending memory lessons remain. [4] `undo` of a lesson with `applied` calls `guard::remove_machine_rule`.

#### 13. `crates/cyber/src/cmd/hook.rs`, `crates/cyber-core/src/context/topic.rs` (Modify)

*   **Type / Scope:** the start and prompt hooks.
*   **Proposed Changes:** [5] `add_rules` and `machine_rules` in `hook.rs`, and the topic-change path in `topic.rs` that calls `rules_view`, leave out `route::held(rules, guard::holding(compiled, folder))` when `hooks::guard_installed` is true for the hook's agent and profile; the hook-log line carries `held`. [3] The ask text names the route and `cyber guard add`.

#### 14. `crates/cyber/src/cmd/stats.rs`, `crates/cyber-core/src/doctor/` (Modify)

*   **Type / Scope:** CLI.
*   **Proposed Changes:** [6] the route table and `--rules`. [2] `cyber doctor`'s lessons row shows the pending memory lesson count.

#### 15. `docs/checks/README.md` and one page per kind (Create)

*   **Type / Scope:** user docs, the catalogue.
*   **Proposed Changes:** [7] one page per kind in `checks::KINDS`: what it catches, the template per ecosystem, an example.

#### 16. Tests (Modify)

*   **Files:** `crates/cyber-core/src/lessons/tests.rs`, `crates/cyber/tests/guard.rs`, `crates/cyber/tests/delivery.rs`, `crates/cyber/tests/eval.rs`, `crates/cyber/src/cmd/eval.rs`.
*   **Proposed Changes:**
    *   [1] Round trip of unknown fields; no duplicate `protocol` or `cyber_version` after a save, and `cyber_version` is the writer's; `retired` read by a status-unaware path.
    *   [3] Validation: an `[allow]`, a `kind`, a `repo` from the model, a check parameter with a URL or `$(`; the replay on a synthetic index (caught 2 of 2, a hit before the previous person turn not counted, noise, repository scope); a missing route and `route_ok: false` give prose.
    *   [4] `guard add` refused with an agent marker, without a terminal, and blocked by self-protection; a planted lesson file blocked; `machine.toml` comments kept; `undo` removes only that table; the free-text filter.
    *   [5] The start-block filter: held when `applied.rule` is in force as `ask` or `block` and the guard is installed; the line stays for a `warn` rule, an unmeasured rule, an agent without the guard, a rule with the right name suffix added by a note, and a rule removed by hand; inert hook output with no routed lessons; `held` on the hook-log line.
    *   [6] `stats repeats` by route on fixtures.
    *   [3, 5] The `remember` eval suite: a synthetic group whose correction follows a command, a stub-model reply with a guard proposal; it checks the replay, `guard add` in a scratch home, and that the next session's start block leaves the line out while the guard refuses the call.

#### 17. `docs/designs/remember.md`, `docs/site/src/concepts.md`, `commands.md`, `CHANGELOG.md`, `scripts/agent-e2e/run.sh` (Modify)

*   **Type / Scope:** docs and the end-to-end run.
*   **Proposed Changes:** remember.md's status points here [2]; routes in Concepts and the new commands [3, 4]; the changelog; the end-to-end run adds one guard rule through `guard add` [5].

### Verification Plan

*   **Build and lint:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`.
*   **Unit and integration tests:** `cargo test --workspace --locked`, with file 16's cases.
*   **Eval:** `cyber eval` with the `remember` suite (file 16).
*   **The gate:** on a copy of the maintainer's home, `cyber lessons scan --routes` over the 116 rules, compared with the maintainer's labels. Pass: the route matches the label on at least 93 of 116. Reported as counts only.
*   **End to end:** `scripts/agent-e2e/run.sh`: the refused call does not run, and the start block lacks the line.

*Drafted with EGM*
