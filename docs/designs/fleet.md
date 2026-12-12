# One fleet: Cyber on every machine your agents run on

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft, reviewed (EGM, 12 December 2026), resolved and re-checked; waiting for the maintainer's approval
*   **Date:** 2026-12-12
*   **Parent:** [the 1.3 plan](../plan-1.3.md); [Releases](#releases) maps each part to the 1.3 minor version that builds it
*   **Written against:** `main` at 4328314a
*   **Terms:** as in [cyber 1.0's Terms](cyber-1.0.md#terms) (kept rule, start block, ingest, night pass, the index, notes) and [the 1.3 plan's Terms](../plan-1.3.md#terms) (fleet, node, unattended node, hub, copy, head, join key, stale, unguarded, signed loosening, hold). This design adds the terms in [Terms this design adds](#terms-this-design-adds).

This is the parent design for 1.3. It says what a node is, how a node joins and leaves a fleet, what leaves a node and what never does, how a rule or a stop reaches every node, what a node does when it cannot reach the hub, how a loosening is signed, and how Cyber counts the calls that ran without the guard. It owns the contracts every 1.3 part shares: the records, the hub's endpoints, the signing format and the line between `cyber` and `cyber-sync`. The other 1.3 designs link here and do not restate these rules. None of them is written yet:

*   `fleet-hooks.md`: hooks for automated runs on unattended nodes, and the `policy` check, amending invariant 7. Needed by 1.3.0.
*   `hub-signin.md`: how a person signs in to the hub with passkeys, and the node key's request signing. Needed by 1.3.1.
*   `org-hub.md`: the org brain's hub, cut to a one-person fleet: storage, limits, API versions, prices, and the constraints listed in [For `org-hub.md`](#for-org-hubmd). Needed by 1.3.1.
*   `org-sync.md`: `cyber-sync`'s process, service files and logs, cut to a fleet, within [For `org-sync.md`](#for-org-syncmd). Needed by 1.3.1.
*   `fleet-view.md`: the fleet views in the CLI and Cyber.app, the stop's page, and the producers of `secret_count` and `repeat_count`. Needed by 1.3.2.

--------------------------------------------------------------------------------

## Overview

A person runs agents on many machines: cloud sandboxes, VPSes, other servers and their own devices. Today each machine with Cyber is on its own. 1.3 joins them:

*   Each machine that runs Cyber and joins is a **node**. It runs `cyber`, the agents' hooks, and `cyber-sync`, the one Cyber program that talks to the network ([org-brain.md](org-brain.md#network-policy-and-the-local-machine)).
*   The nodes join one **fleet** through a **hub**. In 1.3 a fleet belongs to one person, whose own machine, the **primary**, is the only one that changes the fleet's rules.
*   From the hub, each node keeps a local copy of the rules the person marked for the fleet: kept lessons, guard rules and the stops in force. Hooks read that copy as files and never wait on the network.
*   To the hub, each node sends short counts: heartbeats, incidents, rule matches and the unguarded count. Transcripts, the index and notes never leave the node.
*   A rule the person marks reaches every connected node within 60 seconds over the live connection (1.3.2), or 90 seconds by pulling alone (1.3.1); a stop within 10 seconds. A node that has not confirmed the hub's newest record for longer than the fleet's bound (15 minutes by default on a self-hosted hub) is **stale**. A stale unattended node refuses every call a fleet rule or a built-in kind matches until it catches up.
*   A node tightens from any change at once. It loosens only for a record signed on one of the person's own machines with a key the node pinned when it joined, and it reads a fleet lesson into an agent's context only when the lesson is signed the same way. A hub that is broken into can make a fleet stricter, or withhold a change, but cannot loosen a node joined with the person's key, or put words into its agents' context beyond a rule's short reason.
*   Every call in a transcript Cyber reads is either answered by the guard or counted as unguarded, with its reason, so the person sees how much of the fleet the guard covers.

The guard reads the text of a call. It is not a sandbox ([guard.md](guard.md#non-goals)), and this design does not make it one. Keeping an agent inside its machine is the machine's job: the sandbox, the VM, the account it runs as.

## The problem

Agents now run without a person at the keyboard: scheduled jobs, agents that start other agents, and fleets of sandboxes, each running one task. What Cyber does stops at the edge of the machine it runs on:

1.  **Rules stay where they were learned.** A rule kept on the laptop never reaches the agent in a sandbox started an hour later. Each machine has its own home, its own lessons and its own guard rules.
2.  **Automated sessions get no memory.** On the maintainer's machine, in [P0](../plan-1.3.md#p0-the-first-experiment-done)'s 14-day coverage window, none of 6 automated sessions got its start block, against 136 of 140 interactive Claude Code sessions. The tools that start `claude -p`, SDK runs and `codex exec` often use their own settings and skip the person's hooks ([coverage.md](coverage.md)). On an unattended node, every session is automated.
3.  **Nothing stops everything.** When a fleet goes wrong, the only stop is killing machines one at a time. There is no way to say "no agent deploys now" once and have it hold on every machine.
4.  **Nobody sees the whole fleet.** Incidents are counted per machine. Nobody knows how many calls across the fleet ran with no guard at all.
5.  **Loosening needs a terminal on each machine.** A change that makes Cyber looser waits for `cyber accept` at a terminal on that machine ([common.md](common.md#rule-3-tightening-takes-effect-at-once-loosening-needs-a-local-accept-on-each-machine)). A thousand sandboxes have no terminal and no person.
6.  **Fleet data must not leak.** A fleet sends data off machines that hold code, credentials and transcripts. Anything beyond counts and the rules the person chose is a leak.
7.  **A hub must be replaceable.** The hosted hub is how Cyber is paid for ([the 1.3 plan, decision 2](../plan-1.3.md#decisions)); a person must be able to self-host instead, or leave, without losing their fleet.

This design solves 1, 3, 4, 5, 6 and 7. For 2 it gives the copy, the unattended flag and the count that `fleet-hooks.md` needs.

## Goals

Each goal names the problem it serves.

*   **A node joins with one command and no terminal** (1). `cyber fleet join --key-file <path>` from a script joins an empty machine to the fleet, with a join key the person minted once on the primary: one-use, or reusable with an expiry and a use limit, so a script that starts a thousand sandboxes needs one key. Revoking a node takes effect at the hub at once and on the node at its next request.
*   **Every node has the person's rules** (1). A rule or lesson the person marks reaches every connected node's copy within 90 seconds at the 99th percentile by pulling alone (1.3.1), and within 60 seconds over the live connection (1.3.2), measured from the hub's write to the node's log line that applied it.
*   **A stop reaches every connected node and holds on unattended nodes cut off from the hub** (3). A stop reaches every connected node within 10 seconds at the 99th percentile over the live connection, and within 90 seconds if a notice is lost. A cut-off unattended node refuses the stop's calls once stale, if a fleet rule or a built-in kind matches them.
*   **Hooks never wait on the network** (1, 3). With the hub up, down or unreachable, the hook's p99 time stays within 5 milliseconds of 1.0's on the same machine.
*   **The whole fleet in one place** (4). The hub holds, for each node: its last heartbeat, whether it is stale, the records it applied and refused, its incidents, its rule matches and its unguarded count by reason.
*   **What ran without the guard is counted** (2, 4). Every call in a transcript Cyber reads, of a tool the agent's guard hook covers, is either answered by the guard or counted as unguarded with a reason ([The unguarded count](#the-unguarded-count)). A machine thrown away after its job reports with `cyber fleet flush`.
*   **Only signed loosening loosens a node** (5). A node applies a loosening, or a lesson from the hub, only when it is signed by a key in the key set the node pinned at join, in order, never replayed. Nothing else loosens a node: not the hub, not a join key, not an agent on the node.
*   **A bad record never breaks a node** (1, 3). Each record is checked with the guard's own compiler before it applies; a record that fails is kept out and reported, and the records after it, a stop among them, still apply.
*   **Only listed fields leave a node** (6). A test fails if a node sends any field not in [What leaves a node](#what-leaves-a-node), and every value that leaves passes the redaction fixtures in `fixtures/redaction/`.
*   **A node can move hubs** (7). A person moves a node from a self-hosted hub to the hosted one, or back, by joining the new hub at the node; the node keeps its local history, and nothing on the old hub is needed.
*   **Every hub record names its organisation** (7). In 1.3 an organisation has one person; the id is in the first schema so 1.4 can add people without changing a record's shape.

## Non-goals

*   **Containment.** Cyber does not sandbox an agent, watch its processes, files or sockets, or stop a script it wrote and ran. The guard reads call text ([guard.md](guard.md#non-goals)).
*   **Running agents or providing machines.** Cyber starts no agent and rents no compute. It runs beside agents someone else started.
*   **Transcripts, the index or notes on a hub.** They never leave the node. (1.5 lets a person write a note to a shared brain on purpose; that is not this design.)
*   **Holds.** A call refused until the person answers is 1.3.4. It will use this design's signatures.
*   **Teams.** A fleet belongs to one person. Sharing it is 1.4.
*   **Signing in to the hub.** How a person signs in with passkeys and how the node key signs requests are `hub-signin.md`'s. This design says when each is needed.
*   **The hub's insides and `cyber-sync`'s process.** They are `org-hub.md`'s and `org-sync.md`'s, within the constraints this design lists for them.
*   **Hooks for automated runs.** Where a node installs hooks so `claude -p` and `codex exec` run them is `fleet-hooks.md`'s, because it amends invariant 7.
*   **Billing and the hosted hub's terms.** Decided on their own.

## Open Questions

*   **The staleness bound.** 15 minutes is the default for a self-hosted hub; the hosted hub's is longer and published, so one hosted outage does not stop every customer's fleet in the same minute. P0's history has 7 automated sessions in all, too few to set either from run lengths.
*   **Hook timing.** "Within 5 ms of 1.0's p99" has no measurement behind it yet. A hook-timing run is added to `cyber-bench` in 1.3.0's first pull request and measures it before 1.3.0 is tagged.
*   **`workerd` for self-hosting.** That the hub runs unchanged on one `workerd` process, socket hibernation and the automatic `pong:<head>` included, is to be proven by a spike in `org-hub.md` before 1.3.1's code ([Self-hosting](#for-org-hubmd)).
*   **The plan's amendments.** This design changes the merged 1.3 plan, amended in the same pull request: signing moves from passkeys on a hub page to signing keys on the person's machines, with key-set signatures from 1.3.1 (decision 4, Terms, 1.3.3, how pull requests are held); join keys are minted on the primary, and a first join refuses on a person's machine (decision 5); stale refusal covers fleet rules and every built-in kind, and only unattended nodes fail closed (decision 8); a `pong:<head>` set on each write confirms a connected node (decision 14); stops end within 24 hours until 1.3.3; 1.3.1's fleet view is the hub page, with the CLI and app views in 1.3.2.

## Critical User Journeys (CUJs)

### CUJ 1: A sandbox joins the fleet

*   **Given**: the person made the fleet with `cyber fleet init` on their laptop, which became the primary and made a signing key and the fleet recovery key. On the laptop they minted a reusable, ephemeral, unattended join key with `cyber fleet key new`. A script starts a fresh sandbox from an image with Cyber installed and no history.
*   **When**: the script runs `cyber fleet join --key-file /run/secrets/cyber-join`.
*   **Then**: the node makes its node key, checks that the hub's key set matches the fingerprint in the join key and that the hub recorded the key as unattended, applies the first copy, installs the guard and the start hook at user level as 1.0 does, sets the guard to fail closed, and starts `cyber-sync`. The image's build already ran `sudo cyber fleet hooks install --user <agent>`, which adds the managed channel that automated runs read ([fleet-hooks.md](fleet-hooks.md#recipes)). `join` exits 0 only once the first copy is applied. When the sandbox is thrown away, the hub removes the silent node after the removal bound, because the key was ephemeral.

### CUJ 2: A kept rule reaches every node

*   **Given**: 300 nodes are connected. On the primary, the person keeps a guard rule that blocks `git push --force` to `main`.
*   **When**: `cyber lessons keep` asks "this machine only, or the fleet too?", and they answer the fleet.
*   **Then**: Cyber measures the rule on the primary's history. It is under [the bar](guard-rules.md#measuring-before-acting), so it publishes at `block`; under 200 calls in scope, it would publish at `warn`. Every connected node's copy has it within 60 seconds, and it acts as published on nodes with no history of their own. Each node reports how many of its calls the rule matched.

### CUJ 3: Stop everything that deploys

*   **Given**: agents across the fleet are deploying a broken build, and the fleet has a `deploy` rule at `warn`.
*   **When**: the person finds the rule's id with `cyber fleet rules list` and runs `cyber fleet stop --rule <id> --for 2h` on the primary, or sends the stop from the hub page.
*   **Then**: within 10 seconds every connected node refuses the rule's calls, each refusal saying a stop is in force until its end. An unattended node that was cut off refuses them once it goes stale, because a fleet rule matches them. The fleet view lists the nodes that have not confirmed the stop.

### CUJ 4: A node loses the hub

*   **Given**: an unattended VPS loses its route to the hub.
*   **When**: its last confirmation passes the staleness bound.
*   **Then**: its hooks keep answering from the copy with no wait. Calls that a fleet rule or a built-in kind matches are refused with "this node is stale"; everything else runs. Its reports wait in the outbox and are sent when the route comes back. The hub shows the node as stale.

### CUJ 5: How much ran unguarded

*   **Given**: a week of fleet runs, some by agents with no guard hook.
*   **When**: the person opens the fleet view.
*   **Then**: they see, per node and per agent, the calls the guard answered and the calls that ran without it, by reason. Machines removed without a final report are listed as vanished, with their last counts.

### CUJ 6: A node is lost

*   **Given**: a node's machine is taken over, or its node key leaked.
*   **When**: the person revokes the node on the hub page or with `cyber fleet revoke` on the primary.
*   **Then**: the hub answers every request from that node with `403 revoked`. The node keeps the last rules it had, because dropping them would loosen it, shows `revoked` in `cyber fleet status`, and asks the hub once an hour whether it is still revoked. Nothing it sends after the revoke is counted as the fleet's.

### CUJ 7: Lifting a wrong stop

*   **Given**: a stop on `deploy` with two hours to run turns out to be wrong.
*   **When**: the person runs `cyber fleet stop --lift <id>` on the primary, or asks for the lift on the hub page.
*   **Then**: `cyber fleet sign` on the primary shows what the signature does, resolved against the primary's own copy ("lifts the stop on rule <id>: `deploy …`, ends 2 hours early"), and asks for confirmation. Once signed, every connected node checks the signature against its pinned keys and lifts the stop within a minute. A hub page cannot sign; it can only ask.

## Technical Plan (Architecture)

### Terms this design adds

| Term | Meaning |
|---|---|
| **Primary** | The one machine of the person's that changes the fleet: marks rules, sends stops, mints join keys, signs loosenings. Moved with `cyber fleet primary` at a terminal on the new machine. |
| **Attended, unattended** | Set by the join key. An attended node is a machine the person works at; an unattended node runs agents nobody watches. Only unattended nodes refuse for staleness. |
| **Ephemeral** | A join key option: nodes joined with it are removed by the hub after the removal bound of silence. |
| **Node key** | A key pair a node makes at join, with which it signs its requests to the hub. |
| **Signing key** | A key pair on one of the person's attended machines, in the key set, with which loosenings are signed. |
| **Fleet recovery key** | A key derived from a recovery code of 128 random bits that the person writes down at `cyber fleet init`. It signs only key-set changes. It is not cyber 1.0's recovery key, and the two must differ. |
| **Key set** | The signing keys and the fleet recovery key, each with a scope. Every node pins it at join. |
| **Kind** | One of the guard's built-in kinds of call ([guard.md](guard.md#part-b-before-the-fact-a-guard-in-the-agent)), such as `credential-read` or `remote-script`. |
| **Agent marker** | An environment variable that each supported agent sets in the processes it starts ([common.md](common.md#rule-3-tightening-takes-effect-at-once-loosening-needs-a-local-accept-on-each-machine)). A person-only command refuses when one is present. |
| **`confirmed_at`** | When the node last knew its copy was at the hub's head. |
| **Removed, vanished** | Removed: the hub dropped the node from the list. Vanished: removed with no final report. |

### The parts

```text
 Node (sandbox, VPS, device)                          Hub
 ┌──────────────────────────────────────────────┐    ┌──────────────────────────────────┐
 │ agents ── hooks ──▶ cyber guard check        │    │ fleet stream per org_id:         │
 │                     cyber hook (start block) │    │  rules, lessons, stops, settings,│
 │                       │ reads files only     │    │  key set, signatures             │
 │                       ▼                      │    │ nodes, join keys, reports        │
 │ $CYBER_HOME/fleet/hub/    copy, read-only    │    │ hub page: nodes, stops, revoke,  │
 │ $CYBER_HOME/fleet/local/  bundle copy (1.3.0)│    │  loosenings to ask for           │
 │ $CYBER_HOME/fleet/outbox/ records to send    │    └────────────────▲─────────────────┘
 │        ▲ writes            │ reads           │                     │
 │ cyber-sync ──────────────────────────── HTTPS and a WebSocket ─────┘
 │ transcripts, index, notes: never leave       │
 └──────────────────────────────────────────────┘
```

*   **`cyber-sync`** is the org brain's process, cut to a fleet ([org-brain.md](org-brain.md#the-mirror-and-cyber-sync)). It is the only Cyber program that opens a connection or does cryptography. It writes the copy and sends the outbox.
*   **`cyber`** reads the copy as files in its hooks, `cyber context` and `cyber guard check`, and writes the outbox. It opens no connection; [the network test](org-contracts.md#the-network-test) holds.
*   **The copy** follows the mirror's rules ([org-contracts.md](org-contracts.md#files-on-the-members-machine)): one `manifest.json` replaced in one rename, read-only files, a `synced_at` time. It lives under `fleet/`, not `mirror/`, because it holds rules, not brains.

### A node

*   **Identity.** At join a node mints its id (a ULID) and its node key. The id, the hub's address, the organisation id, the key set's fingerprint and the attended flag are pinned in `$CYBER_HOME/fleet/node.toml` (0600), with every other fleet file under one folder that [self-protection](#self-protection) covers. `cyber-sync` stops if any pin changes under it. The node key lives in the OS key store where there is one, otherwise in `fleet/keys/node` (0600).
*   **A first join.** `cyber fleet join --key-file <path>` (or the key on stdin, never as an argument, so it stays out of shell history and transcripts) on a node with no hub copy runs without a terminal, because scripts start sandboxes. It refuses under an agent marker, and on a machine whose index already holds interactive sessions, which is a person's machine; there it needs a terminal. The join key is the person's approval, minted on the primary ([Joining and keys](#joining-and-keys)). The hub recorded the key's attended flag when the primary registered it, and refuses a node that reports another; a node cannot choose its own.
*   **Joining again, or moving hubs.** On a node that already has a hub copy, `cyber fleet join --key-file <path> --replace` is person-only: it needs a terminal, refuses under an agent marker, and self-protection blocks an agent's call to it. Dropping the old copy can loosen the node, so a person does it. The old copy stays in force until the new hub's first copy is applied; then the old copy, its pins and its signed-chain state are deleted, and so is the old hub's outbox, which `--replace` refuses to drop while it is not empty unless `--drop-outbox` is given, the copy starts again from the new hub's current set, and `cyber-sync` restarts on the new pins. The node keeps its own history. A move needs nothing from the old hub.
*   **Hooks.** `join` and `apply` install the guard and the start hook at user level, as 1.0 does, with the guard failing closed. They never run as root. The managed channel that automated runs read is written by a separate root step, `sudo cyber fleet hooks install` ([fleet-hooks.md](fleet-hooks.md#what-the-root-step-does)).
*   **Leaving.** `cyber fleet leave`, person-only, removes the copy, the user-level hooks and `cyber-sync`'s service. It names the root step, `sudo cyber fleet hooks uninstall`, when the node map lists the user, because it cannot remove root-owned files itself. A script that throws the machine away does not need it.
*   **Revoking.** On the hub page or with `cyber fleet revoke <node>` on the primary. The hub answers the node's every request with `403 {"error":"revoked"}`. The node keeps its copy in force, is stale from then on, shows `revoked`, and asks the hub once an hour whether it is still revoked; a node the person restores on the hub page within 7 days resumes. A revoke is not signed, so a hub that is broken into can cut nodes off ([Security](#security)).
*   **Removal.** An ephemeral node silent for the fleet's removal bound (24 hours of the hub's own uptime by default, so an outage does not count) is removed. A removed node whose key was not revoked re-registers on its next request; a node removed without a final report is listed as vanished.

### `cyber` and `cyber-sync`

`cyber` opens no connection, so every command that needs the hub goes through `cyber-sync`:

*   **`cyber-sync join`** reads the join key from stdin, never from its arguments, and exits `0` once the first copy is applied, `2` if the key was refused, `3` after 120 seconds (`--timeout`), `4` if the hub could not be reached. `cyber fleet join` runs it and passes its exit code on.
*   **`cyber-sync run`** is the service: fetch, apply, heartbeat, send the outbox. On a machine with no service manager, `cyber fleet join --no-service` leaves it to the image's supervisor to run in the foreground; without the flag and without a service manager, `join` starts it detached and says so.
*   **`cyber-sync send --timeout <secs>`** sends the outbox once and exits non-zero if anything is left. `cyber fleet flush` uses it.
*   **`cyber-sync sign`** signs a record with a signing key after `cyber` has shown it and the person confirmed ([Decision B](#decision-b-signed-loosening)).
*   **The outbox** is `fleet/outbox/<ulid>.json`, one record per file, written atomically by `cyber`. `cyber-sync` sends them in ULID order and deletes each one after the hub accepts it; a refused record moves to `fleet/outbox/refused/` with the hub's reason, and `cyber fleet status` shows it.
*   **No cache of other nodes.** `cyber fleet rules list` and `status` read this node's copy and outbox. Other nodes are on the hub page.
*   `cyber-sync` is installed beside `cyber` and found there first, then on `PATH`.

### Rules on a node

*   **A `fleet` rule set beside the in-force rules.** The guard compiles the copy's rules into their own rule set in `Compiled`, apart from the built-ins, `machine.toml`, the workspace's guard note and packs. It is not part of the local accept: it is not in the candidate the measuring gate holds, nor in the baseline, nor in the accepted hash, and `cyber accept` does not list it. Each call is checked against both sets and the stricter action wins. The copy's own check ([Applying a copy](#applying-a-copy)) is what governs the fleet set: a node applies a loosening only when it is signed.
*   **Fleet rules act as published.** A fresh node has no history to measure on, so a fleet rule is not held at `warn` by the node's gate. It was measured on the primary before it was published ([Decision A](#decision-a-where-the-fleets-rules-come-from)).
*   **Built-in kinds on an unattended node** act at their default action from the first call, without waiting for 200 calls to be measured, as [guard-rules.md](guard-rules.md#measuring-before-acting) would hold them on a person's machine. On an unattended node every call is treated as headless, so `ask` acts as `block` at all times, because nobody can be asked ([guard.md](guard.md#part-b-before-the-fact-a-guard-in-the-agent)).
*   **Fleet lessons** are a second source for the start block, after the machine-wide kept rules and within the same size limit; when the limit is reached, the newest fleet lessons are dropped first. A lesson is not a restriction: it is text put into every agent's context. So a lesson from the hub copy is read only when it is signed (1.3.3); before that, fleet lessons reach nodes only in a bundle a person or an image applied.
*   **A rule's `reason`** reaches the agent in a refusal. It is capped at 120 characters and shown quoted, as the fleet's, after the rule id; a hub that is broken into can put text there, and that limit is stated in [Security](#security).
*   **A stop** raises its target, one fleet rule or one kind, to `block` on every node until its end time. Its end is checked against the node's clock when a call is checked, not when the rules are compiled, so it ends on time on a node whose files have not changed; a node whose clock is wrong ends it early or late by the same error. Until 1.3.3 every stop must have an end, at most 24 hours away, because nothing could lift it early.
*   **Repository scope.** A fleet rule names a repository only by its remote URL. A rule whose `repo` is a folder on the primary cannot be marked for the fleet, because the folder means nothing on a node and names a path on the person's machine.

### Applying a copy

`cyber-sync` takes the records after its last `seq` one at a time. For each it:

1.  reads the envelope, with unknown fields allowed, and holds the record as `too_new` if `min_cyber_version` is newer than this Cyber;
2.  reads the body strictly (`unreadable`);
3.  compiles it with the guard's own compiler beside the rules already in the copy (`compile`);
4.  classifies it against the copy, itself. A loosening is: a record deleted, an action lowered, any edit to a rule's `match`, `command`, `args`, `unless` or `repo` (a removal plus an addition, [guard-rules.md](guard-rules.md#identity-hashing-and-the-loosening-table)), a stop's end moved earlier or lifted, the bound raised, `on_stale` lowered. A lesson from the hub added or changed is not a tightening: it needs a signature like a loosening. A key-set change carries its own signature ([Decision B](#decision-b-signed-loosening)). A record that needs a signature and has none yet is held as `unsigned_loosening`; one whose signature fails is kept out (`bad_signature`, `chain`). The hub's label counts for nothing.
5.  before 1.3.3, a stop with no end, or an end more than 24 hours after the node applies it, applies with its end cut to 24 hours, because nothing could lift it early. A 1.3.2 node does the same to an open stop sent after 1.3.3.

A record that passes joins the new copy; one that fails is kept out with its reason from that fixed list, and the node reports it. The records after it still apply.

The new copy replaces the old in one rename; the old stays as the last good copy. A record whose version is not above the copy's version of the same id is ignored, so an old version cannot be served again. From 1.3.0 to 1.3.2 every loosening and every hub lesson is held, because nothing but the key set is signed yet; 1.3.3 adds the signature check and the chain.

**Held records and signatures.** A record held as `too_new` or `unsigned_loosening` is kept in `fleet/hub/held/`, not dropped. A signature that checks always moves the chain forward, whatever the state of its target, and is kept in `fleet/hub/signed/` by the `{id, version, hash}` it names. A held record applies when a kept signature names it exactly, whether the signature came before or after it; held records are tried again in `seq` order after every fetch and after an upgrade, so a `too_new` record whose signature was already checked applies once the node can read it. A held record that a newer version of the same id replaces is dropped, and its signature then changes nothing. A signature whose target the node never held, because it took the looser version at join, changes nothing either. So a loosening asked for in 1.3.1 applies on every node once 1.3.3 signs it, and an older node, holding what it cannot read, stays stricter, never looser.

**A join takes the current set.** On a first join, or a `--replace`, the copy is empty, so everything in the hub's current set is a tightening, and records deleted on the hub are simply absent. That is how a loosening the person wrote before 1.3.3 reaches a node: existing nodes hold it until it is signed, and nodes joined after it never get the deleted rule. A node with no chain state takes the first signature that checks as its chain start. That is safe because a signature only releases a record the node holds and names exactly; a hub that serves an old signature as the start releases nothing the node did not receive.

### A node with no hub (1.3.0)

1.3.0 ships no network code. The same records travel in a file:

*   **The bundle** is a JSON Lines file of fleet records in the shapes of [Records](#records), numbered from 1. `cyber fleet bundle --out <file>` on the person's machine writes the rules and lessons they marked for the fleet. In 1.3.0 the machine that marks and bundles is the primary; from 1.3.1, `cyber fleet init` makes it one on the hub.
*   **Applying it.** `cyber fleet apply <file> --unattended|--attended` writes the copy at `fleet/local/` through [Applying a copy](#applying-a-copy), with the same check. An image build or a boot script runs it on a node with no local copy. On a node that has one, a new bundle that would loosen it, or that adds or changes a lesson, needs `--replace`, which is person-only, because a lesson is text every agent reads; a bundle that only adds or raises rules applies from a script.
*   **The attended flag** is pinned in `fleet/node.toml` by the first `apply` or `join`. Moving a node from unattended to attended is a loosening and needs `--replace`.
*   **At a later join** the local copy stays as a second fleet source, and the stricter action wins. It goes only when a person runs `cyber fleet apply --remove`.
*   **`cyber fleet flush --out <file>`** writes the node's reports as JSON Lines to a file, or to stdout.
*   **No staleness.** A node with only a local copy has nothing to confirm against, so it is never stale. Staleness applies to the hub copy only.
*   **Who may apply.** The first `apply` refuses under an agent marker, and on a machine with interactive sessions in its index unless run at a terminal, as a first join does, because a bundle's lessons go into every agent's context. An image build or a boot script on a fresh machine is neither.
*   **The fleet's id.** The first `cyber fleet mark` mints the fleet's id and keeps it in `fleet/marks.json`; every bundle carries it, and `cyber fleet init` keeps it as the organisation id (`init --fleet-id <id>` takes it from a bundle when `init` runs on another machine). The first `apply` pins it in `fleet/node.toml`. A later bundle with another id, or a join to another organisation, needs `--replace`. The hub refuses an `init` whose id is taken.

### Staleness

*   **Confirmed, not merely connected.** Each heartbeat reply carries the hub's head, the newest `seq` in the fleet's stream. A node whose copy is behind fetches. `confirmed_at` is written only when a reply's head equals the copy's `seq`, or a fetch brings the copy up to the head it was given. Over the live connection (1.3.2) the hub sets its automatic reply to `pong:<head>` on each write, so a `pong` proves the head without waking the hub, and a `pong` whose head is ahead of the copy makes the node fetch ([Decision C](#decision-c-how-a-change-reaches-a-node)).
*   **The clock.** `cyber-sync` writes `fleet/confirmed.json` as `{boot_id, boot_ns, wall}`: `boot_ns` from a clock that keeps counting through suspend (`CLOCK_BOOTTIME` on Linux, `mach_continuous_time` on macOS), `boot_id` from `/proc/sys/kernel/random/boot_id` on Linux and `kern.boottime` on macOS. The hook compares them with its own reading. On a node with a hub copy, a different `boot_id`, a clock that reads earlier than the record, or no record at all means stale.
*   A node is **stale** when its last confirmation is older than the fleet's bound, set in the copy (`bound_secs`; 900 by default on a self-hosted hub, longer on the hosted one).
*   **What a stale unattended node refuses** is set by the fleet's `on_stale`:
    *   `matched`, the default: every call that any fleet rule or any built-in kind matches, at any action, `warn` included. A stop targets a fleet rule or a kind, so a stop the node missed would have raised one of those, unless it targets a rule written while the node was cut off, which `all` covers.
    *   `all`: every call the guard checks.

    Each refusal reads "cyber guard: this node is stale (last confirmed <time>)". Moving from `all` to `matched` is a loosening.
*   **Attended nodes** say they are stale in `cyber fleet status` and `cyber doctor`, and refuse nothing for it.
*   **On waking** (a stopped VM, a laptop lid), a node is stale until `cyber-sync` confirms again, so an unattended VM may refuse matched calls for a few seconds after it resumes.
*   **The override.** `cyber fleet override --for <duration>`, person-only, lets a stale unattended node run as if fresh for up to 8 hours. A person reaches a node with `ssh -t`. It is logged, sent to the hub, and its calls are counted. Lifting staleness across the fleet is raising the bound or lowering `on_stale`, which are signed loosenings.
*   A revoked node is stale from the moment it learns it was revoked.

### What leaves a node

Two kinds of data leave a machine, and nothing else.

**Node reports**, from every node, as wire bodies ([Records](#records)). None carries a command, a path, a file's text, a note, a prompt, a session's text or a value a redaction pattern found:

| Body | Sent | Fields |
|---|---|---|
| `join` | once, at join | `node_id`, `node_public_key`, `cyber_version`, `os` (`macos`, `linux` or `windows`) |
| `heartbeat` | every 60 s while `cyber-sync` runs without a socket, every 10 minutes with one, and at once after the copy changes | `copy_seq`, `copy_hash` (SHA-256 of the copy's entries, without `synced_at`), `confirmed_at`, `stale`, `override_until`, `rejected` (each kept-out record's `seq` and its reason), `agents` (each agent in `installed-hooks.json`, whether its guard and start hooks are installed, whether the host allows them), `cyber_version` |
| `report` | after each ingest, and on `cyber fleet flush` | rows of `incident_count {day, agent, kind, count}`, from the guard's log; `rule_count {day, agent, rule_id, checked, matched}`, fleet rules only; `unguarded_count {day, agent, checked, unguarded: {no_hook, policy, failed_ran, unknown}, degraded: {stale, override}}` (`degraded` from 1.3.2) |

`secret_count` and `repeat_count`, which [the plan's decision 6](../plan-1.3.md#decisions) lists, come with the fleet view in 1.3.2; `fleet-view.md` designs what produces them.

**Person writes**, from the primary only: the rules, lessons, stops, settings, key-set changes and signatures of [Records](#records). These carry the rule text the person wrote, on purpose, because they are what the hub hands to every node. They never carry an `[allow]` entry, a folder path, or text a redaction pattern matches: `cyber fleet mark` refuses such a rule and says why.

A test sends one of each from a node and a primary seeded with the redaction fixtures, and fails on any field not in these lists or any value a pattern matches.

### The unguarded count

*   **What the guard counts today.** Each `cyber guard check` adds one byte to `guard/calls/<day>`, for every call it answers, matched or not ([guard.md](guard.md#part-b-before-the-fact-a-guard-in-the-agent)). It does not record the session, so the count cannot be set against a transcript.
*   **What 1.3.0 adds.** The guard also appends one byte to `guard/calls/<day>.sessions/<session>` (days in UTC): `.` for a call answered normally, and from 1.3.2 `s` for one answered while stale and `o` under an override. A call whose hook payload has no session id is counted in the daily file only. `failures.jsonl` gains the session.
*   **What counts as a call.** For each agent, a call in its transcript of a tool its guard hook covers: `Bash|Read|Write|Edit|MultiEdit|WebFetch|mcp__.*` for Claude Code, shell, patches and MCP for Codex, and so on, from each agent's matcher. Glob, Grep and Task calls are outside every matcher and are not counted as unguarded.
*   **Unguarded** per session and day: the transcript's calls minus the calls the guard answered for that session, clamped at 0. A negative difference is flagged in `cyber fleet status` as a count that does not add up, never hidden.
*   **The reason**, the first that applies:

    | Reason | When |
    |---|---|
    | `no_hook` | the agent had no guard hook, as delivery coverage already decides it |
    | `policy` | Cyber's managed hooks are installed, but an administrator's policy switched them off or hid them ([fleet-hooks.md's policy check](fleet-hooks.md#the-policy-check)) |
    | `failed_ran` | the guard failed or timed out and the call ran (fail open) |
    | `unknown` | the rest, as when `cyber` was missing or crashed before it logged |

    A failure on a node that fails closed refused the call, so it is not unguarded.
*   **Answered while degraded** (1.3.2). Calls answered while the node was stale, or under an override, are counted from those bytes beside `checked` (`degraded.stale`, `degraded.override`), not subtracted from it: the guard did answer them, whether or not a rule matched.
*   **Agents whose sessions do not join.** An agent whose transcripts Cyber does not read, or whose hook session ids do not match its transcripts (Cursor, today), is listed as unread, not as zero.
*   **Machines that are thrown away.** A sandbox destroyed after its job never ingests again. `cyber fleet flush`, the last line of a job's script, ingests the machine's sessions, writes the report to the outbox and runs `cyber-sync send --timeout 30`, retrying three times; it exits non-zero if anything is unsent, and the outbox stays for a later `flush`. With `--out <file>` it writes the report to a file instead.

### Records

The shapes live in `contracts/org/` beside the org brain's, with golden fixtures, so the hub and the Rust code test against the same files ([org-contracts.md](org-contracts.md)).

*   **The fleet envelope.** Fleet records are not the org brain's notes, so they have their own envelope: `protocol`, `id` (a ULID), `org_id`, `kind`, `seq`, `version`, `base_version`, `written_at`, `cyber_version`, `min_cyber_version`, `author` (`{kind: "person" | "node", id}`), `deleted`. A node reads the envelope first, then the body. The hub writes `seq`, `version` and `written_at`; the rest is written by the primary.
*   **The stream** is `fleet:<org_id>`, a new variant of the org brain's stream. Notices on the socket are the org brain's `{"type":"seq","stream":"fleet:<org_id>","seq":N}`. The copy's manifest is the org brain's `Manifest`, with its check widened to the fleet stream.
*   **Record kinds:**

    | Kind | Body |
    |---|---|
    | `fleet-rule` | `rule_id` (a ULID minted when the rule is marked), `action`, `match`, `command`, `args`, `unless`, `repo` (remote URL only), `reason`, `measured {calls, share, days}` |
    | `fleet-lesson` | `lesson_id`, `text` |
    | `fleet-stop` | `target` (`{rule_id}` or `{kind}`), `ends_at`, `reason` |
    | `fleet-settings` | `bound_secs`, `removal_bound_secs`, `on_stale` (`matched` or `all`) |
    | `fleet-keyset` | `keys: [{key_id, public_key, alg: "ES256", scope: "fleet", label}]`, `recovery: {public_key, alg: "ES256"}`, `prev_keyset_hash`, `signed_by` (a `key_id` or `recovery`), `sig`; checked by every node from 1.3.1 |
    | `fleet-signature` | `signs: {id, version, hash}`, `counter`, `prev_hash`, `key_id`, `sig` (1.3.3) |
    | `fleet-snapshot` | `as_of_seq`, `set_hash`, `counter`, `key_id`, `sig` (1.3.3) |

*   **Removing** a record is a new version with `deleted: true`. An edit on the primary that changes a rule's match is a new `rule_id` and the old one deleted, so it is a loosening.
*   **Wire bodies** (not envelope records): `join`, `join-reply {org_id, set_seq}`, `heartbeat`, `heartbeat-reply {head, retry_window_secs, api}`, `report`, `write`, `write-result`. A `write` from the primary carries one of: a stream record; `join-key {key_hash, attended, ephemeral, expires_at, uses}`; `revoke {node_id | key_hash}`; `restore {node_id}`; `primary {node_id}`, which the hub applies only after a confirmation on the hub page.
*   **Endpoints**, each request signed with the node key (`hub-signin.md`): `POST /fleet/join`, `POST /fleet/heartbeat`, `POST /fleet/changes` (the org brain's `changes_request` on the fleet stream, with an optional `as_of` for a snapshot's set), `POST /fleet/report`, `POST /fleet/write` (the primary's node key only), `GET /fleet/socket` (1.3.2). The hub page uses the person's sign-in.
*   **What 1.3.1 fixes and what it does not.** 1.3.1 fixes the envelope and the 1.3.1 kinds, the self-signed key set among them. `fleet-signature` and `fleet-snapshot` arrive in 1.3.3 with `min_cyber_version` set to 1.3.3, so a 1.3.1 node holds them as `too_new`, together with the loosenings they sign: an older node stays stricter.
*   **API versions.** Every reply carries the hub's `api`. The hub serves the fleet API at its current version and the one before. A node that gets `api_mismatch` keeps its copy, goes stale instead of failing, and says "upgrade Cyber" in `status` and `doctor`. `too_new` is about records; `api_mismatch` is about the API.

### Decision A: where the fleet's rules come from

The maintainer's decision: the hub holds the fleet's rules, one primary publishes them, only the rules the person marks go out, and Cyber is built so the person remembers to mark them.

*   **The hub holds the set.** The fleet's rules are records on the hub. Every node reads the set, the primary included. Each machine's own rules stay its own. A primary that is offline, lost or replaced leaves the set on the hub, and nodes keep it.
*   **One primary.** `cyber fleet init` makes the first primary. `cyber fleet primary`, at a terminal on another attended machine and confirmed on the hub page, moves the role; the old primary's node key loses its write right.
*   **Only marked rules go out.** The primary publishes a kept rule or lesson only once the person marks it for the fleet. Tightenings publish at once. A lesson goes to the to-sign list too, because it is text every agent will read; in a bundle it applies directly. A loosening, such as unmarking a rule, lowering its action or editing its match, goes into the **to-sign list** ([Decision B](#decision-b-signed-loosening)); until it is signed, nodes keep the old rule, and for an edit both versions, so the stricter one wins.
*   **Measured before it is published.** A guard rule is replayed on the primary's history with the same bar as any rule ([guard-rules.md](guard-rules.md#measuring-before-acting)) and refused over it. A rule with fewer than 200 calls in scope publishes at `warn`; the hub page and `cyber fleet status` then show, from the nodes' `rule_count`, what share of unattended calls it would have refused, and the person raises it once that is under the bar. Raising is a tightening. Stops are not measured: a stop is meant to refuse. Lessons are text and are not measured.
*   **Asked at the keep.** Once the person has marked a first rule on this machine with `cyber fleet mark` (which makes `fleet/marks.json`), or the machine is the fleet's primary, `cyber lessons keep` at a terminal asks one more thing: this machine only, or the fleet too. In Cyber.app, the rules screen offers the same choice through the app's person-confirmed sheet. Rules kept in session, or by `auto_keep`, arrive undecided, because an agent cannot answer a person-only question.
*   **Undecided rules are listed until decided.** `cyber fleet rules pending`, `cyber fleet status` and the morning view list rules kept on the primary with no fleet answer, oldest first, with how many days each has waited and how many of the primary's own automated and sub-agent calls each would have matched in the last 30 days. A rule that matches unattended work is listed first.
*   **Marking is the person's.** `cyber fleet mark <rule> --fleet|--this-machine` needs a terminal and refuses under an agent marker; the app uses its person-confirmed sheet.

#### Who may change the fleet

| Change | From |
|---|---|
| Mark or unmark rules and lessons, send or lift a stop, change settings, mint join keys, revoke a node | the primary: a person-only command, sent with the primary's node key |
| Send a stop with an end at most 24 hours away, revoke or restore a node, ask for a loosening | the hub page, signed in with a passkey (`hub-signin.md`) |
| Sign a loosening | the primary, or another attended machine whose signing key is in the key set |
| Read the set, report its own counts | every node key |

The hub refuses a `write` from any other node key. Join keys are registered only by the primary's node key, so a stolen hub sign-in cannot add nodes.

### Decision B: signed loosening

The maintainer's decision: signed loosening is in 1.3, in 1.3.3. Holds come in 1.3.4. Before 1.3.3, a loosening reaches a node by a person re-joining it (a join takes the current set, [Applying a copy](#applying-a-copy)), by a new bundle with `--replace`, or by a stop reaching its end time.

*   **What must be signed:** the loosenings in [Applying a copy](#applying-a-copy), and every fleet lesson from the hub. Adding a rule, raising an action, sending a stop, lowering the bound and raising `on_stale` are tightenings and apply unsigned ([common.md](common.md#which-direction-is-loosening)).
*   **Signed on the person's machine, never on a hub page.** An authenticator does not show what it signs, so a page served by a hub that is broken into could show one record and have another signed. So the hub page can only ask for a loosening. `cyber fleet sign`, at a terminal on the primary, lists the to-sign list and shows each item's effect resolved against the primary's own copy and marks: the rule text removed or changed, the stop lifted and its end, the lesson's full text. It refuses an item whose target the primary does not hold. On confirmation `cyber-sync sign` signs it. Cyber.app does the same through its person-confirmed sheet. The signature goes to the hub through the outbox.
*   **Signing keys** are ECDSA P-256 (`ES256`) keys on the person's attended machines, kept in the OS key store: the login keychain on macOS, the Secret Service on Linux, the Credential Manager on Windows. Where there is none, they are kept in `fleet/keys/`, locked with a passphrase. `cyber fleet init` makes the first. `cyber fleet keys add` on another attended machine makes another, and a key already in the set signs the change.
*   **The fleet recovery key** is derived with HKDF-SHA256 from a recovery code of 128 random bits, shown once by `cyber fleet init` and read only by local Cyber code. Its public key is on the hub, so the code's length is what stops an offline guess. The derivation is HKDF-SHA256 with salt `cyber-fleet-recovery` and the `org_id` as info, the 32 bytes reduced modulo the P-256 order and refused if zero; item 15's test vectors fix it. It signs only key-set changes, so a person who loses every signing key keeps their fleet. Turning the derived bytes into a P-256 key needs `p256`, which `ring`'s public API does not offer; its licence is in [The node side](#the-node-side-cyber-sync).
*   **The key set** is a list of keys, each with a scope; in 1.3 every scope is the whole fleet, and 1.4 adds keys that cover one team. Each version carries its own signature: the first by the fleet recovery key, each later one by a key in the version before. Every node checks the key set's chain from 1.3.1, starting from the version whose hash is the join key's fingerprint.
*   **The format.**
    *   **A record's hash:** SHA-256 of its RFC 8785 canonical JSON, without `seq` and `written_at`, which the hub writes.
    *   **What is signed:** the canonical JSON of the signature record itself without `sig`, `seq`, `version` and `written_at`, which the hub writes, so `signs` (the target's id, version and hash), `counter`, `prev_hash`, `key_id` and `org_id` are all under the signature. A key set signs the same way.
    *   **The signature:** ES256, raw `r||s`, in base64url.
    *   **Public keys:** SEC1 uncompressed points, in base64url.
    *   **`prev_hash`:** the hash of the previous `fleet-signature` or `fleet-snapshot` record, `sig` included. The first points to the key set's current version.
    *   **The node** keeps its last applied counter and hash in `fleet/hub/chain.json`.
*   **Chained, in order.** Each signature names the record and version it signs, carries a counter, and holds `prev_hash`. A node applies them in order and keeps out a gap, a repeat or a wrong `prev_hash` as `chain`, so an old signed removal cannot be replayed after the rule was added back. The hub accepts one signature per `prev`, so the chain cannot fork.
*   **Signed snapshots.** A node stuck on `chain` recovers from a signed snapshot: `as_of_seq`, the hash of the whole set as of that `seq`, and a counter, all under the signature of a key in the key set. The primary signs one with every `cyber fleet sign`, and on demand with `cyber fleet sign --snapshot`. A stuck node cannot check `prev_hash`, so it checks the signature and refuses a snapshot whose counter is not above its last, or whose `as_of_seq` is below the `seq` of its last applied signature. It then fetches the set as of `as_of_seq` (`changes` with `as_of`), checks it against the hash, and applies every record after `as_of_seq` through the usual path, so a rule added since stays.
*   **What a node checks:** the signature against a key in its pinned key set whose scope covers the record, the counter, and the chain. A check that fails leaves the stricter state in force and is logged. The crates do cryptography, not networking, and live only in `cyber-sync`, which verifies before it writes the copy. `cyber-core` gains no crypto crate.
*   **What signing does not stop.** The hub sets the head. It can withhold one record while serving the rest, or show different nodes different sets, and the nodes stay fresh. Signatures stop a hub from loosening; they do not make it deliver. The fleet view is served by the hub too, so it cannot be the check. The one check outside the hub is the primary's own: `cyber fleet status` on the primary warns when its copy lacks a record it published. This limit is stated, not solved.

#### Joining and keys

*   **Minting a join key.** `cyber fleet key new [--reusable] [--expires <duration>] [--uses <n>] [--ephemeral] [--attended]`, person-only on the primary, makes a key that carries the hub's address, the `org_id`, the fingerprint of the key set (the hash of its first version), the attended flag and a secret, and registers the secret's hash with the hub together with the flag, the expiry, the use limit and whether it is ephemeral. Keys are one-use by default, reusable keys expire within 90 days, and every key has a use limit. The hub page lists keys, with every node each joined, and revokes them.
*   **No trust on first sight.** `cyber fleet join` refuses a key set whose chain of signed versions does not start at the key's fingerprint. Only the primary, which made the key set, trusts it without a check. Whoever can change a join key in transit, in an image or a boot script, can point a node at another hub: keep join keys with the same care as other secrets.
*   **A join key lets a machine read the fleet's rules.** It signs nothing and loosens nothing. It is read from a file or stdin, never from the command line.

### Decision C: how a change reaches a node

The maintainer's decision: a live connection per node, built in 1.3.2. Designed for 1,000 nodes, checked by `scripts/fleet-load` at 1,000 and at 10,000, on the hosted hub and on a self-hosted one.

```text
 cyber-sync (node)                                   Hub
 ─────────────────                                   ───
 1. HTTPS  changes(after = last seq) ──────────────▶ records (cached by org, after, head)
    ◀────────────────────────────── changes (paged)
 2. WSS    upgrade, signed with the node key ─────▶ one object per org_id, accepts and sleeps
 3. every 30 s  "ping" ────────────────────────────▶ answered by the runtime with "pong:<head>"
    ◀──────────────────────────── "pong:<head>"      without waking the object
 4. a rule, stop or key change is written ─────────▶ object sets "pong:<head>", notifies each socket
    ◀──── {"type":"seq","stream":"fleet:<org_id>","seq":N}  (no record)
 5. wait at random (0 to 2 s for a stop), then step 1
 6. check each record and signature, write the copy, write confirmed.json
 7. HTTPS heartbeat (every 60 s without a socket) ─▶ reply {head, retry_window_secs, api}; behind → step 1
    (a pong whose head is ahead of the copy also → step 1)
```

**Pulling is the guarantee; the socket adds speed.** Without a socket, step 7 catches a node up within about 90 seconds of a change. With one, the next `pong:<head>`, within 30 seconds, shows a missed notice and the node fetches. The socket makes a stop arrive in about a second, and its `pong:<head>` lets a connected node confirm without an HTTPS heartbeat.

**The socket carries notices, never records.** A notice says only "the fleet stream is now at seq N", as the org brain's notice does ([org-contracts.md](org-contracts.md#what-cyber-sync-exchanges-with-the-hub)). The node fetches with the same request it makes at start-up and after every reconnect, so there is one path for data, and a notice lost while a node was disconnected costs nothing.

**No herd after a write.** Each node waits a random time after a notice before it fetches: 0 to 2 seconds for a stop, 0 to 30 seconds for anything else. `changes` responses are cached in front of the hub's object, by organisation, `after` and head (the Cache API on Cloudflare, an in-process cache on `workerd`), so the fetches after a write cost one computation and almost no requests to the object.

**No stampede on reconnect.** The wait before attempt k is a random time between 0 and min(60 s, W × 2^k), where W is the `retry_window_secs` the hub sent in its last reply, sized to the fleet: `max(10, nodes / 400)`. Each reconnect is an upgrade and a fetch, so 10,000 nodes spread over 25 seconds make about 800 requests a second, under the 1,000 limit. A close with code 1013 and a number of seconds in its reason makes the node wait at least that long. A join has had no reply yet, so its first attempt waits 0 to 10 seconds.

#### For `org-hub.md`

The hub's insides are `org-hub.md`'s, within these constraints:

*   **One Durable Object per organisation** holds the fleet stream and every node's socket through WebSocket hibernation. Records live in its SQLite storage only, with no D1 or R2, so one `workerd` process holds a whole self-hosted hub. Past the 32,768 sockets one object allows ([state API](https://developers.cloudflare.com/durable-objects/api/state/)), splitting sockets over several objects is the way out; it is not built in 1.3.
*   **The automatic reply** is updated to `pong:<head>` on each write ([Workers best practices](https://developers.cloudflare.com/workers/best-practices/workers-best-practices/)). If the spike shows it does not hold after hibernation or on `workerd`, connected nodes keep the 60-second HTTPS heartbeat.
*   **Heartbeats** read the head in the object. At 1,000 nodes in 1.3.1 that is about 17 requests a second, 1.44 million a day, and the object stays awake. With the socket in 1.3.2, connected nodes send a heartbeat every 10 minutes instead: 144,000 a day. The node's row is rewritten only when a field other than a time changes, and its time fields at most once every 10 minutes. `org-hub.md` prices both against Cloudflare's list of the day before the hosted beta opens, and publishes it.
*   **Revoking** answers `403 revoked` and closes the node's socket with code 4003.
*   **Self-hosting** runs the same code on one `workerd` process, behind a reverse proxy that ends TLS, backed up by copying its SQLite files. `workerd`'s clustering is experimental, so a self-hosted hub is one machine. The contract (the HTTPS bodies and the socket's notices) names no Cloudflare product, as [the plan's decision 1](../plan-1.3.md#decisions) requires.

#### For `org-sync.md`

`cyber-sync`'s process is `org-sync.md`'s, within [`cyber` and `cyber-sync`](#cyber-and-cyber-sync), [Staleness](#staleness) and [The node side](#the-node-side-cyber-sync). Its service files reuse the launchd and systemd writers that `cyber schedule` has today, moved into one shared module.

#### The node side (`cyber-sync`)

*   **One client for HTTPS and the socket.** `reqwest` 0.13 for HTTPS and `reqwest-websocket` 0.6 for the socket, so both use one TLS setup, one proxy setup and one set of trusted roots. A node behind a company proxy that reached the hub over HTTPS but not over the socket would otherwise look healthy and miss every notice.
    *   `reqwest` 0.13 uses rustls with `rustls-platform-verifier`, so a node trusts what its operating system trusts, a company's own root included. It reads `HTTPS_PROXY`, `ALL_PROXY` and, on macOS, the system proxy.
    *   `reqwest-websocket` (MIT) upgrades a `reqwest` request with `tungstenite` underneath. It is kept by one person; if it stops being kept, the same thing is `reqwest`'s `Response::upgrade` and `tungstenite`'s `WebSocketStream::from_raw_socket`, which `cyber-sync` can hold itself.
    *   **The crypto provider is `ring`**, not `reqwest`'s default `aws-lc-rs`, whose `aws-lc-sys` brings a C build and licences outside `deny.toml`. `ring` also verifies and makes the signatures; `p256` is used only to turn the fleet recovery code into a key, which `ring`'s public API cannot do. `cyber-sync` installs `ring`'s provider as its first line ([tokio-tungstenite #336](https://github.com/snapview/tokio-tungstenite/issues/336) shows the panic otherwise).
    *   **Licences.** `rustls-webpki` is ISC, `ring` is `Apache-2.0 AND ISC`, and `subtle`, which `rustls` itself and `p256` both bring, is BSD-3-Clause. The root `deny.toml` allows neither today (`app/deny.toml` allows ISC). The maintainer approved both on 2026-12-12, and the pull request that adds `cyber-sync` adds them. A probe of this closure (`reqwest` 0.13 with `rustls-no-provider`, `reqwest-websocket` 0.6, `rustls` with `ring`, `p256`, `hkdf`, `keyring` 4 with its default stores, `libc`) passes `cargo deny check licenses` on Linux and macOS, x86_64 and aarch64, with those two added and nothing else: `keyring`'s Linux store (`zbus`) brings no new licence. Only `cyber-sync` depends on any of these.
    *   **One thread.** A `tokio` current-thread runtime.
*   **Connecting.** The upgrade is signed with the node key, as every request is. Before it, and after every reconnect, the node fetches everything after its last `seq`.
*   **Knowing the connection is alive.** The node sends `ping` every 30 seconds and expects `pong:<head>` within 10. A missing `pong`, a closed socket or a failed fetch drops the connection and starts the backoff.
*   **What the socket costs a node:** one idle TLS connection and a 4-byte `ping` payload every 30 seconds, with its frame and the reply.

### Self-protection

The copy, its confirmation and the pins decide what a node refuses, so the guard's [self-protection](guard.md#self-protection) rules gain:

*   an agent's reads and writes under `$CYBER_HOME/fleet/`;
*   an agent's call to any person-only fleet command: `join --replace`, `leave`, `apply --replace` and `--remove`, `mark`, `stop`, `settings`, `primary`, `key new`, `keys add`, `keys remove`, `revoke`, `sign`, `override`, `recover`, `init`, and every `cyber-sync` subcommand but `run`, `send` and `join`, each of which also needs a terminal and refuses under an agent marker. A first `join` or `apply`, and `cyber-sync join`, are not on the list, because agents legitimately start sandboxes that join; they refuse under an agent marker, and on a machine with interactive history unless run at a terminal ([A node](#a-node)).

On an unattended node, [fleet-hooks.md](fleet-hooks.md#self-protection) adds the managed files and the root step.

Person-only commands also need a terminal and refuse under an agent marker, as `cyber accept` does. dsh, Muse and Command Code set no marker, so self-protection is what refuses them. This keeps out mistakes and misled agents, not an attacker with a shell running as the person ([guard.md](guard.md#non-goals)).

### Releases

| Minor | What of this design it builds |
|---|---|
| 1.3.0 | The node with no hub: `fleet-hooks.md`'s hooks, the fleet rule set, failing closed, the bundle, applying a copy with every loosening kept out, the unguarded count with `no_hook`, `policy`, `failed_ran` and `unknown`, `flush` to a file, Decision A's marking and reminders, fleet lessons in the start block, self-protection for `fleet/`. |
| 1.3.1 | The hub and `cyber-sync`: `cyber fleet init`, the first signing key and the fleet recovery key, the self-signed key set checked on every node, join keys with the key-set fingerprint, joining, moving and revoking, the records and endpoints, the heartbeat with the head, reports, the to-sign list (only the key set is signed yet), the hub page as the fleet view. |
| 1.3.2 | Decision C's live connection, stops with an end at most 24 hours away, stale refusal and `on_stale`, the override, the degraded counts, the fleet view in the CLI and app (`fleet-view.md`) with `secret_count` and `repeat_count`. |
| 1.3.3 | Decision B's signatures: `cyber fleet sign`, more signing keys, `fleet-signature`, signed hub lessons, the chain, signed snapshots, recovery. |

## Alternatives Considered

Each was weighed while drafting or in the research for [the 1.3 plan](../plan-1.3.md#review), and rejected for the reason given.

### Joining and identity

#### One-use join keys, each minted with a passkey

*   **Pros**: each node is approved on its own.
*   **Cons**: a script that starts a thousand sandboxes needs a thousand passkey touches.
*   **Reason for Rejection**: it breaks the first journey at fleet size. A reusable join key with an expiry and a use limit is approved once.

#### Join keys minted on a hub page

*   **Pros**: no command on the primary; works from any browser.
*   **Cons**: the key's key-set fingerprint would come from a page the hub serves, so a hub that is broken into could hand new nodes its own keys.
*   **Reason for Rejection**: a fingerprint is only worth checking if it comes from the person's own machine.

#### A signed record for moving hubs

*   **Pros**: a node moves without a person at it.
*   **Cons**: more security code, for a step taken rarely.
*   **Reason for Rejection**: a move drops the old copy, which a person should do; `join --replace` at the node is one command, and a thrown-away node simply joins the new hub when it is next made.

### Where the fleet's rules come from

#### Only the hub holds them, with no primary

*   **Pros**: one place where fleet rules live; any of the person's machines can add one.
*   **Cons**: any node key that may write can tighten the whole fleet; a lesson kept on the laptop reaches no sandbox until the person publishes it again.
*   **Reason for Rejection**: it fails when the person forgets, and it widens who can write. The primary is the one writer, and the question at the keep makes forgetting visible.

#### Only a primary publishes, with no set on the hub

*   **Pros**: nothing to store on the hub.
*   **Cons**: the primary must be online to publish.
*   **Reason for Rejection**: a lost or offline primary leaves the fleet with no source of rules. The hub keeps the last published set.

#### Every node publishes its own kept rules, merged on the hub

*   **Pros**: no single place to edit.
*   **Cons**: unattended nodes receive almost no corrections; a misled agent on one node that gets a strict rule kept sends it to every node.
*   **Reason for Rejection**: one compromised or confused node could tighten the whole fleet, and undoing that is a loosening.

#### Every kept rule goes to the fleet unless marked "this machine only"

*   **Pros**: no step to forget.
*   **Cons**: a rule that fits only the laptop, such as "run the simulator before reporting", reaches the fleet first, and taking it back is a loosening.
*   **Reason for Rejection**: a wrong rule on a thousand nodes costs more than a missing one, and the pending list makes forgetting visible.

#### Rings and automatic rollback for new rules

*   **Pros**: a bad rule reaches a few nodes before all of them.
*   **Cons**: a rollout system, its health signals and its rollback, for a fleet of one person.
*   **Reason for Rejection**: for 1.3, a rule is measured on the primary, publishes at `warn` when unmeasured, is compiled on each node before it applies, and `rule_count` shows its effect before the person raises it. Rings can come with organisations in 1.4.

#### Writing the fleet's rules into each agent's managed settings

*   **Pros**: the vendors' own channels outrank everything and resist tampering.
*   **Cons**: Cyber's rules match commands in ways a vendor's permission patterns cannot say, and [invariant 7](../site/src/architecture.md#invariants) forbids any path that writes an agent's permission rules.
*   **Reason for Rejection**: `fleet-hooks.md` writes Cyber's hooks into the managed channel, and the rules stay in Cyber's own files.

### Signed loosening

#### No loosening in 1.3: stops end on their own, removals wait for a re-join

*   **Pros**: no hub, broken into or not, can loosen anything, and there is no signing code.
*   **Cons**: a wrong rule that blocks real work on a thousand nodes is undone only by re-joining every node.
*   **Reason for Rejection**: adopted for 1.3.0 to 1.3.2, replaced in 1.3.3 by the maintainer's decision.

#### The hub may loosen until holds ship

*   **Pros**: removals and early lifts apply at once, with no signing code.
*   **Cons**: for all of 1.3, whoever holds the hub, or the person's sign-in to it, can lift every rule and stop on every node.
*   **Reason for Rejection**: it breaks [common.md](common.md#rule-3-tightening-takes-effect-at-once-loosening-needs-a-local-accept-on-each-machine)'s rule 3 on every node at once.

#### Passkeys on a hub page

*   **Pros**: keys the person already has, synced across devices, with no key store code in Cyber.
*   **Cons**: the page that asks for the signature is served by the hub, and an authenticator never shows what it signs, so a hub that is broken into could have the person sign a record they did not see. Self-hosted hubs on any domain also rule out a native app using the person's passkeys.
*   **Reason for Rejection**: the signature must guard against the hub, so the hub cannot be the place it is made.

#### A timestamp role, as The Update Framework has

*   **Pros**: a client can tell when it is shown an old state, or a newer one is withheld.
*   **Cons**: the timestamp is signed by an online key, which here could only be the hub's.
*   **Reason for Rejection**: the hub is the party the signatures guard against. The chain stops replay. Withholding stays possible, and is stated as a limit in [Decision B](#decision-b-signed-loosening).

#### Threshold signing and a public log of key changes

*   **Pros**: no single lost or stolen key decides; a hub that serves different keys to different nodes can be caught.
*   **Cons**: a signing ceremony and a log to run, for a fleet with one person in it.
*   **Reason for Rejection**: one person has nobody to share a threshold with. The key set is a list of keys with scopes, so 1.4's two-person loosening adds a threshold without a new format.

### How a change reaches a node

#### Short polling every 5 seconds

*   **Pros**: plain HTTPS that any hub and any proxy serves.
*   **Cons**: 1,000 nodes make 200 requests a second, nearly all empty; 10,000 make 2,000.
*   **Reason for Rejection**: the cost grows with the fleet while the stop's 10 seconds stays fixed. A heartbeat every 60 seconds keeps the guarantee at a twelfth of the requests, and the socket brings stops in a second.

#### Long polling

*   **Pros**: a stop arrives in about a second over plain HTTP.
*   **Cons**: the hub holds one waiting request per node; on Cloudflare that again needs a Durable Object, and a held request keeps it awake, where a hibernated WebSocket does not.
*   **Reason for Rejection**: the same object for more cost, and nodes behind something that drops held requests would need a second path.

#### Server-sent events

*   **Pros**: one-way push over HTTP, which is all a notice needs.
*   **Cons**: buffering proxies hold events back, and Durable Objects hibernate only WebSockets.
*   **Reason for Rejection**: the cost of long polling, with the proxy problem the socket already has.

#### Stops over pulling alone in 1.3.1

*   **Pros**: the stop and stale refusal ship one minor version earlier, without the socket.
*   **Cons**: a stop takes up to 90 seconds instead of 10.
*   **Reason for Rejection**: the plan puts the stop with the live connection in 1.3.2, so the stop ships meeting its 10-second goal. Pulling still delivers it when a notice is lost.

#### `tokio-tungstenite` beside `reqwest`

*   **Pros**: a widely used WebSocket crate.
*   **Cons**: it brings its own TLS and proxy setup, so the socket and HTTPS would trust different roots and honour different proxies.
*   **Reason for Rejection**: a node that reached the hub over HTTPS but not over the socket would look healthy and miss every notice.

#### `aws-lc-rs`, `reqwest`'s default provider

*   **Pros**: the default, with no setup.
*   **Cons**: a C build, and licences outside `deny.toml`'s list.
*   **Reason for Rejection**: `ring` covers TLS and the signatures in one library.

### Staleness

#### Never refuse when stale

*   **Pros**: a hub outage never stops work anywhere.
*   **Cons**: an unattended node cut off from the hub never learns of a stop, and nobody is watching it.
*   **Reason for Rejection** for unattended nodes only: a stop a cut-off node can miss forever is not a stop. Attended nodes keep working, because the person is there.

#### Refuse only calls already at `ask` or `block`

*   **Pros**: refuses the fewest calls during an outage.
*   **Cons**: on a headless agent `ask` already refuses and `block` already refuses, so it changes nothing; a rule at `warn` that a missed stop would have raised still runs.
*   **Reason for Rejection**: it adds nothing where it is meant to act.

#### An armed stale action per rule

*   **Pros**: the person says, rule by rule, what a stale node refuses.
*   **Cons**: one more decision per rule, and every rule left unset is unprotected.
*   **Reason for Rejection**: one fleet setting, `on_stale`, covers it with nothing to set per rule.

#### A break-glass override token for scripts

*   **Pros**: a script can lift staleness on many nodes without a person.
*   **Cons**: a standing credential on nodes that an agent there could read, which is what the agent-marker rule keeps out.
*   **Reason for Rejection**: a person reaches a node with `ssh -t`, and lifting staleness across the fleet is raising the bound or lowering `on_stale`, which are signed.

### The hub's runtime

#### A self-hosted hub in Rust (axum and SQLite)

*   **Pros**: one binary, no JavaScript runtime, the language of the rest of Cyber.
*   **Cons**: two hub codebases and two test suites against one contract, and every hub change made twice.
*   **Reason for Rejection**: one codebase on Cloudflare and `workerd` is cheaper to keep right. It is the fallback if the `workerd` spike fails.

--------------------------------------------------------------------------------

## Risks and Mitigations

| Risk | Impact | Mitigation | Owner |
|---|---|---|---|
| A join key is changed in transit, in an image or a boot script | a node joins another hub and sends it counts | keys carry the key-set fingerprint; the hub page lists every node each key joined; keys expire | this design |
| The hub is broken into | it tightens the fleet, withholds records, cuts nodes off with false revokes, reads counts and the rule text, puts up to 120 characters in a rule's reason | nodes refuse any unsigned loosening and unsigned hub lessons; signing never happens on a hub page; withholding is a stated limit, checked only on the primary; revoked nodes keep asking | this design |
| A hosted-hub outage | every unattended node goes stale and refuses matched calls | the hosted bound is longer and published; `on_stale = matched` refuses only what a fleet rule or a risky kind matches | `org-hub.md` |
| More than 32,768 sockets in one organisation | the object refuses new sockets | nodes keep pulling; splitting sockets is the named way out | `org-hub.md` |
| The 1,000 requests a second soft limit | slow fetches after a write or a restart | random wait after notices, cached `changes`, a retry window sized to the fleet | this design, `org-hub.md` |
| `workerd` does not hold sockets or the automatic reply as Cloudflare does | self-hosted hubs need heartbeats or fail | a spike before 1.3.1's code; HTTPS heartbeats as the fallback; axum and SQLite as the last resort | `org-hub.md` |
| `reqwest-websocket` stops being kept | no socket on new `reqwest` versions | `Response::upgrade` with `tungstenite`, held in `cyber-sync` | `org-sync.md` |
| A dependency update brings a licence outside `deny.toml` | `cargo deny` fails in CI | the update waits; a new licence is the maintainer's to approve | the maintainer |
| Every signing key and the recovery code lost | no loosening can be signed | the fleet stays at its strictest; a person re-joins nodes, or makes a new fleet | this design |
| No outside fleets join ([decision 17](../plan-1.3.md#decisions)) | 1.3.1's hub is built for nobody | the maintainer decides before 1.3.1's code | the plan |
| Thin unattended data (7 automated sessions in P0) | the bound and measurement are guesses | `rule_count` measures rules on the fleet; 1.3.0's report measures coverage | this design |
| Agents the guard does not cover (Muse, Command Code, Codex outside shell, patches and MCP) | the count shows gaps the fleet cannot close | listed as unread or `no_hook`, never as zero | `fleet-hooks.md` |

## Non-Functional Requirements

### Security

What each party can do, and what stops it:

| If this is taken over | It can | It cannot | Because |
|---|---|---|---|
| The hub | Add rules and send stops (tightening), withhold records or show nodes different sets, cut nodes off with a false revoke (unattended nodes then refuse matched calls), read the counts and the fleet's rule text, put text in a rule's reason | Loosen a node, put a lesson into an agent's context, serve an old version of a record, roll a node back with an old snapshot, change the key set, get a signature on a record the person did not see | Nodes check signatures, classify loosening themselves, need a signature for hub lessons, and check the chain; signing happens only on the person's machine, which shows the effect from its own copy |
| The person's hub sign-in | Send stops of at most 24 hours, revoke nodes, ask for loosenings | Sign a loosening, register a join key, write rules or settings | Writes come only from the primary's node key; signatures need a signing key |
| The primary | What the person can do | Nothing more | It is the person's machine; taking it over is taking over the person, as with `cyber accept` |
| An agent on the primary | Keep rules (they arrive undecided) | Mark, stop, change settings, sign, mint keys, move the primary, join it to a hub | Person-only commands and self-protection; not a boundary ([guard.md](guard.md#non-goals)) |
| A node key | Read the set, send false counts for its node | Write to the fleet, loosen a node, read other nodes' records | The hub accepts writes only from the primary's key |
| An agent on a node | Join an empty machine with no interactive history, where no agent marker is set, to a hub of its choosing; edit the node's files | Replace or leave a fleet, override staleness, loosen another node | Person-only commands and self-protection; an agent running as the person can still edit files, which this design does not claim to stop |
| A join key | Join nodes, and so read the fleet's rule text, until its expiry or use limit | Loosen anything, sign anything | It joins; the hub page lists the nodes it joined and revokes it |
| The network between | Delay or block traffic, which makes unattended nodes stale so they refuse matched calls; see timing and sizes | Read or change records | TLS with the platform's roots |

*   **Person-only commands** are listed once, in [Self-protection](#self-protection).
*   **The signing code** has a review from outside the project, against its published test vectors, before the hosted hub accepts nodes from the public.

### Privacy

*   Only the fields in [What leaves a node](#what-leaves-a-node) leave a machine; a test fails on any other, and every value passes the redaction fixtures.
*   The rules and lessons the person marks are on the hub by that choice, and readable by any machine holding a join key. On the hosted hub they are covered by its terms. Removing one is a loosening and needs a signature.
*   Node reports carry counts by kind and rule id, never what ran.

### Performance

*   **Hooks.** The guard and the start hook read the copy and `confirmed.json` as files and never wait on the network. Their p99 time stays within 5 ms of 1.0's with the hub up, down or unreachable, measured by `cyber-bench`'s hook-timing run ([Open Questions](#open-questions)).
*   **`cyber-sync` on a node:** one current-thread runtime, one idle TLS connection. Targets, checked in the Verification Plan: under 30 MB of resident memory, and under 1 second of CPU an hour when nothing changes.
*   **The hub:** the request counts and limits in [For `org-hub.md`](#for-org-hubmd).
*   **Reconnects and fetches:** spread by the retry window and the random wait after a notice, under the object's soft limit of 1,000 requests a second.

### Rollout and rollback

*   **Nothing changes until a machine joins or applies a bundle.** With neither, no file under `$CYBER_HOME/fleet/` exists, no hook reads one, and every existing hook test passes unedited.
*   **By minor version** ([Releases](#releases)), each behind the join. The hub serves the fleet API at its current version and the one before.
*   **Records newer than a node** are held as `too_new`, reported, and tried again after an upgrade, so a node on an older Cyber keeps its last good copy and stays stricter.
*   **Rolling back a node:** `cyber fleet leave`. A thrown-away machine needs nothing.
*   **Rolling back a rule:** a signed loosening from 1.3.3; before that, a stop's end time, a new bundle with `--replace`, or deleting it on the hub and re-joining the nodes, which take the current set.

--------------------------------------------------------------------------------

## Detailed Implementation Plan

Grouped by minor version ([Releases](#releases)), each as an ordered list of pull requests that each build and pass the checks on their own. Paths are from the repository root. Code follows [AGENTS.md](../../AGENTS.md): no comments, help text in `about` and `help`.

### 1.3.0: a node needs no hub

Waits for `fleet-hooks.md`'s approval (PR 4), its PR B1 (PR 6), and this design's approval. fleet-hooks.md's PR B1 waits for PRs 3 and 4 here, its PR B2 for PRs 6 and 7, and its PR C for PR 8.

| PR | Items | Waits for |
|---|---|---|
| 1 | 1 (hook timing) | this design |
| 2 | 2, 3 (records and apply) | 1 |
| 3 | 4 (the fleet rule set) | 2 |
| 4 | 5 (failing closed) | 3, `fleet-hooks.md` |
| 5 | 6 (bundle and marking), 7 (start block) | 3 |
| 6 | 8 (the unguarded count) | 1, `fleet-hooks.md` PR B1 |
| 7 | 9 (CLI), 10 (doctor and coverage), 11 (self-protection) | 5, 6 |
| 8 | 12 (bypass set), 13 (docs) | 7 |

#### 1. `crates/cyber-bench/` (Modify)

*   **Type / Scope**: Benchmark.
*   **Proposed Changes**: a `hooks` mode that times `cyber guard check` and `cyber hook` on synthetic payloads, p50 and p99, with no fleet and with a fleet copy (and, once 1.3.2 adds it, with `confirmed.json` stale). Run on `main` first to record 1.0's numbers.

#### 2. `contracts/org/schemas/` and `contracts/org/fixtures/` (Modify)

*   **Type / Scope**: JSON Schema.
*   **Proposed Changes**: `fleet-envelope.json` and `record/fleet-rule.json`, `fleet-lesson.json`, `fleet-stop.json`, `fleet-settings.json`, `fleet-keyset.json`, per [Records](#records). `common.json`'s stream pattern gains `fleet:<ulid>`; `result.json`'s `kind` gains the fleet kinds. For each new schema, `minimal.json`, `full.json`, at least one invalid fixture, and a valid fixture for every enum value, as `crates/cyber-core/tests/org_contracts.rs` requires.

#### 3. `crates/cyber-core/src/fleet.rs`, `crates/cyber-core/src/fleet/{records,apply,loosening}.rs`, `crates/cyber-core/src/lib.rs`, `crates/cyber-core/src/org/{common,local,record}.rs` (Create, Modify)

*   **Type / Scope**: Rust library, no network, no cryptography.
*   **Proposed Changes**:
    *   `fleet::paths(home) -> FleetPaths`: `fleet/node.toml`, `fleet/hub/`, `fleet/local/`, `fleet/outbox/`, `fleet/confirmed.json`, `fleet/keys/`.
    *   `fleet::Node { node_id: Ulid, attended: bool, org_id: Option<Ulid>, hub: Option<HttpsUrl>, keyset_fingerprint: Option<String>, joined_at }`, in `fleet/node.toml`.
    *   `records`: the envelope and kinds, `deny_unknown_fields` on bodies, a lenient envelope read. `Stream::Fleet(Ulid)` in `org/common.rs`; `Manifest::check` accepts the fleet stream in `org/local.rs`; `record::Kind` and `AnyRecord` gain the kinds.
    *   `apply(home, source: CopySource, records: Vec<Envelope>) -> Applied { copy_seq: Count, copy_hash, rejected: Vec<(Count, Reason)> }`, where `CopySource` is `Hub` or `Local` and `Reason` is `Unreadable | TooNew | Compile | UnsignedLoosening | BadSignature | Chain`. Steps 1 to 4 of [Applying a copy](#applying-a-copy); accepted records written with `org::local`'s manifest, one rename.
    *   `loosening::classify(copy, record) -> Tightening | Loosening(LooseningKind)`, with every case in [Applying a copy](#applying-a-copy). In 1.3.0 every `Loosening` is kept out.

#### 4. `crates/cyber-core/src/guard.rs`, `crates/cyber-core/src/guard/check.rs`, `crates/cyber-core/src/guard/tests.rs` (Modify)

*   **Type / Scope**: Rust library.
*   **Proposed Changes**:
    *   `Compiled` gains `fleet: RuleSet`, compiled from both copies' rules, never passed to `candidate`, `merge` or the accepted hash; `read_trusted` and `accept_all` ignore it.
    *   `machine_rule_from` takes a `layer` argument; fleet rules use `"fleet"` and refuse a folder `repo`.
    *   Both copies' `manifest.json` and `fleet/node.toml` are `Source` entries, so `is_fresh` notices them.
    *   `evaluate` checks `in_force` and `fleet` and takes the stricter action; a stop raises its target to `block` while `now < ends_at`, checked per call.
    *   On an unattended node, built-in kinds act at their default action with no measuring hold, every call is treated as headless, and `compile_with` sets `Compiled.fail` to `Fail::Closed`, so the in-process watchdog and every plugin that reads `compiled.json` fail closed too.
    *   Tests: a fleet rule acts at `block` on a node with no history; removing one never enters `waiting`; the accepted hash is unchanged by a fleet copy; a stop ends at `ends_at` without a recompile.

#### 5. `crates/cyber/src/cmd/guard.rs` (Modify)

*   **Type / Scope**: CLI hook entry.
*   **Proposed Changes**: `check` fails closed on an error from `guard::for_check` when `fleet/node.toml` says unattended (today it is `Fail::Open` at lines 177 to 180, the one path that does not read `Compiled.fail`). On an unattended node, the user-level guard is installed with `guard_plan(.., fail_closed = true)`, so each agent's own `onFailure: "block"` or `failClosed` is set. The managed hooks are [fleet-hooks.md](fleet-hooks.md)'s, and fail closed on their own.

#### 6. `crates/cyber-core/src/fleet/{bundle,marks,pending}.rs`, `crates/cyber-core/src/lessons.rs`, `crates/cyber-core/src/accept.rs`, `crates/cyber/src/cmd/lessons.rs`, `app/cyber-app/src/actions.rs`, `crates/cyber-view/src/night/morning.rs` (Create, Modify)

*   **Type / Scope**: Rust library, CLI and app.
*   **Proposed Changes**:
    *   `bundle::write(home, out) -> BundleSummary`: the marked rules and lessons as records, refusing a folder `repo`, an `[allow]` entry or a redaction match, with measurement; a rule with fewer than 200 calls in scope at `warn`.
    *   `marks`: `fleet/marks.json`, `{content_key -> {rule_id, answer: Fleet | ThisMachine | Undecided, kept_at}}`, where `content_key` is the rule's measurement key without its layer.
    *   `pending(home, index: &Index) -> Vec<PendingRule>`: undecided rules, oldest first, with days waited and 30 days of matches on automated and sub-agent calls from `guard::replay_rule(home, index, &index.scopes(), rule, 30, ..)` joined to `session_meta::origins`.
    *   `accept::Action::FleetMark`, through `PersonConfirmed::{terminal_yes, sheet}`.
    *   `lessons::keep_rule` records an undecided mark once the machine is a primary; `cyber lessons keep` at a terminal asks the fleet question; the app's rules screen (`actions.rs` `keep_rule`) offers it through the sheet; the morning view lists pending rules.

#### 7. `crates/cyber-core/src/context.rs` (Modify)

*   **Type / Scope**: Rust library.
*   **Proposed Changes**: `rules_text` takes the local copy's `fleet-lesson`s, and from 1.3.3 the hub copy's signed ones, after the machine-wide kept rules, inside the same budget, dropping the newest fleet lessons first. Tests: a node's start block carries a bundled fleet lesson; an unsigned lesson in the hub copy never reaches it.

#### 8. `crates/cyber-core/src/fleet/unguarded.rs`, `crates/cyber-core/src/guard.rs`, `crates/cyber-core/src/hooks.rs`, `crates/cyber-core/src/coverage.rs` (Create, Modify)

*   **Type / Scope**: Rust library.
*   **Proposed Changes**:
    *   `count_call(home, session: Option<&str>, state: CallState)` also appends one byte to `calls/<day>.sessions/<session>` (`.` in 1.3.0; `s` and `o` from 1.3.2); `activity` keeps reading the daily file; `prune_counts` removes both after 14 days. `log_failure` records the session. Callers in `crates/cyber/src/cmd/guard.rs` pass the session.
    *   `GuardAgent::matcher()` becomes public.
    *   `count(home, index, day) -> Vec<UnguardedRow { day, agent, checked, unguarded: Unguarded { no_hook, policy, failed_ran, unknown } }>` plus `unread: Vec<Agent>` (1.3.2 adds `degraded: Degraded { stale, override_count }`, counted from the session bytes): transcript calls inside the matcher minus answered calls per session, clamped, reasons in order, `no_hook` from `coverage::Context` and `Reason`, `policy` from `fleet-hooks.md`'s check. `override_count` is written as `override` on the wire.
    *   `flush(home, out: Option<&Path>)`: ingests, counts, writes the report.

#### 9. `crates/cyber/src/cmd/fleet.rs`, `crates/cyber/src/main.rs` (Modify)

*   **Type / Scope**: CLI.
*   **Proposed Changes**: `Args` gains an optional subcommand beside today's flattened `--json`; plain `cyber fleet` keeps today's output. Subcommands, each with `about` and `help`:
    *   `bundle --out <file>`;
    *   `apply <file> --unattended|--attended [--replace] [--remove]`;
    *   `rules pending`;
    *   `mark <rule> --fleet|--this-machine`;
    *   `flush [--out <file>]`;
    *   `status [--json]`: the pins, each copy's `seq` and hash, rejected records, pending marks, the unguarded count today, a count that does not add up.

#### 10. `crates/cyber-core/src/doctor.rs`, `crates/cyber-core/src/coverage/report.rs`, `crates/cyber/src/cmd/doctor/coverage.rs`, `crates/cyber-core/src/doctor/security.rs` (Modify)

*   **Type / Scope**: Rust library and CLI.
*   **Proposed Changes**: `doctor` shows `cyber fleet status`'s summary. `doctor --coverage` counts automated sessions on an unattended node toward [coverage.md](coverage.md)'s 99% target instead of listing them apart (`report.rs`'s `Kind::Automated` tally and its line in `cmd/doctor/coverage.rs`). It measures the start hook, as coverage does today.

#### 11. `crates/cyber-core/src/guard.rs` (Modify)

*   **Type / Scope**: Rust library.
*   **Proposed Changes**: [Self-protection](#self-protection)'s paths and commands join the built-in self-protection rules, with a test per command and path.

#### 12. `scripts/bypass-set/` (Create)

*   **Type / Scope**: Shell scripts and a report.
*   **Proposed Changes**: the plan's [goal 1](../plan-1.3.md#the-goal) bypass set: scripted ways around the guard run on a node, counting blocked, logged as `guard-bypass` and unseen; prints JSON.

#### 13. Docs (Modify)

*   **Type / Scope**: Documentation.
*   **Proposed Changes**: `docs/site/src/commands.md` (the new commands), `docs/site/src/security.md` (unattended nodes fail closed; what self-protection adds), `docs/site/src/limits.md` (what the unguarded count does not see), `docs/site/src/architecture.md` (the fleet rule set), `CHANGELOG.md`, and the README's status line in [the plan's promise](../plan-1.3.md#the-promise)'s words.

#### Tests for 1.3.0

In the items above, plus `crates/cyber-core/src/fleet/tests.rs` (Create) and `crates/cyber-core/tests/redaction_fleet.rs` (Create):

*   a bundle round trip;
*   a bundle with one unreadable, one too-new and one uncompilable record applies the other records, including a rule placed after the three bad ones;
*   a looser bundle, or one that adds a lesson, is held without `--replace`, and refused with it under an agent marker;
*   a first `apply` refuses under an agent marker, and on a machine with interactive sessions unless at a terminal;
*   a bundle with another fleet id is refused without `--replace`;
*   per-session call counts and every unguarded reason, including a negative difference;
*   `flush` and bundle records carry only listed fields and pass `fixtures/redaction/` (used, not changed).

### 1.3.1: the hub

Waits for decision 17, `hub-signin.md`, `org-hub.md` (with its `workerd` spike) and `org-sync.md`.

| PR | Items | Waits for |
|---|---|---|
| 1 | 14 (wire schemas and types) | 1.3.0 |
| 2 | 15, 16 (`cyber-sync`, build) | 14, `org-sync.md` |
| 3 | 17 (hub) | 14, `org-hub.md`, `hub-signin.md` |
| 4 | 18 (CLI) | 15 |
| 5 | 19 (ship `cyber-sync`), 20 (docs) | 15, 18 |
| 6 | 21 (tests and the reach report) | 17, 18 |

#### 14. `contracts/org/schemas/wire/`, `crates/cyber-core/src/org/wire.rs`, `crates/cyber-core/tests/org_contracts.rs` (Modify)

*   **Type / Scope**: JSON Schema and Rust types.
*   **Proposed Changes**: `join`, `join-reply`, `heartbeat`, `heartbeat-reply`, `report`, `write`, `write-result` per [Records](#records) and [What leaves a node](#what-leaves-a-node); `changes-request` and `changes` on the fleet stream; `WriteResult` gains the fleet kinds. The heartbeat's `agents` rows carry `why`, from [fleet-hooks.md's fixed list](fleet-hooks.md#the-policy-check). A Rust type per schema, parsed and written back equal; fixtures as in item 2; the type table gains each.

#### 15. `crates/cyber-sync/` (Create)

*   **Type / Scope**: New workspace crate, the only one allowed network crates (`crates/cyber/tests/network_crates.rs` already exempts it).
*   **Proposed Changes**:
    *   `Cargo.toml`: `version.workspace = true`; `reqwest` 0.13 (`rustls-no-provider`, platform verifier), `rustls` with `ring`, `tokio` current-thread, `base64`, `cyber-core`. Versions pinned in `[workspace.dependencies]`.
    *   `main.rs`: installs `ring`'s provider first; subcommands `join`, `run`, `send`, `sign` (1.3.3) per [`cyber` and `cyber-sync`](#cyber-and-cyber-sync).
    *   `run`: fetch after the last `seq` → verify key-set records → `fleet::apply` → heartbeat every 60 s → fetch when behind → send the outbox. After a `403 revoked`, ask once an hour.
    *   `confirmed.rs`: writes `fleet/confirmed.json` only on a head match or a fetch that reached the head it was given; the platform clocks through `libc`, each `unsafe` block with its `// SAFETY:` line, which `no_comments` allows.
    *   `backoff.rs`: full jitter with the hub's `retry_window_secs`, honouring close code 1013.
    *   `init`: makes the node key, a signing key and the fleet recovery key from a new 128-bit recovery code (HKDF-SHA256); signs the key set's first version with the recovery key.
    *   `sign.rs`: ES256 verification and RFC 8785 canonical JSON, used from 1.3.1 for key-set records; `keystore.rs`: the OS key store through the `keyring` crate, falling back to passphrase-locked files in `fleet/keys/`.
    *   Further dependencies: `libc`, `keyring`, and `p256` for the recovery key's derivation, all in `cyber-sync` only.
    *   Test vectors for key-set signatures and the recovery derivation in `contracts/org/fixtures/vectors/fleet-keyset/`.
    *   Requests signed with the node key per `hub-signin.md`.
    *   Service files from the shared module (item 18).

#### 16. `Cargo.toml`, `deny.toml`, `Cargo.lock` (Modify)

*   **Type / Scope**: Build configuration.
*   **Proposed Changes**: `crates/cyber-sync` joins `members`. ISC and BSD-3-Clause join the root `deny.toml` (both approved). `cargo deny check` over the whole dependency closure on every target.

#### 17. `hub/` (Create) and `.github/workflows/hub.yml` (Create)

*   **Type / Scope**: TypeScript Worker, owned by `org-hub.md`; this design sets its fleet behaviour.
*   **Proposed Changes**:
    *   `hub/src/fleet/stream.ts`: the fleet stream per `org_id` in the object's SQLite, monotonic `seq`, `changes` cached by `(org_id, after, head)`.
    *   `hub/src/fleet/join.ts`: checks a join key's hash, expiry, use limit and revocation, counts a use, records the node, returns `join-reply`.
    *   `hub/src/fleet/heartbeat.ts`: replies with the head, the retry window and `api`; rewrites the row only when a field other than a time changes, and the time fields at most once every 10 minutes.
    *   `hub/src/fleet/report.ts`: stores reports by node, day, agent and kind.
    *   `hub/src/fleet/write.ts`: accepts `write` only from the primary's node key, and its `join-key`, `revoke`, `restore` and `primary` bodies; checks a new key-set version's signature against the version before; refuses a stop with no end or one more than 24 hours away; answers everything from a revoked node with `403 revoked`.
    *   `hub/src/fleet/removal.ts`: removes silent ephemeral nodes after the removal bound of hub uptime; marks vanished.
    *   `hub/src/pages/fleet/`: nodes (state, behind, stale, rejected, never confirmed, removed, vanished; revoke), join keys (list, revoke), the fleet's rules, loosenings to ask for.
    *   The contract test from `contracts/org/README.md`, run in `hub.yml` with `npm test`.

#### 18. `crates/cyber/src/cmd/fleet.rs`, `crates/cyber/src/service.rs`, `crates/cyber/src/cmd/schedule.rs` (Modify, Create)

*   **Type / Scope**: CLI.
*   **Proposed Changes**:
    *   `service.rs`: the launchd plist and systemd unit writers moved out of `cmd/schedule.rs`, which keeps using them.
    *   Subcommands:
        *   `init --hub <url>`: person-only; makes the fleet, prints the recovery code once.
        *   `join --key-file <path> [--replace] [--no-service]`, or the key on stdin: the first join from a script; refused under an agent marker, and on a machine with interactive sessions in its index unless run at a terminal; `--replace` person-only; runs `cyber-sync join`, writes `fleet/node.toml`, installs the user-level hooks and the service; the managed channel is the root step's ([fleet-hooks.md](fleet-hooks.md#what-the-root-step-does)).
        *   `leave`, `primary`, `key new`, `revoke <node>`: person-only. `leave` names `sudo cyber fleet hooks uninstall` when the node map lists the user.
        *   `rules list`, from the copy.
        *   `status` gains the hub's pins, `confirmed_at`, the outbox and refused writes, and revocation.
    *   A loosening before 1.3.3 (unmarking, lowering, deleting) is written to the hub as a request and joins the to-sign list, with the message "nodes already joined keep this rule until 1.3.3 can sign its removal; nodes that join from now on take the set without it. To loosen a node now, re-join it at a terminal with `--replace`."

#### 19. `install.sh`, `.github/workflows/release.yml`, `scripts/release.sh`, `docs/is-it-safe.md`, `crates/cyber/tests/is_it_safe.rs` (Modify)

*   **Type / Scope**: Shipping.
*   **Proposed Changes**: `cyber-sync` is built, released and installed beside `cyber`; the release script checks its version with the others; `is-it-safe.md` lists `cyber-sync`, `launchctl` and `systemctl` as programs Cyber starts, and `SHIPPED` gains `cyber-sync`.

#### 20. Docs (Modify)

*   **Type / Scope**: Documentation.
*   **Proposed Changes**: per [org-brain.md](org-brain.md)'s list for the pull request that adds `cyber-sync`: `docs/site/src/security.md`, `docs/site/src/architecture.md` ("The engine makes no network calls" becomes "only `cyber-sync` makes network calls", and the crate table), `docs/is-it-safe.md`, the README's Privacy section; plus `commands.md` and `CHANGELOG.md`.

#### 21. Tests for 1.3.1 (Create)

*   **Type / Scope**: Unit, integration and load tests.
*   **Proposed Changes**:
    *   `crates/cyber-sync/tests/`: a fake hub in-process, `axum` as a dev-dependency of `cyber-sync` only. Cases:
        *   it replies with a stale head, refuses a record, drops a write, and answers `403 revoked`;
        *   `confirmed_at` moves only on a head match;
        *   a node behind fetches on the next heartbeat;
        *   `join` exits 0, 2, 3 and 4 in the right cases, and refuses a key given as an argument;
        *   a key set whose chain does not start at the key's fingerprint, or a later version signed by a key not in the version before, is refused;
        *   a join takes the current set without records deleted on the hub;
        *   a revoked node keeps its copy and asks again an hour later;
        *   a join key whose fingerprint does not match is refused;
        *   an unsigned loosening from the hub is kept out.
    *   `crates/cyber/tests/fleet_cli.rs`: `join --replace`, `leave` and every person-only command refuse under each agent marker and without a terminal.
    *   `scripts/fleet-load/` (Node, against a local `workerd` hub): 1,000 and 10,000 simulated `cyber-sync` clients; prints the [reach report](../plan-1.3.md#the-goal) for pulling as JSON.

### 1.3.2: the stop and the live connection

| PR | Items | Waits for |
|---|---|---|
| 1 | 22 (socket), 23 (hub socket) | 1.3.1, the `workerd` spike |
| 2 | 24 (stale refusal), 25 (stop and override CLI) | 1.3.1 |
| 3 | 26 (fleet views) | `fleet-view.md` |
| 4 | 27 (tests and reports) | 22 to 26 |

#### 22. `crates/cyber-sync/src/socket.rs` (Create), `crates/cyber-sync/Cargo.toml` (Modify)

*   **Type / Scope**: Rust module.
*   **Proposed Changes**: `reqwest-websocket` 0.6 joins here, not in 1.3.1. One connection per node, the upgrade signed with the node key; `ping` every 30 s, `pong:<head>` within 10 s or reconnect, with a head match writing `confirmed.json` and a head ahead of the copy starting a fetch; a notice waits at random (0 to 2 s for a stop, 0 to 30 s otherwise), then fetches; with the socket up, the HTTPS heartbeat drops to every 10 minutes.

#### 23. `hub/src/fleet/socket.ts` (Create)

*   **Type / Scope**: TypeScript.
*   **Proposed Changes**: `acceptWebSocket` with the node id in the attachment; the automatic reply set to `pong:<head>` on each write; a notice to every socket on each write; close 4003 on revoke; the stop page.

#### 24. `crates/cyber-core/src/fleet/stale.rs` (Create), `crates/cyber/src/cmd/guard.rs`, `crates/cyber-core/src/guard.rs` (Modify)

*   **Type / Scope**: Rust.
*   **Proposed Changes**:
    *   `stale::state(home) -> Fresh | Stale { since } | Overridden { until }` from `confirmed.json`, the platform clock and `bound_secs`.
    *   In `cmd/guard.rs::check`, before `decide`: on an unattended stale node, refuse per `on_stale` with the stale reason.
    *   `count_call` writes `s` or `o` for calls answered while stale or under an override, matched or not; `fleet::unguarded` gains `degraded`.
    *   The override is stored in `fleet/override.json`.

#### 25. `crates/cyber/src/cmd/fleet.rs` (Modify)

*   **Type / Scope**: CLI.
*   **Proposed Changes**: `stop --rule <id> | --kind <kind> --for <duration>` (required, at most 24 hours, until 1.3.3 makes an open stop liftable) and `stop --lift <id>` (a loosening: queued for signing), person-only on the primary, through the outbox; `override --for <duration>`, at most 8 hours, person-only; `settings --bound <duration> --on-stale matched|all`, person-only.

#### 26. `crates/cyber-view/src/fleet.rs` (Modify), `app/cyber-app/src/fleet/` (Create)

*   **Type / Scope**: View model and Cyber.app, under [the app's interface](../../CONTRIBUTING.md#the-apps-interface), laid out by `fleet-view.md`.
*   **Proposed Changes**: a `Nodes` section beside today's sessions on the person's attended machines; the stop; `secret_count` and `repeat_count` with the producers `fleet-view.md` designs. How the person's machine reads other nodes, signed in as the person, is `fleet-view.md`'s; a node key never reads another node's records.

#### 27. Tests for 1.3.2 (Create)

*   **Type / Scope**: Unit, integration and load tests.
*   **Proposed Changes**:
    *   `on_stale` cases on a headless payload: a `warn` fleet rule refused when stale, a built-in kind refused, everything else run, `all` refusing every checked call;
    *   a stale node after a `boot_id` change;
    *   lost notices: the fake hub, now with `tokio-tungstenite` as a dev-dependency, drops a notice and the node catches up by heartbeat within 90 s;
    *   a 1013 close;
    *   `scripts/fleet-load/` for stops and lost notices, printing the reach report.

### 1.3.3: signed loosening

| PR | Items | Waits for |
|---|---|---|
| 1 | 28 (schema), 29 (verify and chain) | 1.3.2 |
| 2 | 30 (sign) | 29 |
| 3 | 31 (hub) | 28 |
| 4 | 32 (tests and the outside review) | 29 to 31 |

#### 28. `contracts/org/schemas/record/fleet-signature.json` (Create)

*   **Type / Scope**: JSON Schema with fixtures and test vectors.
*   **Proposed Changes**: the `fleet-signature` and `fleet-snapshot` shapes, `min_cyber_version` 1.3.3. Test vectors written by this item in `contracts/org/fixtures/vectors/fleet-signature/`: canonical bytes, keys, signatures, and chains with a gap, a repeat, a fork, a wrong `prev_hash`, a rewritten `counter`, and a snapshot whose counter is not above the node's.

#### 29. `crates/cyber-sync/src/sign.rs` (Modify) and `crates/cyber-sync/src/chain.rs` (Create)

*   **Type / Scope**: Rust, in `cyber-sync` only.
*   **Proposed Changes**: `verify(record_bytes, signature, keyset) -> Result<(), SignError>` with RFC 8785 canonical JSON and ES256 over `ring`; `chain::check(last, signature)` against `fleet/hub/chain.json`; `fleet::apply` is given the verified set by `cyber-sync`, so `cyber-core` decides from a `Verified` list and links no crypto. Held records in `fleet/hub/held/` apply when their signature checks; a snapshot whose counter is above the node's and whose `seq` is not below its copy's restarts the chain. Hub lessons apply only when signed.

#### 30. `crates/cyber/src/cmd/fleet.rs`, `crates/cyber-sync/src/main.rs`, `app/cyber-app/src/actions.rs` (Modify)

*   **Type / Scope**: CLI and app.
*   **Proposed Changes**: `cyber fleet sign`, person-only: lists the to-sign list (the primary's own loosenings, new lessons, and those asked for on the hub page), shows each item's effect resolved against the primary's own copy and marks, refuses one whose target it does not hold, asks, runs `cyber-sync sign`. `keys add` and `keys remove`; `recover`, which reads the recovery code locally. In the app, `accept::Action::FleetSign` through the sheet.

#### 31. `hub/src/fleet/signature.ts` (Create)

*   **Type / Scope**: TypeScript.
*   **Proposed Changes**: stores signatures, one per `prev`; the page lists loosenings asked for and their state; key-set changes accepted only with a signature by a key in the set or the fleet recovery key.

#### 32. Tests for 1.3.3 (Create)

*   **Type / Scope**: Unit tests and the report on a hub that is broken into.
*   **Proposed Changes**:
    *   every classification case, including a loosening the hub labels a tightening;
    *   each check failing alone;
    *   replay, reorder, gap and fork;
    *   rotating keys and recovering;
    *   `scripts/fleet-hub-compromise/` (Node): drives a hub whose database and code the test controls against a real `cyber-sync`, and prints the plan's [goal 4](../plan-1.3.md#the-goal) report as JSON.

### Verification Plan

*   **Compilation/Build**: `cargo build --workspace --locked`; `cargo build --locked` in `app/`; `npm run build` in `hub/` once it exists.
*   **Unit Tests**: `cargo test --workspace --locked`, including `org_contracts`, `network_crates`, `no_comments`, `is_it_safe` and the fleet tests above; `cargo test --locked` in `app/`, including `tests/ui_rules.rs`; `npm test` in `hub/`.
*   **Static Analysis & Linting**: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check`, `gitleaks`.
*   **First run**: `scripts/first-run-check.sh` after the `doctor` and `cyber fleet` changes.
*   **Redaction**: every record that leaves a machine, in every test, passes `fixtures/redaction/` and carries only listed fields.
*   **Hook timing**: `cyber-bench hooks` before and after each minor, with the hub up, stopped (process killed) and unreachable (traffic dropped); p99 within 5 ms of 1.0's.
*   **`cyber-sync` resources**: resident memory and CPU over an idle hour on a Linux sandbox and a Mac, against [Performance](#performance)'s targets.
*   **E2E/Integration**: the plan's [reports](../plan-1.3.md#the-goal): A node on its own (1.3.0, with item 12's bypass set), Reach (1.3.1 by pulling, 1.3.2 over the socket), A real fleet (after 1.3.2), A hub that is broken into (1.3.3).
