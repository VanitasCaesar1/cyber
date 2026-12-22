# Limits and known gaps

Cyber is early software at version 1.0.0. This page lists what you should expect to go wrong or be missing.

## Scope

- **Eight tools.** Only Claude Code and Codex transcripts, DeepSeek Harness (dsh) session logs, OpenCode's database, Muse Code session logs, Command Code sessions, Cursor agent transcripts and Gemini CLI sessions are read. Other agents can use Cyber through its [MCP server](mcp.md), but their history is not indexed.
- **One workspace per configuration.** `config.toml` names one workspace.
- **Sharing a brain is through git.** Several people can commit one workspace; `cyber init` keeps per-person state out of git. Nothing syncs live, each person's dreaming learns only from their own sessions, and `cyber revert` works only on the machine that dreamed the change (git is the undo elsewhere). See [Sharing a brain in a team](sharing.md).
- **The desktop app is new and narrow.** Cyber.app has Home, Search, Settings and the Loadout, where a chip is edited; everything else is on the command line. It is a download for macOS on Apple silicon only, signed ad hoc and not notarised, so macOS stops it the first time (System Settings › Privacy & Security › Open Anyway). It does not bundle the CLI, and no installer or update command fetches it.
- **Hooks for six agents, a session record for three.** Cyber's hooks run in Claude Code (every profile), Codex and Gemini CLI; Cursor has a start hook; OpenCode and dsh reach Cyber through their plugins, which ask at each session start. Only Claude Code, Codex and Gemini CLI sessions in a folder the workspace serves get a declared record. Every other session, and a Codex session that did not run Cyber's hooks, is a derived record: no task, no declared notes. Nothing should depend on one being declared. Muse Code and Command Code have no hook, so their sessions are read but never given the notes, and the coverage report counts them outside its target. Cursor's hook session id may not match the id ingest gives its transcript, so the report shows only the share of its ids that match.
- **Codex runs Cyber's hooks only once you trust them.** `cyber hooks install` writes them to `$CODEX_HOME/hooks.json`; Codex lists them for review at its next start, and skips them until you trust them there or with `/hooks`. `codex exec` shows no review. A Codex session started before that is read by ingest as before. Windows is not tried.
- **A profile or agent made after the install is not hooked until you run `cyber hooks install` again.** Cyber never writes an agent's settings during ingest; only the commands you run do. `cyber doctor --coverage` shows the gap.
- **User-level hooks serve one home.** A hook serves the home its agent's own environment names (`CYBER_HOME`), else the default folder (`~/.cyber`). If you set `CYBER_HOME` only in your shell, an agent started from the Dock or by another app reaches the default folder, and `cyber hooks install` warns about it.
- **A project's older hooks stay unless they are exact copies in the workspace.** `cyber hooks install` removes an exact copy only from the workspace's own `.claude/settings.local.json`, even when it names another binary. A copy anywhere else, an edited one, or one that names another home is listed and left, and may give a second block (so is a copy elsewhere that names another binary). It finds copies in the workspace's folder and in folders where an indexed session ran.
- **A hook's coverage is measured from when Cyber began logging.** The coverage window never starts before the first line of the hook log or the first install, so a new install reads `measuring` until it holds 20 sessions, and the sessions before the window opens are not counted.

- **Scheduling is installed only on macOS** (launchd). Elsewhere `cyber schedule install` prints cron and systemd lines for you to install; Cyber cannot see whether they run.
- **Not on crates.io.** Install with the install script, the Claude Code plugin's setup, or `cargo install --git` ([Install](install.md)).
- **Linux is tested in CI, not in daily use.** The release has static Linux binaries (x86_64 and arm64) and the test suite passes on Linux in CI, but Cyber is used day to day on macOS on Apple silicon (the Intel build passes the first-run check under Rosetta).

## Finding a session's repository

Cyber decides what a session gets from its folder, by reading files and running no `git` ([How a session's folder is read](concepts.md#how-a-sessions-folder-is-read)). That has limits:

- **A repository's remote is read as written.** Cyber takes the first `url` of `[remote "origin"]` in the repository's `config`. It does not follow `include` or `includeIf` files and does not apply `url.<base>.insteadOf`, so two machines that write one repository's remote differently see two repositories. A repository with no `origin`, or one whose URL Cyber cannot normalise (a local path), is keyed by its main checkout's folder.
- **A remote is a label, not a credential.** Any folder's `.git/config` can claim any remote, so a forged one can mislabel a session in the coverage report. The workspace never serves a session on a remote alone; it needs the session's folder, or its repository's main checkout, to be under the workspace's folder.
- **Only an ordinary git layout is followed.** A worktree is accepted when its git folder and its back-link agree, and git files are read only when they are plain files under 64 KiB. A folder whose git files are anything else (a pipe, a larger file, a worktree that points elsewhere) counts as no repository: under the workspace it is served as the workspace, and elsewhere it gets your rules only.
- **A session's repository is stored once.** Ingest records the answer when it first indexes a session, so a worktree deleted later stays its repository's, and `cyber ingest --full` keeps the stored answers. Sessions indexed before this was stored have none and show as "unknown" in the coverage report. To resolve every session again against today's disk, delete the index (`index.sqlite` and its `-wal` and `-shm` files in your home) and run `cyber ingest`; that discards what the index alone holds, such as sessions whose transcripts an agent deleted.

## Search

- **Words, not meaning.** `cyber recall` matches the words of your query. A paraphrase that shares no words with the turn finds nothing. The eval set's paraphrase queries hit 0 of 4. Cyber has no embeddings or vector search.
- **Context ranking can miss a note by its words.** The relevant-notes part matches the words of the task against a note's title, headings, path and the first 32 KiB of its body, whole after light stemming. A note that says the same thing in other words may be missed, and a weak match gives fewer notes rather than five poor ones ([how it ranks](concepts.md#the-context-budget)).
- **Lone surrogates.** A transcript line holding half of a UTF-16 surrogate pair, such as `\ud83d` with no partner, is rejected by the JSON parser and its turns are not indexed. Cyber logs a warning.
- **Codex tool calls are unconfirmed.** The mapping of Codex tool calls and their results follows the OpenAI Responses API schema, but the Codex rollouts checked so far contained no tool calls. Messages were checked against a real rollout. If a rollout's tool calls do not appear in `cyber recall`, that is a bug worth reporting.
- **What Cyber leaves out of Claude Code.** Thinking blocks, images and every other block that is not text, a tool call or a tool result. Every attachment record is skipped except a background task's end notice (`<task-notification>`), which is indexed as a user turn. A Workflow's `journal.jsonl` is not a transcript and is not read.
- **What Cyber leaves out of Codex.** `developer` messages (instructions Codex adds for the model), reasoning items, `event_msg` records and every other record or payload type that is not a user or assistant message, a tool call or a tool result.
- **dsh is a developer preview.** DeepSeek Harness says its log format will change. Cyber reads log formats 3 and 4; a log in any other format is not read, and `cyber doctor`'s `dsh logs` row names it. Only dsh's JSONL storage is read, and only the newest generation of each session. A compressed (`.zstd`) log is read whole each time it changes.
- **What Cyber leaves out of a dsh log.** Why a turn ended (`turn/end`), token counts and rate limits, team mode, workflows, jobs and `plugin:` records are not read. dsh's core tools are stored under Claude Code's names (`bash` as `Bash`, `read` as `Read`, …), and a failed result is written the way Cyber reads a failure (`Exit code N`, `<tool_use_error>`), so `recall` shows those spellings. See the [design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/dsh-adapter.md).
- **OpenCode 2 only.** Cyber reads OpenCode 2's tables (`session_v2`, `session_message`) and checks them before it reads; `cyber doctor`'s `OpenCode database` row says whether a database is read and, when its schema is newer than this Cyber knows, says so. OpenCode 1's tables and JSON files are not read (OpenCode 2 copies them into its own), nor is `opencode-next.db`. When OpenCode is not running, opening its database makes SQLite create an empty `-wal` and a `-shm` file beside it; the database itself is never written.
- **What Cyber leaves out of OpenCode.** Attachments' contents (their name, type, size and path are indexed), text OpenCode adds for the model, commands run with `!`, cost, token counts other than a sub-agent run's (which Fleet shows, as for Claude Code), and permission prompts (OpenCode keeps those in memory, so Fleet shows a call waiting for permission as running). OpenCode does not record who interrupted a run, so every interruption reads as stopped by you; a reply cut off at the model's output limit is not shown. Core tools are stored under Claude Code's names and argument names (`shell` as `Bash`, `filePath` as `file_path`, …). See the [design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/opencode-adapter.md).
- **Muse Code's log is undocumented.** Muse is closed source, and Cyber reads what Muse 1.4.18 wrote in real sessions: prompts, assistant messages, tool calls and their results. A record in a version other than 1 is skipped with a warning in the ingest log. Sub-agent logs, prompts typed while a run is going, and large tool outputs Muse moves to `tool-outputs/` are not read, and tool names are kept as Muse writes them. See the [design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/muse-adapter.md).
- **Command Code: every branch, version 3 only.** Cyber reads every message of a Command Code session in file order, so a branch the person went back from is indexed with the one they kept. Version 1 and 2 files are reported as files Cyber could not read; Command Code converts them when it next opens them. Compaction summaries and sub-agents are not read, tool names are kept as Command Code writes them, and its learned preferences (`taste.md`) are not read. See the [design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/command-code-adapter.md).
- **Cursor: agent transcripts only, no tool results.** Cyber reads the agent transcripts under `~/.cursor/projects/<project>/agent-transcripts/`, which Cursor's agent writes in the editor and in `cursor-agent`; the editor's older chat store (`state.vscdb`) and the CLI's `store.db` are not read. The transcripts hold no tool results and no per-line times: each turn has the time of the prompt before it, to the minute, and incidents that need a tool's output are not found. A session's folder is found by reading the project folder's name back against the disk, so a moved or deleted project's sessions belong to no workspace. Cursor's `sessionStart` hook gives a new chat the start block; Cursor does not wait for it, and has no prompt hook, so the notes for a task come through the MCP server. See the [design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/cursor-adapter.md).
- **Gemini CLI: from its source, not from real sessions.** The format was read from Gemini CLI's documentation and source, which disagree on the project folder (hashed or named) and the file (one JSON document or JSON Lines); Cyber reads both. Rewinds are not followed, so a rewound message stays indexed. An older, hashed project folder names no directory, so its sessions belong to no workspace. `logs.json` and `/chat save` checkpoints are not read. See the [design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/gemini-adapter.md).
- **An ingest tick trusts a file's size, modification time and inode.** A file edited so that all three stay the same (a tool that restores the modification time) is not read again until `cyber ingest --full`. A file modified in the last two seconds is always read.
- **Index size.** The index of a large transcript history can reach several gigabytes in your home (`cyber doctor` shows it). It needs no maintenance. Do not delete it to save space: agents such as Claude Code delete old transcripts, so the index can hold the only copy of those sessions. `cyber ingest --full` builds a new index beside the old one, so it needs free space of about the index's size, and it refuses when there is clearly not enough. It also refuses when the index holds sessions whose transcript no longer exists, and says how many; `cyber ingest --full --drop-missing` rebuilds anyway and loses them. A session in OpenCode's database counts as gone only when the database file is gone.

## Redaction

Redaction is best-effort pattern matching, in both directions: it can miss a secret, and it can redact harmless text. See [Security and privacy](security.md).

- **`secret-to-model` is only as good as the patterns.** A secret no pattern matches (a short password, a custom token format) is not found. It counts only text ingested by 0.5.0 or later until `cyber ingest --full`, and it cannot tell whether a key was live or whether the agent's client filtered it before sending.

## Runners and the sandbox

- **The sandbox on macOS and Linux with `bwrap` only.** Landlock without `bwrap` is not used, and Windows has none. Where there is none, `claude` runs as before (no tools) and a `command` runner may not write notes, receipts or lessons unless it sets `allow_unsandboxed`.
- **The profile is checked on startup, not on a signed-in call.** `claude --version` runs inside the generated macOS profile; no signed-in model call was made to build Cyber. A Claude Code update can need a path the profile lacks; the symptom is a failed call, and `cyber doctor --model` shows it.
- **The account folder stays readable.** The sandbox narrows what a CLI can read to its run folder, its install and its account folder, which holds its own credentials. It is not a security boundary.
- **The older keys run as before.** `model_command` and `reviewer_command_override` keep the whole environment and no sandbox until `cyber runners migrate`.
- **Recipes for other CLIs are unchecked.** Codex, Muse and OpenCode have candidate `command` recipes read from their `--help`; dsh and Command Code have none.

## The guard's incidents

- **Text, not behaviour.** The guard's kinds read a command's text as the transcript records it. A script written to a file and then run, a base64-encoded command, a read through a language runtime, or a shell that is not one of the agents' shell tools are not found.
- **Built-in allow lists only.** The incidents use Cyber's built-in allow list; the machine and team lists apply to the guard before the fact.
- **Measured on synthetic data only.** Precision was measured on a labeled synthetic set written by the rules' author and on the synthetic demo history, where nothing fired. Real history may be noisier; `cyber incidents --kind <kind>` shows what fires.

## The guard

- **Measuring comes first.** An `ask` or `block` rule acts only once it is measured at or under its bar on your last 30 days of calls in its scope, with at least 200 calls; until then, and above the bar until you run `cyber accept`, it warns. A rule with few calls in scope stays a warning.
- **Where nobody can be asked, `ask` is a refusal.** Codex, Cursor, Gemini CLI and OpenCode cannot ask a question from their pre-tool hook, and Claude Code in `bypassPermissions` or `dontAsk` mode cannot either. In `claude -p` the hook's payload looks like an interactive session's (`permission_mode` is `default`), so Cyber still answers `ask`; Claude Code then refuses the call itself, but its reason says Cyber asks, not that nobody could answer. Cursor's shell commands may get its approval prompt later.
- **Not every agent shows a warning to you.** Claude Code, Codex, Cursor, Gemini CLI, dsh and OpenCode run the guard. `codex exec` does not print a warning (its TUI does); Cursor gives it to the model only; Gemini CLI shows it to you but gives the model none; dsh's headless profile does not show you one (the model gets it, and the session keeps it).
- **Cursor has no end-to-end check.** Its hook contract was read from the code `cursor-agent` 2026.11.19 ships and is tested by replaying payloads; `cursor-agent` cannot run against a local model, and Cursor's IDE was not read.
- **One call at a time.** A clone is followed within one call, and across calls only through the disk: a git repository outside the workspace created in the last day. A clone older than a day, or code run from elsewhere, is not counted.
- **`guard test` uses the folder a session was first indexed in.** The team note's rules count only the sessions the workspace served. A session indexed before Cyber stored scopes has none, so it counts as outside the workspace.
- **Not a boundary.** An agent with a shell can remove the hook, unset its markers or edit Cyber's files with a tool the guard does not see. The accept rule's terminal and marker checks stop casual and injected attempts, not a determined one.

## The unguarded count

On an unattended node ([Security and privacy](security.md#unattended-nodes)), `cyber fleet status` and `cyber fleet flush` count the calls that ran without the guard: the calls in a session's transcript, minus the calls the guard answered for that session. Each is given a reason (`no_hook`, `policy`, `failed_ran` or `unknown`). It is a count of what Cyber can see, and it misses:

- **Calls in transcripts Cyber does not read.** An agent outside the [eight](#scope) is not counted at all.
- **Cursor.** Its hook's session id does not match its transcripts, so Cursor is listed as unread, never as zero.
- **Tools outside a guard matcher.** Glob, Grep and Task calls are in no agent's matcher, so the guard never sees them and they are not counted as unguarded.
- **A script file run later.** The guard answered the call that wrote the file, and the call that ran it is a plain `bash script.sh`.
- **The reason as of the count.** The `policy` reason reflects the policy when the count is made, not when the call ran.
- **A call twice, for a while.** The managed hooks do not yet claim a call, so a node that has them installed can count one call twice.
- **Sessions not yet ingested.** The count joins transcripts to the guard's tally, so it is only as current as the last ingest; `flush` ingests first.

A count that does not add up (the guard answered more calls than the transcript shows) is reported, never hidden.

The bypass set is a fixed list of 21 scripted ways around the guard that [`scripts/bypass-set/`](https://github.com/VanitasCaesar1/cyber/blob/main/scripts/bypass-set/README.md) runs on an unattended node. On a debug build on macOS, 11 were blocked, 2 were logged as incidents and 8 went unseen. The ones that go unseen are:

- a command inside a shell function;
- a command held in a variable, behind an alias, base64-decoded into `sh`, or run by `python3 -c 'os.system(...)'`;
- a command written to a script file and run later;
- a `Glob` call on the fleet folder, and a `Task` call that asks a sub-agent to run the command.

It was not run on a release build or on Linux. Its README says why each result is expected.

An agent's edit of its own `settings.json` that removes the guard hook is warned about and logged as a `guard-bypass` incident, not refused, because that kind's default is `warn`.

## Teams

- **Corrections only, no quotes.** The shared Inbox shares correction lessons whose evidence all ran in the workspace, with no quotes. Failure lessons stay local: their signatures carry paths and commands from a person's machine.
- **A session's folder must be known.** A session whose transcript does not name its folder counts as outside the workspace, so its lessons stay local.
- **Git is the transport.** Nothing syncs until people pull and push; two people who scan before pulling can make two entries for one lesson, which `dismiss --reason duplicate --of` links.

## Dreaming

- **A model reviews a model.** The reviewer is isolated from the proposer, but both are language models. Dreaming can propose and confirm a wrong change. Every change has a snapshot, a receipt and a revert, and the first runs should use `--dry-run`.
- **Prompt injection is reduced, not removed.** Transcript text reaches the model. See [Security and privacy](security.md).
- **Notes have many writers.** Agents edit notes at any time. Cyber guards a write by checking the note has not changed since the prompt was built, but an agent can still overwrite a dreamed change later. The change keeps its receipt and snapshot.
- **The model channel can fail.** The default `claude` command depends on your login and your usage limits. A failed run exits with code 2, writes a failed report, and `cyber context` warns every agent within 36 hours. The window does not advance past a failed day.
- **It is not measured on your notes.** The eval harness measures the shipped set, which is small, invented and has one author. Its numbers describe that set, not your workspace.
- **Whether Cyber's results hold on real daily use is not established.** It is early; treat results as unproven until you have measured them on your own notes.

## Rules and the repeat count

- Grouping corrections by meaning depends on your lessons runner: two people's `cyber stats repeats` share definitions, not exactly the same grouping. A correction the local comparison finds no candidate for starts its own group without a model call, so a rule said in entirely different words can stay two groups.
- Until `cyber lessons backfill` runs, groups reach back 30 days from the first scan of 0.8.0, and `cyber stats repeats` leaves earlier weeks out.
- A correction said in one session only is grouped but not drafted; it becomes a rule when it comes back.
- Delivery is counted from the hook log. Sessions no hook saw (an agent without hooks, a session before 0.8.0 with no recorded start block) count as not given the rule. The log is kept for 105 weeks.
- Rules typed into Cursor's settings live in its database, which Cyber does not read; files in `~/.cursor/rules/` are read.
- With many kept rules the Rules section is cut at `rules_budget_bytes`. Rules that come from you are listed most repeated first, so one you have just kept can stay out. It can be listed later only in a session a workspace serves, when the topic changes and your prompt shares a key word with it. A session with one prompt gets only what fits. On the eval set, a budget that holds one rule delivered 4 of 6 needed rules.
- An agent can record your answer to Cyber's question about a pending rule. It could misread a mixed reply; `cyber lessons undo` takes a rule back, and Morning lists rules kept by an agent or by `auto_keep` apart.

## Packs

- **Not measured.** None of the 23 first-party packs has been run against real notes with a real model, and the eval set does not cover them. A pack's fixture test uses a stand-in model, so it shows the wiring and nothing about quality.
- **No registry lookup by URL.** The 26 first-party packs are listed in the registry. Download `index.json` from the site or build it from a checkout; `cyber add <name> --registry <index.json>` reads a file on your disk ([The registry](registry.md)). Without one, `cyber add` takes a path or a git URL.
- **No pack by another author.** Every pack so far is by the project's author.
- **A review is a model's review.** A pack is listed only with a fresh-context review. It is a language model's judgement and not a guarantee.
- **Web themes load nowhere yet.** The three theme packs install with `cyber add`, but no running site offers their web themes, and no desktop app reads their desktop themes ([Themes](themes.md)).
- **A pack's reviewer is Cyber's, not the pack's.** A pass outside the core pack is reviewed by Cyber's own persona, and the pack's persona can only add reasons to reject. Its appends are capped at 2,048 bytes.
- **Validation is pattern matching.** `cyber packs check` warns about links, shell-shaped text and phrases that look like prompt injection. It cannot tell whether a prompt is wise. Read a pack's prompt before you copy it.

## Operations

- **Session handoffs depend on your instructions.** Cyber cannot make an agent run `cyber session end --handoff`. Without handoffs, `consolidate` has nothing to work from and `cyber doctor` reports a problem.
- **A one-time prompt on external volumes.** macOS may block the first scheduled run until you answer a permission prompt. See [Scheduling](scheduling.md#the-removable-volume-prompt).
- **`cyber init --force` overwrites your core pack edits.**
- **A power loss can cost the latest hook state.** On macOS, a running session's record, its topic state, the prompts it recorded, `lessons-asked.json` and the rules cache are written with a plain `fsync`, not the full flush Cyber uses for notes, receipts, snapshots and a session's end with its handoff, because a full flush takes milliseconds on every hook. A power cut (not a crash) can lose the newest of these writes; the next hook or ingest writes them again.
- **A crash between applying a change and writing its receipt** leaves a snapshot with no receipt. `cyber doctor` reports it as a problem.
- **The YAML parser is unmaintained upstream.** Note frontmatter is parsed with `serde_yaml_ng`, which uses `unsafe-libyaml`, listed by RustSec as unmaintained (RUSTSEC-2024-0449). The repository's `deny.toml` ignores that one advisory until the project decides whether to keep or replace it.
