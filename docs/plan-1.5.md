# The 1.5 plan: what a team knows, shared

Cyber 1.5 brings the org brain's shared knowledge to the hub that 1.3 built and 1.4 opened to teams: each person's shared brain, the team brain, plans that reach the agents they affect, Messages, the hub tools for every agent, and search across what a person may read. Access between teams, activity and files follow in 1.6. This page gives the decisions, the minor versions, the order and the proof.

*   **Written:** 2026-12-12, with [the 1.3 plan](plan-1.3.md) and [the 1.4 plan](plan-1.4.md). Revised the same day after an advisor review in a fresh context, and again after research on hosted services that hold content their vendor cannot read and a second advisor review ([Review](#review)).
*   **Status:** planned. Nothing is built. The parent design, [`org-brain.md`](designs/org-brain.md), is written and proposed; its child designs for 1.5 are not. Each is written with EGM and reviewed in a fresh context before its code.
*   **Kept current by:** the pull request that finishes each item ticks it here.
*   **Builds on:** [`org-brain.md`](designs/org-brain.md) as amended by 1.4; [the 1.3 plan](plan-1.3.md) for the hub, `cyber-sync` and sign-in; [the 1.4 plan](plan-1.4.md) for organisations, teams, roles, wide actions and the audit log.

## Why

1.4 gives a team one set of rules and one say over its agents. It does not share what the team knows. Of the five things the org brain says a team cannot do ([org-brain.md](designs/org-brain.md#the-problem)), 1.5 takes the first three:

1.  **Include people who don't use git,** such as a planner with no terminal.
2.  **Change a plan and have every affected agent know.**
3.  **Ask what a teammate knows** without interrupting them.

The other two, reaching another team's knowledge and seeing what is being worked on, are [1.6](#after-15-16).

## The goal

Run for four weeks, published whatever it says:

*   **Where.** The maintainer's organisation, with at least two teams and eight members; and one other organisation, on the hosted hub once `hosted-content.md` allows it or on its own hub before then, for at least two of those weeks. If either is smaller, the report says so and gives no verdict.
*   **Delivery.** At least 90% of plan changes that concern a connected member reach that member's next prompt as a pointer, counted from the hook logs; changes in every connected mirror within 10 s at the 95th percentile.
*   **Speed and outages.** The org prompt hook at or under 20 ms; with the hub down, every hook and `cyber context` works from the mirror and says how old it is.
*   **Use.** Counted, with no target, because nothing measures them before 1.5: the planner's questions answered by hub tools, and searches answered from a teammate's shared brain.
*   **Failed** if a quarter or more of the members turned the org hooks off and give this design as the reason, as [org-brain.md](designs/org-brain.md#goals) sets it.

## Terms

As in [org-brain.md](designs/org-brain.md#terms): private brain, shared brain, team brain, plan, Message, pointer, mirror, hub tools.

## Decisions

The maintainer's, 12 December 2026:

1.  **The org brain is the design for 1.5,** as 1.4 amends it. Its non-goals hold: no staff monitoring, no model on the hook path or the hub, no agent acting on a received change without its person, and transcripts, session records and each machine's own index never leave that machine. The hub keeps its own search index of hub brains, as the org brain designs it.
2.  **Notes reach a hub only when a person puts them there.** Until 1.5, no note leaves a machine ([1.3 decision 6](plan-1.3.md#decisions)). From 1.5, a note a person writes to their shared brain or a team brain is on the hub by that choice; the private brain never leaves. Rules and lessons a person marks for a fleet (1.3.1) or a team (1.4.0) are on the hub before that, by the same kind of choice, because the hub hands them out.
3.  **Content on the hosted hub gets its own decision first.** Who at Cyber can read an organisation's hub content, whether it is encrypted so the hosted hub cannot, and the data-processing terms, are decided in `hosted-content.md` before the hosted hub stores any organisation's notes. A self-hosted hub is unaffected. *Proposed, from the research:* the design weighs two choices, and until it is approved, 1.5's content lives on self-hosted hubs only.
    *   **Readable content,** with a data-processing agreement, a list of subprocessors and a published security page. Every feature the org brain designs works.
    *   **Content the hosted hub cannot read:** each organisation's key wrapped for each member's device, as Bitwarden does; search on each machine, as Tuta does; recovery through a key the organisation keeps, as 1Password's recovery group does. It removes what the org brain's hub does with content: its full-text index, the secret check on write, and hub tools for a planner with no Cyber installed. It covers notes only: the hub must read rules, roles and the audit log to enforce them.
4.  **What 1.5 builds of the child designs** ([org-brain.md](designs/org-brain.md#child-designs)):
    *   the rest of `org-hub.md` and `org-sync.md` that 1.3 cut: brain storage, the write path with versions and hourly limits, the secret check, purge and backups; the Tokens and Confirmations hub pages; OAuth for MCP clients, the client allow-list and installing the hub tools as remote MCP servers; the mirror of hub brains, the outbox and the Message inbox;
    *   the rest of `org-context.md` that 1.4 did not build: pointers, interactive-session detection, the mirror as a source for `cyber context`, `ask` and `recall`;
    *   `org-tools.md`: the hub tools, `cyber note`, `cyber messages`, Cyber.app's Messages view, and `rule_propose`, which 1.4 left out of `org-rules.md`.
5.  **Scale for many organisations is set in 1.3,** not reviewed later: the hub's limits, its API versioning across self-hosted hubs that upgrade on their own, and its storage per organisation are part of 1.3's `org-hub.md`, because the organisation id and the contract are fixed there.
6.  **No paid add-ons in 1.5.** They are 1.4.x, each built when a paying organisation asks ([1.4 decision 6](plan-1.4.md#decisions)).

## How every pull request is held

As in [the 1.3 plan](plan-1.3.md#how-every-pull-request-is-held), with the org brain's own bar ([org-brain.md](designs/org-brain.md#the-bar-every-later-pull-request-meets)) and shared test harness ([org-brain.md](designs/org-brain.md#shared-test-harness)).

## Designs

1.  `hosted-content.md` (decision 3).
2.  The rest of `org-hub.md` and `org-sync.md` (decision 4).
3.  The rest of `org-context.md`.
4.  `org-tools.md`.

## Minor versions

### 1.5.0: hub brains

Each person's shared brain and each team brain on the hub, with versions, the write path, hourly limits and the secret check; the mirror of hub brains on each machine, and `cyber context`, `ask` and `recall` reading it. On self-hosted hubs, and on the hosted hub once `hosted-content.md` is approved.

### 1.5.1: plans and pointers

Plans with a plan owner, a status, and the repositories and members they affect, every version kept; a change reaches the sessions it concerns as a pointer on the next prompt. The part of 1.5 nobody else offers, so it comes as soon as there are brains to hold plans.

### 1.5.2: the hub tools and search

The hub tools for every agent, including a planner's agent with no Cyber installed, with OAuth for MCP clients and the client allow-list; org search across every brain a person may read. Separate because OAuth for outside clients is its own risk.

### 1.5.3: Messages

Messages to one person and their agent, accepted or declined, and to a team or the organisation as a wide action. Last, because teams already have chat; it ships only if 1.5.0 to 1.5.2's report shows members asking agents to pass things on.

The goal's four weeks run from 1.5.2; the report comes before 1.5.3.

## Not in 1.5

From the org brain's non-goals: staff monitoring, task tracking, live co-editing, two-way sync with git, dreaming on hub brains, a model on the hub, sharing between organisations. Also: access between teams, activity, files and admin reads ([1.6](#after-15-16)); paid add-ons (1.4.x); a team dreamer; per-prompt pointers for dsh, OpenCode and Cursor.

## Order

1.  1.4 tagged.
2.  The designs; `hosted-content.md` before any organisation's notes go to the hosted hub.
3.  **1.5.0**, **1.5.1**, **1.5.2**, each tagged.
4.  The goal's report; then **1.5.3** if it holds.

## After 1.5: 1.6

The org brain's other two problems, planned after 1.5 ships and given a plan of their own then:

*   **Access between teams** (`org-access.md`): team descriptions, requests approved by a team's leaders or a shared brain's person, every read under access shown to the people whose brain was read, text read under access kept out of the reader's index.
*   **Admin reads and purges** (the rest of `org-admin.md`), shown the way access reads are.
*   **Activity** (`org-activity.md`): what each person is working on and finished in the last 7 days, published only if they choose, per repository, with times rounded to 15 minutes.
*   **Files** (the files part of `org-sync.md`): up to 5 GB, straight between a machine and the bucket. On the hosted hub, an organisation brings its own bucket at first, because the org brain does not scan files ([org-brain.md](designs/org-brain.md#non-goals)).

## Open questions

1.  **Storage in the hosted hub's prices.** Prices are per active member from 1.4.0 ([1.4 decision 9](plan-1.4.md#decisions)); whether hub brains add a storage allowance is decided with `hosted-content.md`.

## Review

An advisor review in a fresh context on 2026-12-12, of the first draft, changed:

*   **Ownership:** the parts of `org-hub.md` and `org-sync.md` that 1.3 cut had no release; 1.5 builds them (decision 4). `org-rules.md` needs `org-tools.md` for `rule_propose`, and `org-admin.md` needs `org-access.md` for admin reads, so 1.4 builds each without those parts and 1.5 and 1.6 add them.
*   **1.4's coverage goal** needs the org hooks and the team part of the start block, so 1.4 builds that part of `org-context.md`.
*   **Sign-in:** confirming a team rule and adding a member are wide actions ([org-brain.md](designs/org-brain.md#wide-actions)) that 1.4 ships, so passkeys for members of any identity provider moved into 1.4's amendment.
*   **Non-goals:** retention rules were dropped, because the org brain deletes nothing on a schedule and never deletes the audit log; "compliance reports" were dropped as undefined; "no index on the hub" now says which index.
*   **Notes on a hub:** stated as a change from 1.3 (decision 2), with the hosted hub's handling of content decided first (decision 3).
*   **Scope:** add-ons left 1.5 for 1.4.x on demand; access, activity, files and admin reads moved to 1.6; files on the hosted hub start with the organisation's own bucket.
*   **The goal:** a size for the organisation, a second organisation on the hosted hub, and a threshold on delivery.

Checked against `org-brain.md` before it was taken: the wide actions table, the child designs' dependencies, and the non-goal on deleting data on a schedule.

Research on 2026-12-12, into hosted services that hold content their vendor cannot read (Bitwarden, 1Password, Tuta, Standard Notes, Tailscale) and what organisations ask of a hosted tool, then a second advisor review in a fresh context, changed:

*   **Hosted content:** `hosted-content.md` weighs readable content with a data-processing agreement against content the hosted hub cannot read, and says what each costs; until it is approved, content lives on self-hosted hubs only (decision 3). The research recommended encryption; the advisor pointed out that the org brain's hub reads content (its full-text index, the secret check, hub tools for planners), so encryption would remove 1.5's main features. Both are kept as the design's choices.
*   **Minor versions:** brains, then plans, then the hub tools and search, then Messages, each tagged; Messages only if the report shows a need.
*   **The goal:** the second organisation may run its own hub until the hosted hub may hold content.
