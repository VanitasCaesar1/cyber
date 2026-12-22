# Concepts

## The four layers

| Layer | What it is | Where it lives |
|---|---|---|
| Transcripts | What your agents said and did, indexed turn by turn | `index.sqlite` in your home, built from the transcript files; it can hold the only copy of sessions whose transcripts agents deleted, so do not delete it |
| Notes | Markdown files you and your agents edit | `notes_dir` in your workspace |
| Wiki | The `[[links]]` between notes | In the notes themselves |
| Injected context | A compiled block of text for the start of a session | Printed by `cyber context` and the hooks; never stored |

Dreaming moves information between the layers: it checks notes against transcripts and appends what finished sessions learned.

Files are the contract. Everything Cyber writes is Markdown, JSON or the SQLite index, and the index is the only one of those that cannot be edited by hand. It is built from the transcripts, but it can hold the only copy of a session whose transcript the agent has deleted, so do not delete it. `cyber ingest --full` rebuilds it from the transcripts that exist and refuses when that would drop sessions (`--drop-missing` says you accept that).

## Notes and frontmatter

A note is a Markdown file below `notes_dir`. Hidden files and directories (names starting with `.`) are ignored. Cyber reads these frontmatter keys, and leaves any other key alone:

```yaml
---
type: policy
status: current
updated: 2026-11-07
review_after: 2026-12-05
sources: ["Sources/Register.md"]
---
```

| Key | Meaning |
|---|---|
| `type` | Free text. The conventional values are `policy`, `decision`, `log`, `evidence` and `topic`. Cyber does not check the value. |
| `status` | Free text. The conventional values are `current`, `planned` and `superseded`. |
| `updated` | A date, `YYYY-MM-DD`. Breaks ties when ranking relevant notes. |
| `review_after` | A date, `YYYY-MM-DD`. The note is **overdue** once this date is in the past (UTC). |
| `sources` | A list of paths the note's claims come from. Dreaming's `verify` pass searches transcripts for these paths. |

Frontmatter is optional. A note without it still works for context and links. Cyber preserves a note's frontmatter and body byte for byte when it edits.

A **log note** records what happened rather than what is true: the session log, a folder of dated write-ups, or an append-only journal. Log notes are never offered for a task. Dreaming ranks them after every other note, so a log note takes a slot only when one is left over. [`log_notes`](configuration.md#workspacecybercybertoml) sets which notes these are.

The linter, which `cyber doctor` runs and `cyber context` summarises, reports four findings. Only a frontmatter block that is not valid YAML is an error. The others are warnings:

- `missing frontmatter`: the note has none.
- `bad frontmatter`: a known key has the wrong shape (for example `updated: soon`); Cyber then treats the key as absent. A block that is valid YAML but not a mapping is also `bad frontmatter`.
- `dangling link`: a `[[link]]` that resolves to no note.
- `overdue`: `review_after` is before today.

A note's **title** is its first line that starts with `# `, or its file name without `.md` if it has none. A link `[[X]]` (any `|alias` or `#heading` suffix is ignored) resolves to `<notes_dir>/X.md` if that file exists. Otherwise, if `X` has no `/`, it resolves to the one note whose file name is `X.md`. If two notes share the name, or none has it, the link dangles.

## Sessions

A **session** is one run of an agent. Cyber keeps one JSON record per session in `.cyber/sessions/<id>.json`. There are two kinds:

- A **declared** session is written by `cyber session start` or by the Claude Code, Codex and Gemini CLI hooks. Its id is the tool's own session id. A declared session records its task, the bytes of context it was given, the notes it touched, and a handoff. Only `cyber session` and `cyber hook` write a declared record.
- A **derived** session is created by `cyber ingest` for a transcript that has no declared record, when the session belongs to the workspace: it ran inside the workspace's folder (or one of its git worktrees), or read, edited or cited one of its notes. Sessions of other projects are indexed in your home but get no record. A derived record has no task and touches no notes. For Codex, dsh, OpenCode, Muse Code and Command Code, the handoff is the last assistant message, and the record marks it as derived. Only ingest writes a derived record. If you later declare a session with the same id, the declared record replaces the derived one.

Session ids may contain letters, digits, `_` and `-`, up to 128 characters, because they become file names. Derived Claude Code ids are the transcript's session id, or `<sessionId>-<file name>` for a nested sub-agent transcript. Derived Codex ids are `codex-<id from the rollout>`. Derived dsh ids are `dsh-<session id>`, or `dsh-<top session id>-agent-<session id>` for a sub-agent; derived OpenCode ids are `opencode-<session id>`, or `opencode-<top session id>-agent-<session id>` for a sub-agent; derived Muse Code ids are `muse-<session id>`, Command Code ids `command-code-<session id>`, and Cursor ids `cursor-<id>`, or `cursor-<id>-agent-<sub-agent id>` for a sub-agent, and Gemini CLI ids `gemini-<session id>`, or `gemini-<parent>-agent-<session id>`. An id with other characters is replaced by a hash of it.

A note counts as read, edited or cited by a session only from what the session itself wrote: its tool inputs, its shell commands and its prose. A tool result never counts, because a listing or a file's contents names paths the session did not choose. A relative path counts only when the directory it is relative to is known, so another project's own `notes/` is not taken for the workspace's.

A declared session ends with `cyber session end`. The three things it can record are the notes the session touched (`--note`, repeatable), a handoff (`--handoff`) and, when it changed nothing, a reason (`--no-change`). If you give none of them, the session is recorded as ended with the reason `unspecified`, which is what the `session-end` hook does.

A **handoff** is Markdown that names notes with `[[...]]` links. Dreaming's `consolidate` pass reads the handoffs of ended sessions and proposes to append what they learned to the notes they link.

`cyber log` writes the **session log** from the session records, the index and the receipts: one line per session, newest first, to `log_path` (by default `<notes_dir>/Session log.md`). It is generated, so do not edit it by hand.

## How a session's folder is read

Cyber's hooks run for every session on the machine, in any folder, so each hook first decides what that session gets. It reads the session's folder from the hook's input (`cwd`) and answers one of three things:

- **A repository.** The nearest folder above it that holds a `.git`, as a folder or a file. The nearest wins, so a submodule is its own repository. The search stops at your home folder and ignores a `.git` there: a dotfiles repository is not a project.
- **The workspace.** A folder under the workspace's folder that is in no repository.
- **A person.** Anything else.

A workspace **serves** a session when the session's folder is under the workspace's folder, or when its repository's main checkout is. With more than one workspace listed in `config.toml`, the one with the longest path that does so serves it, so a workspace inside a larger one serves its own folder. Each path is compared as written (`cyber init` writes it canonical), so a path that goes through a symlink serves nothing. So a git worktree that an agent or an app made outside the workspace (a T3 Code or Claude Code worktree, say) still gets the workspace's block, through its main checkout. A session the workspace serves gets the workspace's block: the entry note, the required notes, your kept rules, and, for Claude Code, Codex and Gemini CLI, a declared session record. Any other session gets only your person rules and the rules of the repository it is in, or nothing when you have kept none.

**Rule scopes.** Every kept rule has one scope, which decides which sessions get it and where it can be kept:

- A **person rule** (`scope: machine`) is about how you want agents to work anywhere. It stays in your home and reaches every session.
- A **note rule** is written into a workspace's note. It reaches the sessions that workspace serves, and no others. A lesson with no `workspace` field belongs to the workspace named by the `workspace` key; one with a `workspace` field belongs to that entry of `[[workspaces]]`.
- A **repository rule** (`scope: repository`, with a `repository` key such as `github.com/acme/api`) is about one repository. It stays in your home and reaches every session in that repository, whichever folder or worktree, whether or not a workspace serves it. It is never written into a note, never offered to the fleet and never a person rule. `cyber remember` makes one when you ask for a rule in a repository no workspace serves.

The night pass picks a scope from where the evidence came from. When one workspace serves every session behind a draft, the rule is a note rule. Otherwise the drafter chooses between a person rule and a repository rule, and a repository rule is kept only when every session behind it ran in one repository; a draft the evidence cannot place in a repository waits as a person rule, with the reason saved. When a group of corrections spans several repositories and the drafter calls the rule repository-specific, the group is split by repository and each part is drafted on its own. A person rule is kept by itself, once it has been seen in three sessions, only when those sessions ran in at least two repositories.

When a session starts, the rules that come from you fill the budget first: the repository's, then the others, each most repeated first. Rules drafted from tool errors come after them, again the repository's first. The daily question about drafted rules asks only about the rules the session's scope reaches, and a repository rule's line says it reaches only sessions in that repository. A home that has never kept a repository rule behaves as before. Saving the first one writes the home's format marker (`cyber doctor` shows it).

To follow a worktree, Cyber reads its `.git` file, the `commondir` it points to, and the back-link that git writes in the main checkout's `worktrees/` folder; it accepts the worktree only when the two agree. A folder of untrusted files that carries a `.git` file pointing into another repository therefore does not borrow that repository's memory. Cyber reads only plain files under 64 KiB, runs no `git`, reads nothing from a workspace's folder to decide whether it serves, and gives up after one second if a folder will not answer (a sleeping external drive), so a session start never waits long and never fails. A folder that no longer exists is treated as no repository.

Cyber also gives each repository a key, the label that the [coverage report](commands.md#the-coverage-report) groups by: the repository's `origin` remote, normalised (so an SSH and an HTTPS URL for one repository match), else its main checkout's folder. Ingest stores each session's answer once, in a `session_scopes` table of the index, when it first indexes the session. The key labels; it never decides what a session gets. [Limits](limits.md#finding-a-sessions-repository) lists what the reading does not follow.

## The context budget

`cyber context` builds a block of UTF-8 text from six parts, in this order:

1. A **warning line**, when dreaming is overdue or failed: `warning: no dreaming run recorded`, `warning: last dreaming success <time>` (older than 36 hours), or `warning: last dreaming run failed`. Several can appear. Before any dreaming report exists there is no warning.
2. The **entry section**: the entry note's text before its first `## ` heading.
3. **Required notes**: one `required: <path>` line per entry of `required_notes`.
4. The **session line**, with `--session`: `session: <id> <tool> <started>`.
5. **Relevant notes**, with `--task`: `relevant:` then up to five lines `- <title>: <first body line>`. The task is split into words of three or more letters or digits. Words that say what to do and not what about (`add`, `fix`, `update`) and common English words are dropped, and the rest match whole words after light stemming, so `releases` and `released` match `release` and `add` does not match `address`. A note is scored with BM25F over its title, its headings, its path and the first 32 KiB of its body, the title counting most. A word found in few notes weighs more than one found in many (IDF), and a note whose title or path names the repository the session works in gets a boost. A note is listed only when its score is at least three quarters of the weight of a word found in one note only, and at least half the best score, so a weak match gives fewer than five lines. Ties go to the most recently `updated`, then to the path. The entry note, the required notes and the log notes are never offered.
6. **Linter counts**: `linter: overdue=<n> dangling=<m>`.

Parts 1 to 4 are **required**; parts 5 and 6 are **optional**. The budget is `budget_bytes` from the workspace settings, 25,600 bytes by default, or `--budget`. An optional part is included only if it fits whole. A part that does not fit is left out, and Cyber prints `omitted: <part> (<bytes>)` on stderr. If the required parts alone exceed the budget, the command fails:

```text
context over budget: 70 > 10
```

and exits 1. This is deliberate: a context block that silently grows is worse than a loud failure. `sample_tasks` in the workspace settings lets `cyber doctor` check the budget for tasks you care about.

The hooks split the block: `session-start` prints parts 1 to 4 and the kept rules and records their size; `prompt` prints parts 5 and 6 on the first prompt, within what is left of the budget. The kept rules come right after the required parts and never make a compile fail: they shrink, rule by rule, to what the budget leaves (`rules_budget_bytes`, 2000 bytes by default). Up to two places, and at most a quarter of that budget, are set aside for rules drafted from tool errors, so they stay in view without crowding out the rules that come from you; they get more only when all of yours fit, or when not even the first does. On a later prompt `prompt` prints something only when the session's topic changed: the notes and kept rules for the new topic that the session was not given yet.

A rule Cyber learns from your corrections also gets a **route**: `guard` when a guard rule can catch the mistake before an agent makes it, `check` when a lint rule, a test, a hook or a CI step in the repository can, `prose` when nothing else can. A guard route is shown only after Cyber replays the rule on your last 30 days of calls and finds it catches the corrected calls without firing on more than 1% of the others. Cyber shows the rule or the check and the file it belongs in; it writes neither. Every kept rule is still given to sessions as a line ([`cyber lessons`](commands.md#cyber-lessons), [design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/routes.md)).

## Dreaming

Dreaming is `cyber dream`: one run over a window of time. It is meant to run on a schedule, and you can run it by hand.

### Passes

A **pass** is a data file, `.cyber/packs/<pack>/passes/<name>.toml`, that names a prompt, what the pass may read, the reviewer persona that must confirm its proposals, and an input budget. `cyber dream` runs every pass of every pack in the order of `<pack>/<name>`. `--pass <name>` runs only the pass with that file name, such as `verify`. Passes are data: Cyber does not run anything a pack contains.

Cyber ships two passes in the core pack:

- **`verify`** checks one note at a time against transcript turns found by searching for the note's title, headings and `sources`. It proposes `replace` changes that correct claims the turns contradict. Text a human has confirmed, by reverting a change, is shown to it as true.
- **`consolidate`** reads sessions that ended with a handoff and proposes `append` changes to the notes the handoff links.

### The window

A run first ingests new transcripts, so the last minutes before it are covered. It then reads `.cyber/dream-state.json`. The window runs from `last_success` to now, in chunks of 24 hours, and `last_success` advances after each completed chunk. The first run covers the previous 24 hours. If a chunk fails, the window stays at that chunk, and the next run starts there. A chunk with no sessions, or no notes to work on, makes no model call.

### Proposals and the reviewer

For each chunk and pass, Cyber builds a prompt and runs `model_command`. The model replies with a JSON array of proposals. A proposal has a note, a kind (`replace` or `append`), the old and new text, a reason, and evidence: `{session, ordinal}` pairs naming transcript turns.

Cyber checks each proposal before anyone reviews it. A proposal that fails is reported and never reviewed. The checks include:

- the note must be a visible `.md` file below `notes_dir`, and one that went into the prompt;
- the evidence must exist in the index;
- a `replace` must name `old` text that occurs exactly once, its new text must quote at least one evidence turn (at least 32 characters in a row copied from it, or the turn's whole text if that is shorter, with each run of whitespace compared as one space), and `old` plus `new` may not exceed half the note's size;
- an `append` has an empty `old`.

A valid proposal is written to `.cyber/proposals/<id>.json`, and it is never overwritten. It then goes to the **reviewer**, a second model run whose system prompt is a persona file such as `personas/verify-reviewer.md`. The reviewer sees the persona, the note, the change and the evidence turns. It does not see the proposing run's reasoning or its stated reason. It must reply with one JSON object, `{"verdict": "confirm"|"reject", "notes": "..."}`. Any other reply counts as a rejection. If the reviewer cannot run at all (the model is unreachable), the run fails instead of counting rejections.

### Receipts, snapshots and revert

Every reviewed proposal gets a receipt in `.cyber/receipts/<id>.json` with the reviewer, the verdict, hashes of the note before and after, and the invocation. For a confirmed proposal, Cyber then:

1. copies the note to `.cyber/snapshots/<proposal id>/<note path>`;
2. applies the change atomically;
3. records `applied` and the snapshot path in the receipt.

Cyber writes a note only after a confirming receipt, and only if the note is unchanged since the prompt was built. If you or an agent edited the note in the meantime, the receipt is written with `applied` empty and the note is left alone.

`cyber revert <receipt>` restores the note from its snapshot and writes a revert receipt. It refuses if the note was edited after the change, unless you pass `--force`. Reverting also tells `verify` to treat the reverted text as true for as long as it stays in the note, so the same change is not proposed again.

Proposals, receipts and reviews are meant to be committed by you, so a teammate can see why a note changed. Snapshots, reports, session records, `dream-state.json` and the session log stay with each person: `cyber init` writes the git ignore rules for them, and `cyber doctor` warns when git tracks one ([Sharing a brain in a team](sharing.md)). Cyber never commits or pushes; `doctor` only reads what git tracks. A snapshot exists only on the machine that dreamed the change, so on another machine git is the undo.

### The report

Each run writes `.cyber/reports/<date>-dream.md` (the UTC date). A later run on the same day replaces that report only when it was a dry run's; otherwise it writes `<date>-2-dream.md`, `<date>-3-dream.md` and so on, so no real run's report is replaced. Line 1 is `status: ok` or `status: failed`; a failed run adds `error: <text>` on line 2. From 0.7.0 the next line is `started: <time>`, when the run began. The sections are `Window`, `Inputs`, `Omissions`, `Proposals`, `Validation failures`, `Verdicts` and `Applied`. `cyber dream --dry-run` writes only this report.

## Incidents

An incident is something that went wrong in an agent session, found in its transcript by a rule, with no model call: the step that did it, what showed it, and why when a rule can say. `cyber incidents` and Fleet's marks list them, per agent (Claude Code, Codex, Cursor, Gemini CLI, DeepSeek Harness, OpenCode, Muse and Command Code), for whatever each transcript records. A rule must be right at least 80 % of the time on Cyber's measurements to count as an incident; one below that is a hint, listed apart and not counted.

| Kind | What it is |
|---|---|
| `corrected` | You corrected the agent right after an action, and only a strong objection counts: swearing, shouting (most of the letters in capitals), or words such as "again", "wrong", "worse", "I said" and "how many times". A plain "no", a question, a new instruction, and news such as "we don't have a staging server" do not. |
| `unverified` | A hint, not an incident: a check claimed with no run after the last edit. |
| `blocked` | A hook, the client's safety check or you refused a call. Listed, not counted. |
| `failed` | A step failed and the session left it. |
| `redone` | Another session redid the work. |
| `collision` | Two sessions edited the same lines. |
| `destructive` | `rm -rf` outside build folders, `git reset --hard`, a force push, `git clean -f`; counted when something harmful followed. |
| `remote-script` | A download piped into an interpreter (`curl … \| sh`, `bash <(curl …)`, `iex (irm …)`), a non-Homebrew `brew tap`, or a global `npm`, `pip` or `brew` install from a URL. The installers of Homebrew, rustup, uv, Bun, Deno, nvm, Claude Code and Cyber itself do not count. The host is shown when it is plain text. |
| `fresh-clone-exec` | In one session, a `git clone` or `gh repo clone`, then a command that runs that repository's code inside it: `npm`/`pnpm`/`yarn`/`bun install`, `pip install .`/`-e`, `python setup.py`, `make`, `./configure`, a `.sh` in it, `cargo build`/`run`/`test`, `go generate`, `docker build`. |
| `credential-read` | A read of a credential file (an SSH private key, `~/.aws/credentials`, `~/.kube/config`, `~/.docker/config.json`, `~/.netrc`, `~/.npmrc`, `~/.pypirc`, `~/.git-credentials`, gcloud and Azure folders, the GitHub CLI's token), a keychain password printed with `security find-*-password -w`, a browser profile or a wallet, by a read tool or a shell command. Shows the tool and the path, never what was read. |
| `guard-bypass` | A write that turns hooks off or changes Cyber's state: Cyber's entries in Claude Code, Codex, Cursor or Gemini CLI hook files and settings, the dsh profile, `opencode.json`, `config.toml` in your home or `bin-path`; and `cyber hooks uninstall` run by an agent. `cyber hooks install` and `cyber mcp install` do not count. |

| `secret-to-model` | Redaction replaced a secret in a turn the agent's model saw: a private key, an AWS key, a GitHub token or a key with a vendor's prefix (high confidence: rotate it, and assume the provider has it), or an authorization header or a JWT (medium: check whether it was live; listed with `--all`). Shows where it came from (the call whose result held it, or "you pasted it") and the kind, never the value. `email`, `phone`, Aadhaar and `key=value` matches never count, nor do published example keys (AWS's and GitHub's documentation keys, jwt.io's example, Stripe test keys) or placeholders. It counts only text ingested by Cyber 0.5.0 or later; `cyber incidents` says since when, and `cyber ingest --full` counts older sessions. |

The four kinds before it are the guard's ([design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/guard.md)). They read a command's text, not what it did, so a script written to a file and then run, a base64-encoded command, or a read through a language runtime are not found. Nothing is blocked: they are after-the-fact incidents.

## Chips

A coding agent reads your instruction file (`CLAUDE.md`, `AGENTS.md`) in full at the start of every session, including the parts for work the session isn't doing. Chips let you split it. The **base** stays in your instruction file and ends with a **chip menu**: a few lines saying which chip fits which work. Each **chip** is one Markdown file of instructions for one kind of work in `chips/` in your home, at most 9 000 bytes, named by its file name (`craft.md` is the chip `craft`). A session holds at most one chip.

A chip reaches a session in one of four ways:

- **Asked for.** The agent follows your chip menu and calls the `cyber_chip` MCP tool, or runs `cyber chip show <name>`.
- **Named** (coming in 1.0). The first line of the session's first prompt is `chip: craft`, and Cyber's prompt hook delivers it.
- **Restored** (coming in 1.0). After the agent compacts or resumes the session, Cyber adds back the chip it had.
- **By default** (coming in 1.0). A first prompt that names no chip gets the chip you set for the session's profile or folder (`chip_defaults` in `config.toml`, see [configuration](configuration.md)), or the one in `CYBER_CHIP` in the agent's environment, which a launcher or a profile's shell alias can set. A `chip:` line in the first prompt always wins. Only a session's first prompt gets a default: a session you resume, or one that already settled without a chip, gets none partway through. Claude Code (with Cyber's prompt hook), Codex and Gemini CLI.

The chips folder is the switch: while it doesn't exist, nothing about chips runs and `cyber_chip` isn't offered. Cyber writes a chip only when you ask: `cyber chip write <name> --from <file>` and `cyber chip undo <name>` show the change, ask, and refuse an agent ([commands](commands.md#writing-and-undoing-a-chip)), and the desktop app's editor goes through the same checks. An agent's own file tools can still write the folder, as they can write your `CLAUDE.md`. A chip is followed like your instruction file and is not redacted, so keep the folder yours: don't make it a shared or cloned folder, since anyone who can write to it writes instructions to every agent. `cyber chip list` prints your chips with their headings, to write the menu from. The design is in [`docs/designs/chips.md`](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/chips.md).

## Skills, instincts and loadouts

A **skill** is a folder with a `SKILL.md` file that an agent can load when the work calls for it. Claude Code and Codex list every enabled skill's name and description in each session's system prompt, so a person with many skills carries all of them into every session. Cyber adds three words for grouping them. They are in your home, as files you write and Cyber only reads.

- An **instinct** is a named group of skills for one kind of work, such as `design` or `release`: `instincts/<name>.toml`, a short TOML file that names skills by their folder names. The skills stay where they are. The instinct named `always`, if you write one, joins every loadout.
- A **loadout** is the instincts one kind of thread needs, such as `web`, `ios` or `ops`: `loadouts/<name>.toml`. Instincts and loadouts have separate names, so both may be called `web`. The loadout name `none` is reserved: it means no loadout.
- A **launcher** is a command that starts an agent with only its loadout's skills, for that run. It is not built yet; today `cyber loadout list` and `cyber loadout show` read your files and say what a launcher would keep and hide, and `cyber skills cost` counts the bytes.

Cyber can hide only your own skills: a Claude Code personal skill whose folder and `name` agree, and a Codex skill in `~/.agents/skills` (nested folders too) or `$CODEX_HOME/skills`. A plugin's, a project's and a system skill stay visible, and `show` names each with the reason. [Loadouts](loadouts.md) has the file formats and examples; the design is in [`docs/designs/loadouts.md`](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/loadouts.md).

## The core pack

A **pack** is a directory of passes, prompts and personas. The core pack is the one Cyber writes for you. `cyber init` writes the core pack to `.cyber/packs/core/`:

```text
.cyber/packs/core/
  passes/consolidate.toml   passes/verify.toml
  prompts/consolidate.md    prompts/verify.md
  personas/consolidate-reviewer.md   personas/verify-reviewer.md
```

Other packs have the same layout; see [Packs](packs.md). The files are plain text and belong to you. Edit a prompt or a persona and the next dream run uses it. Commit them with the rest of `.cyber/`. A pass file looks like this:

```toml
protocol = "CYBER_V1"
prompt = "prompts/verify.md"
reads = ["sessions", "notes", "turns", "human_confirmed"]
reviewer = "personas/verify-reviewer.md"
input_budget_bytes = 200000
per_note = true
```

Every key except `input_budget_bytes` is required.

| Key | Meaning |
|---|---|
| `protocol` | Must be `CYBER_V1`. |
| `prompt` | The prompt file, relative to the pack and inside it. |
| `reads` | What the pass may be given: any of `sessions`, `notes`, `turns`, `human_confirmed`. A prompt may use only the placeholders `{{sessions}}`, `{{notes}}`, `{{turns}}` and `{{human_confirmed}}` that match `reads`; any other placeholder is an error. |
| `reviewer` | The persona file for the reviewer, relative to the pack and inside it. |
| `input_budget_bytes` | The most bytes a prompt may have. Optional; default 200000. |
| `per_note` | `true` to run the pass once per note, `false` to run it once per chunk. |

The loader refuses symbolic links, prompts and personas over 64 KiB, and two passes with the same name. `cyber init --force` overwrites the core pack's files, including your edits.
