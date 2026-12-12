# The 1.2 plan: the Poteto plan

Cyber 1.2 puts each repeated correction where it holds: a guard rule when a command shows the mistake, a check in the repository when a lint rule, a test or a hook can catch it, and a line of prose only where nothing else fits. This page gives the order, the pull requests and the proof. It is named after Lauren Tan (poteto), whose talk "All Code Is Slop (Except Mine)" makes the case: every correction to an agent should become a deterministic check, not another line in a rules file.

*   **Written:** 2026-12-10, after the first experiment ([P0](#p0-the-first-experiment-done)). Revised the same day after a fresh-context review (scope, design, and accuracy against the code); [Review](#review) lists what changed.
*   **Status:** P0 to P4.1 are built and ship in 1.0.0 (decision 7); P4.2, the report, and the rest of [Beside 1.2](#beside-12) are open. Each design it names is written and reviewed in a fresh context before its code.
*   **Kept current by:** the pull request that finishes each item ticks it here.
*   **The release now named 1.2,** instincts, loadouts and the registry, has its own plan: [`plan-1.2-loadouts.md`](plan-1.2-loadouts.md).
*   **Builds on:** [`plan-1.0.md`](plan-1.0.md) for 1.0 and the order of 1.x; [`remember.md`](designs/remember.md) for rules; [`guard.md`](designs/guard.md) and [`common.md`](designs/common.md) for the guard.

## Why

"Say it twice. Never again." promises enforcement. What Cyber does today is turn a correction said twice into one line in every later start block. A line is a suggestion: the agent may follow it, over-apply it to work it was never about, or write down why the shortcut was fine this time. Lauren's talk names all three, and Cyber's own data shows them:

*   **About a quarter of rules could be enforced.** Of one person's 116 kept and pending rules, 27 could be held by a guard rule or a repository check, and 4 more could be delivered by a guard warning at the moment they apply. None is today: every rule is prose.
*   **Over-rotation is measurable.** Replayed over 30 days of that person's agent calls, one pending rule would have fired on 11% of all calls. It turned one correction into a law.
*   **Agents write the rules.** 66 of the 116 rules came from memory files agents wrote for themselves, not from what the person said.
*   **Delivery may not be enough.** Two kept rules matched calls after they were kept. If those are true violations, "delivered and ignored" is not zero, as [`remember.md`](designs/remember.md) found on earlier data. This is unverified; [P4](#p4-measure-by-route) checks it.

Cyber's part that others cannot copy is detection: it reads every agent's history, so it knows what a person says twice. 1.2 adds the second half: where that correction should go.

## The goal

**On the maintainer's history, in the 4 weeks after 1.2 is installed, corrections whose rule is held by the guard repeat at least 50% less often per 100 sessions than they did in the 4 weeks before, and less often than prose rules over the same weeks.** The result is a report after the tag, as 1.0's readings are ([P4.2](#p4-measure-by-route)), published whatever it says. If it fails, [Held](#held-until-the-report) stays held and the README keeps today's line.

## Terms

| Term | Meaning |
|---|---|
| **Route** | Where a rule is held: `guard` (a guard rule flags, asks about or stops the call), `check` (a lint rule, test, hook or CI step in a repository), or `prose` (a line in the start block). |
| **Proposal** | The artifact a `guard` or `check` route offers: one guard rule, or a check kind with typed parameters, from which Cyber builds the text and names the file it belongs in. Cyber shows it; the person applies it. |
| **The replay** | Running one proposed guard rule, alone, over the person's indexed calls of the last 30 days in the rule's own scope, through the guard's one measurement (`guard::check::measure`). It gives **caught** (in how many of the sessions where the person made the correction it fires on the calls the person corrected) and **noise** (its share of calls in sessions outside the correction's group). Code, no model. |
| **Over-rotated** | A proposed rule whose noise is above `routes.md`'s 1% bar, which is lower than `guard-rules.md`'s 5%: that one decides whether any rule may act, not whether a drafted rule fits its correction. |
| **In force** | A guard rule the compiled set applies at `ask` or `block` (measured, or accepted), in a layer and repository that apply to the session, for an agent whose guard is installed. `ask` refuses as `block` where nobody can be asked. Only the rule `cyber guard add` wrote for a lesson takes that lesson out of the start block. |
| **Weak evidence** | A line an agent wrote for itself: an agent memory file or an instruction file read as a memory source (`Links.source`). It can join a group the person's corrections formed; it never starts a lesson and never shapes a proposal. |
| **Enforced repeat** | A repeat in a session whose start hook logged the lesson as held by the guard. Counted apart from prose repeats. |
| **Beside 1.2** | Work this plan holds that does not gate the release: the check catalogue, the House and the Dogfood. Each starts after the 1.0 tag and lands when it is ready. |

## Decisions

The maintainer's, 10 December 2026:

1.  **A new design, `routes.md`,** amends `remember.md`; a second, `guard-rules.md`, amends `guard.md` and `common.md`. The shipped designs stay as written.
2.  **A rule whose guard rule is in force leaves the start block.** It reaches the session as the guard's answer, at the moment of the call. A rule held only by a `warn`, or by a guard the session's agent lacks, stays in the start block too ([In force](#terms)).
3.  **The person adds a guard rule; Cyber never does.** A person-only command. A check is printed with the file it belongs in, and Cyber never writes it.
4.  **Lauren's whole plan, with the core first.** The parts that move repeats are the release; the rest of her plan is [beside it](#beside-12), started after the tag and held to the same review.
5.  **No comments in code, in about 99% of cases,** in every codebase. In Cyber's own code that is a test ([H1](#h-house-cybers-own-code)); for other repositories it is a check Cyber proposes ([C](#c-the-check-catalogue)). The 1% is defined, not judged case by case.
6.  **The release is 1.2.** It follows 1.1, the first items of 1.x in [`plan-1.0.md`](plan-1.0.md#1x-in-order). *Replaced by 7.*
7.  **The core ships in 1.0.0** (12 December 2026). The 1.0 tag moved from the commit of 10 December to `main` of 12 December, before its release was published, so 1.0.0 carries P1 to P4.1 with the desktop app's interface system. No Cyber release before it reads these records, so P1.0 and P2.0 need no release of their own. The goal's 4 weeks start when the maintainer installs 1.0.0. The name 1.2 now belongs to instincts, loadouts and a hub ([`ROADMAP.md`](../ROADMAP.md)).

Not worth doing, from the advisor review: a lint generator per language, Cyber writing configs or hooks itself, a model inside the guard, and dropping prose rules. Process, facts and taste have no check: 74 of the 116 rules are prose and stay prose.

## P0: the first experiment (done)

Run on 10 December 2026 on the maintainer's home, with hippo 0.8.6. The rules, the labels and the matched calls stay private; these counts are what is published.

*   **Labels.** 116 rules (37 kept, 79 pending), labelled by an agent, to be relabelled by the maintainer before any gate uses them: 17 guard, 4 guard warning only, 4 guard in part, 10 repository check, 7 already refused by the agent's own tool, 74 prose. Guard or check: 23% (kept rules 24%, or 35% with the warnings). Rules from corrections and from agent memories score the same.
*   **The replay.** 15 candidate rules over 280,732 calls in 30 days, with `guard test` on a copy of the home:
    *   one pending rule fired on 11% of calls: over-rotated;
    *   three fired on real violations, from dozens to thousands of calls;
    *   five fired mostly on text that mentions a command (a `grep` for it, a `find`, a recall query, a quoted string) rather than runs it;
    *   two kept rules matched calls after they were kept.
*   **What the guard lacks**, in `Rule` (`crates/cyber-core/src/guard.rs`): a match on the command that runs, not the whole script; "X without Y" (Rust's `regex` has no lookahead; 3 of 17 rules need it); repository scope (a rule is machine-wide, in the one workspace's note, or in a pack); `ask` and `block` (4 rules say "unless the person asks"); MCP tool inputs (2 rules).

The advisor's bar was a fifth: at or above it, build the routing; under a tenth, the talk doesn't fit Cyber's users and the README says why. At 23% on an agent's labels, 1.2 builds it. The maintainer's own labels confirm or move the number before P2.2's gate uses it.

## How every pull request is held

As in [`plan-1.0.md`](plan-1.0.md#how-every-pull-request-is-held), and:

*   **Design first.** `guard-rules.md` and `routes.md` are written with EGM (`egm-draft`), reviewed by fresh-context reviewers (`egm-review`), resolved (`egm-resolve`) and approved by the maintainer before any code. The review is recorded in the design's pull request.
*   **A check for every rule this plan adds.** Each new invariant ships with the test that enforces it, in the same pull request. A rule with no test says in its design why no test fits.
*   **Verification artifacts.** A pull request that changes what the guard matches attaches the precision table before and after. One that changes a start block attaches the block before and after on the synthetic home.
*   **One name.** Guard reasons start `cyber guard:` and name `cyber` commands, as [`rename.md`](designs/rename.md) and `AGENTS.md` require.
*   **Private data.** Fixtures are synthetic. Counts from the maintainer's history appear only as counts.

## P1: the guard can hold rules

**Design:** `guard-rules.md`. It changes the `cyber-guard` rule format, which teams commit, and the loosening table every machine applies.

| PR | What |
|---|---|
| 1.0 | **Older readers keep what they can read.** Today one unknown key makes `read_block` drop the whole block (`RuleSpec` is `deny_unknown_fields`), so a team note with one new rule would leave an older Cyber with none of the note's rules. From this PR on, an unreadable rule is skipped and reported by `doctor`, and the block's other rules apply. It ships alone in the reader release (the first release after the 1.0 tag), before any new key. `doctor` also says when a note uses a key newer than the workspace's `min_cyber_version`, since editing a note raises nothing today. |
| 1.1 | **Rule identity.** `Rule::id()` and the accepted hash include every new key, and the loosening table in `common.md` gains: any edit to `command`, `args`, `unless` or `repo` is a removal plus an addition. Without it, adding `unless = '.*'` to an existing rule would weaken it without `accept`. |
| 1.2 | **`command`**: a rule matches a simple command the shell parser (`xray/shell.rs`, `simple_commands`) finds, by program and arguments, not the raw script: `npx eas build` matches, `grep "eas build"` does not. It looks inside `bash -c`, `sh -c`, `eval`, `env`, `sudo` and `xargs`. Heredoc bodies are not commands unless they feed an interpreter. `match` keeps working as today. |
| 1.3 | **`unless`**: a second pattern over the same command's arguments only; when it matches, the rule does not fire. `curl … ; echo --compressed` still fires. Not allowed on `kind` rules. |
| 1.4 | **`repo`**: a rule applies only to sessions in the listed repositories, keyed as `scope::RepoKey` keys them (`scope::resolve`), so a repository with no remote is keyed by its path. Allowed in machine rules only: a path never goes into a committed note. Not allowed on `kind` rules. |
| 1.5 | **The 5% check, built.** `guard.md` describes it but no code runs it. The gate lives in the merge: a new `ask` or `block` rule acts only once measured at or under 5% of the last 30 days' calls in its own scope (1% for a built-in kind's default), measured once per rule after ingest and in `guard test`; above it, it warns until `cyber accept`. `guard test` prints each rule's share of calls. |
| 1.6 | **`ask` and `block` take effect,** step 3 of [`guard.md`'s rollout](designs/guard.md#rollout), with the defaults `default_action` holds. On each machine, the switch is a tightening that runs every configured `ask` or `block` rule through 1.5's check first, so a team rule written while the guard only warned cannot start refusing calls unmeasured. |
| 1.7 | **The precision set scores person-written rules.** `scripts/guard-precision/` scores only built-in kinds and self-protection today. It gains a scorer for machine and note rules and the cases the experiment found: mentions in `grep` and `find`, quoted text, heredocs, wrappers, "without a flag", one repository. CI holds precision and recall at 1.0 on it. |

MCP tool inputs (2 rules of 116) are left for later. Known misses stay recorded, as `guard.md` records them: a script written to a file and run later, a language runtime.

## P2: routes

**Design:** `routes.md`. It changes the lesson record, a `CYBER_V1` file.

| PR | What |
|---|---|
| 2.0 | **Older readers keep new fields.** `Lesson` ignores unknown fields today, so an older Cyber that keeps or dismisses a lesson writes it back without them. A flattened map carries unknown fields through a save, and `Route` gets an `Unknown(String)` case as `Status` and `Scope` have. It ships in the release before 2.1. A lesson saved by 1.0 or 1.1 loses its route and becomes prose, the safe direction; `routes.md` says so. |
| 2.1 | **The record:** optional `route` (absent means prose), `proposal`, the replay's numbers, and `applied` (who added the guard rule and when, apart from `kept.by`). |
| 2.2 | **The drafter routes.** The drafting call answers `route` and `proposal` beside `scope`, from turns the person typed only; memory lines never reach the proposal. The prompt names the check kinds Cyber knows ([C](#c-the-check-catalogue)) and says: choose `prose` only when no guard rule or check can catch the mistake. The reviewer checks the route as it checks the rule. **Gate:** on the maintainer's own labels, the drafter's route agrees on at least 80% of rules; below it, routes are shown as suggestions only and the prompt is revisited first. |
| 2.3 | **The replay.** Before a guard proposal is shown, Cyber builds the rule alone, in memory (never through `compile_with`, which writes the accepted set), and runs it over the person's calls in its scope, using the index's stored scopes rather than treating every call as in the workspace. Shown only when it catches the corrected call in at least two evidence sessions and its noise is under the bar ([routes.md](designs/routes.md#the-replay)). Otherwise the lesson is prose, with the reason. |
| 2.4 | **Showing it.** `cyber lessons` and the in-session ask show the route, the proposal and the replay's numbers. |
| 2.5 | **Adding a guard rule:** `cyber guard add --lesson <id> [--yes]`. Person-only: refused under an agent marker (`accept::agent_marker`) or without a terminal, and blocked by self-protection, which also gains the lessons folder, so an agent cannot plant a lesson whose proposal the person then applies. The command parses the proposal into one rule (no `[allow]`, no `kind`, no `repo`, `name` or `reason` from the model), writes the name and reason from the lesson through a free-text filter, replays the rule again itself instead of trusting stored numbers, shows all of it, and with `--yes` appends it to `machine.toml` and records the replay as the rule's measurement, so it acts at once. It prints the same rule for a person to paste into a team's note; it never writes the note. |
| 2.6 | **Delivery moves.** While the rule `cyber guard add` wrote for a lesson is [in force](#terms) for the session, the Rules section leaves the lesson out and the hook logs it as held. The link is the rule's id, recorded in the lesson's `applied`; the rule's name carries the lesson's id and title only so the reason names it. Otherwise the line stays. A `check` route never moves delivery: Cyber cannot see whether a check was applied, so its rule stays a line. |
| 2.7 | **Repository scope** for a routed rule when every evidence session ran in one repository, from the sessions' stored scopes (`Index::scopes()`, which exist today). The lesson's own scope is unchanged. |

## P3: agent-written lines are weak evidence

| PR | What |
|---|---|
| 3.1 | **Plan-1.0's 4.9, moved here:** memory and instruction files become context the lessons pass reads, not lessons it drafts. `cyber lessons retire-sources --yes` retires their pending lessons with a new `retired_reason` (`source-file`); until it runs, `cyber lessons` and `doctor` show the count. Kept ones stay kept. |
| 3.2 | **A lesson needs the person, twice.** A group is drafted only when the person's own corrections reach two sessions, as `remember.md` requires; memory lines add support and never count toward the two. |

## P4: measure by route

| PR | What |
|---|---|
| 4.1 | `cyber stats repeats` gains a route column: prose repeats, enforced repeats (the lessons the start hook logged as held), and rules not yet routed, beside the causes it already gives (`Cause::DeliveredIgnored` among them). For each guard-held rule, its fires since it was added. `--json` carries counts only. |
| 4.2 | **The report,** `docs/eval/routes-<date>.md`, after the tag: the share each route takes on the maintainer's labels, the "delivered and ignored" share of prose repeats (which settles P0's last bullet), and [the goal](#the-goal) over 4 weeks before and after. |

## Held until the report

*   **Rules kept without waiting** (ROADMAP 1.x item 8, plan-1.0's Stage 4 group C) starts only after 4.2 shows the goal met.
*   **The README line** changes only after 4.2, and only if the goal holds. The maintainer decides the words. The advisor's proposal: "Cyber finds what you say twice and puts it where it holds."

## Beside 1.2

Lauren's plan beyond the core. None gates the release; each starts after the 1.0 tag, is its own pull request, and gets the same fresh-context review.

### C: the check catalogue

`docs/checks/`, one short page per kind of check a proposal can name, with the lines to paste for Rust, TypeScript and JavaScript, Go and Python. No code runs from it, and Cyber writes none of it. It starts with the kinds the maintainer's labels need (`no-comments`, `ban-import`, `banned-phrase`, `pre-push`, `commit-message`) and grows only when a drafted proposal names a kind it lacks.

### H: House, Cyber's own code

| PR | What |
|---|---|
| H1 | **No comments.** A workspace test reads every `.rs` file with a Rust lexer (any new dependency through `cargo deny`), so `//` inside a string is not a comment, and fails on a comment outside the allowed kinds: `// SAFETY:` on an `unsafe` block (clippy's `undocumented_unsafe_blocks`), a `# Safety` section on a public `unsafe fn` (clippy's `missing_safety_doc`), and headers tools need. Doc comments count. It starts from a per-file baseline of today's counts and fails when one rises, so new code has none from the first day. |
| H2 | **The sweep,** crate by crate, the baseline lowered in each pull request until it is empty. clap reads `///` as `--help` text, so every command and flag first moves its help into `#[command(about = …)]` and `#[arg(help = …)]`, and a test compares `--help` before and after. A comment that carried a fact the code doesn't show becomes a name, a type, a test, or a line in its design doc. |
| H3 | **`AGENTS.md` to checks.** Each line a test can hold becomes one: Invariant 7's list of writers, "every adapter ships with a redaction test", "no AI author or co-author" (a CI check on commit messages), "packs do not execute". What stays is what no test can hold. |
| H4 | **Property tests** for the guard's `command` matcher and the lesson groups' pre-filter. |
| H5 | **"Shown" in the pull request template:** the artifact a change produces (the precision table, the start block before and after, a screenshot of the app). |

### D: Dogfood, the maintainer's setup

The maintainer's instruction files are long, and most of their lines are prose. Once P1 and P2 land, each checkable line moves to where it holds, with Cyber's own tools. Load limits, for example, belong in the tools that boot a simulator or start a server, which can refuse a third one, with a guard warning at the call. The list and the work stay private; 4.2's report gives the count of lines moved and left as prose.

## Order

1.  The 1.0 tag, 12 December. *Decision 7 put P1 to P4.1 in it.*
2.  **Designs:** `guard-rules.md` and `routes.md`, written and reviewed in parallel; they meet at 2.5 and 2.6.
3.  **P1.0 and P2.0** in the first release after the tag, alone, so every later reader keeps what it cannot read.
4.  **P1.1 to P1.5, P1.7.** Then **P1.6** on the maintainer's real history.
5.  **P3**, then **P2.1 to P2.7**.
6.  **P4.1**, installed on the maintainer's machine as the start of the goal's 4 weeks; **P4.2** after them.
7.  **Beside 1.2:** H1 first (it stops new comments at once), then C, H2 to H5 and D, whenever they fit.
8.  **Held** waits on 4.2.

## Open questions

1.  **What 1.1 holds.** Settled in [`ROADMAP.md`](../ROADMAP.md): one memory per person, rules that don't pile up, the first ten minutes and the notarised app. Nothing here depends on them.
2.  **The noise bar** for the replay. `routes.md` sets it from the maintainer's labelled rules: the highest noise among rules the maintainer labels right, with margin.

## Review

A fresh-context review on 2026-12-10 (scope, design, and accuracy against the code) found, and this revision answers:

*   **Security:** an older reader dropping a whole guard block on one new key (P1.0); new keys outside a rule's identity, so weakening would skip `accept` (P1.1); an agent planting a lesson whose proposal the person applies (2.5); `unless` matched against the whole script (1.3); `repo` in committed notes (1.4); an agent marking a check applied (removed: no such verb).
*   **Contracts:** old readers erasing new lesson fields (2.0); the replay writing the accepted set if it compiled (2.3); the name in text agents read (`cyber guard:`, after the rename).
*   **Delivery:** moving a rule out of the start block when only a `warn`, a missing guard or a fail-open guard holds it ([In force](#terms)).
*   **Scope:** a goal with a target ([The goal](#the-goal)); House, Dogfood and the catalogue off the release ([Beside 1.2](#beside-12)); MCP inputs and `lessons applied` cut; the scope filter in the start block left to Stage 3.
*   **Facts:** heredoc bodies are separate in the parser; the 5% check is described but not built; `guard allow` has no agent-marker check; repository keys are `scope::RepoKey`; the precision harness scores only built-in kinds; `stats repeats` already counts "delivered and ignored"; clap's help text comes from doc comments.

A second review on 2026-12-10, of the two designs (EGM: zoom-out, comprehension, design, structure, style, implementation readiness, codebase details), changed: the measuring gate moved into the merge, so `cyber accept` and acting rules live in the accepted set and `measured.json` is a cache; one measurement over 30 days in a rule's own scope, once per rule, which `guard add` writes so a rule acts at once; the start block's link to a guard rule is its id, not its name; the lesson record's catch-all map drops `protocol` and `cyber_version` on load; Cursor's `ask` refuses as `block`, with no new hook entry; `guard add --note` cut; check proposals are kinds with typed parameters; repeats by route read the start hook's log.
