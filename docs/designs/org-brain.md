# One brain for an organisation

Status: proposed. Written 27 November 2026, against 0.8.6.

This is the parent design for the org brain: one hub that holds an organisation's shared knowledge, and the rules for how people and their agents use it. It sets the rules every part shares: terms, identity, who can read and write what, how text reaches an agent, how writes are ordered, files, the network policy, risks and limits. Each part gets its own child design, listed in [Child designs](#child-designs), which links here and does not restate these rules. [common.md](common.md) works the same way for runners, the team brain, the guard and secrets.

For teams on the hub, it replaces the git-only sharing chosen in [team-brain.md](team-brain.md). Git sharing is unchanged for everyone else.

--------------------------------------------------------------------------------

## Overview

An organisation's people and their agents share knowledge through one hub:

*   Each person has a **private brain**, which stays on their machine, and a **shared brain** on the hub, which their teammates can read.
*   Each team has a **team brain** on the hub, read and written by its members.
*   Agents can search every hub brain their person may read:
    *   their teams' brains and their teammates' shared brains, freely;
    *   other brains, once a person approves an access request.

    Nobody else's private brain can ever be searched.
*   Hub brains hold notes, plans, and files: documents, images, designs, datasets. A file can be up to 5 GB from a terminal, or 1 GiB from a hub page.
*   Org admins can read every hub brain. When an admin who is not on the brain's team reads it, the people it belongs to can see that read.

When someone changes a plan, sends a Message or a leader confirms a team rule, the agents it concerns hear about it:
*   in Claude Code, Codex and Gemini CLI, on the next prompt;
*   in other agents, at the next session start or tool call.

The news comes from the mirror, a local copy of the hub brains that a background process, `hippo-sync`, keeps within seconds of the hub.

A planner who never opens a terminal talks to their own agent in Claude Desktop or claude.ai: "what is the platform team working on?", "move the launch to March and tell Shu".
*   The agent answers from the hub brains the planner may read.
*   It changes the plan and sends a Message to Shu, a developer on the team.
*   Shu's agent tells Shu on his next prompt, and Shu accepts or declines the Message. His answer is recorded; the plan itself has already changed.

The org brain is written for one organisation, the hippo maintainers' own. It runs on Cloudflare, keeps file contents in an S3-compatible bucket chosen when the hub is deployed, and signs people in with [Lullaby](#identity-roles-and-tokens), the org's own identity service. Other organisations, self-hosting the hub's code, and a hosted service are out of scope.

## The problem

hippo knows what every agent on one machine did and learned. Today a team shares that only through git ([Sharing a brain in a team](../site/src/sharing.md)): notes, proposals, review receipts and the shared Inbox are committed, and a teammate sees them after their next pull. That leaves five things a team cannot do:

1. **Include people who don't use git.** The planner in our org makes plans for systems and features. He has no terminal, no clone and no push access.
    *   His plans reach the developers' agents only if a developer copies them into a note.
    *   The agents' work reaches him only if someone writes it up.
2. **Change a plan and have every affected agent know.** When a plan changes, each developer's agents keep working from the old one until the developer pulls, notices and tells them. Nothing records who a change affects.
3. **Ask what a teammate knows.** "Did anyone already fix the token refresh?" may be answered in a teammate's notes, but no agent can reach it without interrupting that teammate.
4. **Reach knowledge in another team.** Another team's notes live in another repository, or nowhere shared, and there is no way to ask for access to part of them.
5. **See what is being worked on without asking.** A planner who wants to know where things stand has to ask each person, who has to work it out from their own sessions.

On top of these, git is a poor home for the files a team shares, such as specs, screenshots, exported designs and data, once there are many or they are large.

[team-brain.md](team-brain.md) named three triggers for building a sync service:
*   duplicate work caused by pull latency;
*   people who must decide without push access;
*   notes that don't live in git.

Problem 1 covers the second and third, and it is the reason for this design. Problems 2 to 5 can't be solved by a better git workflow, because each needs one place that knows people, teams, plans and permissions.

## Terms

| Term | Meaning |
|---|---|
| **Org** | The organisation one hub serves. This design is written for one org, the hippo maintainers' own; "we" and "our" mean that org. |
| **Org brain** | All the hub brains of one org, taken together. |
| **Hub** | The org's server: one Cloudflare Worker with its database (D1), key-value store (KV), Durable Objects, queue and bucket. |
| **Hub tools** | The MCP tools the hub serves to every agent. |
| **Hub page** | A web page the hub serves to a person signed in through Lullaby. |
| **Lullaby** | The org's identity service: an OAuth 2.0 and OpenID Connect server that holds people's accounts, passkeys and the org's membership and roles. The hub trusts one Lullaby instance and one Lullaby organization in it. |
| **Member** | A person in the org, identified by a member id: a ULID the hub mints, linked to their Lullaby account's `sub`. A member's email address and display name are attributes that can change. A display name is unique in the org. |
| **Role** | The org roles are `owner`, `admin` and `member`: the person's role in the Lullaby organization. Every owner and admin is also a member. A team member can also be one of its **leaders**. |
| **Team** | A named group of team members with one or more leaders. Its slug is lowercase ASCII letters, digits and hyphens, at most 40 characters. |
| **Teammate** | Anyone who shares at least one team with you. |
| **Private brain** | A person's own notes, plus the index, rollup and transcripts on their machine. In a team-owned repository, the private notes sit in a git-ignored `private/` folder inside `notes_dir` ([Moving a team from git](#moving-a-team-from-git)). Never on the hub. |
| **Shared brain** | One per member, on the hub: notes, files and activity that member chose to publish. Only they write it. |
| **Team brain** | One per team, on the hub: notes, files, plans and team rules written by its members. |
| **Team on the hub** | A team whose notes and rules live on the hub, either from the start or after `hippo org import`. |
| **Team-owned repository** | A git repository whose normalised `origin` remote is owned by a team on the hub. The org hooks recognise it from a session's working directory, whatever hippo workspace the machine is set up for ([The org hooks](#the-org-hooks)). |
| **Note** | A Markdown document in a hub brain, addressed by a path such as `webhooks/retries.md`. A **folder** is a path prefix such as `webhooks/`. |
| **File** | Any other content in a hub brain, addressed by a path. Its bytes live in the bucket. |
| **Bucket** | The S3-compatible object store that holds every note version and file upload ([Storage](#storage)). |
| **Plan** | A note in a team brain with a plan owner and a status ([Plans](#plans)). |
| **Team rule** | A rule a leader confirmed for a team. It is given as an instruction to its members' sessions in its repositories ([Team rules and lessons](#team-rules-and-lessons)). |
| **Activity** | Facts a member chose to publish about their sessions ([Activity](#activity)). |
| **Message** | Something addressed to one member, one team, or the whole org ([Messages](#messages)). |
| **Prompt** | One turn a person sends to their agent. |
| **Your person** | The person an agent works for. |
| **Pointer** | A short fixed-form line a prompt hook adds to say something changed ([Pointers](#pointers)). |
| **Start block** | The text hippo's session-start hook gives an agent ([architecture.md](../site/src/architecture.md#context)). This design adds a team part. |
| **Rollup** | Per-session facts hippo's ingest builds on the machine from transcripts: repository name, branch, files edited and pull requests. It records no commits and no remote URL. |
| **Mirror** | The read-only local copy of the hub brains a member reads by membership ([The mirror and hippo-sync](#the-mirror-and-hippo-sync)). |
| **Message inbox** | `$HIPPO_HOME/org/inbox/`, the local copy of the Messages sent to one member. Always written "Message inbox", so it is never confused with the lessons Inbox. |
| **Org hooks** | The session-start, prompt and session-end hooks `hippo org join` installs machine-wide, beside hippo's workspace hooks ([The org hooks](#the-org-hooks)). |
| **Outbox** | `$HIPPO_HOME/org/outbox/`: records hippo produces on its own and sends to the hub ([Writes](#writes-order-versions-and-retries)). |
| **Injection log** | Now the hook log, `$HIPPO_HOME/logs/hooks-<yyyy-mm>.jsonl` ([coverage.md](coverage.md#the-hook-log); it replaced `injections.jsonl`), where hippo's hooks record every run and what they injected: session, agent, event, outcome, ids and bytes. The org hooks write to it too, with two new events, `team` and `pointer`. |
| **Open session** | A session the org hooks saw start and not end, with a prompt in the last 12 hours. The org hooks keep this state themselves ([The org hooks](#the-org-hooks)). |
| **Proposal** | A change to a plan from someone other than its plan owner, waiting for that owner. A rule waiting for a leader is a **pending rule**. Neither is related to dreaming proposals. |
| **Access** | (lowercase) A time-limited, read-only permission to read part of another hub brain ([Access](#access)). |
| **Owning team** | The one team a repository belongs to. |
| **Wide action** | An action that needs a confirmation on a hub page ([Wide actions](#wide-actions)). |

`$HIPPO_HOME` is `~/.hippo` unless set otherwise.

Where to read about the rest of hippo:
*   Dreaming, the lessons pass and its reviewer, kept rules, review receipts and the agents hippo reads, including dsh (DeepSeek Harness): [architecture.md](../site/src/architecture.md).
*   Agent markers and the accept rule: [common.md](common.md).
*   The shared Inbox: [Sharing a brain in a team](../site/src/sharing.md#the-shared-inbox).
*   Hippo.app, the macOS app: [the README](../../README.md).

## Goals

Each goal names the problem it serves.

*   **One org of teams and people** (1–5). A person can be in several teams.
    *   Each person signs in once.
    *   Each device and each agent client gets its own token, and any one of them can be revoked alone.
*   **Three kinds of brain** (1, 3): private, shared and team, as defined in [Terms](#terms).
*   **Plans**, each with a plan owner, a status, and the repositories and members it affects. Every version is kept (2).
*   **Every session in a team-owned repository starts with that team's context**, in every agent with a session-start hook, within a fixed byte budget (2).
*   **Changes reach the mirror within 10 seconds of the write, at the 95th percentile**, while the hub is reachable. The next prompt in any interactive Claude Code, Codex or Gemini CLI session a change concerns carries a pointer to it (2).
*   **Messages** reach the person they are addressed to and that person's agent. The sender can ask what happened to each one (1, 2).
*   **Org search** across every hub brain a person may read (3, 4).
*   **Access across teams by request** (4).
    *   The team's leaders approve access to a team brain. The person whose shared brain it is approves access to it.
    *   Every read under access, and every admin read, is shown to the people whose brain was read.
*   **Activity** (5): what each person is working on now and finished in the last 7 days. It is published only if they choose, and they choose per repository.
*   **Files up to 5 GB each**, stored in the bucket and moved straight between the machine and the bucket (1, files).
*   **Lessons can become team rules**, through a leader's confirmation (2, 3).
*   **Every agent uses the same hub tools**, including the agent of a person with no hippo installed, such as the planner (1).
*   **Prompts never wait on the network.** With the hub down, every hook and `hippo context` works from the mirror and says how old it is.
*   **A team that shares through git today can move to the hub, and back**, without losing notes or kept rules.

**How we'll know it works.** We run it for four weeks with our own team, then:
*   The logs count:
    *   plan changes delivered by pointer;
    *   the planner's questions answered by hub tools;
    *   developers who turned the hooks or activity off.
*   A survey of each developer asks which changes they first heard of through a pointer, and why they turned anything off.

The design has failed if a quarter or more of the developers turned the hooks or activity off and give this design as the reason. The other counts don't change that.

## Non-goals

*   **Transcripts, session records, task text or the index leaving a machine.** Two of hippo's invariants are unchanged ([architecture.md](../site/src/architecture.md#invariants)):
    *   Invariant 2: no raw transcript text reaches the index.
    *   Invariant 3: a dreaming proposal's path is checked to lie inside `notes_dir`.
*   **Staff monitoring.** No productivity figures, time tracking or manager dashboards, and no scores for whether someone acted on a Message. Activity is coarse facts each person chose to publish, with times rounded to 15 minutes.
*   **Task tracking.** No assignment, due dates or boards. A plan can link to a tracker item.
*   **Live co-editing.** A write based on an old version is refused. A plan change from someone other than its plan owner becomes a proposal.
*   **Two-way sync with git.** Import is once per repository. Export is one way.
*   **Dreaming on hub brains.** Dreaming keeps working on private notes only. A team dreamer is a later design.
*   **A model running on the hook path or on the hub.** hippo's own model calls stay on each person's machine, under today's review and receipt rules.
*   **Deleting data on a schedule**, other than objects no record refers to ([Writes](#writes-order-versions-and-retries)). The audit log is never deleted. Removing a departed member's data, and purging a leaked secret, are admin actions.
*   **Scanning files for malware.** Files are stored and served as they are.
*   **Anything crossing between organisations, other customers, self-hosting the hub's code, or a hosted service run by hippo.** The bucket can be any S3-compatible service, but that is a choice of storage, not self-hosting.
*   **An agent acting on a received change without its person.** An agent may tell its person and ask. It does not change its task on its own.

## Non-functional requirements

*   **Speed.**
    *   The org prompt hook takes at most 20 ms, because it only reads files.
    *   The team part of the start block is at most 1,536 bytes.
    *   The pointers on one prompt total at most 512 bytes, the staleness line included.
    *   A change reaches every connected mirror within 10 seconds, at the 95th percentile. This is measured from the hub's `written_at` to the time `hippo-sync`'s log shows it applied.
    *   File bytes move at the bucket's speed, because they never pass through the Worker.
*   **Scale.** The expected first year:

    | Measure | Expected |
    |---|---|
    | Members | 30, in 6 teams, on about 40 machines |
    | Notes | 3,000, about 8 KB each, 20 versions each |
    | Files | 200 GB |
    | Live connections per machine | About 20: team brains, teammates' shared brains, the member's own Message inbox |
    | Live connections in total | About 800 |
    | D1 growth | Under 1 GB a year: records, the full-text index and the audit log |

    The design is revisited when any of these happens:
    *   D1 passes 5 GB (its limit is 10 GB);
    *   the org passes 200 members;
    *   a machine needs more than 50 connections.
*   **Cost.**
    *   The hub makes no model calls.
    *   At the scale above, Cloudflare costs are the Workers paid plan ($5 a month) plus R2 storage (about $3 a month for 200 GB). We expect under $20 a month in total.
    *   R2 charges nothing for downloads; other S3 services do.
    *   No hook makes a model call.
*   **Availability.**
    *   A hub outage never stops work: hooks, `hippo context`, local search and dreaming keep running.
    *   Activity waits in the outbox.
    *   Writes and hub tools fail, and say so, until the hub is back.
    *   With Lullaby down, tokens already issued keep working. New sign-ins and wide actions wait for it.
*   **Privacy.**
    *   Transcripts and the index never leave a machine.
    *   Text read under access is kept out of the reader's index.
    *   Activity is published per repository, only after its member chooses.
    *   Admin reads and access reads are shown to the people whose brain was read.
*   **Compatibility.**
    *   A hippo that has not joined an org behaves exactly as today. It installs no background process and no org hooks.
    *   The hub API version is one integer (`api: 1`). Any change to it is a major change.
    *   We upgrade the hub and every client ourselves, so the hub serves one version. A client built for a different version keeps reading its mirror and refuses writes, naming the version it needs.

## Critical user journeys

Every goal has a journey below; CUJ 8 covers "prompts never wait on the network".

### CUJ 1: A plan owner changes a plan and tells one person

*   **Given**:
    *   The platform team owns `api`. *Launch* is an `active` plan in the platform team brain, listing `api`.
    *   Dana, the CEO, is a platform team member, owns *Launch*, and is connected from claude.ai.
    *   Shu, a platform team member, has an interactive Claude Code session open in `api`.
*   **When**:
    *   Dana asks her agent to move the launch to March and tell Shu.
    *   The agent calls `plan_change`, then `send_message` to Shu with `needs_answer`.
    *   claude.ai asks Dana to approve each tool call, and she does. Neither call is a wide action: the plan change edits the plan's text, not the repositories or members it lists, and the Message goes to one person.
*   **Then**:
    *   Within 10 seconds Shu's mirror holds version 8 of *Launch*, and his Message inbox holds Dana's Message.
    *   On Shu's next prompt, the hook adds two pointers, the plan first:
        *   `Plan "Launch" changed to version 8 by "Dana" (dana@…) 1 minute ago. It affects this repository. Read it with plan_read. Ask your person before changing your task.`
        *   `1 Message from "Dana" (dana@…) needs your answer: read it with message_read.`
    *   Shu's agent reads both, tells Shu what changed and what it means for the current task, and asks him.
    *   Shu says "yes, accept it", and the agent calls `message_accept`.
    *   When Dana later asks, her agent calls `message_status` and gets `read 13:04, accepted 13:10`.

### CUJ 2: A developer starts a session

*   **Given**: Asha is in the platform and billing teams. She opens a session in `billing`, which the billing team owns.
*   **When**: The org session-start hook runs.
*   **Then**:
    *   The start block includes the billing team's part, filled as [The team part of the start block](#the-team-part-of-the-start-block) sets.
    *   Platform plans appear only if they list `billing` or Asha.
    *   No network call is made.

### CUJ 3: The planner asks what the team is working on

*   **Given**:
    *   Ravi, the planner, is a platform team member connected from Claude Desktop.
    *   Four of the platform team's eight members publish activity.
*   **When**: Ravi asks what the platform team is working on and what it built this week.
*   **Then**:
    *   His agent calls `activity_read` and `org_search`.
    *   It answers with links to the pull requests it names, and cites each source.
    *   `activity_read`'s result begins `covers 4 of 8 members; latest update 14:15`. The tool description tells the agent to repeat that line in its answer.
    *   Members with no published activity are listed as `no published activity`, never as idle.

### CUJ 4: An agent asks a teammate's brain

*   **Given**: Shu and Asha are both platform team members.
*   **When**: Shu's agent searches Asha's shared brain for whether the token refresh bug was already fixed.
*   **Then**:
    *   It gets matching notes and activity, with their sources, and there is no permission step.
    *   Each result is labelled `from Asha's shared brain, written 12 May`.
    *   Nothing in Asha's private brain can be reached.

### CUJ 5: Asking another team for access

*   **Given**:
    *   Shu is not in the payments team.
    *   Payments lists the description `refunds, webhooks, PSP integrations`.
*   **When**:
    *   Shu's agent searches the org for "refund webhooks". The query matches the description's own text, so the agent sees the description, with no counts and no titles.
    *   The agent calls `access_request` for `webhooks/` for 14 days. The tool says the draft is waiting on the Access requests hub page.
    *   Shu opens that page, touches his passkey, and sends the request.
*   **Then**:
    *   A payments leader sees the request, with the folder's note titles.
    *   She approves it for 7 days, and Shu gets a Message saying so.
    *   Shu's agent reads those notes with `brain_read`. hippo never writes them to Shu's disk, and ingest keeps them out of his index.
    *   Every read is logged, and every payments team member can see the log.
    *   After 7 days the reads stop, and Shu gets a Message saying so.

### CUJ 6: Reusing what was found

*   **Given**: Shu has read access to the payments `webhooks/` folder.
*   **When**: Shu asks his agent to write a platform note on retry handling, using what it read.
*   **Then**:
    *   The agent writes the note with `note_write`. The note carries a provenance header naming:
        *   the payments note it drew on;
        *   that note's version;
        *   the access it came through.
    *   The write records Shu as author, `via` as `mcp:claude-code`, and `drafted_by` as `agent`.
    *   The header is a label. Nothing stops the reuse, and the approval page told the payments leader so.

### CUJ 7: An admin reads a brain

*   **Given**: An admin who is not in any of Shu's teams.
*   **When**: The admin opens Shu's shared brain for admin reading on a hub page, confirms with a passkey, and reads a note.
*   **Then**:
    *   The read is logged.
    *   Shu sees the note, the admin and the time on the Read log hub page.

### CUJ 8: The hub is down

*   **Given**: The hub is unreachable.
*   **When**: Shu starts a session and sends prompts.
*   **Then**:
    *   Every hook returns in its usual time, from the mirror.
    *   The start block says `team context is 40 minutes old`.
    *   Hub tools and CLI writes fail at once, saying the hub is unreachable.
    *   Activity waits in the outbox.
    *   `hippo doctor` shows the sync row as failing.

### CUJ 9: Joining the org

*   **Given**:
    *   Shu has hippo installed.
    *   Shu has a Lullaby account in the org, and an admin added him to the platform team.
*   **When**: Shu runs `hippo org join <hub>` at a terminal and signs in with Lullaby in his browser. The command shows:
    *   the hub's identity;
    *   his teams;
    *   that nothing will be published until he chooses, per repository;
    *   who can read his shared brain.
*   **Then**:
    *   When Shu says yes, `hippo-sync` starts, the hub tools and the org hooks are added to his agents, and the hub's identity is pinned.
    *   An agent cannot run the join or change the hub.
    *   No file in a repository can name a hub.

### CUJ 10: A lesson becomes a team rule

*   **Given**:
    *   The platform team owns `api`.
    *   Shu corrected an agent twice there: "previews run against staging, never production".
    *   The lessons pass drafted the lesson, and the reviewer confirmed it.
*   **When**: Shu keeps it with `hippo lessons keep L-… --team`.
*   **Then**:
    *   A platform leader sees the pending rule on the Rules hub page, with Shu's name and the reviewer's verdict.
    *   She confirms it with her passkey, scoped to `api`.
    *   Within 10 seconds the rule is in every platform team member's mirror. The next session in `api` starts with it.
    *   Later, Asha's lessons pass finds the same correction in her sessions. It matches the confirmed rule and drafts nothing.

### CUJ 11: The planner shares a spec

*   **Given**: Ravi has a 40 MB PDF spec and some screenshots.
*   **When**: He drops them onto the platform team brain's `specs/launch/` folder on the Files hub page.
*   **Then**:
    *   The bytes go straight to the bucket, and the files are recorded in the team brain.
    *   Within 10 seconds every platform team member's mirror has their records.
    *   The screenshots' bytes follow. The PDF's manifest entry is marked `remote`, because it is over 5 MB.
    *   Shu's open session in `api` gets a count of new files in its next pointer.
    *   To get the PDF, his agent calls `file_link`, or Shu runs `hippo files get`.

### CUJ 12: A git-shared team moves to the hub, and back

*   **Given**:
    *   The billing team shares `billing` and `billing-web` through git, each with a committed `notes_dir`.
    *   All five team members have joined.
*   **When**: A billing leader runs `hippo org import` in each repository.
*   **Then**:
    *   Each repository's notes land in the team brain, under `repos/billing/` and `repos/billing-web/`.
    *   The team's kept rules, found from the `hippo:lesson` markers in its notes and the keep decisions in its shared Inbox, become confirmed team rules, marked as imported and scoped to their repository.
    *   The other Inbox decisions become read-only history.
    *   hippo prints the changes for one commit per repository, and a leader makes each commit. The commit:
        *   removes the imported notes and `.hippo/inbox/` from git, keeping the entry, required and guard notes;
        *   adds `notes_dir`'s `private/` folder to `.gitignore`.
    *   From then on, each person's private notes live in that ignored `private/` folder.
    *   Months later, the team runs `hippo org export <dir>` and commits the result. It is back on git sharing, with every version kept.

### CUJ 13: A leader sends a Message to the whole team

*   **Given**: Mei is a platform leader, using Claude Code.
*   **When**: She asks her agent to tell the platform team that the staging database moves on Friday.
*   **Then**:
    *   `send_message` to `team:platform` returns `pending_confirmation: Mei can confirm it on the Confirmations hub page`, with no link.
    *   Mei opens the page herself, checks the text, and touches her passkey.
    *   The hub's queue copies the Message to each team member's Message inbox. Each member's next prompt gets a pointer to it.

### CUJ 14: Choosing whether to publish activity

*   **Given**: Asha has just joined, and opens her first session in `billing`.
*   **When**: The start block includes `Activity for billing is not published. Run hippo org activity to choose.` Asha runs it in a terminal.
*   **Then**:
    *   It shows the exact fields that would be sent:
        *   repository and branch;
        *   folders, two levels deep;
        *   start and end times, rounded to 15 minutes;
        *   pull request links.
    *   Asha chooses `publish`.
    *   From her next session on, the org hooks write activity lines to the outbox, and the start block says `activity for billing is published`.

## Design

### Decisions in brief

*   **One hub on Cloudflare**, rather than git alone, existing tools, or a server of our own. Cloudflare runs the parts we would otherwise operate ([Platform](#platform)).
*   **People sign in with Lullaby**, the org's own identity service. The hub issues its own tokens, because MCP clients need things Lullaby doesn't offer yet ([Identity, roles and tokens](#identity-roles-and-tokens)).
*   **The hub is written in TypeScript**, because Cloudflare ships the OAuth and MCP code we would otherwise write by hand. A shared JSON contract keeps it in step with the Rust CLI ([The hub in Rust](#the-hub-in-rust-workers-rs)).
*   **D1 is the store of record.** Content lives in an S3-compatible bucket. Durable Objects hold only live connections ([Storage](#storage), [Writes](#writes-order-versions-and-retries)).
*   **A read-only local mirror, kept by one background process.** Hooks read files and never wait ([The mirror and hippo-sync](#the-mirror-and-hippo-sync)).
*   **Org hooks installed machine-wide**, because hippo's workspace hooks serve one workspace and a team works in many repositories ([The org hooks](#the-org-hooks)).
*   **Hub tools for every agent**, built once, on the hub ([Org tools in the local hippo mcp too](#org-tools-in-the-local-hippo-mcp-too)).
*   **Pointers, not text, in running sessions.** Wide actions need a fresh passkey sign-in ([Pointers](#pointers), [Wide actions](#wide-actions)).
*   **Each person keeps a shared brain, and activity is opt-in facts** ([Only team brains](#only-team-brains-no-shared-brain-per-person), [No activity](#no-activity-because-github-has-the-commits)).

### The parts

```text
 Developer's machine                                  Cloudflare
 ┌────────────────────────────────────────────┐      ┌────────────────────────────────────────────┐
 │ agents (Claude Code, Codex, Gemini CLI …) ─┼─MCP─▶│ Worker (TypeScript)                        │
 │   │ hooks                                  │      │  OAuth · hub API · hub tools · hub pages   │
 │   ▼                                        │      │  sign-in through Lullaby (OIDC, webhooks)  │
 │ hippo org hooks / context / ask / recall   │      │   │            │              │            │
 │   │ reads files only                       │      │   ▼            ▼              ▼            │
 │   ▼                                        │ HTTPS│ D1 (record)  Durable Objects  Queue        │
 │ $HIPPO_HOME/mirror/<org>/<brain>/  0400    │◀────▶│ versions,    live sockets:    Message      │
 │ $HIPPO_HOME/org/inbox/, outbox/            │ + WS │ seq, access, team brains,     fan-out      │
 │   ▲ writes                                 │      │ Messages,    member brains,                │
 │ hippo-sync (launchd / systemd user unit)   │      │ audit, FTS   member inboxes   KV: OAuth    │
 │                                            │      └────────────────────┬───────────────────────┘
 │ private brain, index, rollup, transcripts: │                           │ S3 API
 │ never leave                                │  signed URLs  ┌───────────▼───────────────────┐
 │                                            │◀─────────────▶│ Bucket: R2 or S3-compatible   │
 └────────────────────────────────────────────┘               │ note versions, files          │
                                                              └───────────────────────────────┘
          Planner's Claude Desktop / claude.ai ── MCP (OAuth) ──▶ Worker
```

*   **`hippo-sync`** is a new binary, and the only hippo program that talks to the hub or the bucket.
    *   It holds the live connections, writes the mirror and the Message inbox, sends the outbox, and moves files.
    *   It runs as a launchd agent on macOS and a systemd user unit on Linux. hippo installs no systemd unit today, so the unit and its `hippo doctor` row are new work in `org-sync.md`.
    *   `hippo org join` installs it, and it has a `hippo doctor` row like the nightly job's.
    *   `install.sh` and the release workflow ship it beside `hippo`, and `install.json` records its path. `hippo` runs it by that absolute path, as [common.md](common.md) rule 4 requires for hooks; `org-sync.md` adds the check that the file is the one recorded.
*   **`hippo`** (the CLI, the hooks and the local MCP server) reads the mirror and the Message inbox as files.
    *   It writes activity to the outbox.
    *   Commands that need the hub run a `hippo-sync` subcommand ([Network policy](#network-policy-and-the-local-machine)).
    *   `hippo` itself never opens a connection, and `hippo-core` stays free of network crates.
*   **Agents talk to the hub tools directly**, over their client's own connection.
*   **The hub** is one TypeScript Worker. It serves:
    *   OAuth;
    *   the API `hippo-sync` uses;
    *   the hub tools;
    *   the hub pages.
*   **`contracts/org/`** holds a JSON Schema for each record, and golden fixtures. The Rust CLI and the hub both test against them, so a record shape that differs between the two fails both test suites.

### Identity, roles and tokens

*   **Signing in is Lullaby's.** Every sign-in, on a hub page, in `hippo org join` and behind every MCP client's authorization, is an OpenID Connect sign-in with Lullaby. The hub is a confidential client of it.
    *   The hub checks the ID token's signature against Lullaby's published keys, and its issuer, audience and expiry.
    *   Lullaby's organization setting requires a second factor for the org.
    *   There is no other way in: no Google sign-in, no password on the hub, and no Cloudflare Access.
    *   The hub serves only on its own domain. Its `workers.dev` and preview addresses are turned off.
*   **Becoming a member.**
    *   A Lullaby account that is a member of the org's Lullaby organization becomes a hub member at its first sign-in. Anyone else is refused. Lullaby's ID token doesn't carry organizations, so at every sign-in the hub reads the account's membership and role from Lullaby's directory API, with a machine client of its own.
    *   The hub mints the member id then and links it to the account's `sub`.
    *   A new member chooses a unique display name. Changing it later is logged.
    *   A member can read nothing until they are in a team.
*   **Lullaby's news reaches the hub** through Lullaby's events: its signed webhooks, and, every 10 minutes, its platform events API, in case a webhook was lost. The organization's own event channel carries only membership events, so the hub reads the platform one, which also carries suspensions, deletions and sign-outs.
    *   **An event is only a signal.** The hub checks the Standard Webhooks signature and timestamp, refuses an event id it has seen, and then reads the member's current membership, role and status from Lullaby. It never takes a role from an event's body.
    *   A changed role in the org's Lullaby organization becomes the member's hub role.
    *   Leaving that organization, or a suspended or deleted account, runs [Leaving the org](#leaving).
    *   Signing out everywhere in Lullaby revokes all the member's hub tokens.
    *   The hub also re-reads a member's membership and status when it refreshes one of their tokens, at most every 10 minutes per member.
*   **One authorization server for hub tokens.** The Worker's OAuth provider issues every token the hub accepts, after a Lullaby sign-in. Lullaby can't fill this role yet: it registers clients only through an admin, takes no `resource` indicator and puts no scopes in its tokens, and MCP clients such as claude.ai register themselves and ask for a token for one server. When Lullaby offers these, the hub can accept Lullaby's tokens directly; that is a later design.
    *   **Device tokens.** `hippo org join` gets one through the OAuth loopback-redirect flow, as `gh auth login` does. It is stored in the macOS keychain, or in a 0600 file under `$HIPPO_HOME` on Linux.
    *   **Client tokens.** Each MCP client gets one through the standard MCP authorization flow.
        *   Redirect addresses are allow-listed: the published callbacks of the clients we use, and loopback for local CLIs.
        *   Any other client needs an admin's approval on a hub page.
        *   The consent page shows the redirect host.
        *   The client's registered name becomes its `via` value, for example `mcp:claude-code`.
    *   **What a token may do.** In the first release, every token carries its member's rights except wide actions. There are no narrower scopes.
    *   **Lifetimes.** Token lifetimes are set in `org-hub.md`.
*   **Revoking.**
    *   Each device and client is listed on the member's Tokens hub page, and can be revoked alone.
    *   Revocation is recorded in D1, and every request checks D1. KV alone is not enough, because it can serve a stale token for up to a minute.
    *   Revoking a token, or removing a member, makes each Durable Object close that token's sockets at once.
*   **Passkeys, through Lullaby.** A member adds a passkey on their Lullaby account page before their first wide action. Members who sign in through single sign-on add one too, or they can't confirm wide actions.
    *   **Confirming.** The hub page sends the person to Lullaby to sign in again, with a `state`, a `nonce` and a PKCE verifier minted for that one pending action and stored with it, and with `prompt=login` and `max_age=0`.
    *   **What the hub accepts.** One ID token, used once, whose:
        *   `nonce` matches the pending action's;
        *   `sub` is the member who owns the action, and `aud` is the hub's client id;
        *   `auth_time` is present and later than the moment the hub started this confirmation;
        *   `amr` includes both `passkey` and `uv` (the authenticator verified the person).
    *   A passkey with user verification needs a touch and a fingerprint, face or PIN, which an agent driving a signed-in browser can't give.
    *   **Why the hub checks, not Lullaby.** Lullaby applies `prompt=login` only in its sign-in page: a request made with an existing session's token gets a code carrying that session's `amr` and `auth_time`, and Lullaby has no `max_age`. That is safe here because Lullaby carries a session's real `amr` and `auth_time` through codes, ID tokens and refreshes, so a session signed in before the confirmation started fails the `auth_time` check. Lullaby fills in an `auth_time` only for a sign-in that recorded no methods, which the `amr` check refuses.
    *   **Remaining:** a pending confirmation's Lullaby round trip must finish within 5 minutes of starting. An agent driving the browser could start one and wait for the person to sign in to Lullaby with their passkey for some other reason within those 5 minutes. The person would see a Lullaby sign-in they didn't ask for.
*   **Roles.**
    *   **Owners and admins** have the same rights on the hub. Who they are is set in Lullaby, where owners name admins. They:
        *   create teams, add and remove team members, and name leaders;
        *   move repositories between teams;
        *   approve new MCP clients;
        *   read brains ([Admin reads and purges](#admin-reads-and-purges)).
    *   **Leader:**
        *   adds and removes members of their team;
        *   assigns to their team repositories that no team owns;
        *   approves access to its brain;
        *   confirms, edits and removes its team rules.

### Teams and membership

*   **Adding a member to a team is a wide action.** It opens every teammate's shared brain to them. The team gets a Message naming who was added and by whom.
*   **Leaving and removal.** A member can leave a team on a hub page, and a leader or admin can remove one. Neither is a wide action, because both narrow what someone can read. Both are logged.
*   **Repositories.** A repository has at most one owning team, matched by its normalised `origin` remote URL. [org-contracts.md](org-contracts.md#shared-definitions-commonjson) sets the normalising rule.

### Who can read and write what

| | Your private brain | Your shared brain | A teammate's shared brain | Your team's brain | Another team's brain | A non-teammate's shared brain |
|---|---|---|---|---|---|---|
| **You read** | yes, on your machine | yes | yes | yes | with access | with access |
| **You write** | yes | yes | no | yes. Only the plan owner changes a plan; others propose. | no | no |
| **An admin reads** | never | as a teammate if they are one; otherwise on hub pages, logged, shown to you | — | as a team member if they are one; otherwise on hub pages, logged, shown to the team | on hub pages, logged, shown to the team | on hub pages, logged, shown to the person |
| **Org search shows** | — | matches | matches | matches | with access: matches in the granted part. Otherwise: the team's description, only when the query matches the description's own text | with access: matches in the granted part. Otherwise: nothing |

*   **When you stop sharing a team with someone**, neither of you can read the other's shared brain from that moment on.
*   **The hub is the only authority on permissions.** Clients only show what the hub returned.

### Wide actions

A **wide action** is any action that does one of these:
*   reaches many people's sessions;
*   requests or grants a permission, or adds someone to a team;
*   changes the repositories or members an `active` plan lists, when an agent drafted the change;
*   opens a brain for admin reading, or purges a version;
*   goes past an hourly limit.

It is confirmed with a fresh passkey sign-in on a hub page ([Passkeys](#identity-roles-and-tokens)).
*   The hub tool returns `pending_confirmation`, and names which hub page to open. It gives no link.
*   The Confirmations hub page lists everything pending for a member, and is where most are confirmed. Four kinds are confirmed on their own page, which the Confirmations page links to: access requests and approvals (Access requests), team rules (Rules), adding a member (Teams), and admin reads and purges (Admin).
*   A pending confirmation expires after 24 hours.

| Through your agent (your MCP client's approval prompt is your confirmation) | Wide: needs a passkey on a hub page |
|---|---|
| Accept or decline a Message sent to you | Send a Message to a team or the org |
| Send a Message to one person, within the hourly limit | Send more one-person Messages than the hourly limit |
| Change a plan you own, or accept or decline a proposal on it | An agent-drafted change to the repositories or members an `active` plan lists |
| Propose a plan change or a team rule | Confirm, edit or remove a team rule (leaders) |
| Write a note, upload a file, delete or revert, within the hourly limit | Writes past the hourly limit, for the next hour |
| Ask, search, read, download | Add a member to a team |
| Draft an access request | Send an access request, or approve one |
| | Open a brain for admin reading, or purge a version (admins) |

*   **Hourly limits.** These are per member, and count only writes with `drafted_by: agent`:
    *   20 Messages to single people;
    *   60 writes, counting note writes, uploads, deletes and reverts together.

    Past a limit, the next such action is a wide action. Confirming it lifts the limit for one hour.
*   **Taking reading away is never wide.** Narrowing or revoking access, leaving a team and removing a member only take reading away, so none of them needs a passkey. Each is logged.
*   **Copying is not a permission.** An agent that has read something can write what it learned anywhere it can write. hippo cannot prevent that.
    *   A note that draws on a note read under access carries a provenance header naming that note, its version and the access.
    *   The header is a label, not a boundary, and the access approval page says so.

### Plans

*   **Where a plan lives.** A plan is a note in one team brain. Any team member can create one, and becomes its plan owner.
*   **What it records.**
    *   A status: `draft`, `active`, `done` or `dropped`.
    *   The repositories and the members it affects. It can list only members who can read its brain.
*   **Who changes it.**
    *   The plan owner changes its text and status directly.
    *   Anyone else who can write the team brain proposes a change instead. Each proposal is also a Message to the plan owner.
    *   The plan owner, or a leader, can name a new plan owner.
*   **Stale proposals.** A proposal records the version it was based on.
    *   If the plan has changed since, the plan owner sees the difference against the current version.
    *   Accepting makes a new version on top of the current one. Nothing is merged automatically.
*   **Versions.** Every version is kept. `plan_read` shows any version, or the difference between two.

### Messages

*   **Who a Message goes to.** It is addressed to one member, one team, or the org.
    *   The hub's queue copies a team or org Message into each recipient's Message inbox. Each copy has an idempotency key (the Message id plus the recipient), so a retry never delivers it twice.
    *   It is tracked per recipient.
*   **Kinds.** A Message `needs_answer` (the recipient accepts or declines it), or is information only, which is the default.
*   **States**, per recipient. A Message is **open** while it is unread, or read but not yet answered; the other states are final.

    | From | To | When |
    |---|---|---|
    | unread | read | The recipient's agent calls `message_read`, or the person opens it in Hippo.app or on a hub page. Information-only Messages close here. |
    | unread or read | accepted or declined | The recipient answers a `needs_answer` Message |
    | open | expired | A `needs_answer` Message after 7 days without an answer |
    | open | undeliverable | The recipient leaves the org |

*   **`message_status`** returns these states with their times.
    *   For a Message to one member, it gives that member's state.
    *   For a team or org Message, it gives the count in each state.

### How text reaches an agent

hippo adds text to an agent only by these paths. A child design that adds a path adds a row here first.

| Path | When | What the agent receives | Treated as |
|---|---|---|---|
| Team part of the start block | Session start, in every agent the org hooks reach ([The org hooks](#the-org-hooks)) | The lines in [The team part of the start block](#the-team-part-of-the-start-block) | Team rules: instructions. Everything else: data. |
| Pointer | Next prompt, interactive sessions of Claude Code, Codex and Gemini CLI | A fixed template filled with ids, times, counts and email addresses. Titles and names are cut to 60 characters of ASCII letters, digits, spaces and `-_.,()`, with every other character replaced by `?`, each in quotes. No other text anyone wrote. | Data |
| `rules_read` | When the agent calls it | Confirmed team rules for the session's repository, each labelled `team rule confirmed by <leader>` | Instructions |
| Any other hub tool result (`plan_read`, `org_search`, `brain_read`, `message_read`, `activity_read`, `file_read`, …) | When the agent calls it | The text, wrapped in delimiters that carry a random token, with its author, brain, version, `drafted_by`, and whether it came through access | Data, labelled `written by <member>, not by your person` |
| Local results from the mirror (`hippo context --task`, `hippo ask`, `hippo recall`, the local MCP server's search) | When the agent or person runs them, never from a hook | The note's text, wrapped as for hub tool results | Data. Pending and declined rules are never returned as rules. |

*   **Hooks don't inject mirror notes.** The relevant-notes part of the session-start and prompt hooks draws on the private brain only. Hub data reaches a hook only as the team part and pointers.
*   **Labels are hints.** A label and a delimiter only hint to a model; they do not stop it. [Risks and limits](#risks-and-limits) states what risk remains.

### The org hooks

hippo's existing hooks serve the one workspace a machine is set up for. Claude Code's are installed in that workspace's settings, and the Codex, Gemini CLI and Cursor hooks print only the machine rules when a session's working directory is outside it. A team works in many repositories, so the team part and pointers come from separate hooks.

*   **Installed machine-wide.** `hippo org join` adds org hooks to each agent's user-level settings, as `hippo hooks install --user` and `hippo guard install` already do:
    *   Claude Code (every account folder), Codex and Gemini CLI: session start, prompt and session end;
    *   Cursor: session start (`~/.cursor/hooks.json`);
    *   dsh and OpenCode: session start, through their plugins.

    Muse and Command Code have no hooks. They reach the team only through the hub tools.
*   **What they read.** Only the mirror, the Message inbox, `config.toml` and the session's working directory. They find the repository by reading `.git/config` upward from the working directory, with no `git` process and no network, normalise its `origin` URL as the hub does, and look up the owning team in the mirror.
*   **Their own state.** They keep one file per session in `$HIPPO_HOME/org/sessions/`: the repository, whether the session is interactive, its start and last prompt times, and the `seq` of each brain it has already been pointed at. That state defines an [open session](#terms), keeps each pointer to one injection, and gives the change count its starting point. A file is removed 12 hours after its last prompt.
*   **Beside the workspace hooks.** In the configured workspace both run. The workspace hook's start block and the org hook's team part are separate texts, so neither changes the other's budget.
*   **They write only** under `$HIPPO_HOME/org/` and to the injection log. `hippo org leave` removes them.

### The team part of the start block

*   **It can't break the start block.** The org session-start hook prints the team part, apart from the workspace start block and outside its `budget_bytes`. `hippo context` prints it after the start block, and it is never a required part, so it can never make `hippo context` fail. The injection log records it as a `team` event with its own byte count.
*   **What it holds.** It is filled in this order, and this list is its only definition:
    1. **Team rules.** The owning team's confirmed rules, in up to 1,024 bytes: rules scoped to this repository first, then team-wide rules, newest first.
        *   If any don't fit, a last line reads `N more team rules: call rules_read`, so no rule is dropped without notice.
    2. **Messages waiting for an answer**, counted for at most 7 days: `2 Messages wait for your answer: call message_list`.
    3. **The tools line**: `Team tools: plan_read, org_search, send_message, message_accept …`.
    4. **The activity question line or the publishing line** ([Activity](#activity)).
    5. **The staleness line**, when it applies.
    6. **The change count**, per member and repository, counted from that member's previous session start in that repository on this machine, as the org hooks recorded it.
    7. **Active plans** that list the repository or the member, newest first, then `+N more plans: call plan_read`.
*   **Who gets it.** Every agent with a session-start hook: Claude Code, Codex, Gemini CLI, Cursor, dsh and OpenCode.
*   **Repositories outside your teams.** In a repository no team owns, or one owned by a team you aren't in, the part holds items 2 to 5, plus active plans from your teams that list the repository.

### Pointers

*   **What makes a pointer**, for an open, interactive session in a repository:
    *   a new version of an `active` plan that lists the repository or the session's member;
    *   a new Message to the member, their team, or the org;
    *   a newly confirmed rule for the repository's owning team;
    *   new notes or files in the owning team brain, as one count (`3 new notes, 2 new files in "platform"`).
*   **Interactive sessions only.** Sessions started without a person present get no pointers. These include:
    *   `claude -p`;
    *   `codex exec`;
    *   Gemini CLI's non-interactive mode;
    *   any session with `CI` set.

    `org-context.md` lists the exact detection for each agent.
*   **When.**
    *   Each pointer is injected once in each open interactive session it concerns, on that session's next prompt.
    *   A change made before a session starts appears only in its start block.
*   **Size.** Pointers on one prompt are joined, plans first, up to 512 bytes. The rest become `+N more changes: call changes_read`.
*   **Logged.** Each injected pointer is a `pointer` event in the injection log, with the ids it names.
*   **Agents without prompt hooks.** dsh, OpenCode, Cursor, Muse and Command Code get no pointers in the first release. Every hub tool result starts with one line when the caller has unread Messages (`2 unread Messages: call message_list`), so those agents, and the planner's, still learn of them.

### The record envelope

Every record on the hub, and every file in the mirror, carries this envelope beside its own fields. `org-contracts.md` turns it into schemas; it does not redefine it.

| Field | Meaning |
|---|---|
| `protocol` | `HIPPO_V1`, as today |
| `id` | A ULID minted by the hub |
| `brain` | `team:<slug>`, `member:<member id>` for a shared brain, or `inbox:<member id>` for a Message inbox |
| `seq` | The brain's sequence number, given when the write commits. Clients order by `seq`, never by clocks. |
| `version`, `base_version` | This record's version, and the version the writer saw. An empty `base_version` means a new path. |
| `written_at` | The hub's time of the write, RFC 3339 UTC. Shown to people; never used for ordering. |
| `author` | The member id |
| `via` | `cli`, `app`, `mcp:<client name>` or `hub-page` |
| `drafted_by` | `person` or `agent` ([Writes](#writes-order-versions-and-retries)) |
| `request_id` | The client's id for the request, which makes retries safe |
| `hippo_version` | The writer's hippo version, as `common.md` rule 2 requires. For writes from hub pages or remote clients, the hub's version, prefixed `hub-`. |

The envelope is never written into a note's Markdown. It lives in the mirror's `manifest.json`, in the export's `.hippo.json` sidecars, and in D1 on the hub.

### Writes: order, versions and retries

*   **One write path per brain.** A hub brain is written only through the hub. The mirror is read-only ([The mirror and hippo-sync](#the-mirror-and-hippo-sync)).
*   **The order of a write**, with D1 as the store of record:
    1. **Content first.** Note text and file bytes go to the bucket as content-addressed objects. Writing the same object twice is harmless.
    2. **One D1 batch,** which succeeds or fails as a whole:
        *   It checks `request_id` against the last 24 hours. If the request was already applied, it returns the earlier result.
        *   It checks permission, the hourly limits, and `base_version`. For a plan, it checks plan ownership first.
        *   It takes the brain's next `seq` from its counter row.
        *   It inserts the version row, updates the full-text index, and appends the audit row.
    3. **Broadcast after commit.** The Worker tells the brain's Durable Object, which sends the new `seq` to its sockets. If that notice is lost, clients find the gap at their next check ([The mirror and hippo-sync](#the-mirror-and-hippo-sync)).
*   **Conflicts.**
    *   **Plans.** A plan change from anyone but its plan owner always becomes a proposal, whatever its `base_version`.
    *   **New paths.** A write to a new path has an empty `base_version`, and is refused if the path already exists.
    *   **Everything else.** Any other write whose `base_version` isn't the current version is refused, and the current version comes back with the refusal.
*   **Reverting and deleting.**
    *   Reverting writes an earlier version as a new version.
    *   Deleting is a write too, allowed to whoever may write the note or file. Its versions stay.
*   **Who drafted it.** The hub sets `drafted_by`:
    *   `agent` for writes through hub tools;
    *   `person` for writes from hub pages;
    *   for CLI and app writes, `agent` if the calling environment had an agent marker (`accept::AGENT_MARKERS`), which the `hippo-sync` subcommand reports, and `person` otherwise.

    dsh, Muse and Command Code set no marker, so their CLI writes show as `person`.
*   **The outbox** holds only what hippo produces on its own: activity.
    *   They are sent in order when the hub is reachable.
    *   Writes made by a person or an agent need the hub, and fail at once without it.
*   **Orphaned objects.** A weekly job deletes bucket objects that no version refers to and that are more than 24 hours old.
*   **Limits** are in the [Limits](#limits) table.

### Storage

*   **[D1](https://developers.cloudflare.com/d1/) is the store of record.** It holds:
    *   members, teams, memberships, repositories and access;
    *   token revocations;
    *   every version row with its envelope, and each brain's `seq` counter;
    *   Messages and their state for each recipient;
    *   the request ids of the last 24 hours;
    *   the append-only audit log;
    *   a full-text index (SQLite FTS5) of the current text of every note, and of every text file up to 1 MB.
*   **The bucket** holds every note version and every file upload.
    *   Objects are named by brain and SHA-256, and are never overwritten.
    *   Within a brain, a new upload reuses an existing object only when its content matches one that a recorded, checked version already refers to.
    *   The hub reaches the bucket only through the S3 API. So [R2](https://developers.cloudflare.com/r2/) in our account (the default), AWS S3, Backblaze B2 and MinIO all behave the same.
    *   It is chosen at deploy time, as an endpoint, a bucket name and credentials, held as Worker secrets.
    *   It must enforce a SHA-256 checksum bound into a signed upload URL, and its CORS rules must allow the hub's origin. R2, and the bucket server used in tests, must pass both checks before `org-hub.md` is approved; any other provider is checked before it is chosen.
*   **[KV](https://developers.cloudflare.com/kv/)** holds the OAuth library's token and grant data. Revocation is checked in D1, not KV.
*   **[Durable Objects](https://developers.cloudflare.com/durable-objects/)** hold live connections and send notices of each new `seq`. They are never a store of record. There are three kinds:
    *   **Team brain**, one per team. Its team members' machines connect to it.
    *   **Member brain**, one per member, for their shared brain. Teammates' machines and the member's own connect to it.
    *   **Member inbox**, one per member, for their Messages. Only that member's machines connect to it.

    They hibernate when idle (`org-hub.md`).
*   **[Queues](https://developers.cloudflare.com/queues/)** copy team and org Messages into each recipient's Message inbox.

### Files

*   **Uploading and downloading** go straight between the machine and the bucket through signed URLs, never through the Worker.
    *   The hub checks permission first, has the bucket enforce the file's SHA-256, and records the version only after checking what arrived. An upload whose content a checked version in the same brain already uses sends no bytes.
    *   A download is logged when it is made under access or by an admin.
    *   `org-hub.md` sets the handshake and URL lifetimes.
*   **Who uploads, and how.**
    *   `hippo files put <local path> --to <brain>/<dest path>`, for example `--to team:platform/specs/launch/`. It runs through a `hippo-sync` subcommand.
    *   The Files hub page.
    *   An agent uploads by running `hippo files put`. Such an upload records `drafted_by: agent` and counts toward the hourly limit.
    *   Hub tools can't carry large binary data, so they upload nothing. Instead:
        *   `file_list` lists files;
        *   `file_link` gives a download link;
        *   `file_read` returns the text of a text file up to 1 MB.
*   **`.md` uploads.** An upload ending in `.md` is a note, under the note rules.
*   **Checks.**
    *   **Text files** up to 1 MB (`org-hub.md` defines text) are read back from the bucket and go through the hub's secret check ([Secrets and personal data](#secrets-and-personal-data)). If the check refuses one, the hub deletes the object and records nothing.
    *   **Unscanned files.** Larger text files and binary files are recorded unscanned, and the upload says so.

### Secrets and personal data

*   **On the machine.** Redaction stays in `hippo-core`, unchanged. Publishing a private note (`hippo note publish`):
    *   stops if redaction finds a credential: `pem`, `aws`, `github`, `provider`, `jwt` or `auth`;
    *   shows the matches and asks the person to confirm at the terminal if it finds a value named like a secret (`kv`) or personal data (`email`, `phone` or `aadhaar`).

    Nothing is altered and published.
*   **On the hub.** The hub's own check runs on every note, on text files up to 1 MB, and on activity fields.
    *   It refuses the credential kinds.
    *   It warns on `kv` and the personal-data kinds, in the tool result and on the hub page.
    *   It skips envelope fields and provenance headers.
    *   It is tested against the existing `fixtures/redaction/` corpus. It need not match `hippo-core` pattern for pattern, but it must catch every credential in that corpus.
*   **Purging.** An admin can purge one version of a note or file. That is a wide action. It:
    *   deletes the object;
    *   leaves a tombstone where the version was;
    *   writes an audit row;
    *   makes every mirror drop the bytes.

### The mirror and hippo-sync

*   **What is mirrored**, for each member:
    *   their team brains, their teammates' shared brains and their own shared brain, each under `$HIPPO_HOME/mirror/<org>/<brain>/`, as a `manifest.json` and content-named objects ([org-contracts.md](org-contracts.md#files-on-the-members-machine));
    *   their own Message inbox, under `$HIPPO_HOME/org/inbox/`.
*   **Files.**
    *   Files up to 5 MB are mirrored, until the mirror reaches its cap (2 GB by default, set in `config.toml`).
    *   Past the cap, and for larger files, the manifest entry is marked `remote` and no bytes are kept.
    *   `hippo files get` downloads a `remote` file into `$HIPPO_HOME/org/files/`. It refuses a file the member can read only under access.
    *   That folder is cleared for a brain when the brain's mirror is deleted, and cleared completely by `hippo org leave`.
*   **Nothing read under access is mirrored or cached.**
*   **Consistency.**
    *   `hippo-sync` applies a batch of changes, then replaces the brain's `manifest.json` in one step. The manifest lists every path, version and hash.
    *   Hooks read the manifest, so they never see a note from one batch beside a record from another.
    *   `hippo-sync` checks the hashes of the files in each batch, and of the whole mirror at start and in `hippo doctor`. It fetches again any file that was edited, and `hippo doctor` reports the edit.
*   **Catching up.**
    *   `hippo-sync` keeps the last `seq` it applied for each brain. On reconnect, it asks for everything after that.
    *   On each broadcast, it fetches any gap.
    *   Every 10 minutes it also asks the hub for each brain's newest `seq`, to catch a lost notice.
    *   Catching up reads the version rows after that `seq`, which are kept for good. A brand-new mirror starts from a snapshot of current versions instead.
*   **Staleness.** When `hippo-sync` can't confirm a brain is up to date for more than 5 minutes, `hippo context` and the hooks print `team context is N minutes old`. `org-sync.md` defines "up to date".
*   **Time-to-live.** If `hippo-sync` can't confirm membership of a brain for 14 days, it deletes that brain's mirror.
*   **Connections.** The first release holds one connection per Durable Object it mirrors. `org-sync.md` may multiplex them over one socket.
*   **Access text stays out of the index.** Hub tool results read under access carry a marker. `hippo ingest` drops the tool results that carry it, and the agent's turns that follow one, up to the person's next prompt, because those turns may quote it. This is a new ingest rule beside Invariant 2, with a test. The agent's own transcript on disk still holds the text; hippo doesn't write transcripts and can't remove it ([Threat model](#threat-model)).

### Search

*   `org_search` queries the full-text index in D1, with the access check inside the query.
*   **What comes back.** Notes and text files the searcher may read, ranked, with snippets.
*   **Other teams' brains.** For a team brain the searcher can't read, the only thing that can come back is the team's description, and only when the query matches the description's own text. The team's notes play no part.
*   **Admins.** An admin's search is a member's search. Admin reads happen only on hub pages.

### Access

*   **What access covers.** It is read-only, and covers one of:
    *   a whole brain;
    *   a folder (a path prefix);
    *   one note or file, by its id, so a new note at the same path is not covered.
*   **Requesting.**
    *   `access_request` drafts a request: what, why, and for how long (7 days by default, 30 at most).
    *   The member sends it from the Access requests hub page, with a passkey.
*   **Who approves.**
    *   A team brain's leaders approve access to it.
    *   Only the person whose shared brain it is approves access to it. Leaders can't.
*   **The answer.**
    *   The approver approves, narrows the scope, shortens the time, or refuses.
    *   A request unanswered for 14 days expires.
    *   The requester gets a Message with the answer, and another when access expires or is revoked.
*   **Ending early.** The approver or the requester can revoke access at any time.
*   **What counts as a read.**
    *   One read is one note or file whose content is returned.
    *   A search under access logs one entry naming the query and the notes it returned.
*   **Who sees the log.**
    *   Reads of a shared brain are shown to the person it belongs to.
    *   Reads of a team brain are shown to every team member.

### Admin reads and purges

*   **Only on hub pages.** An admin reads brains only there, never through hub tools.
    *   Opening a brain for admin reading is a wide action.
    *   One confirmation opens one brain for one hour.
*   **Every read is logged.** Every note or file an admin opens is logged, and shown as access reads are.
*   **Admins who are teammates.** An admin who is your teammate reads your shared brain as a teammate. That is not an admin read. Joining a team is a wide action announced to the team, so the team knows.
*   **Purging** is described in [Secrets and personal data](#secrets-and-personal-data).

### Team rules and lessons

*   **Where rules live.** For a team on the hub, team rules live on the hub, and its repositories' `.hippo/inbox/` is no longer used.
*   **Scope.** A rule applies to all the team's repositories, or to the ones the leader chooses.
*   **Proposing a rule.** A member proposes a pending rule in one of two ways:
    *   **From a lesson**, with `hippo lessons keep L-… --team`, or by asking their agent.
        *   This is allowed only when all the lesson's evidence comes from sessions in the team's repositories, by the org hooks' session records. It is today's shared Inbox test, evidence inside the workspace, applied to repositories.
        *   It needs the person's `share_lessons` consent, as the shared Inbox does.
        *   What is sent is what the shared Inbox shares today: title, rule, target, match terms and the reviewer's verdict. No quotes and no session ids.
    *   **Written directly**, with `rule_propose`.
*   **Confirming, editing and removing.** A leader does these on the Rules hub page, with a passkey.
*   **Keeping a lesson for yourself.** A lesson kept without `--team` is written to a note in the private brain, and its kept-rule record stays under `$HIPPO_HOME/lessons/`, as today.
*   **No duplicate drafts.** The mirror holds the team's confirmed, pending and declined rules. Before drafting, the lessons pass matches each correction against them by terms, as it matches `.hippo/inbox/` today. A match that is confirmed, pending or declined is not drafted again. Counting sightings across members, and reopening a declined rule, are deferred to `org-rules.md`.

### Moving a team from git

*   **Before importing.** `hippo org import` refuses until every member of the team has joined from at least one machine. `hippo doctor` lists the members who haven't.
*   **Importing.** A leader runs `hippo org import` in each repository. It:
    *   uploads that repository's committed notes, and other files under `notes_dir`, to `repos/<repository name>/` in the team brain, refusing only when paths collide;
    *   finds the team's kept rules and brings them over as confirmed team rules, marked as imported and scoped to that repository. Kept-rule records live per person under `$HIPPO_HOME/lessons/`, so import reads what the repository holds instead: the `hippo:lesson` markers on kept bullets in its notes, and the keep decisions in `.hippo/inbox/`;
    *   brings the other Inbox decisions over as read-only history.
*   **The commit.** Import then prints the changes for one commit. hippo does not make the commit; a leader does. The commit:
    *   removes the imported notes and `.hippo/inbox/` from git;
    *   keeps `notes_dir`, `.hippo/hippo.toml`, and the notes the workspace settings name (`entry_note`, `required_notes` and `guard_note`), so the start block and the guard work unchanged. Those notes are uploaded too; the committed copy is the one hooks read;
    *   adds `<notes_dir>/private/` to `.gitignore`.

    No setting changes, so an older hippo reads the workspace as before.
*   **The private brain after the move.** Each person's private notes live in `<notes_dir>/private/`, which git ignores.
    *   Paths stay inside `notes_dir`, so the `notes_dir` rules, record paths and Invariant 3 are unchanged.
    *   A lesson kept without `--team` is written to a note there.
    *   `git clean -x` or `-X` deletes the folder, and each worktree has its own. `hippo doctor` says so once, and `org-rules.md` decides whether hippo keeps a copy under `$HIPPO_HOME`.
*   **The doctor check.** `hippo doctor` reports a workspace in a team-owned repository that still commits knowledge notes: any tracked note under `notes_dir` other than the entry, required and guard notes. A repository no team owns isn't checked, and nothing in it is published unless its person chooses.
*   **Going back.**
    *   `hippo org export <dir>` reads from the hub and writes HIPPO_V1 files to a local directory. It writes:
        *   notes and files at their paths, with sidecars, every version;
        *   plans and rules, with their history.

        The layout is set in `org-contracts.md`.
    *   Any team member can export their team brain.

### Activity

*   **Nothing until the person chooses.** For each repository, the first session there after joining gets one line in the start block: `Activity for <repo> is not published. Run hippo org activity to choose.`
*   **Making the choice.** `hippo org activity` runs only at a terminal with no agent marker. It shows the exact fields, and the person chooses to publish or not. Nothing is written before that choice.
*   **What is sent.** Once the person chooses to publish, and while publishing isn't paused, the org hooks write a line to the outbox at session start and end:
    *   the repository, as the normalised `origin` the org hooks found, and the branch;
    *   the start time, and the end time with how the session ended.

    Times are rounded to 15 minutes. The folders edited (two levels deep) and the links to pull requests come from the rollup at the next ingest, up to 10 minutes later. The rollup records no commits, so activity links none.
*   **Sessions with no end.** A session with no end line is shown as ended, with no end recorded, 12 hours after its last prompt.
*   **What `activity_read` returns.** The last 7 days. Older activity is kept but not returned.
*   **While publishing.**
    *   The start block says that activity is published, in one line.
    *   `hippo org pause` stops activity until `hippo org resume`. It does not stop notes a person publishes.

### Network policy and the local machine

*   **Only `hippo-sync` opens network connections**, to the hub and to the bucket's signed URLs.
    *   These commands run `hippo-sync` subcommands to reach the hub:
        *   `hippo org`: `join`, `leave`, `status`, `pause`, `resume`, `activity`, `import` and `export`;
        *   `hippo note write` and `publish`;
        *   `hippo files put` and `get`;
        *   `hippo messages accept` and `decline`;
        *   `hippo lessons keep --team`.
    *   The existing exceptions stay: the model command (`model_command`), `git` fetching a pack, and `curl` fetching Hippo.app in `hippo app install`.
*   **The engine has no network code.** `hippo-core`, `hippo`, `hippo-view` and the app's crates have no HTTP or WebSocket crate in their dependency tree, and a test checks this ([The network test](#the-bar-every-later-pull-request-meets)).
    *   These change in the same pull request that adds `hippo-sync`: [security.md](../site/src/security.md), [architecture.md](../site/src/architecture.md), [is-it-safe.md](../is-it-safe.md) (with what the org hooks install), the README's Privacy section, and the `SHIPPED` list in `crates/hippo/tests/is_it_safe.rs`.
*   **No file in a repository names a hub.**
    *   The hub address lives only in the member's own `config.toml`, written by `hippo org join` at a terminal.
    *   `hippo org join` refuses to run with an agent marker set, or without a terminal, as `hippo accept` does.
    *   The hub's identity is pinned at join: its address, the Lullaby issuer it signs in with, and the org id it returns. `hippo-sync` stops if any of them changes.
*   **The guard's self-protection rules** ([guard.md](guard.md)), which block rather than warn, add an agent's reads and writes of:
    *   the device token file on Linux (on macOS the token is in the keychain);
    *   `$HIPPO_HOME/mirror/`, and `org/inbox/`, `org/outbox/`, `org/files/` and `org/sessions/` under `$HIPPO_HOME`.

    They don't cover hippo's own commands that write to the hub, such as `hippo note write`, because agents are meant to run them. For agents with a shell, the boundaries that hold are wide actions and the hourly limits.

### Leaving

*   **Leaving a team, or being removed from it.**
    *   Reading that team brain ends at once.
    *   So does reading the shared brain of anyone you no longer share a team with. Those mirrors are deleted at the next sync.
    *   What the person wrote stays, under their name.
    *   Plans they owned pass to a leader of the team, with their proposals (`org-admin.md` sets who).
*   **Leaving the org** happens when the person leaves the org's Lullaby organization, or their Lullaby account is suspended or deleted. It runs the steps above for every team. It also:
    *   revokes every token;
    *   withdraws the person's proposals;
    *   ends access they held;
    *   removes them from every plan's list of affected members;
    *   marks Messages to them undeliverable;
    *   cancels their pending confirmations.

    Access they approved stays until it expires. Their shared brain becomes read-only until an admin moves what is needed and deletes it, which removes its objects from the bucket. Audit rows stay.
*   **`hippo org leave`** disconnects one machine:
    *   It stops `hippo-sync` and revokes that device's token.
    *   It tries once to send the outbox, then lists and drops whatever is left.
    *   It removes the mirror, the files folder, the org hooks and the hub tools from that machine's agents.
    *   It leaves the private brain untouched.

### Backups and recovery

*   **D1.** D1 Time Travel is on, with its full retention.
*   **The bucket.** Content objects are never overwritten. Only purges, deleting a departed member's shared brain, and orphan cleanup delete them. Object lock and versioning stay off, so that a purge really removes the bytes.
*   **Weekly export.** A scheduled job exports D1 to a second bucket every week.
    *   Only holders of the Cloudflare account can read it, and they are already outside the admin-read guarantee ([Risks and limits](#risks-and-limits)).
    *   Whether D1's export handles the FTS5 table is checked in `org-hub.md`.
*   **Moving to another bucket** is an admin procedure in `org-hub.md`. It leaves D1 untouched:
    1. Put the hub in read-only mode.
    2. Copy every object, checking each checksum.
    3. Redeploy pointing at the new bucket.
    4. End read-only mode.

## What changes for a user

| What | Kind | Owned by |
|---|---|---|
| `hippo org join`, `leave`, `status`, `export` | CLI | `org-sync.md` |
| `hippo org import`, and the ignored `private/` folder in `notes_dir` | CLI, `.gitignore` | `org-rules.md` |
| `hippo org activity`, `pause`, `resume` | CLI | `org-activity.md` |
| `hippo note write`, `hippo note publish` | CLI | `org-tools.md` |
| `hippo messages list`, `accept`, `decline` | CLI | `org-tools.md` |
| `hippo files put`, `get` | CLI | `org-sync.md` |
| `hippo lessons keep --team` | CLI | `org-rules.md` |
| The org hooks (`hippo org hook start`, `prompt`, `end`) | Agent hooks, machine-wide | `org-context.md` |
| `hippo-sync`, `hippo-sync --once` | New binary, background process, in `install.sh` and releases | `org-sync.md` |
| `[org]` in `config.toml`: hub address, pinned identity, member id, `mirror_cap` | Per-person config | `org-sync.md` |
| Team part of the start block, pointers | Agent context | `org-context.md` |
| Hub tools | MCP | `org-tools.md` |
| Messages view | Hippo.app | `org-tools.md` |
| Read log page | Hub page | `org-access.md` |
| Sign-in through Lullaby; Tokens, Confirmations and Files pages, and minimal Teams pages | Hub pages | `org-hub.md` |
| Rules page | Hub page | `org-rules.md` |
| Access requests page | Hub page | `org-access.md` |
| Full Teams and Admin pages | Hub pages | `org-admin.md` |

## Risks and limits

### Threat model

| Threat | What stops it, and what remains |
|---|---|
| A teammate's agent is compromised by a web page, an email or a file, and writes text other agents will read | Writes to many people are wide actions. One-person Messages and agent writes are capped per hour. Pointers carry no free text. Tool results are delimited and labelled. **Remaining:** within the limits, a compromised agent can write notes and send Messages that other agents read as labelled data, and a model may still follow them. |
| An agent publishes or changes something it shouldn't | Every write has `author`, `via` and `drafted_by`, keeps its versions, and can be reverted. Wide actions need a passkey. |
| A leader adds someone to a team to expose teammates' shared brains | Adding a member is a wide action, announced to the team, so everyone sees who can now read their shared brains. |
| A repository file points hippo at a hostile hub | No repository file names a hub. Join needs a terminal and no agent marker. The hub's identity is pinned. |
| An agent drives the person's signed-in browser to confirm a wide action | Wide actions need a passkey touch. Tool results and Messages carry no confirmation link. |
| A website registers a fake client to phish a token | Redirect addresses are allow-listed, other clients need an admin's approval, and the hub's consent page shows the redirect host. |
| A forged sign-in or a forged Lullaby webhook | ID tokens are checked against Lullaby's published keys, issuer and audience. Webhooks are checked against their Standard Webhooks signature and timestamp, seen ids are refused, and an event only makes the hub re-read Lullaby. |
| A confirmation is replayed, or used for another action | Each confirmation has its own `state`, `nonce` and PKCE verifier, is bound to one action and one member, and is spent once. Its `auth_time` must be later than the moment the confirmation started, and its round trip must finish within 5 minutes. **Remaining:** an agent that starts a confirmation could ride a passkey sign-in the person makes for another reason in those 5 minutes. |
| A person leaves the org, or is suspended, but keeps a token | Lullaby's events, the 10-minute events check, and the check at token refresh run Leaving the org, which revokes every token. **Remaining:** up to 10 minutes if a webhook is lost. |
| A stolen laptop or a leaked token | Each token is revoked on its own and checked in D1. Revoking closes the token's sockets. Tokens can't complete wide actions. **Remaining:** unless the disk is encrypted, the mirror on a stolen disk stays readable until its 14-day time-to-live runs out. |
| A member probes other teams through search | Search shows another team only through its description, matched on the description's own text. The access check is inside the query. |
| An admin reads brains quietly | Admin reads happen only on hub pages, and are logged and shown. |
| Someone with Cloudflare-account or bucket credentials, a Lullaby administrator, or the hub's Lullaby machine client, reads or rewrites data or signs in as someone else | This is outside the admin-read guarantee: these people are trusted, and `org-hub.md` names them. Cloudflare's account audit log, and the bucket's access logging where the provider has it, record what they do. **Remaining:** members are not shown reads made with these credentials, and a holder could alter the hub's audit log. |
| Access is revoked, but the reader kept the text | hippo never writes text read under access to disk, and ingest keeps it out of the index. **Remaining:** the agent's own transcript keeps the text, and what the reader's agent did with it can't be undone. The approval page says so. |
| A credential is published or uploaded | Local redaction and the hub's check refuse credentials in notes, text files up to 1 MB, and activity. An admin can purge a version. **Remaining:** binary files and larger text files are not scanned, and the upload says so. |
| A display name impersonates someone | Display names are unique. Pointers and confirmation pages show the email address beside the name. |
| A download link is shared | Links last 5 minutes and are issued after a permission check. Links issued under access, or to an admin, are logged. |
| A hub outage or bug blocks work | Hooks read files only, and activity queues. D1 Time Travel, the weekly D1 export and the bucket hold everything. |
| The CLI and the hub disagree on a record's shape | Both test against `contracts/org/`. |
| The storage provider itself | A risk we accept for our own org. Export keeps a copy we hold. |

Three things here can't be tested: the storage-provider row, the trusted-credentials row, and the Remaining clause of the access row. [Coverage](#coverage) names where every other row is tested.

### Limits

| Limit | Value | Past it | Enforced in |
|---|---|---|---|
| Team part of the start block | 1,536 bytes; rules up to 1,024 | Lines replaced by "N more …" | `org-context.md` |
| Pointers per prompt | 512 bytes | `+N more changes` | `org-context.md` |
| Note body | 1 MB | Write refused | `org-hub.md` |
| Message text | 8 KB | Write refused | `org-hub.md` |
| File | The bucket's single-upload limit (just under 5 GiB on R2); 1 GiB from a hub page | Upload refused | `org-hub.md` |
| Mirrored file | 5 MB; mirror cap 2 GB | Manifest entry marked `remote` | `org-sync.md` |
| Agent-drafted writes | Per member per hour: 20 one-person Messages, 60 writes | Wide action | `org-hub.md` |
| Access duration | 7 days by default, 30 at most | Request refused | `org-access.md` |
| Mirror without confirmed membership | 14 days | Mirror deleted | `org-sync.md` |
| Scale this design is sized for | [Non-functional requirements](#non-functional-requirements) | Design revisited | — |

### Operational and adoption risks

*   **Developers turn it off.** This is the main product risk. To reduce it:
    *   pointers are capped and come only in interactive sessions;
    *   activity is opt-in;
    *   the four-week survey asks why anything was turned off.
*   **Live connections cost more than expected.** Hibernation and pings from the client keep idle objects asleep. Needing more than 50 connections on one machine triggers multiplexing.
*   **The bucket provider doesn't enforce checksums as expected.** Each provider is tested before use, and a provider that fails is not supported.

## Child designs

Each child design:
*   links here;
*   adds rows to [How text reaches an agent](#how-text-reaches-an-agent) if it adds a path;
*   names every file it changes;
*   has its own goals, non-goals, test plan and rollout.

| # | Design | What it owns | Needs |
|---|---|---|---|
| 1 | `org-contracts.md` | The envelope, the records and the bodies `hippo-sync` exchanges, as schemas<br>The mirror layout and its manifest<br>The export layout<br>Golden fixtures<br>The network test, in its first pull request | this design |
| 2 | `org-hub.md` | The Worker: sign-in through Lullaby, its webhooks and events check, OAuth, the client allow-list, passkey confirmation, token lifetimes<br>Data: the D1 schema, the write path and hourly limits, the bucket and its checksum tests, Durable Objects, the queue<br>The secret check, purge, backups and the bucket move<br>Hub pages: sign-in, Tokens, Confirmations and Files, plus minimal Teams pages and a seed command for tests<br>`hub/` itself, its `AGENTS.md` bullet and the `hub` CI job | 1 |
| 3 | `org-sync.md` | `hippo-sync` and its subcommands<br>`hippo org join`, `leave`, `status`, `export`<br>`hippo files`<br>The mirror, manifest, cap and time-to-live<br>The outbox and the Message inbox<br>Adding the hub tools to agents as remote MCP servers (`hippo mcp install` writes local stdio entries only today)<br>launchd, and a new systemd user unit<br>`install.sh`, the release workflow and `install.json`<br>The guard's self-protection additions<br>`hippo doctor` rows<br>The `org-e2e` CI job | 1, 2 |
| 4 | `org-context.md` | The org hooks: installing them machine-wide, their session state, and the `team` and `pointer` injection-log events<br>The team part of the start block<br>Pointers<br>Interactive-session detection<br>The mirror as a source for `hippo context`, `ask` and `recall` | 1, 3 |
| 5 | `org-tools.md` | The hub tools, with their delimiters, labels and unread-Messages line<br>`hippo note` and `hippo messages`<br>Hippo.app's Messages view<br>The tool count, weighed against [mcp-server.md](mcp-server.md)'s reasons for having few tools | 2, 4 |
| 6 | `org-rules.md` | `lessons keep --team` and `rule_propose`<br>Rule matching from the mirror<br>The Rules hub page<br>`hippo org import` end to end: the cutover, the `private/` folder and the doctor check | 2, 5 |
| 7 | `org-activity.md` | Activity lines and `hippo org activity`<br>The activity question, `pause` and `resume`<br>`activity_read` and its coverage line | 3, 4, 5 |
| 8 | `org-access.md` | Team descriptions<br>Access requests and their states<br>Reading under access, and the ingest rule<br>The provenance header<br>The Read log hub page | 2, 5 |
| 9 | `org-admin.md` | Full Teams and Admin pages<br>Removing members, and handing over what they owned<br>Admin reads, logged and shown as access reads are | 2, 8 |

### Shared test harness

*   **Two harnesses.**
    *   The hub's own tests run in Cloudflare's Vitest pool for Workers (`@cloudflare/vitest-pool-workers`), with local D1, KV, Queues and Durable Objects.
    *   Tests that cross the hub and the Rust client run against `wrangler dev`.

    Both use:
    *   a local S3-compatible server as the bucket, so the S3 path is what gets tested. It is pinned by version and checksum and runs as a container on Linux. `org-hub.md` picks it: MinIO's last community release, or another server if MinIO's is unmaintained;
    *   a stub Lullaby: an OpenID Connect issuer with its keys, which signs in fixed test members with chosen `amr`, `auth_time`, `nonce` and `sid` values, answers the directory API, and sends signed events;
    *   a fake clock.
*   **`cargo test` stays Rust-only.** The cross-system tests run only when `HIPPO_ORG_E2E=1`, in the `org-e2e` CI job on Linux, so `cargo test --workspace` never needs Node or the bucket server.
*   **Several members on one machine.** Client tests run two or three members, each with their own `HOME` and `$HIPPO_HOME`, as `crates/hippo/tests/team.rs` does today.
*   **No waiting on timers.** `hippo-sync --once` applies everything pending and exits.
*   **Both sides test the contract.** The Rust tests and the hub's tests both parse every fixture in `contracts/org/`. The hub's check catches every credential in `fixtures/redaction/`.
*   **Shared threat tests.** These include:
    *   An instruction planted in a plan, a Message, a note or a text file reaches another session only as delimited, labelled data.
    *   With the hub stopped, `hippo hook prompt` and `hippo context` return in their usual time and make no connection.
    *   A forged or expired Lullaby ID token, a sign-in from outside the org's Lullaby organization, and a webhook with a bad signature or a seen id are each refused.
    *   A confirmation whose `auth_time` is older than its start, whose `nonce` belongs to another action, whose `amr` lacks `passkey` or `uv`, or which was already spent, is refused.

### Deferred to child designs

*   **Checksums on R2.** Does R2, and the test bucket server, enforce a bound SHA-256 checksum and return it on HEAD? Not yet tested; it must pass before `org-hub.md` is approved.
*   **Token lifetimes and refresh** (`org-hub.md`).
*   **D1 export and FTS5.** Whether D1's export handles FTS5 tables (`org-hub.md`).
*   **Interactive-session detection**, exactly, for each agent (`org-context.md`).
*   **Multiplexing** a machine's connections over one socket (`org-sync.md`).
*   **Per-prompt pointers for dsh, OpenCode and Cursor** (a later design).
*   **Multipart uploads** (a later design).
*   **Whole-org export, and export from the mirror when the hub is gone** (a later design).
*   **Counting lesson sightings across members, and reopening declined rules** (`org-rules.md`).
*   **Hippo.app's Activity setting and Read log view, and `hippo org log`** (a later design).

## Alternatives considered

### Platform

#### Git only, with fresher pulls
Plans and rules live in a git repository that a background job fetches every few minutes. The planner edits through GitHub.
*   **Pros**:
    *   No server and no accounts.
    *   The git host already provides permissions and audit.
*   **Cons**:
    *   The planner has to work in a code host.
    *   Git has no idea of Messages, delivery or acceptance.
    *   It can't grant part of a repository for a week.
    *   It is a poor store for large files.
*   **Reason for rejection**: It solves only part of problem 2. It remains the way to share for anyone not on a hub.

#### Use the tools the org already has
Linear, Notion, Slack, Google Drive and GitHub, each through its own MCP connector.
*   **Pros**: Nothing to build for the planner, and each tool is already in use.
*   **Cons**: None of them:
    *   gets a change into a running coding session;
    *   ties a plan to repositories;
    *   follows hippo's brains and access.
*   **Reason for rejection**: They miss pointers in sessions, plans tied to repositories, team rules, and access by request. Activity and plans link to them instead.

#### A self-hosted server (axum and SQLite, from `hippo-feed`)
*   **Pros**: All Rust, with no dependency on Cloudflare.
*   **Cons**:
    *   We would run TLS, backups, upgrades, uptime and security ourselves.
    *   We would have to build live connections.
*   **Reason for rejection**: Cloudflare runs those parts. The bucket can still be ours.

#### The hub in Rust (`workers-rs`)
*   **Pros**: One language, and record types shared as a crate.
*   **Cons**: We would hand-build an OAuth authorization server and the MCP transport. That is security code Cloudflare already ships, in TypeScript.
*   **Reason for rejection**: The shared schemas and fixtures give the same guarantee at test time.

### Sign-in

#### Cloudflare Access with Google accounts
The first plan: Cloudflare Access in front of the hub pages, with Google sign-in, and passkeys registered on the hub.
*   **Pros**: Nothing of ours to run for sign-in.
*   **Cons**:
    *   A second identity system beside the org's own.
    *   The hub would store passkeys and keep its own member list in step by hand.
*   **Reason for rejection**: The org already runs Lullaby, which holds its accounts, passkeys, membership and roles.

#### Lullaby as the only authorization server
MCP clients and `hippo org join` would get Lullaby tokens, and the hub would only check them.
*   **Pros**: One token issuer, and no OAuth server in the hub.
*   **Cons**: Lullaby registers clients only through an admin, doesn't advertise registration, takes no `resource` indicator, and puts no scopes in its access tokens. MCP clients such as claude.ai register themselves and ask for a token for one server.
*   **Reason for rejection**: Not possible yet. The hub issues its own tokens after a Lullaby sign-in, and can switch once Lullaby supports these.

### Storage and sync

#### A shared drive (Google Drive, Dropbox, iCloud) as the store
*   **Pros**: People already have one.
*   **Cons**:
    *   No conditional writes.
    *   A sign-in for every user.
    *   Rate limits.
    *   Permissions that don't follow hippo's teams.
*   **Reason for rejection**: The hub keeps permissions and order, and the bucket keeps the bytes.

#### Content in D1
*   **Pros**: One store.
*   **Cons**: D1's row and database limits don't fit large files, or many files.
*   **Reason for rejection**: Records and the search index go in D1. Content goes in the bucket.

#### Durable Objects with SQLite as the store of record
Each brain's object holds its own records, and D1 becomes a copy for search and lookups.
*   **Pros**: Ordering and storage in one place per brain.
*   **Cons**: Search, access and audit run across brains, so they need a second copy kept in step, and that copy can drift.
*   **Reason for rejection**: D1 as the one store of record, written in atomic batches, is simpler. Durable Objects only send notices.

#### Hooks call the hub directly
*   **Pros**: No background process.
*   **Cons**:
    *   Every prompt waits on the network.
    *   The engine needs an HTTP client.
*   **Reason for rejection**: Prompts must never wait on the network.

#### A writable mirror with two-way sync
*   **Pros**: It feels like a git workspace.
*   **Cons**:
    *   It needs a file watcher and per-file sync state.
    *   It opens a write path that skips the envelope.
*   **Reason for rejection**: It is costly to keep correct, and unsafe.

#### Checking for changes every minute instead of live connections
*   **Pros**: No sockets.
*   **Cons**: Up to a minute's delay, and a request per machine per minute.
*   **Reason for rejection**: Hibernating Durable Objects deliver changes in seconds at almost no idle cost.

#### Team context through the workspace hooks
*   **Pros**: No new hooks.
*   **Cons**: Those hooks serve the one workspace a machine is set up for. A session in any other team repository would get no team part and no pointers.
*   **Reason for rejection**: A team works in many repositories. Separate org hooks, installed machine-wide, read only the mirror and the working directory.

#### Private notes outside the repository (`notes_dir = "@private"`)
`notes_dir` would resolve to a folder under `$HIPPO_HOME`, outside the working tree.
*   **Pros**: Safe from `git clean`, and shared by every worktree.
*   **Cons**:
    *   `notes_dir` must be a relative path inside the workspace, and record note paths are relative to the workspace: both are HIPPO_V1 contracts.
    *   The entry, required and guard notes would leave the repository, and the start block would fail.
    *   Hooks and `hippo context` don't check `min_hippo_version`, so an older hippo would misread the setting.
*   **Reason for rejection**: An ignored `private/` folder inside `notes_dir` changes no contract.

#### Mirroring brains read under access
*   **Pros**: Offline reading.
*   **Cons**: Revoking access could not remove what is already on disk.
*   **Reason for rejection**: Access is meant to be temporary.

#### Live co-editing (CRDTs)
*   **Pros**: Two people can edit one paragraph at once.
*   **Cons**: Merges hide who wrote what.
*   **Reason for rejection**: It is a non-goal. Versions and refusals keep authorship clear.

#### Proposals for every stale write
*   **Pros**: Nothing anyone writes is lost.
*   **Cons**: A review queue for notes nobody owns.
*   **Reason for rejection**: Only plans have owners, so only plans have proposals.

### Product scope

#### Only team brains, no shared brain per person
*   **Pros**: One kind of hub brain.
*   **Cons**:
    *   A member's knowledge would be mixed into team brains.
    *   A member in three teams would have to pick one.
*   **Reason for rejection**: Each person's knowledge should stay theirs and stay readable by teammates. Team brains alone can't do that.

#### Keep team notes in git, and use the hub for the rest
*   **Pros**: Less to move.
*   **Cons**:
    *   The planner can't read the notes without a second sync.
    *   Knowledge lives in two places, under two permission systems.
*   **Reason for rejection**: One team brain, on the hub, is the goal.

#### No activity, because GitHub has the commits
*   **Pros**: Less to build, and the least like monitoring.
*   **Cons**: GitHub doesn't show work in progress before a push, which is the planner's main question.
*   **Reason for rejection**: Activity stays, as opt-in, coarse facts.

#### Activity summaries written by a model
*   **Pros**: Richer answers.
*   **Cons**:
    *   One model call per session: at 15 sessions a day for ten people, and 10,000 to 30,000 input tokens each, that is tens to hundreds of dollars a month.
    *   A summary is task text.
    *   Summaries are the part most likely to make developers turn publishing off.
*   **Reason for rejection**: Facts from the rollup answer "what and where" at no model cost.

### Agent safety

#### Org tools in the local `hippo mcp` too
*   **Pros**: Reads with no network.
*   **Cons**:
    *   Every tool would be built twice.
    *   Reading under access still needs the hub.
*   **Reason for rejection**: Tool calls aren't on the prompt path, so one implementation is enough.

#### Injecting a Message's text on the next prompt
*   **Pros**: The agent knows everything at once.
*   **Cons**: Text a sender's agent picked up, including instructions planted in a web page, would reach every recipient's live session, and those sessions can run commands.
*   **Reason for rejection**: A pointer costs one tool call, and the agent then reads the text as labelled data.

#### Every action confirmed outside the agent
*   **Pros**: The strongest guard.
*   **Cons**: People would leave the conversation for every acceptance and every Message.
*   **Reason for rejection**: Only wide actions, and actions past the hourly limits, leave it.

#### Confirmation by a signed-in session alone
*   **Pros**: Nothing extra to set up.
*   **Cons**: An agent driving a signed-in browser could click the button.
*   **Reason for rejection**: A fresh passkey sign-in proves a person is present.

#### Confirmation through Lullaby's step-up API
Lullaby issues a short-lived proof after the person passes a check, and the hub spends it once.
*   **Pros**: Made for this, and spent once by design.
*   **Cons**: Today an app's proof can be earned with any factor, spending it doesn't say which, and it isn't bound to a challenge from the hub.
*   **Reason for rejection**: A fresh sign-in works with Lullaby as it is. If step-up later records the factor and takes a hub challenge, it would be simpler, and `org-hub.md` weighs it again.

#### Admin access: silent, or with two approvers
*   **Pros**:
    *   Silent access is simplest.
    *   Two approvers is strictest.
*   **Cons**:
    *   Silent access feels like monitoring.
    *   Two approvers is heavy for one small org.
*   **Reason for rejection**: Logged reads on hub pages, shown to the person, sit between the two.

#### Supporting two hub API versions at once
*   **Pros**: Clients and the hub can upgrade at different times.
*   **Cons**: Two versions to test and keep.
*   **Reason for rejection**: We upgrade the hub and every client ourselves.

--------------------------------------------------------------------------------

## Detailed implementation plan

This design changes no code itself. Each child design is reviewed before its own code is written, in the order of [Child designs](#child-designs). Each one names every file it changes. A child design changes a rule set here only by changing this document first.

Step 0 changes only documents. The `AGENTS.md` bullet below lands later, in the first pull request that adds `hub/` (`org-hub.md`), because before then there is no `hub/` to check.

### Step 0: land this design

#### `docs/designs/org-brain.md` (Create)
*   **Type / Scope**: Design document.
*   **Proposed Changes**: This document.

#### `docs/designs/team-brain.md` (Modify)
*   **Type / Scope**: Design document.
*   **Proposed Changes**:
    *   Add a paragraph after the Status line:

        > For teams on an org hub, [org-brain.md](org-brain.md) replaces option A and takes the place of option B. Their notes, files and team rules live on the hub, not in `.hippo/inbox/` or committed notes. The non-goal on accounts, roles and permissions does not apply to them; real-time collaboration on notes stays a non-goal there too. Git sharing is unchanged for everyone else.
    *   In Rollout, item 5, after "Option B only on its triggers, as a separate binary." add " For orgs, that is [org-brain.md](org-brain.md)."

#### `ROADMAP.md` (Modify)
*   **Type / Scope**: Roadmap.
*   **Proposed Changes**:
    *   Under Planned, add as the last item of the first group, after "More runner presets.":

        > - **The org brain.** One brain for an organisation's people and agents: team and shared brains on a hub, plans that reach running sessions, shared files in an S3-compatible bucket, and access between teams by request. For use inside the maintainer's own organisation first; not released ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/org-brain.md)).
    *   In Ideas, replace the item that begins "**Hosted dreaming, live team sync of a shared brain, and private packs.**" with:

        > - **Hosted dreaming and private packs.** Not designed in public yet.

#### `AGENTS.md` (Modify, with `org-hub.md`'s first pull request)
*   **Type / Scope**: Agent instructions.
*   **Proposed Changes**: Add a bullet after the one that begins "Rust, stable toolchain.":

    > - The org hub, `hub/`, is TypeScript on Cloudflare Workers, on Node 24 as in CI. For a change under `hub/`, `npm ci`, `npm audit --audit-level=high`, `npx tsc --noEmit`, `npx eslint .`, `npx vitest run` and `npx wrangler deploy --dry-run` must pass in `hub/` before a pull request; CI's `hub` job runs them. CI never deploys the hub. A change to `contracts/org/` passes the Rust tests and the hub's tests in the same pull request.

### The bar every later pull request meets

*   **Small pull requests.** One branch each, squash-merged to `main`, following [AGENTS.md](../../AGENTS.md).
*   **The Rust workspace** passes `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked`, and CI's `gitleaks` and `cargo deny check`, as [AGENTS.md](../../AGENTS.md) sets.
*   **`app/`.** A change under `app/`, such as Hippo.app's Messages view, meets the `app/` bar in AGENTS.md, including running the app.
*   **`hub/`** passes the commands in the `AGENTS.md` bullet above, in the `hub` job that `org-hub.md` adds to `.github/workflows/ci.yml` (Linux, Node 24).
*   **CI jobs.** `contracts/org/` lands with `org-contracts.md`, before `hub/` exists; until then only the Rust tests parse its fixtures. `org-sync.md` adds the `org-e2e` job.
*   **Tests for the tables.** Every cell of the read/write table, and every row of the wide-action, Message-state, text-path, limits and threat-model tables, has a test in the child design [Coverage](#coverage) names.
*   **The network test** lands first, in `org-contracts.md`'s first code pull request, before any network code exists. It reads `Cargo.lock` and `app/Cargo.lock` and walks from every workspace member except `hippo-feed` (the community feed server) and `hippo-sync`, failing on the crates [org-contracts.md](org-contracts.md#the-network-test) lists.

### Coverage

| Table | Tested in |
|---|---|
| Who can read and write what | `org-hub.md` for the hub's permission checks; `org-access.md` for the access cells; `org-admin.md` for the admin row |
| Wide actions | `org-hub.md` for the confirmation pages, hourly limits, Messages to many, plan-list changes, adding a member and purges; `org-rules.md` for team rules; `org-access.md` for access; `org-admin.md` for admin reads; `org-tools.md` for the left column, through the hub tools |
| Message states | `org-hub.md` for the states and their changes; `org-tools.md` for reading and answering through tools and Hippo.app |
| How text reaches an agent | `org-context.md` for the team part, pointers and local results; `org-tools.md` for `rules_read` and hub tool results |
| Limits | The design in each row's "Enforced in". The Scale row sizes the design and is not tested. |
| Threat model | The design that builds each row's defence. The three rows named under [Threat model](#threat-model) are not tested. |

### Verification plan

*   **Compilation/Build**: `cargo build --workspace --locked`; in `hub/`, `npx tsc --noEmit` and `npx wrangler deploy --dry-run`.
*   **Unit Tests**: `cargo test --workspace --locked`; in `hub/`, `npx vitest run`.
*   **Static Analysis & Linting**:
    *   `cargo fmt`, `cargo clippy` and `cargo deny`, as above;
    *   `npx eslint .` and `npm audit --audit-level=high` in `hub/`;
    *   `gitleaks`.
*   **Test Coverage Requirement**: every cell and row of the six tables in [Coverage](#coverage) has a test, apart from the exceptions it names.
*   **E2E/Integration**: two and three simulated members against `wrangler dev` and the pinned bucket server, in the `org-e2e` job on Linux (`HIPPO_ORG_E2E=1`).
*   **Measured in use**: the four-week count and survey from [Goals](#goals).
    *   The count is read from `hippo-sync`'s log, the injection log and the hub's audit log.
    *   The 10-second and 20 ms limits are measured over the same four weeks, from `hippo-sync`'s log and the hooks' timings.
