# The 1.4 plan: Cyber as the anchor for a team's agents

Cyber 1.4 is for teams and organisations. Whoever starts an agent, on whatever machine, it starts from the same rules, notes and guard, and what it does comes back to the same place. 1.3's fleet becomes shared by the people who run it. This page gives the decisions, the minor versions, the order and the proof.

*   **Written:** 2026-12-12, with [the 1.3 plan](plan-1.3.md). Revised the same day after research on layered policy, roles, audit and identity in other team products, and an advisor review in a fresh context ([Review](#review)).
*   **Status:** planned. Nothing is designed or built. Each design it names is written with EGM and reviewed in a fresh context before its code.
*   **Kept current by:** the pull request that finishes each item ticks it here.
*   **Builds on:** [the 1.3 plan](plan-1.3.md) for the hub, nodes and the fleet; [`org-brain.md`](designs/org-brain.md) for identity, roles, teams and leaving; [`team-brain.md`](designs/team-brain.md) for the shared Inbox teams use through git today.

## Why

A team that shares through git today ([team-brain.md](designs/team-brain.md)) shares lessons and decisions after each pull. It cannot:

*   **Give every member's agents the team's rules,** on every machine they run on, the moment a rule is kept.
*   **Say who may do what:** who answers a fleet's holds, who may stop it, who may loosen a rule for the team.
*   **See what the team's agents did** that the team must know about: incidents, secrets that reached a model, the unguarded count.
*   **Take a person's access away** when they leave, across every machine they joined.

The team 1.4 is for has 3 to 30 people and no device management. A larger organisation already has managed settings and a security vendor; there Cyber is the source of rules learned from its people, and it hands them to the organisation's own channels ([What others do](#what-others-do)).

## The goal

In the maintainer's own organisation and at least one team outside the project, over 4 weeks after each minor version named is installed, published whatever it says:

*   **Coverage (1.4.0).** At least 99% of eligible sessions on joined machines start with the team's rules, counted as [coverage.md](designs/coverage.md) counts them (sessions with a start-hook record over sessions ingest found), automated sessions rated apart.
*   **Reach (1.4.0).** A team rule kept by a leader reaches every member's connected nodes within 60 s.
*   **Repeats (1.4.0).** Repeats of a team rule across members, per 100 sessions, against the 4 weeks before, counted by route as [plan-1.2.md](plan-1.2.md#p4-measure-by-route) counts them.
*   **Roles (1.4.2).** Every hold answered and every loosening accepted by someone whose role allows it, each in the audit log.

## Terms

| Term | Meaning |
|---|---|
| **Organisation** | The people on one hub, signed in through the organisation's own identity provider. |
| **Team** | People in an organisation who share rules, an Inbox and fleets. |
| **Layer** | Where a rule is kept: organisation, team, person, repository. How layers merge is [decision 3](#decisions). |
| **Role** | Owner or admin, leader, member, as [org-brain.md](designs/org-brain.md#identity-roles-and-tokens) has them; plus answerer, a member named to answer a fleet's holds. |
| **The audit log** | Every answer, stop, loosening, join, revoke and admin read, with who did it and when. |

## Decisions

The maintainer's, 12 December 2026. The amendments to 3 and 4, and decisions 7 to 11, are proposed by this revision, from the research and the review, and wait for the maintainer's approval in its pull request.

1.  **The org brain opens beyond one organisation.** Each organisation runs its own hub, or uses the hosted one ([1.3 decision 2](plan-1.3.md#decisions)). Sign-in is any OpenID Connect provider (Google Workspace, Okta, Entra, Lullaby), not Lullaby only. This amends [org-brain.md](designs/org-brain.md), which scoped out other organisations and self-hosting. Wide actions that 1.4 ships, adding a member to a team and confirming a team rule ([org-brain.md](designs/org-brain.md#wide-actions)), are confirmed with a fresh passkey sign-in, using [1.3's passkeys](plan-1.3.md#designs): the amendment says how a member of any provider enrols a passkey, how it is bound to their account, and how it is recovered.
2.  **The anchor first.** 1.4 is team rules, the team Inbox on the hub, shared fleets, roles, the audit log and leaving. The org brain's shared brains, plans, Messages, files and access requests are 1.5.
3.  **Rules in layers.** Organisation, then team, then person, then repository; the stricter rule wins. Loosening a layer needs a signed answer from someone whose role covers it; loosening the whole organisation needs two people. *Proposed amendment:* "the stricter rule wins" holds for guard rules, whose actions are ordered, but not for kept lessons, which are prose: an organisation's "use pnpm" and a person's "use npm" have no stricter one. So `org-policy.md` merges them two ways:
    *   **Guard rules:** a `block` or `ask` at any layer applies; an allow entry applies only where every layer above allows it, so an administrator's allow never loosens a member's machine below that member's own setting, and [common.md](designs/common.md)'s rule 3 stays true on every node.
    *   **Lessons:** all of them reach the start block, ordered by layer and labelled with it, each layer with its own share of the start block's size limit, so an organisation cannot crowd out a person's rules.
    *   Every rule shows the layer it came from, in the CLI, the app and the hub's pages.
4.  **Roles on a fleet.** Any member may stop a fleet, because a stop only tightens. Answerers on a rota answer its holds. Leaders accept loosening for their team, admins for the organisation. *Proposed amendment, replacing the rota:* named answerers answer a fleet's holds, and a leader answers when none is named; a rota, with turns and hand-offs, waits until a team asks for one.
5.  **Agents act for their person.** Every run records its person, node and agent. When a person leaves, every node they joined is revoked and their open holds are withdrawn ([org-brain.md](designs/org-brain.md#leaving)).
6.  **What is paid.** The hosted hub is paid. Organisation add-ons on the hub, provisioning users with SCIM and streaming the audit log to a SIEM, are a separate hub module, built in 1.4.x, each when a paying organisation asks. The module is source-available under the Functional Source License with MIT as its future licence (FSL-1.1-MIT): anyone can read, run and change it, nobody may sell it as a competing service, and each version becomes MIT two years after its release. It lives in a directory of its own, with its own licence file. Everything on a person's machines stays MIT, and so do the safety parts of 1.4: layers, roles, two-person loosening and the audit log with its export.
7.  *Proposed.* **Sign-in is free.** OpenID Connect sign-in is in the MIT hub, self-hosted or hosted, because single sign-on is basic security for any team, and charging for it (the "SSO tax") is what teams resent most. SAML comes only when an organisation asks, in the paid module.
8.  *Proposed.* **The audit log speaks the format organisations already collect.** Each node and the hub write the audit log as a documented JSON Lines file whose field names follow OpenTelemetry's, which an organisation's own collector can read. No network code on the node and nothing paid. Streaming from the hosted hub to a SIEM is the paid add-on of decision 6.
9.  *Proposed.* **Prices and terms are published before 1.4.0.** Per active member, with an allowance of connected nodes ([1.3 decision 2](plan-1.3.md#decisions)); members who did not sync in a month are not billed. How the hosted service bills is its own work, outside this repository.
10. *Proposed.* **Contributions.** Code under MIT takes a Developer Certificate of Origin sign-off from now on. The FSL directory, and the contributor agreement its relicensing needs, are created with the first add-on, not before.
11. *Proposed.* **An outside team before the code.** 1.4.0's code starts once at least one team outside the project, of three or more people, agrees to run it. Until then its designs may be written and reviewed.

## What others do

From research on 2026-12-12 ([Review](#review) gives the sources).

| Who | What they do | In 1.4 |
|---|---|---|
| AWS Organizations' service control policies | An allow must exist at every level; an explicit deny at any level wins. | Decision 3's guard rules. |
| GitHub rulesets and enterprise policies | Rulesets combine and the most restrictive applies; an enterprise policy is either enforced or left to each organisation. | Decision 3. An "enforced" flag matters only for defaults a lower layer may replace, which 1.4.0 does not have. |
| Google Workspace organisational units | A child unit can override its parent; the console shows "inherited" or "overridden". | The opposite of Cyber's model; only its display of where a setting comes from is taken. |
| Claude Code managed settings | Managed settings outrank the rest; lists merge, some values only tighten. | Decision 3, and a 1.4.x export ([1.4.x](#14x-on-request)). |
| Claude Code, Cursor, Copilot, Codex | Audit is exported as OpenTelemetry events or to a SIEM; Copilot keeps 180 days. | Decision 8. |
| Infisical, Sentry, Tailscale | SCIM and SIEM streaming are priced for larger organisations; Tailscale charges per user and not per device. | Decisions 6 and 9. |
| sso.tax | A public list of products that charge more for single sign-on. | Decision 7. |

## T0: the first experiment

Before any design: how the maintainer's organisation shares today through git (members, lessons kept, decisions made, time from a keep to a teammate's pull), and which of its rules would sit in a team layer, and which would conflict across layers as prose (decision 3). Counts only.

## How every pull request is held

As in [the 1.3 plan](plan-1.3.md#how-every-pull-request-is-held).

## Designs

1.  The `org-brain.md` amendment: other organisations, self-hosting and the hosted hub, any OpenID Connect provider; and the part of `org-hub.md` that confirms a wide action with a passkey, on the Rules and Teams pages, where the org brain confirms team rules and new members. The Confirmations page that lists every kind comes with 1.5.
2.  `org-policy.md`: the layers and the two merges (decision 3), and how a node applies them. The key set 1.3 pins on each node grows into a roster of who may sign for which layer, signed by the owner's keys; 1.3.1 already gives each key a scope.
3.  `org-rules.md`, from the org brain's child designs: team rules, the Rules hub page, moving a git-shared team to the hub. Without `rule_propose`, which needs the hub tools of 1.5; in 1.4 a rule is proposed from the CLI or the hub page, and a rule added on the hub page is measured on its proposer's machine before it applies, as 1.3's fleet rules are.
4.  The org hooks and the team part of the start block, from `org-context.md`, because the coverage goal counts them. Pointers and the rest come in [1.5](plan-1.5.md).
5.  `audit.md`: the log, what it records, its file format (decision 8), export.
6.  `team-fleet.md`: shared fleets, roles, answerers, two-person loosening, and who sees a member's incidents ([Open questions](#open-questions)).
7.  `org-admin.md`, from the org brain's child designs: removing members and handing over what they owned. Admin reads and purges need `org-access.md` and come with it after 1.5.

## Minor versions

### 1.4.0: the team

*   Members, teams and the three roles on the hub, with OpenID Connect sign-in and passkeys for wide actions.
*   Team rules on the hub with both merges (decision 3), the team part of the start block and the org hooks; the team Inbox on the hub; a git-shared team moves over.
*   The audit log and its JSON Lines export (decision 8), early, because it is what an organisation asks for first.
*   Leaving: every node a person joined revoked, their holds withdrawn, what they owned handed over.
*   The goal's report, then the tag.

### 1.4.1: shared fleets

*   A fleet belongs to a team; members' nodes join it; the fleet view by team.
*   Stops by any member; loosening by leaders and admins, signed with 1.3.3's signatures and checked against the roster.

### 1.4.2: two people and holds for teams

*   Two-person loosening for the organisation layer.
*   Holds (1.3.4) routed to the fleet's answerers, or its leaders.

### 1.4.x: on request

Each when a paying organisation asks, in the paid module (decision 6) unless marked:

*   SCIM provisioning.
*   SIEM streaming from the hosted hub.
*   SAML sign-in.
*   An export of the guard's hooks and the team's rules for an organisation's own device management to deliver, in each agent's managed settings format (MIT, because it runs on the person's machine).
*   A rota for answerers.

## Not in 1.4

Billing code in this repository (decision 9), sharing between organisations, moving a team from the hub back to git as a feature (the export already exists), the org brain's shared brains, plans, Messages and hub tools ([1.5](plan-1.5.md)), and its access requests, activity and files (after 1.5).

## Order

1.  1.3 through 1.3.3 tagged; 1.4.2 also needs 1.3.4's holds.
2.  **T0**, and the designs alongside 1.3.x.
3.  Decision 11's outside team.
4.  **1.4.0**, **1.4.1**, **1.4.2**, each tagged.
5.  **1.4.x** items when asked.

## Open questions

1.  **Who may see a member's incidents.** A leader needs a team's incidents; whether they see each member's, or only counts, is settled in `team-fleet.md`. The advisor recommends counts by team for leaders, with each member's own rows theirs, which keeps the org brain's non-goal of no staff monitoring and protects 1.5's failure test (a quarter of members turning the org hooks off).

## Review

Research on 2026-12-12, into layered policy and approvals (AWS service control policies, GitHub rulesets and enterprise policies, Tailscale grants, Cloudflare Gateway, Google Workspace), what organisations expect from a hosted tool (single sign-on, SCIM, audit logs and retention, data-processing terms, SOC 2), how open-source companies with a hosted service price it (Tailscale, Sentry, PostHog, Grafana, GitLab, Supabase, Infisical, Bitwarden), and how coding-agent vendors audit, then an advisor review in a fresh context, changed:

*   **Layers:** two merges instead of one, because lessons are prose and have no stricter one (decision 3); every rule shows its layer.
*   **Roles:** named answerers instead of a rota (decision 4).
*   **Free and paid:** OpenID Connect free (decision 7); SAML on request; the audit log as a JSON Lines file a collector reads (decision 8).
*   **Money:** prices per active member published before 1.4.0 (decision 9); a sign-off for MIT contributions now, the FSL directory with the first add-on (decision 10).
*   **Demand:** an outside team before the code (decision 11).
*   **Minor versions:** 1.4.0 the team, 1.4.1 shared fleets, 1.4.2 two people and holds, 1.4.x on request.
*   **Cut:** moving a team back to git as a feature.

Checked and not taken: an "enforced" flag per rule in 1.4.0 (no layer may replace a default yet); a staged rollout of organisation rules (a rule is measured on its proposer's machine first, and can be published at `warn`).
