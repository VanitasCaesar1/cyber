# Architecture

This page is for someone who wants to know how Cyber works inside before reading the code or changing it. The pages it links say the same things in more detail, one feature at a time.

## Files are the contract

Cyber is a command-line program (`cyber`) and a set of plain files. Everything a person or an agent needs to read is a file: Markdown notes, JSON records, TOML settings and pass files. The one exception is the SQLite index. It is built from the transcripts, but it is not only a cache: agents delete old transcripts, and the index can hold the only copy of those sessions. `cyber ingest --full` rebuilds it from the transcripts on disk, so it refuses when that would drop such sessions, unless you pass `--drop-missing`. Changing the shape of a record, a pass file, a pack manifest or a report is a change to the contract, not a refactor.

There are two places on disk:

| Place | What it holds | Shared? |
|---|---|---|
| Your home (`CYBER_HOME`; `cyber doctor` shows it) | `config.toml`, the index (`index.sqlite`), the rollup (`rollup.sqlite`), usage figures, lessons, logs | Never: it belongs to one machine |
| The workspace | The notes under `notes_dir`, and `.cyber/` beside them | Partly, through git ([below](#what-is-shared-and-what-is-per-person)) |

## The layers

| Layer | What it is | Kept in |
|---|---|---|
| Transcripts | What agents said and did, turn by turn | The agents' own files, read by `cyber ingest` into the index |
| Notes | Markdown files people and agents edit | `notes_dir` |
| Wiki | The `[[links]]` between notes | The notes |
| Injected context | The block an agent gets at the start of a session | Printed by `cyber context` and the hooks; never stored |

Reading goes up the layers: an agent starts from the injected context, which is built from notes, and notes are kept true against transcripts. Dreaming is the only thing that writes notes on its own, and only through a second reviewer ([below](#dreaming)).

## The code

| Part | What it does |
|---|---|
| `crates/cyber-core` | The engine: adapters, redaction, the index, records, notes and links, context, dreaming, packs, lessons, incidents, the rollup |
| `crates/cyber` | The command-line program and its tests, including the end-to-end runs on synthetic history |
| `crates/cyber-view` | What `cyber view` and the night's briefing show, computed from the engine, with no window code; it writes no file and starts no thread, so CI builds and tests it on Linux as well as macOS |
| `crates/cyber-registry` | Checks the pack registry's entries, reviews a pack and builds the registry index |
| `crates/cyber-theme` | The web theme contract: the base stylesheet, built-in themes and the checks for custom CSS |
| `crates/cyber-bench` | Not shipped: a generator of synthetic transcript history at three sizes, for benchmarks and guards |

The engine makes no network calls of its own. Data leaves the machine only through three kinds of child process: the model command, `git` fetching a pack, and the system `curl` fetching a release of the desktop app when you run `cyber app install` or `cyber app update` ([Security and privacy](security.md)). Those two commands trust the downloaded app by its signature, pinned to the project's Developer ID team, and by Gatekeeper's notarisation check (`spctl`, which may contact Apple), not by the checksum beside the zip; every system program they start goes through one `Tools` implementation in `app_install/tools.rs`, so the rest of the module is tested with fakes on every platform.

## Invariants

Rules hold everywhere in the engine, and the code refers to them by number:

1. **No note is written by dreaming without a confirming receipt.** A write needs a receipt that names the proposal, whose `proposal_hash` matches the proposal file, whose verdict is `confirm`, and whose `before_hash` equals the note's current hash. In code, the write function takes a value that only those checks can produce.
2. **No raw transcript text reaches the index.** Redaction is the only way to make text the index accepts. Reasoning blocks are never indexed.
3. **A proposal's note path is checked before review.** As written, it is relative, has no `..`, and names a visible `.md` file below `notes_dir`; after links are resolved it is still a regular file inside `notes_dir` and not under `.cyber/`. A proposal that fails is reported and never reviewed.
4. **A model run is isolated and leaves no transcript.** Cyber runs a model only through the argv in `model_command`, with the prompt on stdin. The default runs `claude -p` with no tools, no settings files, no MCP servers and no saved session, from a scratch working directory under `model-runs/` in your home, which ingest never reads. A test checks that such a run cannot read a file in its working directory or the workspace.

7. **Cyber writes an agent's memory file only through `agent_files::apply`, and an agent's settings only through the paths listed here.** `agent_files::apply` writes no permission or settings file. An agent's settings, hooks or MCP configuration file is written only by: `hooks::install_file` and `hooks::uninstall_file`, for Cyber's own hook entries; `SettingsPlan::apply`, for the hook and guard entries its plans name; `hooks::remove_project_copies`, for Cyber's own unedited project copies; `cyber mcp install --write` (`cmd/mcp/install.rs`), for Cyber's own MCP-server entry; `fleet::managed::install` and `fleet::managed::uninstall`, run only by `sudo cyber fleet hooks install|uninstall` for users the node map pins as unattended, which write only what [the fleet-hooks design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/fleet-hooks.md#what-cyber-writes) lists: Claude Code's `managed-settings.d/50-cyber-fleet.json`, Cyber's plugin folder, the node map, Cyber's own entries in Codex's `/etc/codex/hooks.json`, and an `/etc/codex/requirements.toml` holding only `[features] hooks = true`, only when none exists, and never a permission rule or another policy key; and `skills::set` and `skills::undo`, and `skills::set_many` and `skills::undo_loadout` through `cyber loadout apply`, for keys `skillOverrides.<name>` in a Claude Code profile's `<profile>/settings.json`, for the person only ([design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/skill-toggles.md), [loadouts](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/loadouts.md)). No path writes an agent's permission rules, and a new writer or a new key needs a design that amends this list.

## The home's locks and the home merge

Two lock files in your home keep writers apart. `ingest.lock` is taken by an ingest, so one at a time writes the index. `home.lock` is taken by the passes that write lessons in bulk (`cyber dream`'s lessons pass, `cyber lessons scan` and the other scans, and the first-run drafting) and by `cyber home merge`, so a lessons pass and a merge never run together in one home. A command that finds a lock held says so and stops; a hook and a command of yours (a keep, an undo) take neither.

`cyber home merge <source>` folds another home into this one. It only reads the source: its files are read once while planning and its index is attached read-only, and it takes none of the source's locks. In the target it holds both locks, saves a copy of every file it replaces in `home-merge/<merge-id>/` with a manifest of what it created, appended and inserted, and then applies the plan in a fixed order with the index rows last. The kept log is only ever appended to. `cyber home merge --undo` takes the same two locks, checks the lessons it wrote by their decisions (not their bytes, so the nightly pass's group links do not block it) and the other files by their hashes, and only the latest merge not yet undone can be undone. [The design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/home-merge.md) has the rest.

## The index and redaction

`cyber ingest` finds transcripts under `transcript_roots` (Claude Code, Codex, DeepSeek Harness, OpenCode, Muse Code, Command Code, Cursor and Gemini CLI), parses each with an adapter, and writes turns into `index.sqlite`, a full-text index of every turn. A file whose size, modification time and inode are as the last ingest saw them is skipped without being read, and one that differs is hashed and skipped when its hash has not changed (`cyber ingest --full` reads every file). Ingest reads only regular files under a transcript root and does not follow symbolic links; a file reached through two overlapping roots is read once. OpenCode keeps every session in one SQLite database, which Cyber opens read-only and reads session by session: a session whose change stamp has not moved is skipped, so an ingest reads only what changed. When ingest first indexes a session, it also records the session's scope in the index: the repository its folder belongs to (by the remote's address, else by the main checkout's path), or the folder itself. That answer is kept: a worktree deleted later stays its repository's, and `cyber ingest --full` carries each session's answer over to the new index. Deleting the index files by hand resolves every session again against the folders on disk today. Before any text is written, redaction replaces keys, tokens, emails and a few other patterns with `[redacted:<kind>]`. Each adapter has a test that plants a fake secret of every kind and checks that none reaches the index. Reasoning blocks are never indexed. Redaction is pattern matching, so it is a safeguard and not a guarantee.

After indexing, ingest brings the **rollup** up to date when the tick indexed a file (a tick that changed nothing leaves it alone, unless it is missing, in another format, or an earlier refresh did not finish, which a `rollup.pending` file in the home records): `rollup.sqlite` holds per-session facts computed from the index (work time, edits, pull requests, waits, claims and their evidence, incidents). It is a cache. When its format changes, the old file is deleted and rebuilt at the next ingest. The overview, `fleet`, `incidents` and `xray` read it.

The rollup's format number rises only when its tables change, because an older Cyber treats a file of another format as missing. A change in how rows are computed raises a revision instead, kept in a `revision` table that older versions neither read nor write: the next refresh computes every session again, and the file stays in its format.

### Recall order

`cyber recall` returns the best matches first: lowest `bm25` score, then the newest turn, then the session id and the turn's ordinal, so a full tie is stable however the index was built. It first lists every match's row id and score by `bm25` alone, which the full-text index answers without reading the turns' content (it reads only the index and each match's size). It reads a turn's `ts` only for rows that tie at a score the limit reaches. Then it runs `snippet()` and reads the columns for only the rows that survive the limit (at most 200). A common word therefore costs one ranking pass, not one snippet and one row read per match.

## Sessions, and which ones belong to a workspace

A session is one run of an agent, and the workspace keeps a JSON record of it in `.cyber/sessions/<id>.json`.

- A **declared** record is written by the Claude Code, Codex and Gemini CLI hooks (`SessionStart`, `UserPromptSubmit`, `SessionEnd`) or by `cyber session start` and `end`. It holds the task, the bytes of context the session was given, the notes it touched and a handoff.
- A **derived** record is written by ingest for a session with no declared record, but only when that session belongs to a workspace: it ran inside the workspace's folder or one of its git worktrees, or it read, edited or cited one of its notes. With several workspaces listed, the record goes into the one that serves the session's folder (the longest path wins when one workspace sits inside another), else the first listed one whose notes it read, edited or cited. Every other session is indexed in your home, where search and the overview see it, and leaves nothing in a workspace. Ingest removes records an older version wrote for other projects, and says how many.

A handoff names notes with `[[links]]`. Dreaming reads handoffs to learn which notes a session's work bears on.

## Hooks and coverage

Cyber's hooks live in each agent's own user-level settings, not in a project, so a session in any folder reaches Cyber; `installed-hooks.json` in your home records which files hold them and where you said no. Each run of `cyber hook` does five things, in this order, and never prints on stderr or fails the session:

1. It stands down when it runs inside a model run Cyber started (`CYBER_RUNNER`), when there is no `config.toml`, or when the home's `format.json` is newer than this Cyber.
2. For a start, it claims `hook-state/claims/<session>.start-<source>` for 10 seconds, so two copies of a hook answering one start give one block.
3. It resolves the session's folder to a repository, a workspace or a person, by reading files ([Concepts](concepts.md#how-a-sessions-folder-is-read)), and decides which workspace in `config.toml`'s list serves it: the one whose path holds the folder or its repository's main checkout, the longest path when several do. It compares each entry's path as written and reads nothing from it, so a workspace on a sleeping drive cannot stall a session start.
4. It prints the serving workspace's block for a served session; any session also gets your person rules and the repository rules for the repository it is in ([concepts](concepts.md#how-a-sessions-folder-is-read) lists the rule scopes).
5. It appends one line to the month's hook log, `logs/hooks-<yyyy-mm>.jsonl`, with the outcome ([the log](commands.md#the-hook-log)).

The prompt hook carries one more thing, once a local day: the daily summary and the ask. The first prompt a person types each day, in any folder (it runs before the workspace step), claims `hook-state/claims/summary-<yyyy-mm-dd>` with an exclusive create that has no time window, so a second session a minute later finds it taken. A subagent's prompt and an automated session's prompt, read with the test coverage uses for its separate line (`CLAUDE_CODE_ENTRYPOINT` starting `sdk-`, a Codex or Gemini transcript that says it was an automated run, or a temporary folder), never claim it, and while there is nothing to say no claim is made. The text is the count of rules kept since the last summary (`state/summary.json`; 24 hours with no file), the ask for up to three waiting rules (a rule whose lesson says it came from the person's own words, `origin = "remember"`, first) and a health line when `state/health.json` is off. It is added within the hook's budget, and only an ask that was added marks its rules asked. The start blocks of Claude Code, Codex and Gemini CLI no longer carry the ask ([the design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/lesson-gates.md#the-daily-summary)).

The prompt hook also records what the person types, for `cyber remember`. For an interactive, top-level Claude Code or Codex session (not Gemini CLI, not an automated run, not a subagent, and not a session whose id the hook had to generate), in any folder, it writes `hook-state/<session>.prompts`: JSON lines `{"at", "text"}`, one per prompt, with the text redacted like everything Cyber ingests, cut at 4,000 characters and private to you (0600). Words an agent relayed, hook feedback, attachment markers and quoted citations are left out. Each write drops entries older than 24 hours and keeps the last 20, so no prompt outlives a day however long the session runs, and the `hook-state/` sweep deletes a file left behind. The file never leaves your machine and is in no backup, and an agent's write to it is refused by the guard's self-protection.

Ingest, separately, stores each session's resolved scope in the index (`session_scopes`). `cyber doctor --coverage` joins four things over a window: the sessions in the rollup, the hook log, what `cyber hooks status` finds installed now, and the install record, and says which sessions got their block and why the others did not ([the report](commands.md#the-coverage-report)). A session joins its hook line by id: the hook writes the id ingest gives the session (`codex-<id>`, `gemini-<id>`, and so on). Nothing in the report is stored: it is computed from those files each time.

## The fleet rule set

A node is a machine that runs Cyber for agents nobody watches. `cyber fleet apply` writes a bundle of the person's rules and lessons as its local copy under `fleet/local/` in the home, one `manifest.json` replaced in one rename, with the pins (node id, fleet id, attended or not) in `fleet/node.toml`. Each record is read, compiled with the guard's own compiler and checked against the copy before it joins it; one that fails is kept out with a reason and the others still apply. A record that loosens the copy (a rule removed or lowered, a lesson added or changed) is kept out until a person applies the bundle with `--replace`. Nothing is signed yet, so every loosening is held.

The guard compiles the copy's rules into their own set, beside the rules in force and apart from the built-ins, `machine.toml`, the guard note and the packs. The set is not in the accept: it is not in the candidate the measuring gate holds, not in the baseline and not in the accepted hash, and `cyber accept` does not list it. Each call is checked against both sets and the stricter action wins. A fleet rule acts as published, because it was measured on the primary before it was bundled. A node's start block takes the copy's lessons after your kept rules, inside the same size limit, newest dropped first.

In 1.3.0 a node has no hub and no network code: the bundle is a file you carry, and the local copy is the only fleet source. The guard also adds one byte per answered call to a file for the session under `guard/calls/`, and the unguarded count sets that against each session's transcript calls ([limits](limits.md#the-unguarded-count)).

## Context

`cyber context` (and the `session-start` and `prompt` hooks) build the injected block from the entry note, the required notes, a session line, up to five relevant notes for the task, and linter counts, within `budget_bytes`. Optional parts are left out whole when they do not fit; when the required parts alone do not fit, the command fails rather than grow silently ([Concepts](concepts.md#the-context-budget)). `cyber brief` builds a start block for any agent, adding past sessions that already did part of the task.

## Dreaming

`cyber dream` runs over a window of time, from the last successful run to now, in chunks of 24 hours. Each chunk runs the passes of every pack in the workspace; with several workspaces listed each is dreamed in turn, and with none the run indexes and runs the lessons pass only. A pass is a TOML file that names a prompt, what the pass may read (`sessions`, `notes`, `turns`, `human_confirmed`), an input budget and the reviewer persona. A pass only ever sees the notes that the chunk's sessions touched or cited.

1. **Propose.** Cyber builds the prompt, marks every piece of transcript and note text as untrusted data, and runs the model command. The model replies with proposals: a `replace` or an `append` on one note, with evidence that names transcript turns.
2. **Validate.** Before any review, each proposal is checked in code: the note exists and was in the prompt, the evidence turns exist, a `replace` names text that occurs once and quotes its evidence, the change is not larger than half the note. A proposal that fails is reported and goes no further.
3. **Review.** A valid proposal goes to a second model run, the reviewer. Its system prompt is the persona file, and it sees only the note, the change and the evidence turns, never the first run's reasoning. It answers `confirm` or `reject`; anything else is a rejection. For a pass outside the core pack, the persona is one that ships inside Cyber, not the pack's own.
4. **Apply.** Only a confirming receipt lets the change through (in code, `notes::apply` takes a value that only a confirming receipt can produce). The note must be unchanged since the prompt was built.

The window advances only when a chunk completes, so a failed run is picked up where it stopped. Every run writes a report in `.cyber/reports/`.

The **lessons** pass runs once after dreaming, over every listed workspace at once (or with `cyber lessons scan`). It draws a note rule from a session only when one writable workspace serves every session behind the draft, and a team folder is read and written only for the one workspace that serves the evidence. It places each correction a person typed into a group of corrections that state the same rule, across the whole history (`groups.json` in your home): most by a local comparison of words, the rest by one batched model call that sees only a few candidate groups. A group that spans two sessions is drafted as a rule, and a second run reviews the draft; a group that takes back an older rule drafts its replacement. Rule lines from agent memories the person turned on (`cyber lessons sources`) join the same groups as support; they never start a lesson, since an agent wrote them ([routes.md](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/routes.md)). A confirmed lesson waits in the Inbox until a person keeps or dismisses it (or an agent records their answer to Cyber's question in the session). Keeping a workspace rule writes it into a note with a receipt; a machine rule and a repository rule stay in your home. Kept rules go into every start block, inside the workspace and, for person rules and the repository's own rules, outside it, except a rule whose guard rule you added with `cyber guard add` while the guard holds it for the session (the hook reads `guard/compiled.json` at that moment and trusts it as the guard does, and the rules cache is not involved), and a long session gets the rules and notes of a new topic when its topic changes ([remember.md](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/remember.md)).

## Receipts, snapshots and revert

Every reviewed proposal gets a receipt in `.cyber/receipts/`: who reviewed it, the verdict, hashes of the note before and after, and how the reviewer was invoked. Before a confirmed change is applied, the note is copied to `.cyber/snapshots/<proposal>/`. `cyber revert <receipt>` restores the note from that snapshot and writes a revert receipt; it refuses when the note was edited since, unless forced. Reverted text is shown to later `verify` runs as confirmed by a human, so the same change is not proposed again. A snapshot exists only on the machine that dreamed the change; elsewhere, git's history is the undo.

## Signals read from the transcripts

Some views read the rollup with rules and no model:

- **Claims.** `xray` lists what an agent said it did (tests pass, pushed, merged, deployed) beside the evidence: a run of the check after the last edit that could change it, CI on the pushed head, or the output of a wrapper, a background task or a delegated session. A check claimed with no such run is listed as a hint to check, not counted as an incident, because the rule is not precise enough for that.
- **Incidents.** Corrections, blocked and failed steps, work redone by another session, collisions between sessions and destructive commands, each with the step that caused it when a rule can say.

## Packs and their review

A pack is a directory of passes, prompts, reviewer personas, note templates and fixture tests. It holds no code, and Cyber runs nothing a pack contains. `cyber add` copies a pack into `.cyber/packs/`, and from then on the files belong to the workspace; `origin.json` records where they came from, so updates can be shown as a diff and never overwrite local edits silently.

Before a pack is written, it is reviewed once in a fresh context: a persona that ships inside Cyber reads the pack's files as untrusted data and confirms only a pack that does what its README says and nothing else. The verdict goes into `origin.json`; a rejection stops the add. Listed packs are reviewed the same way in the [registry](registry.md), with the review stored under `registry/reviews/` and pinned to exactly the content it read.

Themes for a desktop app and for the web pages are packs too: a `theme.json` and a `theme.css` instead of passes ([Themes](themes.md)).

## What is shared and what is per person

A team shares a workspace through git; nothing syncs live and there are no accounts. Each person's dreaming learns from their own sessions.

| In the workspace | Shared or per person |
|---|---|
| Notes, `.cyber/cyber.toml`, `.cyber/packs/` | Shared |
| `.cyber/proposals/`, `receipts/`, `reviews/` | Shared: a teammate can see why a note changed |
| `.cyber/sessions/`, `snapshots/`, `reports/`, `dream-state.json`, the session log | Per person, ignored by the rules `cyber init` writes |

`cyber doctor` warns when git tracks a per-person file and names the commands that fix it. Cyber itself never commits or pushes. [Sharing a brain in a team](sharing.md) has the details.

## Proposing a change

New designs are written for public readers under `docs/designs/` before code, as the [contributing guide](contributing.md) says. A change to any record format, the pack format, the registry index or the security model starts there.
