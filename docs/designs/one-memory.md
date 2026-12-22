# One memory: every repository in one home, with or without a workspace

*   **Author:** Chakravarthi Chintapatla
*   **Status:** In review
*   **Date:** 2026-12-14
*   **Parent:** [cyber 1.0](cyber-1.0.md): [Goal 3](cyber-1.0.md#goals), [Terms](cyber-1.0.md#terms), [Where things live](cyber-1.0.md#where-things-live), [One memory](cyber-1.0.md#one-memory-one-memorymd) and [Stage 3](cyber-1.0.md#stage-3-one-memory-and-the-home-merge-one-memorymd-home-mergemd-in-1x). Merging separate homes into one is [home-merge.md](home-merge.md), which builds on this design.
*   **Builds on:** [coverage.md](coverage.md), which added the resolver (`scope::resolve`) and the index's `session_scopes` table; [rules-cache.md](rules-cache.md), which serves kept rules from one file.
*   **Marked calls:** decisions with more than one defensible answer are marked **Call C1** to **Call C11** where they are made, and listed under [Calls to check](#calls-to-check).

--------------------------------------------------------------------------------

## Terms

As in [cyber 1.0's Terms](cyber-1.0.md#terms), plus:

| Term | Meaning |
|---|---|
| **Home** | Cyber's data folder: `$CYBER_HOME`, else `~/.cyber` (`cyber doctor` shows it). |
| **Workspace** | A notes folder set up with `cyber init`, holding `.cyber/cyber.toml`. Each has an id: the `workspace_id` in its `cyber.toml`, else a key made from its path, as local accepts already key it (`accept::key`). |
| **Served** | A workspace *serves* a session when the session's folder, or its repository's main checkout, is under the workspace's path, as today. So a workspace inside a larger repository serves the sessions in its own folder, and a worktree of a repository whose main checkout is under the workspace is served too. A served session gets the workspace's notes and a *session record* (a file in the workspace's `.cyber/sessions/` that dreaming reads). |
| **Repository key** | How a repository is named: its normalised `origin` remote (`git@github.com:Acme/API.git` and `https://github.com/acme/api` both become `github.com/acme/api`), else its main checkout's absolute path. A git worktree has its main checkout's key: the resolver follows the worktree's `commondir` file, which points at the main checkout's `.git`. The index's `session_scopes` table stores, per session, a repository key, a folder with no repository, or `unknown`, resolved once by ingest. |
| **Lesson**, **rule** | A lesson is a drafted rule, one file in the home's `lessons/`, `pending` until the person keeps it or gives it a decided status (dismissed, declined, rejected or retired; [home-merge.md](home-merge.md#terms) lists them). A rule is a kept lesson; start blocks carry rules. |
| **Scope** | Which sessions a rule reaches. **Person rule:** every session; its file says `scope: machine`, an older name kept for compatibility. **Note rule** (workspace scope): a bullet written into one of a workspace's notes, with a marker comment (`<!-- cyber:lesson L-<id> -->`), reaching the sessions that workspace serves. **Repository rule** (new): the sessions of one repository. |
| **Start block**, **ask** | The start block is what Cyber's start hook gives a session. The ask is its question about up to three waiting lessons. |
| **Dreaming** | The nightly step that proposes edits to a workspace's notes from that workspace's sessions, has a fresh-context reviewer confirm each, and only then writes it. It needs a workspace. |
| **Lessons pass** | The nightly step that clusters the person's repeated corrections into *groups* and drafts one lesson per group. It reads the whole index. |
| **Team lessons** | Lessons a workspace shares with other people through its own folder in git ([sharing](../site/src/sharing.md)). |
| **Fleet rules** | Rules the person marked on another of their machines for the whole fleet, kept as a local copy that hooks read ([fleet.md](fleet.md)). Fleet marks are how a rule is offered to the fleet. |
| **Guard rules** | Rules the guard enforces before an agent's command runs. The person's own are in the home's `guard/machine.toml`; a workspace adds its guard note. |
| **T3 Code** | An app that starts agents in a git worktree per task, under `~/.t3/worktrees/`. |

## Overview

Cyber is meant to keep one home per person. Today a home knows at most one workspace (`workspace = "<path>"` in `config.toml`), so a person with several projects runs several homes. A rule is a person rule (every session) or a note rule (the sessions the workspace serves). A session in a repository no workspace serves gets person rules only.

This design lets one home do the work of several:

1.  **Any number of workspaces.** `config.toml` keeps its `workspace` key for the first and takes `[[workspaces]]` tables for more.
2.  **Repository rules** for repositories no workspace serves. Such a rule reaches every session in that repository, in any folder, worktree, profile or agent. A repository a workspace serves keeps getting note rules, exactly as today.
3.  **The nightly pass works with no workspace.** `cyber dream` runs the lessons pass over every session in the home even with no workspace, and dreams each workspace's notes when there are any.
4.  **Each session sees only its own scope.** The rules, the ask and the guard rules a session gets are those of its repository, its serving workspace and the person.

Existing rules keep their scope and reach the same sessions. The home's format changes from 1 to 2 the first time Cyber writes something a 1.0 engine would misread.

## The problem

**The split is by folder, but the work isn't.** On the author's machine there are three homes, one per project (`~/.cyber`, `~/.cyber-projb`, `~/.cyber-projc`), because one home can bind one workspace. The default home already reads every transcript (its `transcript_roots` include `~/.claude*/projects`), so it indexes the second project's sessions too, and the second home's index, 736 MB, holds the same files again. A rule learned in one home reaches only the sessions whose hooks point at that home.

**A repository no workspace serves gets only person rules.** The start hook gives a served session the workspace's block and any other session person rules alone (`machine_rules` in `crates/cyber/src/cmd/hook.rs`). Such a session also gets no ask, so a lesson drafted from it is never put to the person in a session. There is no way to say "in this repository, always run `just check`" without making that repository's folder a notes workspace.

**The nightly pass needs a workspace.** `cyber dream` loads one and exits with `NoWorkspace` when there is none, and `cyber schedule` then installs only the ingest job. The lessons pass already reads corrections from the whole index; it uses the workspace to list notes a rule could go into, to keep rules into them, and to read and update team lessons.

**What this does not fix.** A note rule about one repository, learned in a workspace that holds several (the author's default workspace holds eight repositories and 25 kept note rules), still reaches all of them. Narrowing it needs the person's judgement and comes later ([Non-goals](#non-goals)).

## Goals

1.  **Each rule reaches exactly the sessions its scope names.**
    *   A repository rule is in the start block of every top-level session whose folder resolves to that repository: the main checkout, a subfolder, any git worktree, in any Claude Code profile and any agent with a start hook.
    *   Person and note rules reach exactly the sessions they reach today.
    *   A session is asked only about lessons of its own scope, and a command run in a workspace's folder is checked against that workspace's guard rules.
    *   **Measure:** `tests/one_memory.rs`, with three Claude Code profiles, Codex, two workspaces and a repository no workspace serves: each start block holds exactly the rules and asks its scope gives, none from another repository or workspace; and a guard check in each workspace uses that workspace's guard settings.
2.  **A home holds any number of workspaces.**
    *   `config.toml` keeps `workspace` for the first and takes `[[workspaces]]` for more; a 1.0 config loads unchanged.
    *   Every command that needs one workspace picks it the same way, and refuses with the list when it can't.
    *   **Measure:** config round-trip tests; one test per command family for the pick and the refusal; `cyber init --force` on one workspace leaves the others and every other key in place.
3.  **The nightly pass runs without a workspace.**
    *   With no workspace, `cyber dream` ingests, runs the lessons pass over every session, and drafts person and repository rules. With several, it dreams each workspace's notes once and runs the lessons pass once.
    *   **Measure:** an end-to-end test on a home with no workspace that drafts a repository rule from sessions in one repository, one of them indexed before `session_scopes` existed.
4.  **An existing home keeps working, and a 1.0 engine can't misread the new shapes.**
    *   On an existing home, the new engine writes nothing in a new shape until a second workspace or a repository lesson is added. Every kept rule reaches the same sessions as before.
    *   The first write of a `[[workspaces]]` table or a repository lesson writes `format.json` (format 2) first. A 1.0 hook and a 1.0 app then stop with `engine-too-old` instead of giving a wrong block.
    *   **Measure:** a test that runs the new engine's ingest, dream (with a stub model runner) and hooks on a copy of a 1.0 home with one workspace and checks that no file was rewritten into a new shape; a test that `format.json` exists before the first repository lesson file and before the first `[[workspaces]]` table.

## Non-goals

*   **Merging homes.** Folding a second home into this one is [home-merge.md](home-merge.md).
*   **Moving the home.** It stays `$CYBER_HOME`, else `~/.cyber` ([decision 16](cyber-1.0.md#revision-record)).
*   **Re-scoping existing rules.** The parent maps a note rule to a repository rule when its workspace binds exactly one repository. **Call C1:** this design doesn't. On the author's homes it would change no rule; it needs a rewrite of lesson files with its own snapshot and undo; and judging "binds one repository" from the workspace's path would widen a rule written for one service of a monorepo to the whole monorepo. A later design can propose narrowing a note rule to a repository from its evidence, for the person to keep.
*   **Joining renamed repositories.** This repository was renamed from `hippo` to `cyber`, so its sessions sit under two keys (156 and 305 sessions on 2026-12-14). A group whose evidence has both keys is drafted as two repository lessons, and the person dismisses one. An alias table can come later, applied when keys are read, never stored.
*   **Workspaces that serve repositories outside their folder.** The parent's `remotes` list would let a workspace serve a repository by its remote key wherever it is checked out. [coverage.md](coverage.md) forbids serving a workspace's memory on a remote match alone, because a folder can claim any remote in its own `.git/config`; it asks for a check the folder can't fake, such as a main checkout the person registered. **Call C2:** `remotes` is left out until a notes folder kept outside its repository is asked for.
*   **Keeping rules without the person.** That is the later part of the lesson gates ([cyber 1.0](cyber-1.0.md#lessons-without-a-person-lesson-gatesmd)). Today's `auto_keep` check, off by default, gains one limit here.
*   **Facts, decisions and open work by repository** ([memory.md](cyber-1.0.md#the-memory-itself-memorymd)). They will use the same scopes; this design builds only rules.
*   **Folder scope.** A session in a folder with no repository and no workspace gets person rules; no rule is scoped to such a folder.
*   **A new index format.** `session_scopes` is unchanged.
*   **Commands to list or remove workspaces.** `cyber doctor` lists them and says how to remove one (delete its table, or its `workspace` line, from `config.toml`); adding one stays `cyber init`.
*   **Sharing repository rules through the fleet.** Fleet marks offer person rules only, as today.

## Open questions

None.

## Critical user journeys

### CUJ 1: A repository rule in a worktree, with no workspace

*   **Given:** no workspace serves `acme/api`. Over the past weeks the person told Claude Code three times to run `just check` before committing there. The lessons pass drafted "Run `just check` before committing" as a repository rule for `github.com/acme/api`; the next session in `acme/api` asked about it, and the person kept it.
*   **When:** T3 Code opens a worktree of `acme/api` and starts Codex there.
*   **Then:** Codex's start hook resolves the folder to `github.com/acme/api`, and the start block holds the person rules and that repository rule. No session record is written and nothing is written in the worktree. A session in `acme/web` neither gets the rule nor was ever asked about it.

### CUJ 2: A second workspace

*   **Given:** the home's `config.toml` has `workspace = "/Users/me/Code/acme"` and no `format.json`.
*   **When:** the person runs `cyber init --workspace /Users/me/Code/beta`.
*   **Then:** Cyber writes `format.json` (format 2), then appends a `[[workspaces]]` table for `beta`, leaving the `workspace` line as it is, and prints both. A session in `beta` gets beta's notes and rules; a session in `acme` gets acme's. `cyber brief` run from `~/Downloads` refuses, listing both and naming `--workspace`. A hook still running a 1.0 binary now logs `engine-too-old` and gives nothing rather than acme's block in a beta session.

### CUJ 3: Upgrading the engine on an existing home

*   **Given:** a 1.0 home with one workspace, seven kept note rules and eight person rules.
*   **When:** the person upgrades Cyber and works as usual for a week, all of it in repositories the workspace serves.
*   **Then:** no file in the home is rewritten into a new shape and `format.json` is not written: every lesson drafted is a person or note rule, as today. Sessions get the same rules as before.

## Technical plan

### What changes, in one picture

```text
 config.toml
   workspace = "<path>"            first workspace (as today)
   [[workspaces]] path = "<path>"  further workspaces
        │
        ▼
 scope::resolve(workspaces, cwd)  ──►  where: Repository(key) | Workspace | Person
                                       serving workspace: Option<entry path>
        │                                    │
        │ start hook                         │ ingest
        ▼                                    ▼
 for this session:                     session_scopes row, as today
   person rules (+ fleet rules)        session record in the serving workspace
 + repository rules for its key
 + the serving workspace's note rules
 + an ask about waiting lessons of the same scopes
        │
        ▼
 start block (+ the serving workspace's notes, as today)

 nightly: cyber dream
   ingest ─► for each workspace: dreaming over its notes
          ─► one lessons pass over every session (no workspace needed)
                scope: note rule if one workspace serves all the evidence,
                       else person or repository, from what the rule says
```

### Config

```toml
workspace = "/Users/me/Code/acme"

[[workspaces]]
path = "/Users/me/Code/beta"
```

*   **The list** is the `workspace` key, if present, followed by each `[[workspaces]]` table's `path` (absolute after `~` expansion). **Call C3:** the old key stays as the first entry rather than being rewritten into a table, so a 1.0 engine reading the file still sees the first workspace, and a config never needs two shapes merged. A config with only tables is valid too.
*   **In code**, `Config` gains `workspaces: Vec<Entry>`, where `Entry { path: PathBuf, from_key: bool }` and `from_key` marks the entry that came from the `workspace` key. `Config.workspace` stays and keeps meaning that key, so code that reads it keeps compiling while each reader moves, in the PR listed below, to the list (code that means "every workspace") or to the pick (code that means "the workspace this command works in"). `Workspace::load_entry(&Config, &Entry)` loads one entry; `Workspace::load(&Config)` keeps loading the key's entry.
*   **Duplicates.** Two entries with the same path as written, after `~` expansion, are a load error naming both. Loading never touches the disk, so a workspace on a sleeping drive can't stall a hook while the config loads. Two workspaces that share a `workspace_id` (two clones of one notes repository) would make a note rule's workspace ambiguous; `cyber init` refuses to add the second, `cyber doctor` reports them, and [home-merge.md](home-merge.md) refuses to merge one in.
*   **`cyber init`** adds an entry through `config::add_workspace_entry(home, path, write)`: the `workspace` key when there is none, else a `[[workspaces]]` table appended at the end of the file, calling `ensure_home_format` first. With `write = false` it returns the change without writing, for [home-merge.md](home-merge.md)'s dry run. The file's comments and other keys stay. `--force` re-initialises only the named workspace's `.cyber/` and its own entry; it no longer rewrites the rest of `config.toml` from the template.
*   **Removing one** is deleting its line or table by hand. That deletes nothing in the workspace and keeps its rules in the home; they are delivered nowhere until the entry comes back, and `cyber doctor` says so.

### The home's format

`format.json` has a reader in the hook and the app (each stops on a format newer than it knows) and no writer; a home without it is format 1. **Call C4:** the first time Cyber writes either of the two shapes a 1.0 engine misreads, it writes `{"format": 2, "engine": "<version>"}` first:

*   a `[[workspaces]]` table, which a 1.0 engine ignores, so it would serve the first workspace's block in a second workspace's sessions;
*   a repository lesson, which a 1.0 engine reads with an unknown scope and, having no note target, would keep as a person rule (`keep_rule_by` takes the person path for a lesson with no target), sending one repository's rule to every session.

Both writers call one function that writes `format.json` if it is missing. Today's `HOME_FORMAT` constant is both the current format and the value assumed when the file is missing; it splits into two: a missing file means 1, and the engine's current format is 2.

The gate covers hooks and the app. A 1.0 command-line binary checks no format; the risk of one still installed beside the new one is under [Risks](#risks-and-mitigations).

### Which workspace serves a session

`scope::resolve` takes the list instead of one path. It finds the repository as today (the nearest `.git` walking up, a worktree followed to its main checkout, never above the user's home) and picks the serving workspace: an entry whose path holds the session's folder or the repository's main checkout, as today's test does for the one workspace. **Call C5:** when several entries hold it, the one with the longest path wins (over both tests), so a workspace nested inside another serves its own folder. The resolver returns the serving entry's path; the workspace's id is read from its `cyber.toml` only on a served run, as the workspace's settings are today.

The answer is one of four cases:

| The session's folder | `where` | Serving workspace |
|---|---|---|
| in a repository whose main checkout, or the folder itself, is under a workspace | `Repository(key)` | that workspace |
| in a repository, with neither under a workspace | `Repository(key)` | none |
| not in a repository, under a workspace | `Workspace` | that workspace |
| anything else | `Person` (the resolver's existing name; it means "no repository or workspace", not person rules) | none |

**Time.** Today the hook resolves the session's folder within one second, and has a second one-second limit to canonicalise the workspace path. With several entries, the hook compares the session's resolved folder and main checkout against each entry's path as written, with no disk access, so the second limit and its read go away. `cyber init` already writes a canonical path, and `cyber doctor` warns about an entry that isn't canonical (a hand edit, a symlink), which coverage.md's doctor check already does for the one path. A session start's worst case drops to one second.

### Rules, asks and guard rules by scope

**Lesson files.** `lessons::Scope` (stored at `links.scope`, flattened into the lesson) gains `Repository`. A repository lesson writes `"scope": "repository"` and its key in a new top-level field, `"repository": "github.com/acme/api"`, and never has a note target. A note lesson for any workspace but the one in the `workspace` key writes `"workspace": "<id>"`, so a home with several workspaces knows which folder `target.note` is relative to. A note lesson for the `workspace` key's workspace writes no such field, so a 1.0 home's lesson files keep their shape.

**Deciding a rule's scope in code.** Today several readers decide "person rule" as `scope == machine` *or* "no note target", which would count a repository rule as a person rule. `RulesView`'s rule gets an explicit scope (person, repository with key, note with workspace) in place of its `machine` flag, decided once:

*   `machine` scope, or no scope and no note target (a lesson from before scopes existed): person;
*   `repository` with a key: repository;
*   a note target: note, in the lesson's `workspace`, or, with no `workspace` field, the entry from the `workspace` key, the one workspace a 1.0 home had and so the one that wrote every older note lesson; with no `workspace` key, such a lesson is delivered nowhere until it comes back;
*   anything else: delivered nowhere, as an unknown scope already is today.

Every reader uses that decision: the hook's paths (`machine_rules` in `cmd/hook.rs` becomes "rules for the resolved session"), `kept_rules` in `cyber context` and the MCP server, the topic refresh that re-sends matching rules mid-session (`context/topic.rs`), the compiled context's rule filter (`context.rs`), the eval harness (`eval/remember.rs`), the first-run preview, keeping and undoing, fleet marks, which offer person rules only, and the app, which today decides "into a note" as "scope isn't machine" (`data.rs`) and "person rule" as "kept with no note" (`actions.rs`). Waiting lessons in the rules cache (`Candidate`) carry the same scope, so the ask can be filtered.

**Delivery.** A session gets repository rules whose key equals the session's, then today's list: the kept person rules and the serving workspace's note rules (found in its notes by marker or line), in today's order, then fleet rules. Each rule appears at most once. **Call C6:** all share one budget (`rules_budget_bytes`), filled in that order, so when they don't fit, fleet rules are cut first, as today, and repository rules last, because a repository rule is the most specific thing the session can be told. ([rule-order.md](rule-order.md#the-order) amends this for a repository's rules drafted from tool errors: they come after the general rules that come from the person.) For a session no repository rule applies to, nothing changes. The rules cache (`cache/rules.json`) stores each rule's scope, so the hook still reads one file.

**The ask.** The ask offers only waiting lessons of the session's own scopes: person lessons, repository lessons with the session's key, and note lessons of its serving workspace. A lesson drafted in one repository is never shown in another, which today's ask (any waiting lesson in the home) would do. Sessions no workspace serves get the ask too, so a repository lesson can be put to the person in its own repository; that path lands with the filter, never before it. [lesson-gates.md](lesson-gates.md), which lands before this design, moves the ask into a daily summary built in `changes.rs`; its list of waiting lessons takes the same filter for the session it is shown in.

**Guard rules.** Today the guard compiles one file (`guard/compiled.json`) from the person's guard rules (`guard/machine.toml`) plus the one workspace's guard note, packs, fail mode and local accepts, and a check uses it in every folder. That file stays, compiled with the `workspace` key's workspace (or none), so a home with one workspace sees no change. **Call C10:** each `[[workspaces]]` entry gets its own file, `guard/compiled-<key>.json`, where `<key>` is the key `Compiled` already carries (`accept::key`: the workspace's id, else `path-<hash>`), and `compiled.json` gains a list of those entries, each with its path as written and its file name. `guard::for_check(home, cwd)` reads `compiled.json` as today; when the tool call's folder (`cwd` in the call, as given) is under one of the listed paths, longest first, it reads that entry's file instead. The check never loads `config.toml` or a workspace's `cyber.toml`, and reads at most two small files. It tests the folder only, with no git walk on this path: a worktree outside every listed path is checked with `compiled.json`, as every folder is today. Compiling writes every file in one go; when any is stale, the check recompiles them all, as it recompiles the one file today. The readers of the compiled file move to these functions: `cmd/guard.rs`, `lessons/route.rs` (`read_trusted`), `doctor/security.rs` and `lessons.rs`.

### Drafting and keeping rules

**The scope of a draft.** **Call C7:** the lessons pass decides the scope from the evidence first and the rule's text second:

*   **Note rule** when one workspace serves every evidence session. This is today's behaviour for a workspace, unchanged: the rule goes into a note, where the workspace's team sees it.
*   Otherwise the drafter chooses from what the rule says: **person** ("never add emojis to commit messages") or **repository** ("run `just check` before committing"). Today's rule that forces `machine` when there is no workspace goes.

**The evidence's repositories.** A lesson's evidence is the newest six corrections of its group, of any age. The pass reads each one's repository key through a new per-session lookup, `lessons::route::session_repo`: the session's `session_scopes` row (`Index::scopes`), else, for a session indexed before that table existed, its folder from the transcript's head resolved as it is on disk now (`scope::repository`), for this run only, never stored, so a folder deleted or moved since can't become a permanent wrong row. A folder that no longer exists counts as no repository. The guard route's `evidence_repo`, which needs every member to share one key, is rebuilt on the same lookup.

**Where the evidence limits the scope** (the parent's rule):

*   A **repository** draft takes the key of its evidence. When the evidence spans several repositories, the pass first splits the group: the original group keeps its id, its `lesson` link and `reverses`, and the members of the repository with the most of them (on a tie, the newest correction's repository); each other repository's members move to a new group with a new id and no lesson; members with no repository stay in the original group. It then drafts one lesson per group that needs one, so each group keeps one lesson and each lesson one scope. Split groups are never rejoined. A later correction from another repository joins whichever group it matches and is split off the same way at that group's next draft.
*   **Batching.** Today `draft_clusters` drafts a batch against one workspace's notes. The pass makes one batch per serving workspace, with that workspace's notes, and one batch with no notes for clusters no single workspace serves.
*   **Call C8:** when the drafter chooses repository but no evidence session has a repository, the draft is saved as a person lesson that waits with `why = "no repository in the evidence"`, rather than dropped.
*   **`auto_keep`** (off by default) gains one limit: it keeps a person rule without the person only when the evidence spans at least two repositories, so a rule learned in one repository isn't sent to every session unasked.

**Per-workspace settings.** A workspace's `cyber.toml` can turn its lessons off (`lessons = false`) and refuse writes from an older Cyber (`min_cyber_version`). With one pass per home, both apply per workspace: evidence sessions served by a workspace with lessons off are left out of the pass, and a workspace that refuses writes gets no note rules or team updates from it. Team lessons are matched and updated (`team::write_seen`) only for a group whose evidence one workspace serves, in that workspace's folder; evidence from another workspace or from an unserved repository is never written into a team's shared folder.

**`cyber remember`** ([lesson-gates.md](lesson-gates.md)) scopes a rule from where it is said: in a folder a workspace serves, a note rule, as lesson-gates decides; with `--machine`, a person rule. **Call C11:** in a repository no workspace serves, a repository rule for that repository, where lesson-gates makes it a person rule; outside any repository, a person rule.

**Keeping.** Keeping a repository rule needs no workspace and writes no note; `keep_rule_by`, which today sets `machine` on every keep with no note target, keeps `repository` as it is; like a person rule, it is recorded in the lesson file's `kept` field, which `cyber lessons undo` reads, and a line is appended to the kept log (`lessons/kept.jsonl`). Keeping a note rule still writes its bullet through dreaming's validate-and-confirm path, into the lesson's workspace. The ask's text shows each lesson's scope, so the person sees a draft's reach before keeping it, and dismisses one whose scope is wrong.

### The nightly pass and other commands

**`cyber dream`** loads the config, with or without a workspace, and runs ingest. Then, for each workspace, it dreams that workspace's notes with that workspace's sessions. Then it runs the lessons pass once, with the list of workspaces; with none, the pass runs without notes. A workspace whose folder is missing (an unmounted drive) is skipped with a line in the report. `cyber schedule` installs the dream job with or without a workspace.

**Ingest** stays global. For each newly indexed session it stores the scope, as today, and writes the session record into the serving workspace, if any. A session that edited a workspace's notes but ran elsewhere still belongs to that workspace, as today; with two such workspaces, the first in the list.

**Commands that need one workspace.** Twenty-seven command modules load "the workspace" today. They fall into three families:

*   **Home-wide**, needing none: `lessons` (keeping a note rule uses the lesson's workspace), `dream`, `ingest`, `ask`, `show`, `stats`, `incidents`, `fleet`.
*   **Writing or reading the whole list:** `init`, `setup`, `start` and the first-run steps add an entry; `settings` and `schedule` read every entry.
*   **Working in one workspace:** `brief`, `context`, `log`, `session`, `revert`, `review`, `add`, `packs`, `xray`, `eval`, `view`, `accept`, `guard`, and the MCP server's note tools. **Call C9:** they take `--workspace <path>` when given; else the workspace serving the current folder; else the only workspace; else they refuse, listing the workspaces and naming `--workspace`. Each of these commands gets the flag from one shared argument struct (`WorkspacePick`, flattened into its arguments) and passes it to the loaders, which become `cmd::load_in(&WorkspacePick)` and its siblings; `cmd::load()` stays as the pick with no flag. The flag is not global, because `init`, `setup` and `hooks` already have a `--workspace` of their own (on `hooks` it names a project folder for a hook copy), and clap refuses a global argument with the same name.

`cyber-view` already takes a workspace from its caller; its callers loop over the list.

**Doctor** lists each workspace with its path and whether its folder exists, says how to remove an entry, notes the home's format, and warns about an entry that isn't canonical, two entries that reach the same folder, and two workspaces with one id.

### Formats this touches

| What | Change | Older readers |
|---|---|---|
| `config.toml` | `[[workspaces]]` tables after the `workspace` key | A 1.0 engine ignores the tables and sees the first workspace; `format.json` stops its hooks and app. |
| `format.json` | first writer; format 2, before the first table or repository lesson | The hook and the app already refuse a newer format. |
| Lesson files (`CYBER_V1`, the version tag of Cyber's file formats) | `scope` may be `repository`; new fields `repository` and `workspace` | Gated by `format.json`; a 1.0 command-line binary would read `repository` as unknown ([Risks](#risks-and-mitigations)). |
| `groups.json` | a group may be split into several; no new fields | Unchanged shape. |
| `cache/rules.json` | each rule carries its scope | A cache, rebuilt on mismatch. |
| `guard/compiled.json` | gains the list of table workspaces and their files | A cache, rebuilt on mismatch. |
| `guard/compiled-<key>.json` | one compiled file per `[[workspaces]]` entry | A cache; a 1.0 guard keeps using `compiled.json`. |

### The app

The app moves to the list. Home and Settings show each workspace; the Memory section labels each rule `Everywhere` (person), the repository's key, or the workspace's name; and "No workspace is set up yet" says rules work without one. Each screen change follows [desktop.md](desktop.md), in its own pull request.

### Where this departs from the parent and other designs

*   **[cyber 1.0](cyber-1.0.md), One memory:**
    *   the old `workspace` key stays as the first entry (C3) rather than becoming a table;
    *   no `remotes` (C2);
    *   no re-scoping of existing note rules (C1);
    *   a rule whose evidence one workspace serves is a note rule (C7), so repository rules are for repositories no workspace serves;
    *   Stage 3's "sessions, ingest and dreaming run per bound workspace" becomes: ingest stays global, dreaming runs per workspace, the lessons pass once per home;
    *   Stage 3's "one memory adds the rows for sessions indexed before it" becomes: the lessons pass resolves those sessions when it needs them and stores nothing.
*   **[coverage.md](coverage.md):** the resolver takes the list and returns the serving entry; the hook compares entries as written instead of canonicalising the workspace path on every run, and doctor's existing warning about a non-canonical path covers each entry. coverage.md's risk table assigns this design two items. The remote-match rule is kept by leaving `remotes` out. `non-default-home` (user-level hooks serve `~/.cyber` unless the agent's environment sets `CYBER_HOME`) goes away for a person whose one home is `~/.cyber`; [home-merge.md](home-merge.md) repeats the warning when it merges into another home. The per-project homes that cyber-1.0 said this design would migrate are folded in by [home-merge.md](home-merge.md).
*   **[rules-cache.md](rules-cache.md):** cached rules carry their scope; the ask is filtered by the session's scope.
*   **The guard:** one compiled file per `[[workspaces]]` entry beside today's (C10).
*   **[lesson-gates.md](lesson-gates.md)**, which lands first: the summary's waiting list is filtered by scope, and `cyber remember` can make a repository rule (C11).
*   **"One workspace per machine"** is printed by `cyber setup` (`cmd/setup.rs`) and written in `docs/site/src/commands.md`; both change.

## Security and privacy

*   **No new data.** Repository keys and folders are already in `session_scopes` and the transcripts.
*   **A repository's rules and drafts stay in that repository.** A rule or a waiting draft learned in a client's repository reaches, and is shown to, only sessions in a folder with that repository's key. The explicit scope decision delivers an unknown scope nowhere. Tests check that a rule or ask keyed to one remote never reaches a session in another, a fork with a different owner included, and that no reader takes a repository rule for a person rule.
*   **The key is what the folder says about itself.** A folder's `origin` remote is in its own `.git/config`, so a downloaded folder can claim `github.com/acme/api` and receive that repository's rules and asks. Workspace memory (notes, session records, note rules, team lessons) is never served this way: a workspace serves only folders under its own path. For repository rules this is accepted, because they are short instructions, redacted on ingest, not notes or transcripts. The ask shows each draft's scope, so the person sees where a rule will reach before keeping it.
*   **Team folders get only their own workspace's evidence** (above).
*   **Removing a workspace deletes nothing** in its folder and keeps its rules in the home.

## Non-functional requirements

*   **Hook time.** Resolving the folder keeps today's one-second limit; comparing it with the entries reads nothing, however many workspaces there are. Reading the rules stays one file.
*   **Nightly time.** For each drafted lesson, the lessons pass reads the head of at most six transcripts, and only those whose session has no stored scope; on the author's home the pass drafts a few lessons a night.
*   **Rollback.** Going back to a 1.0 engine on a format-2 home: delete `format.json` and the `[[workspaces]]` tables, and dismiss or delete repository lessons and note lessons that have a `workspace` field (`cyber lessons dismiss` before the downgrade). The `workspace` key's workspace, its note rules and all person rules work under 1.0 as before. `docs/site/src/troubleshooting.md` gives these steps. No automatic downgrade is built.

## Risks and mitigations

| Risk | Mitigation |
|---|---|
| A folder claims another repository's remote and gets its rules and asks. | Accepted for repository rules (Security); workspace memory needs the path. |
| A reader treats a repository rule as a person rule. | One scope decision used by every reader; unknown means nowhere; a test per reader. |
| A 1.0 hook or app reads the new shapes. | `format.json` is written before the first table or repository lesson. |
| A 1.0 command-line binary still runs on the home, most likely the scheduled `cyber dream`. | It checks no format, so it could keep a repository lesson as a person rule or add a second `workspace` line. `cyber doctor` widens two checks it has: the one that warns when the dream job runs another binary than this one (`packs/install.rs`) and the `bin-path` check, to say so when that binary is older than the home's format. A second `workspace` key is a load error naming both. |
| Old evidence sessions have no stored scope, or their folder moved. | Resolved from today's disk for this run only, never stored; a draft with no repository waits as a person lesson. |
| A rename splits a repository's evidence. | Two drafts; the person dismisses one ([Non-goals](#non-goals)). |
| An entry isn't canonical (a symlink, a hand edit), so the hook's comparison misses it. | `cyber init` writes canonical paths; `cyber doctor` warns about any that isn't. |
| `cyber init --force` wipes other workspaces. | It now re-initialises only its own workspace and entry; a test. |
| A workspace on a sleeping drive stalls session starts. | Neither loading the config nor comparing entries touches the disk. |

## Alternatives considered

### Keep one workspace per home and copy rules between homes

*   **Pros:** no config change; projects stay isolated.
*   **Cons:** every home re-indexes the same transcripts; a rule never crosses homes unless copied.
*   **Why not:** the split is by folder, but the person and their mistakes cross folders ([the parent's alternative](cyber-1.0.md#keep-one-home-per-project-and-copy-rules-between-homes)).

### Scope by folder path instead of repository

*   **Pros:** no git needed.
*   **Cons:** a worktree or a second clone is another folder, so rules miss the sessions apps like T3 Code start.
*   **Why not:** the parent rejected it ([Scope by folder path](cyber-1.0.md#scope-by-folder-path-or-by-a-marker-file)), and coverage.md's resolver is built on repositories.

### Repository rules written into a note in the repository

*   **Pros:** visible in the repository; travels with it.
*   **Cons:** writes into every repository the person works in, clients' and open-source ones included, and puts private rules into commits.
*   **Why not:** Cyber writes only into workspaces.

### Rewrite the `workspace` key into `[[workspaces]]` (the first draft of this design)

*   **Pros:** one shape for every entry.
*   **Cons:** a 1.0 engine then sees no workspace at all; a config can hold both shapes after an old binary edits it.
*   **Why not:** keeping the old key as the first entry costs nothing and degrades better (C3).

### Re-scope existing note rules on upgrade (the parent's mapping)

*   **Pros:** a note rule in a one-repository workspace would reach clones outside the folder.
*   **Cons:** changes no rule on the author's homes; rewrites lesson files, needing a snapshot, an undo and a trigger; a path test widens a monorepo service's rule.
*   **Why not:** C1.

### Repository rules for served repositories too

*   **Pros:** a repository rule would reach a second clone of a served repository outside the workspace folder.
*   **Cons:** a workspace's team stops seeing new rules in its notes, and team sharing changes silently.
*   **Why not:** C7 keeps today's behaviour where a workspace exists.

### Backfill every old session's scope

*   **Pros:** every session has a stored row.
*   **Cons:** reads the transcripts of about 14,000 sessions on the author's home; stores answers taken from today's disk as if ingest had made them.
*   **Why not:** drafting needs a few rows a night, and an answer from today's disk shouldn't be stored.

## Calls to check

| Call | Chosen | The other answer | Why not the other |
|---|---|---|---|
| C1 | Existing note rules keep their scope. | Map them to repository rules (the parent). | [Alternatives](#re-scope-existing-note-rules-on-upgrade-the-parents-mapping). |
| C2 | No `remotes`: a workspace serves only folders under its path. | `remotes` with a check the folder can't fake. | Nobody needs it yet, and the check doesn't exist. |
| C3 | The `workspace` key stays as the first entry. | Rewrite it into a table. | [Alternatives](#rewrite-the-workspace-key-into-workspaces-the-first-draft-of-this-design). |
| C4 | `format.json` is written before the first table or repository lesson. | Write it at install, on the first run of the new engine. | That would lock out a 1.0 hook on homes that use nothing new. |
| C5 | Nested workspaces: the longest path serves. | Refuse nested workspaces. | A notes folder inside a larger one is a normal layout, and the longer path is the more specific. |
| C6 | Repository rules go before today's list in the budget, so they are cut last; the rest keeps today's order. Amended by [rule-order.md](rule-order.md#the-order) for rules drafted from tool errors. | Repository rules after today's list. | A repository rule is the most specific thing a session can be told; sessions with none are unchanged. |
| C7 | A rule whose evidence one workspace serves is a note rule. | Let the drafter choose repository there too. | [Alternatives](#repository-rules-for-served-repositories-too). |
| C8 | A repository draft with no repository in its evidence waits as a person lesson. | Drop it. | The correction was real; the person decides. |
| C9 | Workspace commands: `--workspace`, else the serving workspace, else the only one, else refuse. | Always require `--workspace` with two or more. | Inside a workspace the answer is never in doubt; the flag is for scripts and other folders. |
| C10 | Guard: `compiled.json` as today, plus one file per table workspace, picked by the tool call's folder alone. | Resolve the repository on every tool call. | A git walk on every call costs time the guard doesn't have; a worktree outside a listed path keeps today's file. |
| C11 | `cyber remember` in a repository no workspace serves makes a repository rule. | A person rule, as lesson-gates has it. | "Use pnpm here" said in a repository is about that repository; `--machine` still makes a person rule. |

## Detailed implementation

Each pull request builds, passes `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked`, and updates the docs it touches. They land in this order, after [lesson-gates.md](lesson-gates.md)'s. **Nothing writes a `[[workspaces]]` table until PR 4**, when the resolver, the scopes and the nightly loop that a second workspace needs are all in place; until then a hand-written table is read into the list and used only by tests. No release is cut between these PRs: 1.1 ships with all of them.

### PR 1: the config list, the format gate and the pick

*   `crates/cyber-core/src/config.rs` (Modify): `Entry { path, from_key }` and `Config.workspaces`, read from the `workspace` key and `[[workspaces]]` tables, with `Config.workspace` unchanged; the duplicate-path error without touching the disk; `add_workspace_entry(home, path, write)` (the key, else a table; `ensure_home_format` first) and the duplicate-id refusal, not yet called by `init`; `HOME_FORMAT` split into the missing-file default (1) and the current format (2); `ensure_home_format` writes `format.json` if missing; `Workspace::load_entry`. Tests: round-trip of both shapes, a config with only tables, the duplicate-path error, `add_workspace_entry` with and without `write`, the format written before the first table, `every_template_key_follows_a_comment_naming_it`.
*   `crates/cyber-core/templates/config.toml` (Modify): a commented `[[workspaces]]` example.
*   `crates/cyber/src/cmd/mod.rs` (Modify): `WorkspacePick`; `load_in`, `load_for_write_in`, `load_recovered_in` and `load_recovered_for_write_in` take it and pick (C9); today's names call them with no flag.
*   The working-in-one-workspace commands (Modify), each flattening `WorkspacePick` and calling the `_in` loaders: `crates/cyber/src/cmd/{brief,context,log,session,revert,review,add,packs,xray,eval,view,accept,guard}.rs`, `cmd/mcp/server.rs`.
*   `crates/cyber/tests/workspaces.rs` (Create): the pick and its refusal for a command of each family, on a config with two hand-written entries.

### PR 2: the resolver, ingest, coverage and the guard

*   `crates/cyber-core/src/scope.rs` (Modify): `resolve`, `from_stored` and `resolve_roots` take the entries and return the serving entry; the folder-or-main-checkout test against each entry as written; longest path (C5); `canonical_workspace` used only by doctor.
*   `crates/cyber-core/src/coverage.rs`, `hooks/all.rs`, `hooks/copies.rs` (Modify): "served" and workspace paths from the list.
*   `crates/cyber-core/src/{ingest,sessions}.rs` (Modify): session records into the serving workspace.
*   `crates/cyber/src/cmd/hook.rs` (Modify): every path resolves against the list and loads the serving entry; the canonicalising step goes.
*   `crates/cyber-core/src/guard.rs`, `guard/check.rs`, `accept.rs` (Modify): `compile_all`; `compiled.json` with its list of table entries; `for_check(home, cwd)`; `compiled_path(home, Option<&str>)`. Its readers `crates/cyber/src/cmd/guard.rs`, `lessons/route.rs`, `doctor/security.rs` and `lessons.rs` (Modify) call them.
*   Tests: nested workspaces, worktrees, an entry whose folder is missing, a guard check under a table workspace, in a worktree outside it and with one workspace (the file unchanged).

### PR 3: repository rules, the scope decision, and the ask by scope

*   `crates/cyber-core/src/lessons.rs` (Modify): `Scope::Repository`; the `repository` and `workspace` fields; the scope decision; saving a repository lesson calls `ensure_home_format` first; `keep_rule_by` keeps `repository`; note lessons without `workspace` belong to the `workspace` key's entry; the scope in the ask's text.
*   `crates/cyber-core/src/lessons/rules_cache.rs` (Modify): the explicit scope on `Rule` and `Candidate` in place of `machine`; rules and asks for a resolved session; repository rules first in the budget (C6).
*   `crates/cyber-core/src/context.rs`, `context/topic.rs`, `eval/remember.rs`, `onboard/preview.rs`, `fleet/marks.rs` (Modify): the scope decision; fleet marks offer person rules only.
*   `crates/cyber/src/cmd/hook.rs` (Modify): `machine_rules` becomes the rules for the resolved session; the ask added to the unserved start paths, filtered.
*   `crates/cyber/src/cmd/{context,lessons}.rs`, `cmd/mcp/server.rs` (Modify): the scope decision.
*   `crates/cyber-core/src/changes.rs`, `crates/cyber/src/cmd/remember.rs`, `crates/cyber-core/src/lessons/draft.rs` (Modify, created by lesson-gates): the summary's waiting list by scope; `remember`'s repository scope (C11).
*   `app/cyber-app/src/{data,actions}.rs` (Modify): keeping uses the scope decision, so a repository lesson is never kept into a note or offered to the fleet.
*   Tests updated for the removed `machine` flag: `lessons/tests.rs`, `lessons/rules_cache/tests.rs`, `onboard/deliver_tests.rs`, `fleet/managed/entry_tests.rs`.
*   `crates/cyber/tests/one_memory.rs` (Create): Goal 1's test; a reader-by-reader test that a repository rule is never a person rule; an ask in one repository never shows another's draft; the budget order (C6).

### PR 4: drafting by scope, the nightly loop, and a second workspace

*   `crates/cyber-core/src/lessons/route.rs` (Modify): `session_repo`; `evidence_repo` rebuilt on it.
*   `crates/cyber-core/src/lessons/draft.rs` (Modify): C7's scope order, the person-or-repository prompt, no forced `machine`, C8; batches by serving workspace.
*   `crates/cyber-core/src/lessons.rs`, `lessons/groups.rs`, `lessons/team.rs` (Modify): `scan_with` takes the list; splitting a group by repository, as defined above; per-workspace `lessons = false` and `min_cyber_version`; team matching and `write_seen` only for a group one workspace serves; `auto_keep`'s two-repository limit. Its callers `crates/cyber/src/cmd/lessons.rs` and `eval/remember.rs` (Modify) pass the list.
*   `crates/cyber-core/src/dream/mod.rs`, `crates/cyber/src/cmd/dream.rs` (Modify): the loop over workspaces and one lessons pass; the no-workspace path.
*   `crates/cyber/src/cmd/schedule.rs` (Modify): the dream job without a workspace.
*   `crates/cyber-core/src/onboard/drafting.rs` (Modify): the same scope order in first-run drafts.
*   `crates/cyber/src/cmd/{init,setup,start}.rs`, `cmd/onboard/{steps,terminal}.rs` (Modify): adding a workspace through `add_workspace_entry`; `init --force` touches only its own entry and folder; `setup` loses "one workspace per machine"; `settings` and `stats` read the list.
*   Tests: Goal 2's and Goal 3's tests; `crates/cyber/tests/one_memory.rs` gains Goal 4's, which checks that a 1.0-shaped home, after a day of sessions and a nightly pass, has no `format.json`, no table, no lesson with `scope: repository` or a `workspace` field, and no `compiled-<key>.json`; a split across two repositories; evidence with no repository; a team folder never written from another workspace's evidence; `cyber schedule` with no workspace; `init` adding a second workspace and `--force`.

### PR 5: doctor

*   `crates/cyber-core/src/doctor.rs` (Modify): the workspace list, how to remove an entry, the home's format, non-canonical entries, two entries reaching one folder, two workspaces with one id.
*   `crates/cyber-core/src/doctor/security.rs`, `packs/install.rs` (Modify): the `bin-path` check and the dream-job check run that binary's `--version` with a two-second timeout and warn when it is older than 1.1.0, the first engine that knows format 2, or doesn't answer.
*   Tests: each new warning, and none on a 1.0-shaped home.

### PR 6: the app

*   `app/cyber-app/src/{home,settings_view,shell,sheet}.rs` (Modify): workspaces in Home and Settings, scope labels in Memory, the no-workspace copy; app screen tests and renders as desktop.md requires.

### Docs, in the pull request that changes each

*   `docs/site/src/architecture.md`, `configuration.md`, `commands.md`, `scheduling.md`, `concepts.md`, `troubleshooting.md` (the downgrade steps), `README.md` (Modify).
*   `docs/designs/cyber-1.0.md` (Modify): One memory and Stage 3, per the departures above; the config key table's `[[workspaces]]` row without `remotes`.
*   `docs/designs/coverage.md`, `rules-cache.md` (Modify): a pointer to this design where it changes them.
*   `docs/designs/README.md` (Modify): list this design.
*   `ROADMAP.md`, `CHANGELOG.md` (Modify): the 1.1 entry.
