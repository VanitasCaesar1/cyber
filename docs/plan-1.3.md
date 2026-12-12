# The 1.3 plan: a fleet of agents in hand

Cyber 1.3 is for people who run hundreds or thousands of agents at once, on a schedule, with nobody watching most of them, spread over cloud sandboxes, VPSes, other compute and devices. Each of those machines runs Cyber beside its agents. First each machine carries the person's rules and counts what ran without the guard on its own; then the machines join one fleet through a hub: one set of rules for every agent, one stop that reaches all of them, and a count of what ran without the guard. This page gives the promise, the decisions, the minor versions, the order and the proof.

*   **Written:** 2026-12-12, after an advisor review in a fresh context. Revised the same day after research on how device management, endpoint security, coordination services and update frameworks push policy to fleets, and a second advisor review ([Review](#review)).
*   **Status:** planned. [P0](#p0-the-first-experiment-done) is done; `fleet.md` is in draft; nothing is built. Each design it names is written with EGM and reviewed in a fresh context before its code.
*   **Kept current by:** the pull request that finishes each item ticks it here.
*   **Builds on:** [`org-brain.md`](designs/org-brain.md) and [`org-contracts.md`](designs/org-contracts.md) for the hub, `cyber-sync` and the record envelope; [`guard.md`](designs/guard.md), [`guard-rules.md`](designs/guard-rules.md) and [`common.md`](designs/common.md) for the guard and the accept rule; [`coverage.md`](designs/coverage.md) for counting sessions; [`plan-1.0.md`](plan-1.0.md) for 1.1, which comes first.

## Why

Agents now run without a person at the keyboard: scheduled jobs, agents started by other agents, and fleets of sandboxes each running a task. What Cyber does for one person on one machine stops at the edge of that machine:

*   **Rules stay where they were learned.** A rule kept on the laptop never reaches the agent in a sandbox started an hour later.
*   **Nobody can be asked.** In Codex, Cursor, Gemini CLI, OpenCode and `claude -p`, the guard's `ask` already becomes a refusal ([guard-rules.md](designs/guard-rules.md#ask-and-block-in-each-agent)). An unattended fleet can only be refused, never asked.
*   **Automated sessions skip hooks.** [coverage.md](designs/coverage.md) rates `claude -p`, SDK runs and `codex exec` apart from its 99% target, because the tools that start them often use their own settings, which skip the person's hooks. A fleet is almost all automated sessions. P0 measured it: 0 of 6 automated sessions got their start block.
*   **Loosening needs a terminal on each machine.** [common.md](designs/common.md#rule-3-tightening-takes-effect-at-once-loosening-needs-a-local-accept-on-each-machine) waits for `cyber accept` at a terminal. A thousand sandboxes have no terminal and no person.
*   **Nothing stops everything at once.** When a fleet goes wrong, the only stop today is killing machines one by one.

## The promise

**One set of rules and one stop for every machine your agents run on, whoever makes the agents, and a count of what ran without the guard. Containment is your sandbox's job.**

*   **Whoever makes the agents.** Claude Code's server-managed settings and Codex's cloud-managed requirements already deliver one vendor's policy to that vendor's agents, with tamper resistance Cyber cannot match. Cyber's part is the same rules across every agent it guards, learned from the person's own corrections ([What others do](#what-others-do)).
*   **Not a boundary.** The guard reads the text of a tool call ([guard.md](designs/guard.md#non-goals)): an agent with a shell runs as its person and can write a script to a file and run it ([common.md](designs/common.md#rule-3-tightening-takes-effect-at-once-loosening-needs-a-local-accept-on-each-machine)). Muse and Command Code have no guard hook, and Codex's covers shell, patches and MCP calls only. 1.3 does not claim more than that. It makes each machine's gaps visible instead, and the README says so in the same words.
*   **The fleet carries what your own machines learned.** Unattended agents get no corrections, so Cyber learns nothing new from them. Rules come from the machines where a person works.
*   **One queue of questions** joins the promise with holds, in 1.3.4, not before.

## The goal

Each minor version has a report, published whatever it says:

1.  **A node on its own (1.3.0).** On machines set up with the unattended recipe, at least 99% of automated sessions start with their start block, counted as [coverage.md](designs/coverage.md) counts them; every call in a transcript Cyber reads, of a tool the agent's guard hook covers, is either answered by the guard or counted as unguarded with its reason. The bypass set: a fixed, published set of scripted ways around the guard, run on a node: how many were blocked, how many were logged as `guard-bypass` incidents, and how many went unseen.
2.  **Reach (1.3.1 and 1.3.2).** Against the hub with 1,000 simulated nodes (`cyber-sync` clients, no agents): at the 99th percentile, a kept rule reaches the connected nodes within 90 s by pulling alone (1.3.1); over the live connection, a kept rule within 60 s and a stop within 10 s, and both still within 90 s when the hub loses its notices part way through (1.3.2). The report gives the tail and names every node that never got either. The hook's p99 time is unchanged with the hub up, down or unreachable.
3.  **A real fleet (1.3.2).** At least 5,000 agent-hours of unattended agents over 2 weeks, on at least three kinds of machine (a cloud sandbox, a VPS, a Mac), from the maintainer and the outside fleets of [decision 17](#decisions). The report counts incidents, would-be holds per agent-hour, stops, and the share of calls that ran without the guard, by agent and by reason.
4.  **A hub that is broken into (1.3.3).** With the hub's database and code under a tester's control, a node refuses every loosening not signed by the person, every replayed or reordered signed record, and every key-set change not signed by a key it holds. The signature checks pass published test vectors.

## Terms

| Term | Meaning |
|---|---|
| **Fleet** | Every machine where one person's agents run under Cyber, joined to one hub. In 1.3 a fleet belongs to one person; [1.4](plan-1.4.md) shares it. |
| **Node** | One machine in the fleet: a sandbox, VPS, other compute or a device. It runs `cyber`, `cyber-sync` and the agents' hooks, and has its own key. |
| **Unattended node** | A node set up for agents nobody watches. Only unattended nodes refuse calls for being stale. The person's own machines are attended. |
| **The hub** | The service the nodes join: rules out, heartbeats, incidents and counts in, the stop. The org brain's hub, reused for an organisation of one. **The registry** is the git repository that lists packs; 1.2's loadouts are built into each release, and neither has accounts. |
| **The copy** | A node's local copy of the fleet's rules, which its hooks read. Hooks never wait on the network. |
| **Head** | The number of the hub's newest fleet record. A node whose copy is behind the head fetches. |
| **Join key** | What a person approves a node with. One-use or reusable, with an expiry and a use limit, and optionally ephemeral. |
| **Stale** | A node that has not confirmed the hub's head within the fleet's bound (set in `fleet.md`). |
| **Unguarded** | A call that ran without the guard's answer, with a reason: no guard hook, the host ignored Cyber's hooks, the guard failed or timed out and the call ran, or unknown. Calls the guard answered while the node was stale or under an override are counted apart, as answered while degraded ([`fleet.md`](designs/fleet.md#the-unguarded-count)). |
| **Signed loosening** | A loosening signed on one of the person's own machines with a signing key, and checked on each node against the key set pinned at join ([`fleet.md`](designs/fleet.md#decision-b-signed-loosening)). |
| **Hold** | A call refused until the person answers it. 1.3.4. |

## Decisions

The maintainer's, 12 December 2026. Decision 11 is the maintainer's choice, made on 12 December while drafting `fleet.md` (its Decision B); placing it in 1.3.3 is proposed. The amendments to 2 to 9, and decisions 12 to 17, are proposed by this revision, from the research and the second review, and wait for the maintainer's approval in its pull request.

1.  **One hub, from the org brain.** 1.3 reuses the org brain's record envelope and contracts ([`contracts/org/`](../contracts/org/)) and `cyber-sync` as the only Cyber program that opens a connection ([org-brain.md](designs/org-brain.md#network-policy-and-the-local-machine)). It reuses the contracts, not the whole design: the org brain chose TypeScript, Durable Objects and Lullaby for one organisation and ruled out self-hosting ([org-brain.md](designs/org-brain.md#overview)). The hub's contract needs nothing that only Cloudflare offers; Cloudflare is the first implementation.
2.  **A paid hosted hub; self-hosting is free and MIT.** Everything that runs on a person's machines stays MIT. The hosted hub is how Cyber makes money: one command instead of a deploy. *Proposed amendment:* it is priced per active member, with an allowance of nodes connected at once and a small rate for nodes past it at the month's peak; never per node ever joined, because ephemeral sandboxes make that count meaningless, and never per agent-hour, because charging for the customer's own compute is resented. In 1.3 the hosted hub is an invited beta with no charge and published caps; prices and terms are set before 1.4.0. Transcripts and the index never reach any hub, hosted or not.
3.  **What 1.3 builds so the paid path exists:** an organisation id on every hub record from the first schema; a published, versioned hub contract, so a hosted hub and a self-hosted one can replace each other; node and usage counts on the hub; and nodes that can move from one hub to another (*proposed amendment:* by joining the new one).
4.  **One sign-in design for the hub and the registry.** People sign in with passkeys. A one-person hub needs two passkeys or a recovery code before it accepts a node. *Amended by `fleet.md`:* passkeys are for signing in to the hub only; loosenings are signed on the person's own machines with signing keys, never on a hub page, because an authenticator does not show what it signs and the page is served by the hub. A fleet is made with a signing key and a fleet recovery key. The hub verifies the passkeys itself, which is new security code: the org brain left that to Lullaby. *Proposed amendment:* the registry has no accounts in 1.2 ([the 1.2 plan](plan-1.2-loadouts.md#decisions)); if outside loadouts are listed through the hub, they use this sign-in.
5.  **Nodes have their own identity.** A node makes its own key at join; the person can revoke a node alone. *Proposed amendment:* a node joins with a **join key**, which the person mints once on their primary machine (*amended by `fleet.md`*, so the key carries a key-set fingerprint the hub did not serve): one-use, or reusable with an expiry and a use limit, and optionally ephemeral, so a node that goes silent past its bound is removed instead of waiting to be revoked. A script that starts a thousand sandboxes needs one key, not a thousand passkey touches. `cyber fleet join` needs no terminal, because scripts start sandboxes; the key is what a person approved. *Amended by `fleet.md`:* the key is read from a file or stdin, and a first join refuses under an agent marker or on a machine with interactive sessions, which is a person's own.
6.  **What leaves a node:** heartbeats, incidents, secret-reached rows (the kind and the turn, never the value, as [secrets.md](designs/secrets.md) has them), repeat counts and the unguarded count. *Proposed amendment:* also which fleet records the node applied or refused, by number, hash and a reason from a fixed list, never free text. Rules a person marks for the fleet are on the hub by that choice, from 1.3.1: they are what the hub hands out, and on the hosted hub they are covered by its terms. Transcripts, the index and notes never leave; from [1.5](plan-1.5.md), a note a person writes to a shared or team brain is on the hub by that choice. Holds, which carry a call's redacted text, come in 1.3.4 (*proposed numbering*; they were 1.3.x).
7.  **Tightening applies at once, on every node.** A kept rule, a new guard rule and a stop apply at each node's next call, from its copy; hooks read files and never wait on the network. *Proposed amendment:* a fleet rule can be published at `warn` first and raised later; raising it is a tightening.
8.  **Fail closed only when the guard breaks.** On a node, a guard that crashes or times out refuses (`fail = "closed"`, which unattended nodes default to; *amended by `fleet.md`*: the person's own machines keep their workspace's setting), where the agent supports it. When the hub is unreachable, the node keeps its rules and everything else runs. *Proposed amendment:* only an **unattended** node refuses once stale (*amended by `fleet.md`*: every call that a fleet rule or any built-in kind matches, at any action, because a headless agent already refuses `ask` and a missed stop raises a rule or a kind; or every checked call, if the fleet's `on_stale` says so); the person's own machines never refuse for staleness, because offline work at a terminal is normal. The bound is per fleet; the hosted hub's default is longer than a self-hosted one's and published, so one outage of the hosted hub does not stop every customer's fleet in the same minute. A person at a terminal can override staleness for a set time; the override is logged and its calls are counted as answered under an override.
9.  **Hooks where automated runs read them.** A node installs the guard and the start hook where `claude -p`, SDK runs and `codex exec` read them: one Cyber-owned file in Claude Code's managed settings folder, and Codex's managed hooks, on unattended nodes only (*proposed amendment:* the file and the unattended-only limit). *Decided by [fleet-hooks.md](designs/fleet-hooks.md), which amends it:* the managed file also force-enables a Cyber plugin in a root-owned folder, a root-owned node map says whose rules apply, and a separate root step, `sudo cyber fleet hooks install`, writes them. That writes an agent's settings, which [invariant 7](site/src/architecture.md) allows only through the writers it lists, so `fleet-hooks.md` amends that list before any code. *Proposed amendment:* it writes hooks, never permission rules: Cyber's rules stay Cyber's, and are not translated into a vendor's settings.
10. **Out of 1.3:** chips from repeated work and starting threads in control planes such as T3 Code. Neither is about safety. They stay ideas in [ROADMAP.md](../ROADMAP.md) until 1.3 ships.
11. **Signed loosening is in 1.3** (`fleet.md` Decision B), in 1.3.3, after the hub and the stop and before holds. Until then a loosening reaches a node by a person re-joining it, which takes the hub's current set (an ephemeral node is replaced anyway), by a new bundle applied at a terminal, or by a stop reaching its end; `cyber accept` does not cover the fleet's rules (`fleet.md`). 1.3.1 fixes the envelope and the records 1.3.3 signs; the signature record itself arrives in 1.3.3, and older nodes hold it, with the loosening it signs, as too new, which leaves them stricter.
12. *Proposed.* **The node decides what is a loosening.** Each node compares its copy with the new records itself: a record gone, an action lowered, any edit to a rule's match, a stop lifted early, a bound raised, `on_stale` lowered, and any lesson from the hub (the full list is `fleet.md`'s). The hub's label counts for nothing. Without this, a hub that is broken into could call a loosening a tightening and skip the signature.
13. *Proposed.* **Signed records are chained.** Each signed record names the record it changes and that record's version, carries a counter, and holds the hash of the fleet's previous signed record. A node applies them in order and refuses a gap or a repeat, so an old signed removal cannot be replayed after the rule was added back. 1.3 does not add an update framework's timestamp role: only the hub could sign it, and the hub is the party the signatures guard against.
14. *Proposed.* **Pulling is the guarantee; the live connection adds speed.** Every node's heartbeat, once a minute, gets a reply that carries the head; a node behind it fetches. Only a heartbeat reply or a fetch marks a node fresh. The live connection (`fleet.md` Decision C) only brings a change sooner: a plain reply to a keep-alive proves the connection, not the copy. *Amended by `fleet.md`:* the hub sets its automatic reply to `pong:<head>` on each write, so a connected node confirms the head from it and sends its HTTPS heartbeat every 10 minutes.
15. *Proposed.* **Check before applying, keep the last good copy.** `cyber-sync` compiles each record with the guard's own compiler before it replaces the copy, one record at a time, so one bad rule cannot hold back a stop that came with it. A record a node cannot read or compile is kept out and reported. `cyber fleet join` succeeds only once the first copy is applied; a joined node with no copy is stale.
16. *Proposed.* **Hooks a host ignores are counted.** Claude Code's `allowManagedHooksOnly`, and the same settings in other agents, let an administrator switch off every hook not delivered as managed. A node whose hooks are installed but ignored counts its calls as unguarded with the reason `policy`, so the count never blames the wrong cause. *Decided by [fleet-hooks.md](designs/fleet-hooks.md#the-policy-check):* its policy check also covers a policy that hides Cyber's managed file, and gives the reason from a fixed list.
17. *Proposed.* **Outside fleets before the hub.** Before 1.3.1's code, at least three people outside the project who run unattended agents run 1.3.0 and agree to join a hub. If none can be found, the maintainer decides whether the hub goes ahead; this plan does not assume it.

## What others do

From research on 2026-12-12 into how others push policy to many machines ([Review](#review) gives the sources). Each line is a lesson and where 1.3 takes it.

| Who | What they do | In 1.3 |
|---|---|---|
| CrowdStrike, after the July 2024 outage | A content file the sensor could not read crashed every Windows host it reached at once. Its fixes: test each file in the real interpreter, check bounds at run time, deploy in stages, let customers choose when content arrives. | Decision 15: each record is compiled by the guard's own compiler before it applies, and the last good copy stays. Decision 7's `warn` first is the small form of a staged rollout. |
| Apple device management, Intune | The push only wakes the device, which then fetches; a scheduled check-in covers lost pushes. | Decision 14: the heartbeat reply is the guarantee, the live connection a hint. |
| Envoy's configuration protocol | Each client acknowledges the version it applied, or refuses it with a reason, and keeps its last configuration when the server is gone. | Decisions 6 and 15: applied and refused records reported by number, hash and reason. |
| Tailscale | Its control plane can be down while devices keep working on their cached policy; reusable, expiring, ephemeral keys join machines in bulk; Tailnet Lock has every node check signatures the coordination server cannot forge. | Decisions 5, 8 and 11. |
| Teleport | Locks deny at once, can expire, and each node chooses whether a stale view of locks still allows access or denies it. | Decision 8, per node kind; stops with an end time ([1.3.2](#132-the-stop-and-the-live-connection)). |
| The Update Framework (TUF), Uptane | Versions that never go back, a chain of signed root changes, and a recovery path for lost keys. | Decisions 11 and 13; the recovery key in `fleet.md`. Threshold signing waits for 1.4, where two-person loosening (1.4.2) is its form. |
| Claude Code, Codex, Cursor | Managed settings outrank the person's; an admin can allow only managed hooks; cloud runs take their own policy and not the device's. | Decisions 9 and 16; cloud agents get a setup recipe in 1.3.x, not a promise. |

Not taken: rings and automatic rollback for a fleet of one person (the rule is measured on the publisher's own history first, which is the canary), a public log of key changes (the join key carries the key set's fingerprint, and the limit is stated), and testing past 32,768 connections to one hub object (the naming leaves room).

## P0: the first experiment (done)

Before any design: replay the guard over the maintainer's existing sessions, and count would-be asks per agent-hour, by rule and by kind of session.

*   It decides [Holds](#134-holds): if 1,000 agents would raise more than about 20 distinct asks an hour, answers cover a whole rule by default, never one call.
*   It gives the first count of what automated sessions run without hooks today.
*   Counts are published; the calls stay private.

Run on 12 December 2026 on the maintainer's home, with cyber 1.0.0, over 30 days: 5,625 sessions and 288,052 calls. A read-only replay through the guard's own `evaluate`, joined to each session's origin (`session_meta::origins`), with agent-hours counted as time between turns, each gap capped at 5 minutes. A hold is one rule and one call's text; "distinct" counts each once per clock hour.

*   **The rules.** The maintainer has no guard rule of their own and no guard installed, so only the built-in kinds that ask by default acted: `credential-read` and `remote-script`.
*   **Unattended history is thin.** 7 automated sessions, 1.8 agent-hours. Sub-agents stand in for unattended agents: 4,514 sessions, 342 agent-hours, a median of 7 and at most 529 running in one clock hour.
*   **Sub-agents:** 7 asks; 0.012 distinct holds per agent-hour, or about 12 an hour at 1,000 agents. Under the gate.
*   **All sessions:** 1,274 asks in 1,310 agent-hours; 0.835 distinct holds per agent-hour, or about 835 an hour at 1,000 agents. Far over the gate. At most 2 distinct rules fired in any hour.
*   **One kind makes the load.** `credential-read` is 1,263 of the 1,274 asks.
*   **Automated sessions get no memory.** `cyber doctor --coverage` over 14 days: 0 of 6 automated sessions got their start block, against 136 of 140 interactive Claude Code sessions. This is [decision 9](#decisions)'s gap, measured.
*   **Codex is nearly invisible to the replay.** 57 Codex sessions held 2 indexed calls. Checked before 1.3.0, because a guard count that misses an agent misses its calls.

The reading: a fleet that behaves like these sub-agents raises few holds, and one that behaves like interactive sessions raises far too many to answer one by one. The extrapolation is linear and assumes the same mix of work, so it is a bound, not a forecast. The gate is met on the conservative reading: **answers cover a whole rule by default**, which [Holds](#134-holds) already says. P0 runs again on the real fleet in 1.3.2, and with the guard rules the routes propose, once the maintainer keeps some.

## How every pull request is held

As in [`plan-1.0.md`](plan-1.0.md#how-every-pull-request-is-held), and:

*   **Design first.** Each design below is written with EGM (`egm-draft`), reviewed by fresh-context reviewers (`egm-review`), resolved and approved by the maintainer before any code. The review is recorded in the design's pull request.
*   **The network test holds.** `cyber-core`, `cyber`, `cyber-view` and the app's crates gain no network crate; only `cyber-sync` connects ([org-contracts.md](designs/org-contracts.md#the-network-test)).
*   **Redaction on the way out.** Every record that leaves a node has a redaction test with the fixtures in `fixtures/redaction/`, as every adapter does on the way in.
*   **Security code is held apart.** The signing code (the key set's signatures in 1.3.1, loosening in 1.3.3) uses one signature algorithm, ships with published test vectors, and has a review from outside the project before the hosted hub accepts nodes from strangers.
*   **Synthetic fleets only in tests.** Fixtures and test fleets are synthetic. Counts from real fleets appear only as counts.

## Designs

Written and reviewed in this order. Each minor version names the designs it needs.

1.  `fleet-hooks.md`: hooks for automated runs and the unattended setup, amending invariant 7 (decisions 9 and 16). Needed by 1.3.0.
2.  `fleet.md`, the parent: nodes, join keys, the copy, what leaves a node, staleness, the unguarded count, where the fleet's rules come from, signed loosening, and how a change reaches a node. [Drafted and reviewed](designs/fleet.md). Its node-only parts are needed by 1.3.0; the rest by 1.3.1 to 1.3.3.
3.  `hub-signin.md`: signing in to the hub with passkeys, and the node key's request signing. Needed by 1.3.1. Join keys and signed loosening are `fleet.md`'s.
4.  The org brain's `org-hub.md` and `org-sync.md`, cut to what a one-person fleet needs, with the hub contract kept free of Cloudflare-only parts. They set the hub's limits for many organisations and its API versioning across self-hosted hubs that upgrade on their own, because the organisation id and the contract are fixed here. The rest of both designs comes in [1.5](plan-1.5.md). Needed by 1.3.1.
5.  `fleet-view.md`: the CLI and app views, the stop's page, and what produces the secret and repeat counts. Needed by 1.3.2.

## Minor versions

### 1.3.0: a node needs no hub

P0's biggest gap needs no hub and no passkey: automated sessions start with no rules and no guard.

*   **Hooks for automated runs** (`fleet-hooks.md`): on a node set up as unattended, the start hook and the guard where `claude -p`, SDK runs and `codex exec` read them, with `fail = "closed"`.
*   **Setup recipes** for a container image, cloud-init, and a Mac or Linux device.
*   **A rules bundle.** The person's own machine writes the rules they mark for the fleet to one file (`fleet.md` Decision A's marking starts here, with its reminders); an image or a boot script applies it. A looser bundle needs a person at a terminal (`--replace`); otherwise a loosening is a re-join at a terminal, from 1.3.1, or waits for 1.3.3's signatures.
*   **The unguarded count on the node**, by reason (`no_hook`, `policy`, `failed_ran`, `unknown`; calls answered while stale or overridden are counted apart from 1.3.2), with a command a script runs at the end of a job to write the counts to a file it keeps, because an ephemeral sandbox never ingests later.
*   **The bypass set** and the report ([goal 1](#the-goal)).

### 1.3.1: the hub

The first network code. Needs decision 17's outside fleets.

*   The hub, against the contract: self-hosted, and the hosted beta (decision 2).
*   `cyber-sync` on a node, launchd on macOS and a systemd user unit on Linux.
*   Join keys (decision 5), `cyber fleet join`, revoking a node, and ephemeral nodes removed when silent.
*   The copy, checked record by record before it applies (decision 15); the head on every heartbeat reply (decision 14); applied and refused records reported (decision 6).
*   The fleet's rules on the hub, published by the primary (`fleet.md` Decision A), which alone may change the fleet.
*   The hub page shows the whole fleet: each node's state (current, behind, stale, refused a record, never confirmed, removed, vanished without reporting), incidents, rule matches and the unguarded count by reason. The CLI and app views come in 1.3.2.
*   The key set (signing keys and the fleet recovery key, each with a scope), made by `cyber fleet init` and pinned by every node at join (decisions 11 and 13).
*   Every loosening, and every lesson from the hub, is held by the node until 1.3.3 signs it; a person re-joins a node, which takes the hub's current set. Lessons reach nodes in bundles until then.
*   The reach report for rules by pulling ([goal 2](#the-goal)).

### 1.3.2: the stop and the live connection

*   The live connection (`fleet.md` Decision C): each node holds one connection to the hub, which notifies it of a change; it then fetches as in 1.3.1.
*   The stop: one kind of call, or one rule raised to `block`, on every node, with an end time at most 24 hours away until 1.3.3 can sign an early lift; an open stop after that. A stop is a tightening, so it applies at once; reaching its end time is not a loosening, because each node had the end time when it applied the stop.
*   Stale refusal on unattended nodes, and the person's override (decision 8).
*   The fleet view in the CLI and the app (`fleet-view.md`), with secrets that reached a model and repeats.
*   The reach report for stops and the real fleet's report ([goals 2 and 3](#the-goal)).

### 1.3.3: signed loosening

*   Signatures from the person's signing keys, made on their own machines and checked on every node against the key set pinned at join (`fleet.md` Decision B): removing a fleet rule, lowering an action, editing a rule's `match`, `command`, `args`, `unless` or `repo`, lifting a stop or moving its end earlier, raising the staleness bound, lowering `on_stale`, and every lesson from the hub, which reaches agents' context. Key-set changes are signed from 1.3.1.
*   The node decides what is a loosening (decision 12); signed records are chained (decision 13).
*   The fleet recovery key signs key-set changes, so a person who loses every signing key keeps their fleet. Nodes pin it from 1.3.1.
*   On a person's own machines, `cyber accept` stays.
*   The report on a hub that is broken into ([goal 4](#the-goal)).

### 1.3.4: holds

Holds are the hardest part and come last, shaped by [P0](#p0-the-first-experiment-done):

*   **Refuse and retry.** The guard refuses a held call with its hold id, and the refusal text is the contract: "held as H123; run the same command again once `cyber hold status H123` says answered." A `cyber_hold` MCP tool that waits is an extra, not the path.
*   **An answer is a rule.** An answer covers one rule on the fleet for a time the person picks: a time-limited allow, signed on the person's device with 1.3.3's signatures. One call, or one run, only when asked.
*   **The same hold reaches the person once.** The hub merges holds by rule and redacted call.
*   **Before its design is approved,** each agent's behaviour after a refused call (does it retry the same command, rephrase it, or give up) is run in `scripts/agent-e2e/`.
*   Sending, publishing, buying and production changes become built-in kinds that hold.

### Later in 1.3.x

*   **Cloud agents** that take their vendor's policy and not the device's (Codex cloud, Claude Code cloud sessions): a setup recipe with a reusable join key, where the vendor runs a setup script; otherwise listed as unread.
*   **Each node's exposure,** where it can be measured: credentials the agent can read, open egress, running as root.
*   **Outside loadouts through the hub,** if the maintainer chooses the hub for them ([the 1.2 plan's open question 1](plan-1.2-loadouts.md#open-questions)), with `hub-signin.md`'s sign-in for publishers.

## Not in 1.3

Running agents, providing machines, billing (decision 2), transcripts or notes on a hub, teams ([1.4](plan-1.4.md)), writing a vendor's permission rules (decision 9), threshold signing and staged rings (1.4 adds people who sign; a one-person fleet measures a rule on its publisher's history), and a signed record for moving hubs (a move is a re-join).

## Order

1.  1.1 first: one memory per person, because a node is a Cyber home ([plan-1.0.md](plan-1.0.md#1x-in-order)).
2.  **P0**, done on 12 December 2026. `fleet-hooks.md` and `fleet.md` alongside 1.1.
3.  **1.3.0.**
4.  Decision 17's outside fleets; `hub-signin.md` and the cut `org-hub.md` and `org-sync.md`.
5.  **1.3.1**, **1.3.2**, **1.3.3**, each tagged with its report.
6.  **1.3.4**, holds.

## Open questions

1.  **The staleness bound.** 15 minutes is `fleet.md`'s default for a self-hosted hub, longer on the hosted one. P0 has too few automated sessions to set either from run lengths; the hosted bound is set from the hosted hub's measured uptime before the beta opens.
2.  **The hosted hub's terms, prices and the trademark.** The README says only that the mark may be used to refer to the project. Decided before 1.4.0 (decision 2). The research's anchors: Tailscale charges $8 and $18 per user a month with the user's devices free; Fleet $7 per host a month; Datadog $15 to $23 per host a month. The advisor's starting point: about $8 per member a month with a generous node allowance, and a higher tier for organisations.
3.  **Hold text on a hosted hub.** Encrypting a hold's text so a hosted hub routes only ciphertext would keep commands off it, but the person must then decrypt holds on their phone. Settled in the holds design.
4.  **Signed loosening's place.** The advisor recommends 1.3.3, as planned here, and argues it could move later still: few 1.3 nodes are long-lived and headless, and it is the largest piece of security code in the plan. The maintainer's decision keeps it in 1.3; moving it into 1.3.1 instead is a change to this order only, since 1.3.1 already fixes the key set and the records it signs.

## Review

An advisor review in a fresh context on 2026-12-12, of the first draft, changed:

*   **The promise:** "safe at thousands of agents" became [The promise](#the-promise), because the guard is a check on text, not a boundary.
*   **Scope:** holds and signed answers moved after the first tag, after P0; chips from repeated work and control planes left 1.3.
*   **Holds:** the refusal text is the contract, the MCP wait tool an extra; answers cover a rule by default.
*   **Signing:** stated as protection against a hub that is broken into, on nodes only; `cyber accept` stays on the person's machines.
*   **Fail closed:** only for a guard that breaks; a stale node, not an unreachable hub, refuses the risky kinds.
*   **Identity:** node keys, expiring join tokens (now join keys) and passkey recovery; one sign-in design with the registry.
*   **The hub:** the org brain's contracts, not its Cloudflare-only design.
*   **The goal:** agent-hours instead of agents, a bypass count, and the unguarded count.
*   **Money:** a paid hosted hub, and what 1.3 builds so it can exist.

Checked against the repository and not taken from that review: decision 9 (automated sessions skip hooks, from [coverage.md](designs/coverage.md)); keeping 1,000 simulated nodes for reach, against the review's 200 to 300, because the claim is thousands; and session coverage, which [coverage.md](designs/coverage.md) already measures against the sessions ingest found.

Research on 2026-12-12, into how others push policy to fleets (Apple device management, Intune, CrowdStrike's root-cause analysis of Channel File 291, osquery and Fleet, Tailscale, Teleport, LaunchDarkly, Envoy's configuration protocol, The Update Framework, Uptane, Sigstore) and how vendors govern coding agents (Claude Code's and Codex's managed settings, Cursor, Gemini CLI, GitHub Copilot's coding agent), then a second advisor review in a fresh context, changed:

*   **Minor versions.** 1.3.0 ships the node without a hub, which P0's 0 of 6 says is the first gap; the hub, the stop, signed loosening and holds follow as 1.3.1 to 1.3.4, each with its report.
*   **Staleness:** a keep-alive reply no longer marks a node fresh; only a heartbeat reply with the head, or a fetch, does (decision 14). In the first draft of `fleet.md`, a node that missed a notice could stay fresh and never get a stop.
*   **Joining:** reusable, expiring, ephemeral join keys, because one-use keys made each of a thousand sandboxes need a passkey touch (decision 5).
*   **Signing:** the node decides what is a loosening (decision 12), and signed records are chained against replay (decision 13).
*   **Safety of the push:** records checked by the guard's own compiler before they apply, with the last good copy kept (decision 15); `warn` first for a new fleet rule (decision 7).
*   **Stale refusal:** on unattended nodes only, a longer hosted default, and a logged override (decision 8).
*   **Counting:** the `policy` reason for hooks a host ignores (decision 16), and counts written at the end of a job, because ephemeral nodes never ingest later.
*   **The promise:** "whoever makes the agents", "one queue of questions" only with holds, and the fleet carries what the person's own machines learned.
*   **Money:** priced per active member with a node allowance; the 1.3 hosted hub an invited beta (decision 2).
*   **Demand:** outside fleets before the hub (decision 17).
*   **Cut:** node exposure moved to later in 1.3.x; a signed record for moving hubs; testing past 32,768 connections.

Checked and not taken from the second review: moving signed loosening after holds or out of 1.3 (decision 11 keeps the maintainer's choice; [open question 4](#open-questions)); dropping the live connection (it lands in 1.3.2, as designed). Checked against the draft before it was taken: the keep-alive that marked a node fresh, the one-use key minted with a passkey, and the unguarded count computed only at ingest.
