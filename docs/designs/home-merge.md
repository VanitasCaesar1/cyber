# Home merge: fold a second home into this one, with a dry run and an undo

*   **Author:** Chakravarthi Chintapatla
*   **Status:** In review
*   **Date:** 2026-12-14
*   **Parent:** [cyber 1.0](cyber-1.0.md): [One memory](cyber-1.0.md#one-memory-one-memorymd) (its "Merging homes" and "Where the merged home lives" items), [Where things live](cyber-1.0.md#where-things-live) and [Stage 3](cyber-1.0.md#stage-3-one-memory-and-the-home-merge-one-memorymd-home-mergemd-in-1x).
*   **Builds on:** [one-memory.md](one-memory.md): its config list and format gate (its PR 1), its resolver that serves from the list (PR 2), and its lesson scopes with the `workspace` field (PR 3). Those land first.
*   **Marked calls:** decisions with more than one defensible answer are marked **Call H1** to **Call H8** where they are made, in reading order, and listed under [Calls to check](#calls-to-check).

--------------------------------------------------------------------------------

## Terms

As in [cyber 1.0's Terms](cyber-1.0.md#terms) and [one-memory.md's](one-memory.md#terms) (person, note and repository rules among them), plus the following; **Lesson** repeats one-memory.md's with the full list of statuses.

| Term | Meaning |
|---|---|
| **Target**, **source** | The **target** is the home being merged into, the one `cyber doctor` shows. The **source** is the other home, named on the command line. |
| **Lesson** | A drafted rule, one file in the home's `lessons/`. Most are drafted from repeated corrections; some come from asks, from corrections an agent reported, or from lines in the agents' own memory files. Its `status` is `pending` (waiting for the person), `kept` (it is a **rule**, given to sessions at start), or a **decided** status that stops it being asked about again: `dismissed`, `declined` (the person said no when asked), `rejected` (the reviewer said no) or `retired`. A rejected lesson may have no rule text. |
| **Kept log**, **receipt** | `lessons/kept.jsonl`: one line, appended, for each keep or undo of a person or repository rule, with the id of its **receipt**, the record of who kept it and how, and a few other actions (`guard-add`, `guard-remove`, `retire-source`). Note rules leave their receipt in the workspace instead. Nothing reads the log today; the lesson file's `kept` field is what delivery and `cyber lessons undo` read. |
| **Guard rule** | A rule the guard enforces before an agent's command runs, in `guard/machine.toml`. Some come from lessons and carry the lesson's id in their name (`[L-<id>]`). |
| **Chip**, **loadout**, **instinct** | A chip is a short named instruction file in `chips/`; one can be the default for new sessions. A loadout (`loadouts/<name>.toml`) is a set of skills the person wrote; it can name instincts, defined in `instincts/<name>.toml`, and the two kinds share one namespace. |
| **`full_guard`** | The check that stops a rebuild of the index from dropping sessions whose transcript is gone, and then checks free space. |
| **Person log** | `logs/person-<yyyy-mm>.jsonl`: one line for each thing the person did to their home. |

## Overview

Before [one-memory.md](one-memory.md), a person who wanted Cyber in two projects made two homes and pointed each project at one with `CYBER_HOME`. `cyber home merge <source>` folds such a home into the target:

*   its workspaces, its transcript folders and its memory sources;
*   its lessons, keeping their ids, with duplicates of the target's lessons settled; its kept log;
*   its guard rules, chips, loadouts and instincts;
*   the index rows of the sessions the target hasn't indexed.

`--dry-run` lists every change and writes nothing. Before writing anything, the merge saves a copy of every target file it will change, and `cyber home merge --undo` puts the target back. The merge only reads the source and never writes it.

## The problem

**Three homes on one machine.** On the author's machine there are `~/.cyber` (one workspace, 414 lessons), `~/.cyber-projb` (one workspace, 14 lessons, 6 kept person rules) and `~/.cyber-projc` (one workspace, no lessons), each with its own scheduled jobs. The user-level hooks carry no home, so they use the default home. The other two homes are reached only through project copies of the hooks written by hand with a `CYBER_HOME=` prefix, in the projects' `.claude/settings.local.json` and `.claude/settings.json`. A Claude Code session in project B gets B's rules through that copy, and a Codex session there gets the default home's, because Codex's hooks are user-level and the copy is in `.claude/`, which only Claude Code reads.

**One memory doesn't bring the old decisions across.** [one-memory.md](one-memory.md) lets the default home hold all three workspaces, but the decisions made in the other homes (rules kept, drafts declined or dismissed) stay where they are, and re-drafting can't recover them ([Alternatives](#add-the-sources-workspace-and-let-the-lessons-pass-re-draft-from-the-shared-index)).

**No backup exists yet.** Backup is [later in 1.x](cyber-1.0.md#backup-and-restore-backupmd). Until then the merge's own copy of what it changes is the only copy Cyber makes, so the merge must be previewable, undoable and unable to lose a session that exists nowhere else.

**Lesson ids travel.** Lesson ids are ULIDs (sortable random ids), made in each home separately, so they never match. They are written outside the lesson files: as markers in workspace notes (`<!-- cyber:lesson L-<id> -->`), in guard rule names, in receipts and in the kept log. A merge that renumbered or dropped lessons would orphan those.

**The disk is nearly full.** On 2026-12-14 the author's main disk had 12 GB free, and the default home's index is 7.9 GB. A copy of both homes, as the parent sketched, would take 8.6 GB of the 12 GB free.

**How much there is to copy, on the author's machine.** Measured the same day: every session in the other two indexes (1,156 in project B's, 1 in project C's) is already in the default home's index, because its `transcript_roots` already cover their transcripts. Two of project B's 14 lessons duplicate the default home's (declined drafts with no rule, same kind and key).

## Goals

1.  **Every source record is merged or listed.** After a merge, each lesson, decision, kept-log line, guard rule, chip, loadout, instinct and indexed session from the source is in the target, settled as a duplicate, or named in the dry run's "not merged" list with its reason.
    *   **Measure:** a merge test on two generated homes with overlapping lessons, decided and pending, of the same and of different scopes; a source session whose transcript is gone, one under a folder the target excludes, and one the target already has; and conflicting chips. Every source record is in the target or in the list. Running the merge a second time changes nothing.
2.  **The person sees everything before it happens.** `--dry-run` lists every change, in text and JSON: lessons copied, duplicates and which side wins, conflicts, person rules that will now reach every session, settings added, sessions copied, records not merged and why, the space needed, and the schedules and hook copies that still point at the source.
    *   **Measure:** the dry run's JSON equals, item for item, what the merge then writes (a test compares them).
3.  **It can be undone after normal use.** `cyber home merge --undo` puts every target file the merge replaced back as it was, and deletes the files it created and the index rows it inserted that the target hasn't since made its own. A nightly pass or a day of sessions in between doesn't stop it.
    *   **Measure:** an undo test, run once straight after a merge, once after a merge stopped partway, and once after a lessons pass and some hook runs: every target file the merge replaced or created, and the index's rows, match their state before the merge, except what the pass and the hooks wrote, which stays. The kept log keeps the lines the merge appended ([Undo](#undo)).
4.  **Delivery works across the merged home.** A session in the source's repositories gets the source's rules from the target home.
    *   **Measure:** after merging a home whose workspace holds `acme/web`, a Codex session in `acme/web` gets that home's note rules and person rules.

## Non-goals

*   **Moving the home.** **Call H1:** the merged home is the target, wherever it already is (`$CYBER_HOME`, else `~/.cyber`, [decision 16](cyber-1.0.md#revision-record)). Nothing is renamed or moved, so no hook, plugin, MCP entry or schedule needs repointing, and Stage 3's "if the merge also moves the home" doesn't happen.
*   **Merging two machines.** Both homes are on this machine. A second machine is a restore ([backup](cyber-1.0.md#backup-and-restore-backupmd)), not a merge.
*   **Removing the source home.** The person deletes it when satisfied; undo doesn't need it.
*   **Changing what still points at the source.** The merge lists the scheduled jobs and hook copies that still use the source; it doesn't change them ([below](#what-still-points-at-the-source)).
*   **Merging groups.** The lessons pass, part of `cyber dream`, clusters corrections from the index into groups. The target's index already holds the source's sessions, or will after the merge, so its pass groups them; copied lessons arrive with no group and are linked by that pass, as a lesson with no group is today.
*   **Merging local accepts.** They loosen security settings, per machine and per workspace ([common.md](common.md)). The dry run lists the source's; the person accepts again where needed.
*   **Merging per-machine and cache files.** [What is not merged](#what-is-not-merged) lists them.
*   **Merging workspace folders.** Each workspace keeps its folder, notes and `.cyber/`; the merge adds the source's workspace to the target's list.

## Open questions

None.

## Critical user journeys

### CUJ 1: The dry run

*   **Given:** the default home and `~/.cyber-projb`.
*   **When:** the person runs `cyber home merge ~/.cyber-projb --dry-run`.
*   **Then:** Cyber prints, and writes nothing:
    *   the workspace `/Users/me/Code/projb` to add (which makes the target's home format 2), and two transcript folders already covered;
    *   14 lessons: 12 copied as they are, and 2 copied as dismissed duplicates of target lessons (declined drafts with no rule, same kind and key); no conflicts;
    *   6 kept person rules that until now reached only sessions using the source and will now reach every session, each with its dismiss command;
    *   0 sessions to copy;
    *   the source's local accepts and the other records not merged, each with its reason;
    *   the space needed (a few MB) and the space free;
    *   two launchd jobs that still run the source, with the commands that stop them and, when they were the home's only schedule, `cyber schedule install` to run for the target; and a hook copy pinned to the source in the project's `.claude/settings.local.json`, with the lines to delete.

### CUJ 2: The merge

*   **Given:** the dry run above.
*   **When:** the person runs `cyber home merge ~/.cyber-projb`.
*   **Then:** Cyber builds the plan again, prints its summary (and any difference from the last dry run) with the warning, and asks to go on. Then it takes the target's locks, saves its copy to `home-merge/<merge-id>/`, applies the plan, and prints what changed, the undo command, and what still points at the source. Its person log gets a `home-merge` line recording the source, the counts and the merge's id. Once the person deletes the pinned hook copy, the next Claude Code session in project B gets B's rules from the default home.

### CUJ 3: Undo the next day

*   **Given:** the merge ran yesterday; the nightly pass ran overnight; sessions started this morning; and the person kept one of the copied lessons an hour ago.
*   **When:** they run `cyber home merge --undo`.
*   **Then:** Cyber refuses and names the one lesson whose decision changed since the merge. The nightly pass's group links and the morning's sessions don't block it. With `--force` it undoes the merge anyway, deleting that lesson too; the message says so before asking.

### CUJ 4: A session that exists only in the source

*   **Given:** the source indexed a Codex session last month; its transcript has since been deleted, and the target never indexed it.
*   **When:** the merge runs.
*   **Then:** the session's index rows are copied into the target's index and its id goes in the merge's journal. `cyber ask` finds it, and `full_guard` protects it as it protects the target's own sessions whose transcript is gone.

## Technical plan

### What changes, in one picture

```text
 cyber home merge <source> [--dry-run]
   │
   ├─ checks: not the same home, neither inside the other, both readable,
   │          source format known, no shared workspace id, target's locks free, space
   │
   ├─ plan (reads only): source lessons, kept log, chips, loadouts, instincts,
   │                     guard/machine.toml, config.toml, accepted/ (listed),
   │                     index (read-only, one transaction); the target's same files
   │      └─► Plan { copies, duplicates, conflicts, widened, settings, sessions,
   │                 not_merged, still_pointing, space }     ── --dry-run prints it
   │
   ├─ confirm:  the plan's summary, the warning, yes / --yes
   │
   ├─ copy:     home-merge/<merge-id>/ = each target file the plan replaces,
   │            its before and after state, the files it creates, the entries
   │            it appends, the journal of inserted session ids
   │
   ├─ apply:    lessons, kept log (appended), chips, loadouts, instincts, guard/machine.toml,
   │            config.toml (and format.json when it adds a table), index rows
   │
   └─ after:    rules cache dropped, rollup marked for refresh, person-log line,
                what still points at the source listed

 cyber home merge --undo [<merge-id>]
   └─ decisions unchanged since? ─► put files back ─► delete created files
      ─► delete journaled rows ─► clean groups
```

### The command

*   `cyber home merge <source> [--dry-run] [--json] [--yes]` and `cyber home merge --undo [<merge-id>] [--force] [--yes]`, in a new `crates/cyber/src/cmd/home.rs`.
*   **Person-only.** The merge and its undo confirm through `PersonConfirmed::terminal_yes` with a new `Action::HomeMerge { source: PathBuf, plan_sha256: String }` (or `Action::HomeMergeUndo { merge_id: String }`), each with its arm in `Action::command()`; it refuses when an agent is detected or there is no terminal. The guard's self-protection gains an arm that refuses an agent's `cyber home merge` in any home, as it already refuses `cyber fleet mark`, and adds `home-merge/` to the files it protects from agents.
*   **The warning**, shown with the plan's summary before the merge writes: "Copy this home (`<target>`) to another disk first. The merge saves only the files it changes, in `home-merge/`, and Cyber makes no other copy until backup is set up." It asks to go on, or takes `--yes` from a terminal. The merge always builds its own plan; if the source changed since the last dry run (its schedules may have run), the summary says what differs.

### The plan's JSON

`--dry-run --json` prints the plan, and the merge writes the same object into its manifest; Goal 2's test compares the two. Its fields, all arrays unless noted:

| Field | Each item |
|---|---|
| `source`, `target` | (strings) the two homes |
| `lessons_copied` | lesson id, scope, status |
| `duplicates` | winner id, loser id, which home each came from |
| `conflicts` | kept id, other id, its status, the command that reverses it |
| `widened` | lesson id and rule of each person rule (and guard rule) that will now reach every session |
| `kept_log_lines` | receipt id, action, lesson id |
| `guard_rules` | rule name |
| `chips`, `loadouts`, `instincts` | name, `copied` or `listed`, reason |
| `settings` | key, value added, or the difference listed |
| `sessions_copied` | session id, transcript path |
| `not_merged` | path or id, reason |
| `still_pointing` | kind (`launchd`, `hook-copy`, `check`), file, line or label, command; `partial` when the hook scan stopped |
| `space` | (object) bytes needed, bytes free |

### Checks before anything else

The merge refuses, writing nothing, when:

*   the source and target are the same folder after `canonicalize`, or one is inside the other;
*   a source workspace has the same `workspace_id` as one of the target's but a different path (two clones of one notes repository), because a note rule names its workspace by id ([one-memory.md](one-memory.md#rules-asks-and-guard-rules-by-scope)); the refusal names both paths;
*   the source has no `config.toml` (not a home), or either home can't be read;
*   the source's home format is newer than this engine, or its index's schema version isn't the current one. The refusal tells the person to run `cyber ingest` with `CYBER_HOME=<source>` first, which upgrades an older index; that is the person's step, and it writes the source;
*   the target's ingest lock or home lock (`home.lock`, [below](#concurrency)) is held: an ingest, a nightly pass or another merge is running;
*   the target's disk has less free space than the copy, plus the source's index rows to copy (estimated from their text, doubled for the full-text index), plus 10%, measured with the free-space check `full_guard` already has.

### Concurrency

*   **The target.** The merge holds the target's ingest lock for its whole run, so no ingest writes the index, and a home lock (`home.lock`), which the nightly pass also takes, so no lessons pass writes lessons during a merge. Both use the try-lock helper ingest uses today, changed to take a file name. The home lock is taken where lessons are written in bulk: `lessons::scan_with` and `lessons::scan_routes`, whatever calls them (`cyber dream`, `cyber lessons`, the eval harness, first-run drafting). Hooks and a person's own commands take neither lock. The files they write are handled where the merge writes them:
    *   `lessons/kept.jsonl` (keeps and undos, an agent's included): the merge appends its lines, as `cyber lessons keep` does, and never replaces the file;
    *   a lesson file (a person's keep): checked against the plan right before it is replaced (below).
*   **The source.** The merge reads the source's files once, while planning, and its index attached read-only (a `file:…?mode=ro` URI, as `full_guard` already attaches an index) inside one read transaction, so a source ingest running at the same moment gives it a consistent view. It never takes the source's locks.

### What is merged, and how

**Lessons.** Every source lesson is copied with its own id, the loser of a duplicate pair included, so every marker, guard rule name, receipt and kept-log line that names it still resolves. A source lesson whose id the target already has (a second run of the same merge) is skipped. A copied lesson's group link is cleared ([Non-goals](#non-goals)). A copied lesson keeps its scope:

*   a **note rule** gets the source workspace's id in its `workspace` field, and the source's workspace joins the target's list, so the bullet in that workspace's notes keeps reaching the sessions that workspace serves. Without the field, [one-memory.md](one-memory.md#rules-asks-and-guard-rules-by-scope) would read it as belonging to the target's `workspace` key's workspace. When the target has no workspace at all, the source's becomes its `workspace` key and the field is left out, as one-memory.md writes it;
*   a **repository rule** keeps its key;
*   a **person rule** stays a person rule. **Call H2:** in the source it reached only sessions whose hooks pointed at the source; in the target it reaches every session. Before one-memory.md the drafter could choose only between person and note, so some of these rules may really be about one repository; the merge doesn't guess which. The dry run and the merge's output list each such rule under "will now reach every session", with its dismiss command, and so do guard rules that come with them.

Then duplicates are settled:

*   **What a duplicate is.** **Call H3:** two lessons are duplicates when they have the same scope (both person; both repository with the same key; both note rules in the same workspace), and either their normalised rules are equal (whitespace collapsed, case folded, a trailing full stop dropped) or, when neither has a rule, their kind and key are equal. The parent deduplicates "by lesson key and normalised rule text"; this makes the rule text decide, and the key only when there is no rule, because a correction's key is its top four terms and two different rules can share them. Two lessons with the same text and different scopes are both kept, so a merge never narrows where a rule reaches.
*   **Which one wins.** A kept lesson wins over any other status; a decided one wins over a pending one; between two in the same class (both kept, both decided, or both pending), the target's wins. The loser is saved in the target with `status = dismissed` and `superseded_by = <winner id>`, as superseding already works. The winner's evidence is left as it is, and the loser keeps its own. `cyber lessons restore` brings the loser back; it now also clears `superseded_by`, because a kept lesson that still names a winner is never delivered (`RulesView` skips it), so today a restored and re-kept loser would stay silent.
*   **Conflicts.** **Call H4:** when one home kept a rule and the other gave its duplicate a decided status, the kept one wins and stays delivered, because a merge never removes a rule from delivery. The dry run and the merge's output list each conflict with the command that reverses it.

**The kept log.** `lessons/kept.jsonl` gains, appended in time order, the source's lines the target's log lacks, compared on receipt id, action and lesson id together (an undo reuses its keep's receipt id), so the receipts of copied rules are on record in the target. `lessons-state.json` (scan statistics) keeps the target's.

**Guard rules.** Rules in the source's `guard/machine.toml` whose name the target's file lacks are appended, a duplicate loser's included when it was kept: a merge never stops blocking a command that was blocked before. The rest of `guard/` (measurements, call logs, compiled files) is per machine and not merged; the guard recompiles.

**Chips, loadouts and instincts.** A source chip, loadout or instinct whose name the target lacks is copied; a loadout's or instinct's name is checked against both kinds, since they share a namespace. A copied loadout's instincts are copied with it. **Call H5:** one with the same name and different content is not copied, and neither is a loadout that needs it; the dry run lists them, and the person renames or copies them by hand.

**Settings in `config.toml`.**

| Key | Merge |
|---|---|
| `workspace` / `[[workspaces]]` | each source entry whose path the target lacks is added through one-memory.md's add-entry function, the one `cyber init` uses: into the `workspace` key when the target has none, which keeps the home at format 1, else as a `[[workspaces]]` table, written after `format.json` (format 2), as one-memory.md requires |
| `transcript_roots` | source entries not already present, as text, are added; ingest reads each file once whatever globs match it |
| `memory_sources`, `memory_sources_off` | union; a source turned on in one home and off in the other keeps the target's choice |
| `exclude_roots` | the target's; the dry run lists the source's extra entries, because adding them could stop the target reading folders it reads today |
| everything else (`model_command`, `dream_at`, `ingest_interval_minutes`, runners, roles, chip defaults, …) | the target's; differences are listed |

Workspaces are added through one-memory.md's `config::add_workspace_entry`; the list keys through the comment-preserving editor `cyber config add` uses (`settings::plan_text` with `Op::Add`), which handles `transcript_roots`, `memory_sources` and `memory_sources_off`. Both return the change without writing it (`plan_text` always does; `add_workspace_entry` with `write = false`), for the dry run.

**The index.** **Call H6:** a source session whose id the target's index lacks is copied, unless its transcript is under one of the target's `exclude_roots`; those are listed under "not merged", because copying them would undo the person's exclusion and make every later `ingest --full` refuse to drop them. Copying covers a session whose transcript is gone, and also protects one whose transcript still exists but could be deleted before the target's next ingest reads it. The copy reuses the onboarding import's row copier (`Index::absorb_attached`), which already copies a session's rows in `sessions`, `turns`, `turn_keys`, `redactions` and `session_scopes` and skips rows ingest wrote for a transcript it couldn't parse. It gains three options for the merge: copy only the named ids; insert only, so a target row is never deleted or replaced, where the onboarding import deletes rows that clash on id or transcript path; and copy no `file_stats` rows, where the import copies them all. A source session whose transcript path the target already indexes under another id is not copied, and is listed under "not merged": the target has read that transcript itself. Each copied id goes in the merge's journal with its transcript path. No `file_stats` row is copied (`file_stats` is ingest's record of each transcript file it has read), so if the transcript still exists, the target's next ingest reads it, replaces the copied rows with its own, and writes the `file_stats` row that marks the session as the target's own. Ingest never removes index rows for transcripts outside its folders, so a copied session stays.

### What is not merged

Each is listed in the dry run with its reason: `accepted/` and `groups.json` ([Non-goals](#non-goals)); `lessons-asked.json`, which only spaces out the start block's question, so at worst a copied lesson is asked about once more; `hook-state/`, including the key Cyber uses to claim a session start, which is per home; `logs/`; `install.json`; `bin-path`; `ingest-state.json`; `onboard-state.json` and `onboard-scratch/`; `installed-hooks.json`; `fleet/`, a machine identity; `runners/`; `model-runs/` and `review-runs/`; `chips-undo/` and `skills-undo/`, undo records of that home's own changes; `installed/`; the rest of `guard/`; `rollup.sqlite`, `usage.sqlite` and `cache/`. A file in the source the merge doesn't know is listed as unknown and not copied.

### The copy and apply

**The copy.** **Call H7:** the merge copies only the target files it replaces, not both homes. The source is never written, so a copy of it protects nothing, and the target's index and kept log only gain entries, which the manifest lists. In `home-merge/<merge-id>/`, where the merge's id is `merge-` and the start time in UTC (`merge-20261214T183000Z`):

*   `manifest.json`: the merge's id, time, engine version and source path; for each target file the plan replaces, its path, its SHA-256 before and after, and, for a lesson, its status, scope and rule before and after; the files the merge creates, with the same; the lines appended to the kept log; the journal of inserted session ids with their transcript paths; any lesson skipped while applying;
*   `files/`: a copy of each target file the plan replaces, at its relative path.

On the author's homes that is a few megabytes. The copy stays until the person deletes it; `cyber doctor` lists each and its size.

**Apply.** The manifest is written in full before the first change. Then, in this order: lesson files, the kept log's appended lines, chips, instincts and loadouts, `guard/machine.toml`, `format.json` (only when a table is added) and `config.toml`, and the index rows (one SQLite transaction) last. Files are replaced atomically. Before replacing a target lesson file, the merge checks it still matches the plan; if a person's command changed it since, that lesson is left alone, marked skipped in the manifest, and listed. After apply the merge drops `cache/rules.json`, marks the rollup for refresh, and appends a `home-merge` line to the person log with the source, the counts and the merge's id. Nothing reads it yet; it is the record a later digest can show.

### Undo

`cyber home merge --undo [<merge-id>]` undoes the latest merge. **Call H8:** only the latest merge not yet undone can be undone, so two merges unwind in reverse order and never restore over each other; a `<merge-id>` that isn't the latest is refused, naming the one to undo first.

1.  **Checks.** For each lesson file the merge replaced or created, its status, scope and rule must match the manifest's "before" or "after", or the file must be absent; a change to anything else (a group link, evidence, counts) doesn't block, because the nightly pass makes those. Other replaced files must be at their "before" or "after" hash. A file that fails is listed, and the undo refuses unless `--force`. Accepting either state means a merge that stopped partway is undone the same way as a finished one.
2.  **Files.** Each target file saved in `files/` is restored; each file the merge created, copied source lessons included, is deleted, except `format.json`: once a home is format 2 it stays format 2, because something written since the merge (a repository lesson, another workspace) may need it.
3.  **The kept log** keeps the lines the merge appended. The log is append-only and nothing reads it; delivery and `cyber lessons undo` read the lesson file's `kept` field, and the undo deleted the copied lesson files. A later merge skips lines whose receipt id is already in the log.
4.  **Index.** The journaled sessions' rows are deleted in one transaction, except a session whose transcript path now has a `file_stats` row: the target's ingest has read that transcript since, so the rows are the target's own. The undo says how many it kept.
5.  **After.** Groups in `groups.json` that point at a deleted lesson lose that link, so the next pass drafts them again; the rules cache is dropped, the rollup marked for refresh, and the manifest marked undone. The copy stays until the person deletes it.

### What still points at the source

Two things keep using the source after a merge: its schedules keep writing to it, and a pinned hook copy keeps serving its rules instead of the target's.

*   **Schedules.** On macOS the merge reads each plist in `~/Library/LaunchAgents/` whose label starts with `dev.cyber.` (`plutil -convert json -o - <plist>`; the dream-job check in `packs/install.rs` already runs `plutil`, though only to extract one field of one file) and lists every job whose `ProgramArguments` or `EnvironmentVariables.CYBER_HOME` name the source's path, with the `launchctl bootout` command that stops it. Cyber's own labels are fixed (`dev.cyber.ingest`, `dev.cyber.dream`), so a `cyber schedule install` run for the source replaced the target's jobs; when the listed jobs carry those labels, the list ends with `cyber schedule install`, to run afterwards for the target. Elsewhere it prints the lines `cyber schedule` already prints for finding cron and systemd jobs (`crontab -l | grep cyber`, `systemctl --user list-timers 'cyber-*'`), for the person to check.
*   **Hook copies pinned to the source.** A hook command that begins `CYBER_HOME=<source> …` in a project's `.claude/settings.local.json` or `.claude/settings.json`, found by the scan `cyber hooks install` already runs, which reports such a copy as pinned to another home. That scan stops after two seconds; when it does, the list says it is partial. That scan keeps such copies on purpose ([coverage.md](coverage.md): removing one would switch the project to another home's memory), so the merge lists each file and line for the person to delete.

The merge only lists these. It writes no agent settings file and no schedule, so the list of code paths allowed to write an agent's settings ([Invariant 7](../site/src/architecture.md#invariants)) is unchanged, and Cyber's own schedule names are fixed (`dev.cyber.ingest`, `dev.cyber.dream`), so any other was written by hand or by another tool. The list is printed after the dry run and the merge.

### Formats this touches

| What | Change | Older readers |
|---|---|---|
| `home-merge/<merge-id>/manifest.json` | new, per machine | Only `cyber home merge` reads it. |
| `home.lock` | new lock file, taken by the merge and the nightly pass | A 1.0 nightly pass doesn't take it; the format gate stops a 1.0 hook, and a 1.0 command-line binary beside the new one is one-memory.md's risk. |
| `logs/person-<yyyy-mm>.jsonl` | a `home-merge` line kind | Readers of the log skip kinds they don't know. |
| `config.toml`, `format.json` | the `workspace` key, or `[[workspaces]]` and format 2, as one-memory.md defines them | As in one-memory.md. |
| Lesson files, kept log, chips, loadouts, `guard/machine.toml` | no new fields | Unchanged. |

### Where this departs from the parent

*   **The copy holds the target's replaced files and a journal, not both homes** (H7). The parent wrote "a snapshot of both homes"; the source is never written, and copying the 7.9 GB index would use most of the free space for no protection.
*   **The merged home is the target, not moved** (H1). This settles the parent's "Where the merged home lives".
*   **Duplicates need the same scope and the same normalised rule** (H3); the parent's key decides only when there is no rule.
*   **Groups and local accepts are not merged** ([Non-goals](#non-goals)). The parent listed groups.
*   **Sessions under the target's exclusions are listed, not copied; other absent sessions are copied whether or not their transcript is gone** (H6). The parent copied sessions whose transcript is gone.
*   **`home.lock`** joins the per-machine files in the parent's [Where things live](cyber-1.0.md#where-things-live), beside `home-merge/`, which it already lists.
*   **The dry run's accuracy is tested on generated homes**, not on copies of real ones as the parent's risk table asks, because the project's fixtures may hold no private data. The author also runs the dry run and the merge on copies of their own homes before the release and reports the counts in the pull request.

## Security and privacy

*   **No new data enters the target** beyond what the source already holds. Copied index rows carry the redaction the source's engine applied when it ingested them; the merge doesn't redact again. A source ingested by an older engine may hold text a newer redaction pass would remove; the dry run notes when the source's engine is older than the target's, and `cyber ingest --full` on the target re-reads every transcript that still exists.
*   **Files keep their modes:** 0600 files under 0700 folders, the copy included.
*   **Person-only, and agents can't run it against another home** (above).
*   **No security setting is loosened by a merge:** local accepts are not copied, the target's `exclude_roots` stays, and excluded sessions are not copied in.
*   **A rule reaches new sessions only after the person is shown it:** the source's person rules and their guard rules, which now reach every session, are listed before and after.

## Non-functional requirements

*   **Time.** The merge holds the ingest lock while it runs, so scheduled ingests wait. Planning reads the source's lesson files and one read transaction of its index; applying writes a few files and, when there are sessions to copy, one transaction. On the author's homes (14 lessons, 0 sessions) it is expected to take seconds; copying many sessions costs about what ingesting them would.
*   **Rollback.** `cyber home merge --undo`. Going back to a 1.0 engine after a merge that added a `[[workspaces]]` table also needs one-memory.md's downgrade steps.

## Risks and mitigations

| Risk | Mitigation |
|---|---|
| A wrong duplicate match hides a rule. | Same scope and equal normalised rules; the loser stays as `dismissed` with `superseded_by`, so `cyber lessons restore` brings it back; the dry run lists every pair. |
| A source's person rules reach sessions they never reached. | Listed in the dry run and the merge's output, each with its dismiss command (H2). |
| A merge un-keeps a rule or stops a guard rule. | Kept wins (H4); a kept loser's guard rule is appended. |
| A restored duplicate loser stays silent after it is kept again. | `cyber lessons restore` clears `superseded_by`. |
| A session only in the source is lost. | Copied, journaled, and protected afterwards by `full_guard`; excluded ones are listed, and stay in the source until the person deletes it. |
| An agent keeps a rule during the merge and its kept-log line is lost. | The merge appends to the kept log and never replaces it. |
| The nightly pass or hooks change files after the merge, so undo refuses. | Undo compares lessons on their decisions, not bytes; the kept log and index are never replaced. |
| The disk fills during the merge. | Space checked first; atomic writes; undo accepts a partial merge. |
| The source changes between the dry run and the merge. | The merge plans again and shows any difference before asking. |
| The source keeps being written, or keeps serving a project, after the merge. | Its launchd jobs and pinned hook copies are listed with what to do, after the dry run and after the merge. |
| User-level hooks serve `~/.cyber` while the target is another home (coverage.md's `non-default-home`). | Merging into the default home removes the case. When the target isn't the default, the dry run repeats coverage.md's warning. |
| Undo after a person's later decisions throws them away. | Refused unless `--force`, with the changed lessons listed first. |
| Two clones of one notes repository, one in each home. | Refused before planning, naming both paths. |

## Alternatives considered

### Add the source's workspace and let the lessons pass re-draft from the shared index

*   **Pros:** no lesson merge at all; the target already indexes the source's sessions.
*   **Cons:** the 6 kept rules would wait for the person again; declined and dismissed drafts would come back as new asks; lessons from asks, reported corrections and memory files can't be re-drafted from the index.
*   **Why not:** the decisions are the part of a home that can't be rebuilt.

### Copy both homes in full before merging

*   **Pros:** the simplest undo: put two folders back.
*   **Cons:** about 8.6 GB on the author's machine, which has 12 GB free; the source is never written, so its copy protects nothing.
*   **Why not:** the replaced files and a journal restore the same state for a few megabytes.

### Copy only sessions whose transcript is gone

*   **Pros:** fewer rows copied; the target's ingest reads the rest.
*   **Cons:** a transcript deleted between the merge and the next ingest is lost.
*   **Why not:** copying every absent, non-excluded session costs the rows ingest would write anyway.

### Renumber source lessons into the target's id space

*   **Pros:** none in practice: ULIDs don't collide.
*   **Cons:** orphans every note marker, guard rule name, receipt and kept-log line that names the old id.
*   **Why not:** copying with the same id keeps every reference.

### Move the merged home to a new folder and switch to it

*   **Pros:** both old homes stay untouched; switching back is changing one variable.
*   **Cons:** every hook, plugin, MCP entry and schedule must be repointed; a second full index on a full disk.
*   **Why not:** merging into the existing default home changes nothing outside the home.

### Let the newer decision win in a conflict

*   **Pros:** respects the person's latest choice.
*   **Cons:** a merge would silently remove a rule sessions are told today.
*   **Why not:** a merge never removes a rule from delivery; the person reverses it with one listed command.

## Calls to check

| Call | Chosen | The other answer | Why not the other |
|---|---|---|---|
| H1 | The merged home is the target; nothing moves. | Move it to a new folder. | [Alternatives](#move-the-merged-home-to-a-new-folder-and-switch-to-it). |
| H2 | The source's person rules stay person rules and are listed as now reaching every session. | Copy them as pending; or narrow them to the source workspace's repositories. | Pending throws away kept decisions; narrowing guesses at what the person meant. |
| H3 | Duplicates: same scope and equal normalised rules, or same kind and key when neither has a rule. | Key and rule text, whatever the scope (the parent). | A key match can join two different rules, and a scope mismatch would narrow a rule. |
| H4 | Kept wins a conflict. | The newer decision wins. | [Alternatives](#let-the-newer-decision-win-in-a-conflict). |
| H5 | Chips, loadouts and instincts with the same name and different content are listed, not copied. | Copy as `<name>-<source>`. | A renamed copy is a new chip or loadout nobody chose, and a default chip can't be two chips. |
| H6 | Every absent session is copied, except those under the target's exclusions. | Only those whose transcript is gone. | [Alternatives](#copy-only-sessions-whose-transcript-is-gone). |
| H7 | Copy only the target's replaced files, plus a manifest of created files, appended kept-log lines and inserted rows. | Copy both homes in full. | [Alternatives](#copy-both-homes-in-full-before-merging). |
| H8 | Only the latest merge can be undone. | Undo any merge by id. | Undoing an older merge could put back files a later merge depends on. |

## Detailed implementation

Each pull request builds, passes `cargo fmt`, clippy and the tests, and updates the docs it touches. They land after one-memory.md's PRs 1 to 3.

### PR 1: the plan and the dry run

*   `crates/cyber-core/src/home_merge.rs` (Create): `Plan` and its JSON, as above; the checks; reading both homes (the source's index attached read-only in one transaction); scopes of copied lessons and H2's list; duplicates (H3), winners and conflicts (H4); kept log, guard rules, chips, loadouts and instincts (H5); settings; sessions to copy and excluded ones (H6); records not merged; space needed; what still points at the source (launchd jobs, pinned hook copies, the cron and systemd lines to check); the plan's text and JSON.
*   `crates/cyber-core/src/lessons.rs` (Modify): a public normalised-rule function used only to find duplicates; the rules cache keeps its own whitespace-only normalisation, which note-rule lookup depends on. `restore` clears `superseded_by`, with a test.
*   `crates/cyber-core/src/full_guard.rs` (Modify): `free_bytes` and the read-only attach (`uri_escape`) made public.
*   `crates/cyber-core/src/packs/install.rs` (Modify): a function that returns a plist's `Label`, `ProgramArguments` and `EnvironmentVariables` through `plutil -convert json`, used by the merge; `schedule_warning` unchanged.
*   `crates/cyber-core/src/hooks/copies.rs` (Modify): expose the home each pinned copy names.
*   `crates/cyber/src/cmd/home.rs` (Create): `cyber home merge <source> --dry-run [--json]`.
*   `crates/cyber/src/main.rs` (Modify): `Command::Home` with `merge`; the `GROUPS` test, which checks every command is listed in the help's groups.
*   `crates/cyber/tests/home_merge.rs` (Create): plans on generated homes: duplicates of the same and different scopes, conflicts, chips, a loadout with its instincts, sessions (gone, excluded, present, already in the target, the same transcript under another id), the refusals (a shared workspace id included).

### PR 2: the copy, apply and the lock

*   `crates/cyber-core/src/home_merge.rs` (Modify): the manifest and copy; the confirmation with the plan's summary and its difference from the last dry run; apply in order with the per-lesson check; the person-log line.
*   `crates/cyber-core/src/index.rs` (Modify): `absorb_attached` takes an id filter, an insert-only mode and a no-`file_stats` mode; a read-only attach of another index; deleting named sessions whose transcript path has no `file_stats` row, for undo.
*   Settings applied through `config::add_workspace_entry` (one-memory.md's PR 1) and `settings::plan_text`.
*   `crates/cyber-core/src/lessons.rs` (Modify): appending kept-log lines from another log.
*   `crates/cyber-core/src/ingest.rs` (Modify): the lock helper takes a file name. `crates/cyber-core/src/lessons.rs` (Modify): `scan_with` and `scan_routes` take the home lock and report it held.
*   `crates/cyber-core/src/accept.rs` (Modify): `Action::HomeMerge` and `Action::HomeMergeUndo`, and their `command()` arms.
*   `crates/cyber-core/src/guard/check.rs` (Modify): an arm refusing an agent's `cyber home merge` in any home; `home-merge/` added to the protected paths.
*   `crates/cyber-core/src/person_log.rs` (Modify): the `home-merge` entry.
*   `crates/cyber/src/cmd/home.rs` (Modify): the merge, the warning and confirmation, `--yes`.
*   Tests: Goal 1's and Goal 4's tests; the dry-run-equals-merge test (Goal 2); a kept-log line appended by another process during the merge survives; `cyber lessons scan` refuses while the merge holds `home.lock`; an agent's `cyber home merge` is refused by the guard.

### PR 3: undo and doctor

*   `crates/cyber-core/src/home_merge.rs` (Modify): undo: the decision check for lessons and hash check for other files, H8, putting files back, deletions, index rows, cleaning group links, `--force`.
*   `crates/cyber-core/src/doctor.rs` (Modify): merge copies and their sizes.
*   `crates/cyber/src/cmd/home.rs` (Modify): `--undo [<merge-id>] [--force]`.
*   Tests: Goal 3's three runs; undo refused after a decision changed; `--force`; two merges undone in order; a copied session re-read by ingest keeps its rows; `format.json` kept after undo.

### Docs, in the pull request that changes each

*   `docs/site/src/commands.md`, `docs/site/src/troubleshooting.md` (Modify): `cyber home merge`, its dry run and undo, and what to do with the old home afterwards.
*   `docs/site/src/architecture.md` (Modify): the home lock, and that a merge never writes the source.
*   `docs/designs/cyber-1.0.md` (Modify): One memory and Stage 3, per the departures above; `home.lock` in Where things live.
*   `docs/designs/README.md` (Modify): list this design.
*   `ROADMAP.md`, `CHANGELOG.md` (Modify): the 1.1 entry.
