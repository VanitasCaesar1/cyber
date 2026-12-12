# The 1.3 plan: a fleet of agents in hand

Cyber 1.3 is for people who run hundreds or thousands of agents at once, on a schedule, with nobody watching most of them, spread over cloud sandboxes, VPSes, other compute and devices. Each of those machines runs Cyber beside its agents, and they join one fleet through a hub: one set of rules for every agent, one stop that reaches all of them, and a count of what ran without the guard. This page gives the promise, the decisions, the order and the proof.

*   **Written:** 2026-12-12, after an advisor review in a fresh context ([Review](#review)).
*   **Status:** planned. [P0](#p0-the-first-experiment-done) is done; nothing is designed or built. Each design it names is written with EGM and reviewed in a fresh context before its code.
*   **Kept current by:** the pull request that finishes each item ticks it here.
*   **Builds on:** [`org-brain.md`](designs/org-brain.md) and [`org-contracts.md`](designs/org-contracts.md) for the hub, `cyber-sync` and the record envelope; [`guard.md`](designs/guard.md), [`guard-rules.md`](designs/guard-rules.md) and [`common.md`](designs/common.md) for the guard and the accept rule; [`coverage.md`](designs/coverage.md) for counting sessions; [`plan-1.0.md`](plan-1.0.md) for 1.1, which comes first.

## Why

Agents now run without a person at the keyboard: scheduled jobs, agents started by other agents, and fleets of sandboxes each running a task. What Cyber does for one person on one machine stops at the edge of that machine:

*   **Rules stay where they were learned.** A rule kept on the laptop never reaches the agent in a sandbox started an hour later.
*   **Nobody can be asked.** In Codex, Cursor, Gemini CLI, OpenCode and `claude -p`, the guard's `ask` already becomes a refusal ([guard-rules.md](designs/guard-rules.md#ask-and-block-in-each-agent)). An unattended fleet can only be refused, never asked.
*   **Automated sessions skip hooks.** [coverage.md](designs/coverage.md) rates `claude -p`, SDK runs and `codex exec` apart from its 99% target, because the tools that start them often use their own settings, which skip the person's hooks. A fleet is almost all automated sessions.
*   **Loosening needs a terminal on each machine.** [common.md](designs/common.md#rule-3-tightening-takes-effect-at-once-loosening-needs-a-local-accept-on-each-machine) waits for `cyber accept` at a terminal. A thousand sandboxes have no terminal and no person.
*   **Nothing stops everything at once.** When a fleet goes wrong, the only stop today is killing machines one by one.

## The promise

**One set of rules, one stop and one queue of questions for every machine your agents run on, and a count of what ran without the guard. Containment is your sandbox's job.**

The guard reads the text of a tool call. It is not a security boundary ([guard.md](designs/guard.md#non-goals)): an agent with a shell runs as its person and can write a script to a file and run it ([common.md](designs/common.md#rule-3-tightening-takes-effect-at-once-loosening-needs-a-local-accept-on-each-machine)). Muse and Command Code have no guard hook, and Codex's covers shell, patches and MCP calls only. 1.3 does not claim more than that. It makes each machine's gaps visible instead ([F4](#f4-the-fleet-view-the-stop-and-the-unguarded-count)), and the README says so in the same words.

## The goal

Three reports after the tag, each published whatever it says:

1.  **Reach.** Against the hub with 1,000 simulated nodes (`cyber-sync` clients, no agents): a kept rule reaches every connected node within 60 s; a stop reaches every connected node within 10 s; the report gives the tail and names every node that never got either. The hook's p99 time is unchanged with the hub up, down or unreachable.
2.  **A real fleet.** The maintainer runs at least 5,000 agent-hours of unattended agents over 2 weeks, on at least three kinds of machine (a cloud sandbox, a VPS, a Mac). The report counts incidents, would-be holds per agent-hour, stops, and the share of calls that ran without the guard, by agent and by reason (no hook, guard failed, stale rules).
3.  **Bypasses.** A fixed, published set of scripted ways around the guard, run on a node: how many were blocked, how many were logged as `guard-bypass` incidents, and how many went unseen.

## Terms

| Term | Meaning |
|---|---|
| **Fleet** | Every machine where one person's agents run under Cyber, joined to one hub. In 1.3 a fleet belongs to one person; [1.4](plan-1.4.md) shares it. |
| **Node** | One machine in the fleet: a sandbox, VPS, other compute or a device. It runs `cyber`, `cyber-sync` and the agents' hooks, and has its own key. |
| **The hub** | The service the nodes join: rules out, heartbeats, incidents and holds in, the stop. The org brain's hub, reused for an organisation of one. 1.2's public service for instincts, chips and loadouts is **the registry**, not the hub. |
| **Stale** | A node whose copy of the rules is older than the fleet's bound (set in `fleet.md`). |
| **Unguarded** | A call that ran without the guard's answer: the agent has no guard hook, the guard failed or timed out, or the node was stale. |
| **Hold** | A call refused until the person answers it. 1.3.x, not 1.3 ([Holds](#holds-13x)). |
| **Signed answer** | A loosening or a hold's answer, signed by a key on one of the person's devices. 1.3.x. |

## Decisions

The maintainer's, 12 December 2026:

1.  **One hub, from the org brain.** 1.3 reuses the org brain's record envelope and contracts ([`contracts/org/`](../contracts/org/)) and `cyber-sync` as the only Cyber program that opens a connection ([org-brain.md](designs/org-brain.md#network-policy-and-the-local-machine)). It reuses the contracts, not the whole design: the org brain chose TypeScript, Durable Objects and Lullaby for one organisation and ruled out self-hosting ([org-brain.md](designs/org-brain.md#overview)). The hub's contract needs nothing that only Cloudflare offers; Cloudflare is the first implementation.
2.  **A paid hosted hub; self-hosting is free and MIT.** Everything that runs on a person's machines stays MIT. The hosted hub is how Cyber makes money: one command instead of a deploy, priced per node or per seat. Transcripts and the index never reach any hub, hosted or not, so the promise holds for both.
3.  **What 1.3 builds so the paid path exists:** an organisation id on every hub record from the first schema; a published, versioned hub contract, so a hosted hub and a self-hosted one can replace each other; node and usage counts on the hub; and nodes that can move from one hub to another.
4.  **One sign-in design for the hub and the registry.** People sign in with passkeys. A one-person hub needs two passkeys or a recovery code before it accepts a node. The hub verifies the passkeys itself, which is new security code: the org brain left that to Lullaby.
5.  **Nodes have their own identity.** A node joins with a one-use token that expires; the node makes its own key; the person can revoke a node alone. `cyber fleet join` needs no terminal, because scripts start sandboxes; the token is what a person approved.
6.  **What leaves a node:** heartbeats, incidents, secret-reached rows (the kind and the turn, never the value, as [secrets.md](designs/secrets.md) has them), repeat counts, and the unguarded count. Transcripts, the index and notes never leave; from [1.5](plan-1.5.md), a note a person writes to a shared or team brain is on the hub by that choice. Holds, which carry a call's redacted text, come in 1.3.x.
7.  **Tightening applies at once, on every node.** A kept rule, a new guard rule and a stop apply at each node's next call, from its local copy; hooks read files and never wait on the network.
8.  **Fail closed only when the guard breaks.** On a node, a guard that crashes or times out refuses (`fail = "closed"`, which nodes default to), where the agent supports it. When the hub is unreachable, the node keeps its rules and everything else runs; once the node is stale, the risky kinds (the built-in `ask` kinds, and the person's `block` rules) refuse until it reconnects.
9.  **Hooks where automated runs read them.** A node installs the guard and the start hook where `claude -p`, SDK runs and `codex exec` read them, such as Claude Code's managed settings. That writes an agent's settings file, which [invariant 7](site/src/architecture.md) allows only through the writers it lists, so `fleet-hooks.md` amends that list before any code.
10. **Out of 1.3:** chips from repeated work and starting threads in control planes such as T3 Code. Neither is about safety. They stay ideas in [ROADMAP.md](../ROADMAP.md) until 1.3 ships.

## P0: the first experiment (done)

Before any design: replay the guard over the maintainer's existing sessions, and count would-be asks per agent-hour, by rule and by kind of session.

*   It decides [Holds](#holds-13x): if 1,000 agents would raise more than about 20 distinct asks an hour, answers cover a whole rule by default, never one call.
*   It gives the first count of what automated sessions run without hooks today.
*   Counts are published; the calls stay private.

Run on 12 December 2026 on the maintainer's home, with cyber 1.0.0, over 30 days: 5,625 sessions and 288,052 calls. A read-only replay through the guard's own `evaluate`, joined to each session's origin (`session_meta::origins`), with agent-hours counted as time between turns, each gap capped at 5 minutes. A hold is one rule and one call's text; "distinct" counts each once per clock hour.

*   **The rules.** The maintainer has no guard rule of their own and no guard installed, so only the built-in kinds that ask by default acted: `credential-read` and `remote-script`.
*   **Unattended history is thin.** 7 automated sessions, 1.8 agent-hours. Sub-agents stand in for unattended agents: 4,514 sessions, 342 agent-hours, a median of 7 and at most 529 running in one clock hour.
*   **Sub-agents:** 7 asks; 0.012 distinct holds per agent-hour, or about 12 an hour at 1,000 agents. Under the gate.
*   **All sessions:** 1,274 asks in 1,310 agent-hours; 0.835 distinct holds per agent-hour, or about 835 an hour at 1,000 agents. Far over the gate. At most 2 distinct rules fired in any hour.
*   **One kind makes the load.** `credential-read` is 1,263 of the 1,274 asks.
*   **Automated sessions get no memory.** `cyber doctor --coverage` over 14 days: 0 of 6 automated sessions got their start block, against 136 of 140 interactive Claude Code sessions. This is [decision 9](#decisions)'s gap, measured.
*   **Codex is nearly invisible to the replay.** 57 Codex sessions held 2 indexed calls. Checked before F3, because a guard count that misses an agent misses its calls.

The reading: a fleet that behaves like these sub-agents raises few holds, and one that behaves like interactive sessions raises far too many to answer one by one. The extrapolation is linear and assumes the same mix of work, so it is a bound, not a forecast. The gate is met on the conservative reading: **answers cover a whole rule by default**, which [Holds](#holds-13x) already says. P0 runs again on the real fleet in F5, and with the guard rules the routes propose, once the maintainer keeps some.

## How every pull request is held

As in [`plan-1.0.md`](plan-1.0.md#how-every-pull-request-is-held), and:

*   **Design first.** Each design below is written with EGM (`egm-draft`), reviewed by fresh-context reviewers (`egm-review`), resolved and approved by the maintainer before any code. The review is recorded in the design's pull request.
*   **The network test holds.** `cyber-core`, `cyber`, `cyber-view` and the app's crates gain no network crate; only `cyber-sync` connects ([org-contracts.md](designs/org-contracts.md#the-network-test)).
*   **Redaction on the way out.** Every record that leaves a node has a redaction test with the fixtures in `fixtures/redaction/`, as every adapter does on the way in.
*   **Synthetic fleets only in tests.** Fixtures and test fleets are synthetic. Counts from the maintainer's fleet appear only as counts.

## F1: designs

Written and reviewed in this order; the first two can run in parallel.

1.  `fleet.md`, the parent: nodes, joining and revoking, what leaves a node, staleness, the unguarded count, moving hubs, the organisation id.
2.  `hub-signin.md`: passkeys, recovery, node keys and tokens, shared with the registry.
3.  The org brain's `org-hub.md` and `org-sync.md`, cut to what a one-person fleet needs, with the hub contract kept free of Cloudflare-only parts. They set the hub's limits for many organisations and its API versioning across self-hosted hubs that upgrade on their own, because the organisation id and the contract are fixed here. The rest of both designs comes in [1.5](plan-1.5.md).
4.  `fleet-hooks.md`: hooks for automated runs, amending invariant 7.
5.  `fleet-view.md`: the CLI and app views and the stop.

## F2: the hub, sync and joining

*   The hub, against the contract: rules out; heartbeats, incidents and counts in; the stop.
*   `cyber-sync` on a node, launchd on macOS and a systemd user unit on Linux.
*   `cyber fleet join <token>` and revoking a node; setup recipes for a container image, cloud-init and a Mac or Linux device.

## F3: one set of rules

*   Kept rules, guard rules and the start block reach every node's local copy.
*   Tightening at once (decision 7); loosening on a node waits for 1.3.x's signed answers, so until then a loosening is applied by re-joining the node.
*   Staleness and fail closed (decision 8), tested per agent: Claude Code's `onFailure`, Cursor's `failClosed`, and the agents that cannot fail closed named in the report.

## F4: the fleet view, the stop and the unguarded count

*   Today `cyber fleet` shows one machine's sessions and headroom; it gains the whole fleet rather than a new command. The view lists nodes, their staleness, incidents, secrets that reached a model, repeats and the unguarded count by reason.
*   The stop: one kind of call, or one rule raised to `block`, on every node. A stop is a tightening, so it applies at once.
*   Each node's exposure, measured where it can be: credentials readable by the agent, open egress, running as root.

## F5: the reports and the tag

The three reports in [The goal](#the-goal), then the tag.

## Holds: 1.3.x

Holds are the hardest part and come after the tag, shaped by [P0](#p0-the-first-experiment-done):

*   **Refuse and retry.** The guard refuses a held call with its hold id, and the refusal text is the contract: "held as H123; run the same command again once `cyber hold status H123` says answered." A `cyber_hold` MCP tool that waits is an extra, not the path.
*   **Answers cover a rule by default.** An answer covers one rule on the fleet for a time the person picks; one call, or one run, only when asked.
*   **The same hold reaches the person once.** The hub merges holds by rule and redacted call.
*   **Signed loosening on nodes.** Each node keeps the person's public keys from joining and checks every loosening and every answer against them. What signing buys is narrow and stated as such: a hub that is broken into cannot loosen a fleet. An agent with a shell can still change its own node's files. On a person's own machines, `cyber accept` stays.
*   **Before its design is approved,** each agent's behaviour after a refused call (does it retry the same command, rephrase it, or give up) is run in `scripts/agent-e2e/`.
*   Sending, publishing, buying and production changes become built-in kinds that hold.

## Not in 1.3

Running agents, providing machines, billing (the hosted hub's terms are their own decision), transcripts or notes on a hub, teams ([1.4](plan-1.4.md)).

## Order

1.  1.1 first: one memory per person, because a node is a Cyber home ([plan-1.0.md](plan-1.0.md#1x-in-order)).
2.  **P0**, done on 12 December 2026; the F1 designs alongside 1.1.
3.  **F2**, once 1.1's one-home-per-person is built.
4.  **F3**, then **F4**.
5.  **F5** and the tag.
6.  **Holds** in 1.3.x.

## Open questions

1.  **The staleness bound.** Minutes or hours; `fleet.md` sets it from P0's run lengths.
2.  **The hosted hub's terms and the trademark.** The README says only that the mark may be used to refer to the project. Both are decided before the hosted hub opens.
3.  **Hold text on a hosted hub.** Encrypting a hold's text so a hosted hub routes only ciphertext would keep commands off it, but the person must then decrypt holds on their phone. Settled in the holds design.

## Review

An advisor review in a fresh context on 2026-12-12, of the first draft, changed:

*   **The promise:** "safe at thousands of agents" became [The promise](#the-promise), because the guard is a check on text, not a boundary.
*   **Scope:** holds and signed answers moved to 1.3.x after P0; chips from repeated work and control planes left 1.3.
*   **Holds:** the refusal text is the contract, the MCP wait tool an extra; answers cover a rule by default.
*   **Signing:** stated as protection against a hub that is broken into, on nodes only; `cyber accept` stays on the person's machines.
*   **Fail closed:** only for a guard that breaks; a stale node, not an unreachable hub, refuses the risky kinds.
*   **Identity:** node keys, expiring tokens and passkey recovery; one sign-in design with the registry.
*   **The hub:** the org brain's contracts, not its Cloudflare-only design.
*   **The goal:** agent-hours instead of agents, a bypass count, and the unguarded count.
*   **Money:** a paid hosted hub, and what 1.3 builds so it can exist.

Checked against the repository and not taken from the review: decision 9 (automated sessions skip hooks, from [coverage.md](designs/coverage.md)); keeping 1,000 simulated nodes for reach, against the review's 200 to 300, because the claim is thousands; and session coverage, which [coverage.md](designs/coverage.md) already measures against the sessions ingest found.
