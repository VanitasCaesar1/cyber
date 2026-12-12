# The 1.2 plan: instincts, loadouts and the registry

Cyber 1.2 lets a thread carry only the skills its work needs, and gives a person loadouts they did not write, reviewed on their own machine before anything is used. This page gives the decisions, the minor versions, the order and the proof. [`plan-1.2.md`](plan-1.2.md) is an older plan, the Poteto plan, whose core shipped in 1.0.0; the name 1.2 now belongs to this release.

*   **Written:** 2026-12-12, after research on how other agent and extension marketplaces vet, pin and lose control of what they list, and an advisor review in a fresh context ([Review](#review)).
*   **Status:** planned. The two designs are written and in review: [`loadouts.md`](designs/loadouts.md) ([#345](https://github.com/VanitasCaesar1/cyber/pull/345)) and [`installed-loadouts.md`](designs/installed-loadouts.md) ([#346](https://github.com/VanitasCaesar1/cyber/pull/346), stacked on it). Nothing is built.
*   **Kept current by:** the pull request that finishes each item ticks it here.
*   **Builds on:** [`skill-toggles.md`](designs/skill-toggles.md) for the profile-wide writer; [`cuts.md`](designs/cuts.md) for the frozen registry; [`guard.md`](designs/guard.md) for the guard the installed layer extends.

## Why

*   **Every session carries every skill.** Claude Code and Codex list each enabled skill's name and description in every session's system prompt. The maintainer has 202 skills. Nothing groups them by kind of work, and nothing turns them off for one thread.
*   **A beginner starts with nothing grouped.** Skills are shared one at a time, or as plugins that are on in every session and can carry hooks and MCP servers.
*   **A shared skill is text an agent acts on.** It can tell the agent to run a download, read credentials or copy itself into the person's own skill folder. The marketplaces that list skills today are where that has gone wrong ([What others do](#what-others-do)).

## The goal

Each minor version has its own, published whatever it says:

1.  **The gate (1.2.0).** `loadouts.md` Goal 1: on the maintainer's machine, the maintainer's own loadouts cut the bytes of skill names and descriptions a session starts with by at least half. If none does, 1.2 is a measuring release: it ships the measuring commands (`cyber skills cost` and `cyber stats skills`) and stops, and the installed loadouts wait for a later release.
2.  **The outcome (after 1.2.0).** Bytes are a stand-in. Over the 4 weeks after the maintainer starts using loadouts: skill loads per 100 sessions with and without a loadout, and who started each, from `cyber stats skills`; and the corrections the person made about a skill (a wrong one loaded, a needed one hidden), from transcripts. Counts only; no target, because nothing measures it today.
3.  **The installed layer (1.2.1).** `installed-loadouts.md`'s goals, plus the guard's ask rate in installed sessions, measured alone, and its three listed ways past the checks run as a fixed bypass set: how many were refused, how many asked, how many went unseen.

## Decisions

The maintainer's, 12 December 2026, from the two designs:

1.  **Two designs:** `loadouts.md` for instincts, loadouts, the launcher and the profile-wide route; `installed-loadouts.md` for loadouts a person did not write.
2.  **First-party loadouts only in 1.2.** The maintainers assemble and review them; each release carries them and their reviews inside the binary, pinned by content hash. `cyber add` fetches nothing.
3.  **Loadouts from anyone else wait for the hub.** No publishing, no accounts and no outside listings in 1.2 ([Open questions](#open-questions) records the advisor's alternative).
4.  **The launcher passes flags.** No agent file changes to start a thread. Apps that start the agent themselves use the profile-wide route through the writer [invariant 7](site/src/architecture.md#invariants) already lists, with undo.
5.  **Installed sessions are guarded harder, and refuse when the guard cannot answer.** The guard is still not a security boundary; `installed-loadouts.md` lists what it misses.
6.  **No telemetry.** Nothing reports what anyone launched or loaded.

New in this plan, proposed for the maintainer's approval with the designs:

7.  **Three tags, not one launch.** The designs launch together. This plan tags the installed layer (1.2.1) after the launcher (1.2.0), so a fail-closed guard layer is measured on its own before Codex and the profile-wide route arrive (1.2.2).
8.  **Five to ten first-party loadouts at launch,** one per common kind of work, as `installed-loadouts.md` has it. Each is third-party text the maintainers re-review on every change, plus a check of each Claude Code release for what a skill may run. Each vendored skill records its upstream source and commit, so a re-sync is a diff.
9.  **No ranking by installs, ever.** `ROADMAP.md` promised items ranked by installs still in use after 14 days. That needs the telemetry decision 6 forbids. Loadouts are listed in the maintainers' order with facts beside them, as `installed-loadouts.md` Goal 7 has it.
10. **Say what a review proves.** The approval screen and the docs say a fresh-context model review is a reading, not an audit, and that a withdrawn loadout stays usable until the person upgrades.

## What others do

From research on 2026-12-12 ([sources](#review)). Each line is what happened elsewhere and what 1.2 does about it.

| Where | What happened | 1.2 |
|---|---|---|
| Claude Code plugin marketplaces | Admin controls allow or block whole sources by repository and ref; a community marketplace was taken over, and pinning by commit limited the harm. | Nothing is fetched; each loadout is pinned by content hash inside the binary. |
| VS Code and Open VSX | Sleeper extensions added a malicious dependency in a later update; established publishers' accounts were taken over. | No accounts and no updates from outside; a new version is a new Cyber release with a new review. |
| npm | Malicious versions carried valid provenance: provenance proves where a package was built, not that its build was meant. | The receipt binds the review to the hash and says what it does not prove (decision 10). |
| The MCP Registry | Listing proves control of a namespace, not safety. | First-party only (decision 2); the bar for anyone else is named before it opens ([Open questions](#open-questions)). |

The incidents attack accounts and references that can change. 1.2 has neither. That is why first-party first is the right start, and why the bar for outside loadouts is about evidence, not features.

## How every pull request is held

As in [`plan-1.0.md`](plan-1.0.md#how-every-pull-request-is-held), and:

*   **The designs are approved first.** Each step names the design section it builds.
*   **Gates run before the code they decide.** The measurement before the launcher; the Codex check on the current release and the oldest supported one before `cyber codex`; the `--settings` merge check before the launcher's JSON.
*   **No network.** The launcher, `cyber add` and the installed layer gain no network client.

## Minor versions

### 1.2.0: measure, then your own loadouts

*   `cyber skills cost` for each Claude Code profile and for Codex (`loadouts.md` step 1). The gate runs here.
*   Instincts, loadouts, `cyber loadout list` and `show`, and defaults per folder (step 2).
*   `cyber claude --loadout`, the hook log's loadout fields, and `cyber doctor --coverage` for sessions started without their default (step 3). Claude Code only.

### 1.2.1: first-party loadouts

*   `installed-loadouts.md`'s steps: the installed form, its receipt and hash, the scan, the local review, the approval at a terminal, `--plugin-dir` delivery, `CYBER_INSTALLED` and the installed layer of the guard.
*   Five to ten loadouts (decision 8), each with its upstream sources recorded.
*   The bypass set and the ask rate (goal 3), before the tag.

### 1.2.2: Codex and apps that start the agent

*   `cyber codex --loadout`, once its gate passes; until then it fails open with the reason (`loadouts.md` Open Questions).
*   The profile-wide route, `cyber loadout apply`, with undo (step 4).
*   The app's names for instincts and loadouts (step 5).

### Later in 1.2.x

*   **Chips in loadouts,** after the Scorecard's verdict, as an amendment to `chips.md` and `scorecard.md`.
*   **Loadouts from anyone else,** if the maintainer opens them before the hub ([Open questions](#open-questions)).

## Not in 1.2

Publishing, accounts, ranking, outside listings, switching chips inside a thread, hiding plugin or project skills, agents other than Claude Code and Codex, and Windows, as the designs' non-goals have them.

## Order

1.  The designs approved (#345, then #346).
2.  **1.2.0:** step 1 and its gate; then steps 2 and 3.
3.  **1.2.1:** `installed-loadouts.md`, its bypass set, the tag.
4.  **1.2.2:** Codex, the profile-wide route, the app's names.
5.  The outcome report (goal 2), 4 weeks after 1.2.0.

## Open questions

1.  **Where outside loadouts are listed, and the bar.** The maintainer decided they wait for the hub. The advisor recommends listing them sooner in the git registry Cyber already has, by commit and content hash through reviewed pull requests, because the incidents above attack accounts and changing references, which that registry does not have, and because tying a marketplace to a fleet control plane couples two products. Either way, the bar is evidence: the three ways past `installed-loadouts.md`'s checks closed, 1.2.1's ask rate measured, and none of the bypass set unseen. Decided after 1.2.1's report.
2.  **Three tags or one launch** (decision 7), with the designs' approval.

## Review

Research on 2026-12-12 (marketplaces and registries for agent extensions: Claude Code plugins, the MCP Registry, VS Code and Open VSX, npm), then an advisor review in a fresh context of this plan's inputs. The research notes are kept outside the repository; their sources include the Claude Code plugin docs, Socket's GlassWorm and npm reports, GitHub's npm security plan and the MCP Registry's authentication docs.

Taken: the outcome report beside the byte gate; what 1.2 is if the gate fails; three tags; recorded sources for each vendored skill; no ranking by installs; what a review proves and how long a withdrawal takes.

Not taken: listing outside loadouts in 1.2.x through the git registry. It goes against the maintainer's decision 3, so it is recorded as an open question with the advisor's reasons rather than planned. Three loadouts at launch instead of five to ten: the maintainer chose five to ten.
