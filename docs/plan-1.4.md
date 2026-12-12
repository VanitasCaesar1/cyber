# The 1.4 plan: Cyber as the anchor for a team's agents

Cyber 1.4 is for teams and organisations. Whoever starts an agent, on whatever machine, it starts from the same rules, notes and guard, and what it does comes back to the same place. 1.3's fleet becomes shared by the people who run it. This page gives the decisions, the order and the proof.

*   **Written:** 2026-12-12, with [the 1.3 plan](plan-1.3.md).
*   **Status:** planned. Nothing is designed or built. Each design it names is written with EGM and reviewed in a fresh context before its code.
*   **Kept current by:** the pull request that finishes each item ticks it here.
*   **Builds on:** [the 1.3 plan](plan-1.3.md) for the hub, nodes and the fleet; [`org-brain.md`](designs/org-brain.md) for identity, roles, teams and leaving; [`team-brain.md`](designs/team-brain.md) for the shared Inbox teams use through git today.

## Why

A team that shares through git today ([team-brain.md](designs/team-brain.md)) shares lessons and decisions after each pull. It cannot:

*   **Give every member's agents the team's rules,** on every machine they run on, the moment a rule is kept.
*   **Say who may do what:** who answers a fleet's holds, who may stop it, who may loosen a rule for the team.
*   **See what every member's agents did** that the team must know about: incidents, secrets that reached a model, the unguarded count.
*   **Take a person's access away** when they leave, across every machine they joined.

## The goal

In the maintainer's own organisation, over 4 weeks after 1.4 is installed, published whatever it says:

*   **Coverage.** At least 99% of eligible sessions on joined machines start with the team's rules, counted as [coverage.md](designs/coverage.md) counts them (sessions with a start-hook record over sessions ingest found), automated sessions rated apart.
*   **Reach.** A team rule kept by a leader reaches every member's connected nodes within 60 s.
*   **Repeats.** Repeats of a team rule across members, per 100 sessions, against the 4 weeks before, counted by route as [plan-1.2.md](plan-1.2.md#p4-measure-by-route) counts them.
*   **Roles.** Every hold answered and every loosening accepted by someone whose role allows it, each in the audit log.

## Terms

| Term | Meaning |
|---|---|
| **Organisation** | The people on one hub, signed in through the organisation's own identity provider. |
| **Team** | People in an organisation who share rules, an Inbox and fleets. |
| **Layer** | Where a rule is kept: organisation, team, person, repository. The stricter rule wins. |
| **Role** | Owner or admin, leader, member, as [org-brain.md](designs/org-brain.md#identity-roles-and-tokens) has them; plus answerer, a member on the rota for a fleet's holds. |
| **The audit log** | Every answer, stop, loosening, join, revoke and admin read, with who did it and when. |

## Decisions

The maintainer's, 12 December 2026:

1.  **The org brain opens beyond one organisation.** Each organisation runs its own hub, or uses the hosted one ([1.3 decision 2](plan-1.3.md#decisions)). Sign-in is any OpenID Connect provider (Google Workspace, Okta, Entra, Lullaby), not Lullaby only. This amends [org-brain.md](designs/org-brain.md), which scoped out other organisations and self-hosting. Wide actions that 1.4 ships, adding a member to a team and confirming a team rule ([org-brain.md](designs/org-brain.md#wide-actions)), are confirmed with a fresh passkey sign-in, using [1.3's passkeys](plan-1.3.md#f1-designs): the amendment says how a member of any provider enrols a passkey, how it is bound to their account, and how it is recovered.
2.  **The anchor first.** 1.4 is team rules, the team Inbox on the hub, shared fleets, roles, the audit log and leaving. The org brain's shared brains, plans, Messages, files and access requests are 1.5.
3.  **Rules in layers.** Organisation, then team, then person, then repository; the stricter rule wins. Loosening a layer needs a signed answer from someone whose role covers it; loosening the whole organisation needs two people.
4.  **Roles on a fleet.** Any member may stop a fleet, because a stop only tightens. Answerers on a rota answer its holds. Leaders accept loosening for their team, admins for the organisation.
5.  **Agents act for their person.** Every run records its person, node and agent. When a person leaves, every node they joined is revoked and their open holds are withdrawn ([org-brain.md](designs/org-brain.md#leaving)).
6.  **What is paid.** The hosted hub is paid. Organisation add-ons on the hub, provisioning users with SCIM and streaming the audit log to a SIEM, are a separate hub module, built in 1.4.x, each when a paying organisation asks. The module is source-available under the Functional Source License with MIT as its future licence (FSL-1.1-MIT): anyone can read, run and change it, nobody may sell it as a competing service, and each version becomes MIT two years after its release. It lives in a directory of its own, with its own licence file. Everything on a person's machines stays MIT, and so do the safety parts of 1.4: layers, roles, two-person loosening and the audit log with its export.

## T0: the first experiment

Before any design: how the maintainer's organisation shares today through git (members, lessons kept, decisions made, time from a keep to a teammate's pull), and which of its rules would sit in a team layer. Counts only.

## How every pull request is held

As in [the 1.3 plan](plan-1.3.md#how-every-pull-request-is-held).

## T1: designs

1.  The `org-brain.md` amendment: other organisations, self-hosting and the hosted hub, any OpenID Connect provider.
2.  `org-rules.md`, from the org brain's child designs: team rules, the Rules hub page, moving a git-shared team to the hub and back. Without `rule_propose`, which needs the hub tools of 1.5; in 1.4 a rule is proposed from the CLI or the hub page.
3.  The org hooks and the team part of the start block, from `org-context.md`, because the coverage goal counts them. Pointers and the rest come in [1.5](plan-1.5.md).
4.  `team-fleet.md`: shared fleets, roles, the answerers' rota, two-person loosening.
5.  `org-policy.md`: the layers, and how a node merges them.
6.  `audit.md`: the log, what it records, export.
7.  `org-admin.md`, from the org brain's child designs: removing members and handing over what they owned. Admin reads and purges need `org-access.md` and come with it after 1.5.

## T2: members, teams and sign-in

The hub's members, teams and roles, with sign-in through the organisation's provider. Audit log export lands here, early, because it is what an organisation asks for first.

## T3: team rules and the Inbox on the hub

Team rules and the team Inbox move to the hub, and a git-shared team moves over and back ([org-brain.md](designs/org-brain.md#moving-a-team-from-git)).

## T4: shared fleets and roles

A fleet belongs to a team; roles decide who answers, stops and loosens; holds go to the rota; two-person loosening for the organisation layer.

## T5: leaving and the audit log

Leaving revokes nodes and withdraws holds; the audit log is complete.

## T6: the report and the tag

The goal's report, then the tag.

## Not in 1.4

Billing (the hosted hub's terms are their own decision), SCIM, sharing between organisations, the org brain's shared brains, plans, Messages and hub tools ([1.5](plan-1.5.md)), and its access requests, activity and files (after 1.5).

## Order

1.  1.3 tagged, and holds in 1.3.x, because answerers need holds.
2.  **T0**, and the **T1** designs alongside 1.3.x.
3.  **T2**, **T3**, **T4**, **T5** in order.
4.  **T6** and the tag.

## Open questions

1.  **Who may see a member's incidents.** A leader needs a team's incidents; whether they see each member's, or only counts, is settled in `team-fleet.md`.
