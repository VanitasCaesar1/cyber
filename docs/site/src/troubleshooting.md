# Troubleshooting with cyber doctor

Run `cyber doctor` first when something looks wrong. It prints one row per check. This is a new setup on macOS with notes and a few sessions:

```text
check | status | detail
config | ok | /home/you/.cyber/config.toml; workspace /home/you/work
notes_dir | ok | /home/you/work/notes
linter | warn | 9 notes; 0 errors, 5 warnings (2 missing frontmatter, 0 bad frontmatter, 2 dangling links, 1 overdue)
index | ok | last ingest 2026-11-08T08:37:26.694814Z: 3 files seen, 0 indexed
parse failures | ok | none
unindexed files | ok | 3 transcript files, all indexed
sample tasks | ok | none configured
last report | ok | no dreaming report yet
last success | ok | not set up yet: no dreaming run yet; cyber dream runs one (it calls the model)
receipts | ok | no applied receipt
snapshots | ok | none
proposals | ok | 0 proposals, each with a receipt
launchd | ok | not set up yet: no schedule, so the index updates when you run cyber or cyber ingest; cyber schedule install ingests every 10 minutes and dreams at 03:30
sessions | ok | 1 declared sessions ended in the last 7 days: 0 ended unspecified, 0 of them ran a session-end command, 0 others edited notes their transcripts show, 0 left no trace
session records | ok | 4 records
model | ok | not checked (cyber doctor --model sends one word through claude)
```

Status is `ok`, `warn` or `problem`. `doctor` exits 1 if any row is a `problem`, and 0 otherwise. A `warn` never changes the exit code. A healthy new setup passes: no schedule and no dreaming run yet are `ok` rows whose detail starts `not set up yet:`. If the configuration cannot be loaded, including before setup (`cyber is not set up yet`; run `cyber`), the report is that one `config` row.

`doctor` makes no model call unless you run `cyber doctor --model`, which sends one word through your `model_command` and fills the `model` row with the result. A nightly check should pass `--model`.

## The checks

| Check | Problem when | Warning when |
|---|---|---|
| `config` | `config.toml` or `cyber.toml` fails to load | |
| `notes_dir` | the directory is missing | |
| `linter` | a note has frontmatter that is not valid YAML | any other finding: missing or bad frontmatter, dangling link, overdue note |
| `index` | the index is missing, `ingest-state.json` is missing, or the last ingest is older than three ingest intervals while the ingest job is installed (macOS). Without the job it is `ok` and says the index updates when you run `cyber` or `cyber ingest` | off macOS, an index older than three intervals; the detail names `cyber schedule` |
| `parse failures` | | a transcript did not parse; it is named |
| `unindexed files` | | transcript files exist that the index does not hold: new since the last ingest, or sharing a session id with another file |
| `sample tasks` | a task in `sample_tasks` needs more than `budget_bytes` | |
| `last report` | the newest dreaming report starts with `status: failed`, for any reason but a usage limit | the run stopped at the model's usage limit; the detail gives the reset time when the message names one, and the next run tries again |
| `last success` | no success is recorded once a report exists, or `last_success` is older than 50 hours while the dream job is installed (a night missed) | `last_success` is older than 26 hours while the dream job is installed (last night's pass has not succeeded), or older than 36 hours without it. No dreaming run yet, or only dry runs, is `ok` (`not set up yet:`) |
| `receipts` | a dreamed note matches neither hash of its newest applied receipt, within 24 hours of the change | the same mismatch found later than 24 hours after the change |
| `snapshots` | a snapshot directory has no receipt (reports its total size) | |
| `proposals` | | a proposal has no receipt, meaning its review failed |
| `launchd` | launchd could not start an installed job (`launchctl print` says `job state = spawn failed`, or names a `last exit reason` such as `OS_REASON_CODESIGNING`), or its last run exited with a nonzero code (a job launchd has not loaded, or loaded from another file, is not judged) | one job file is missing from `~/Library/LaunchAgents` (macOS only), or an installed job file was written by an older Cyber and lacks background priority (run `cyber schedule install` once). Neither installed is `ok` (`not set up yet:`) |
| `sessions` | | more than half of the declared sessions that ended in the last 7 days left no trace: they ended `unspecified` (no notes, handoff or reason given to Cyber) and their transcripts show neither a note edit nor a session-end command run in a shell (such as your own tool's `session-end`) |
| `session records` | | a record cannot be read, an indexed session has no record (the detail names `cyber ingest --full`), or a derived record has no indexed session |
| `workspaces` | | Never: with more than one workspace it lists them and says how to remove one |
| `workspace path` | | an entry in `config.toml` is a path that resolves to another, for example through a symlink |
| `workspace overlap` | | two entries reach one folder |
| `workspace id` | | two workspaces share one `workspace_id` |
| `workspace folder` | | an entry's folder is missing, for example a drive that is not mounted |
| `home format` | `format.json` is newer than this Cyber knows | |
| `bin-path` | | `bin-path` is missing or names no file, or, in a home of format 2, names a Cyber older than 1.1.0 or one that does not answer `--version` within two seconds |
| `dream job engine` | | in a home of format 2, the nightly job runs another Cyber than this one, older than 1.1.0 or not answering `--version` within two seconds (macOS) |
| `model` | | `model_command` is empty, its program is not on `PATH` (then it is not run), or, with `--model`, the run failed. Without `--model` the row is `ok` and says `not checked` |

## Common problems

**`launchd | problem`.** launchd could not start a job, or its last run failed. The detail names the job and the fix. A job launchd refused (often `OS_REASON_CODESIGNING`, after its binary was replaced by `cargo install` or a build) needs reloading: `launchctl bootout gui/$UID/<label>`, then `launchctl bootstrap gui/$UID ~/Library/LaunchAgents/<label>.plist`, or `cyber schedule install`. A run that exited with an error leaves its reason in `logs/<label>.log` in your home.

**`launchd | warn`.** One of the two job files is missing. On a Mac, run `cyber schedule install`. On another system this check does not apply; `cyber schedule install` prints cron and systemd lines instead, see [Scheduling](scheduling.md).

**`index | problem`: `no index; run cyber ingest`, or a stale index.** Run `cyber ingest`. If scheduled ingests stopped, look at `logs/dev.cyber.ingest.log` in your home. On a Mac with the workspace or transcripts on an external volume, a launchd job may be waiting on the "removable volume" prompt; see [Scheduling](scheduling.md#the-removable-volume-prompt).

**`index` fails with a message about the index format.** The index is of a format Cyber cannot read. Use the Cyber version that wrote it, or run `cyber ingest --full`, which rebuilds the index from the transcripts on disk. It refuses, and changes nothing, when the index holds sessions whose transcripts are gone; it says how many, and `--drop-missing` rebuilds anyway and loses them.

**After `cyber home merge`: what to do with the old home.** The merge reads the old home and never changes it, and it keeps working: its scheduled jobs still write to it, and a project's `.claude/settings.local.json` or `.claude/settings.json` that starts its hook command with `CYBER_HOME=<old home>` still serves that project from it. The merge lists both when it finishes (`cyber home merge <old home> --dry-run` lists them again): stop each job with the `launchctl bootout` command it prints, run `cyber schedule install` for the merged home if the old home held the only schedule, and delete the pinned hook line so the project's sessions read the merged home. Delete the old home itself only when you are satisfied; a session that exists only in it, such as one under a folder the target excludes, is kept there. The merge's saved copy stays in `home-merge/` in your home until you delete it.

**To undo a merge.** `cyber home merge --undo` puts the home back as it was before the latest merge (see [`cyber home`](commands.md#undoing)). It refuses and names the lesson or file that changed since, such as a copied lesson you kept in the meantime; look at the list, and run it with `--force` only if you are willing to lose those changes. It works after a merge that stopped partway too. It leaves `format.json` and the kept log's appended lines in place. A copy that is missing or damaged in `home-merge/<merge-id>/files/` stops it, with nothing changed; put the file back by hand from your own copy of the home. `cyber doctor`'s `merge copies` row lists the copies and their sizes. Once you are sure you will not undo a merge, delete its folder in `home-merge/` to free the space: an undo needs the folder of the latest merge not yet undone, and nothing else reads them.

**`sessions | problem`.** Agents are ending sessions without notes, a handoff or a reason. The `session-end` hook alone always records `unspecified`. Ask agents to run `cyber session end --handoff <file>` or `--no-change <reason>` before they finish, in your own instruction files.

**`last report | problem` or `last success | problem`.** The nightly dreaming run failed or has not run. Read the newest `.cyber/reports/<date>-dream.md`: its second line is the error. `cyber context` also prints a `warning:` line at the top of every context block when dreaming is overdue or failed, so agents see it too. A failed run leaves the window at the failed day, so the next run retries it. Fix the cause, often a model that is signed out or rate-limited, and run `cyber dream`. See `logs/dev.cyber.dream.log` in your home for scheduled runs.

**`model | warn`.** Cyber could not get a reply from `model_command`. The row, like a failed `cyber dream`, shows the model's own message, for example `Not logged in · Please run /login`. When the program is not on `PATH` it says so and names `cyber config set model_command '<JSON array>' --yes`. A common cause is that `claude` is not signed in for the profile Cyber runs under; set `CLAUDE_CONFIG_DIR` and re-run `cyber schedule install`. Run `cyber doctor --model` to check again.

**`receipts | problem`.** A note that dreaming changed less than 24 hours ago matches neither its text before the change nor its text after. Someone edited it right after. Look at the note, and at the receipt named in `.cyber/receipts/`. If the change is wrong, `cyber revert <receipt> --force`.

**`snapshots | problem`.** A snapshot directory exists without a receipt, which happens if Cyber stopped between copying the snapshot and writing the receipt. Look in `.cyber/snapshots/` and check the note it names.

**`workspace path | warn`.** An entry in `config.toml` names a folder through a link or another spelling. A hook compares the session's folder with each entry as written, with no disk access, so such an entry serves no session. The row gives the path to write instead; edit the line or table in `config.toml` by hand.

**`workspace overlap | warn`.** Two entries reach one folder, for example one of them through a symlink. Keep one and delete the other's line or table in `config.toml`.

**`workspace id | warn`.** Two workspaces, usually two clones of one notes repository, share a `workspace_id`, so a note rule's workspace is ambiguous. Give one of them a new `workspace_id` in its `.cyber/cyber.toml`.

**`workspace folder | warn`.** An entry's folder is not there, for example on a drive that is not mounted. No session is served from it until it is back. To stop listing a workspace, delete its `workspace` line or its `[[workspaces]]` table in `config.toml` by hand. Nothing in the workspace is deleted, and its rules stay in your home: they reach no session until the entry is listed again.

**`bin-path | warn` or `dream job engine | warn`: older than 1.1.0.** A home of format 2 (it has a `format.json` saying so) holds shapes a Cyber older than 1.1.0 misreads: a command-line 1.0 binary checks no format, so the nightly `cyber dream` it runs could keep one repository's rule as a rule for every session. Install a newer Cyber, then run `cyber start` (it rewrites `bin-path`) and `cyber schedule install` (it points the nightly job at the binary that runs it). A Cyber that does not answer `--version` within two seconds is treated the same way.

**`home format | problem`.** `format.json` in your home names a format newer than this Cyber reads, so its hooks and the app stop on the home rather than guess. Update Cyber.

**Going back to Cyber 1.0 after a home reached format 2.** Cyber writes `format.json` (format 2) before it first writes a `[[workspaces]]` table or a lesson for one repository. A 1.0 hook or app stops on it (`engine-too-old`), and a 1.0 command-line binary ignores it. To go back:

1. Dismiss each repository lesson, and each note lesson that has a `workspace` field, with `cyber dismiss <id>` (`cyber lessons` lists them). A 1.0 Cyber would read a repository lesson with an unknown scope and keep it as a rule for every session.
2. Delete the `[[workspaces]]` tables from `config.toml`. The `workspace` key is the first workspace and keeps working under 1.0; the workspaces you take out are not deleted and their rules stay in your home.
3. Delete `format.json` from your home.
4. Install the 1.0 Cyber and run `cyber doctor`.

The `workspace` key's workspace, its note rules and all person rules work under 1.0 as before. Cyber has no automatic downgrade.

**`context over budget`.** The entry note's opening section, the required notes, the session line and any warning exceed `budget_bytes`. Shorten the entry note's text before its first `## ` heading, remove `required_notes`, or raise the budget. Long context makes instructions harder for agents to follow, so shortening is the better fix.

**`cyber recall` finds nothing for a paraphrase.** Search matches words in order, not meaning. Try a distinctive word or phrase from the turn. With `--raw` you can use FTS5 syntax such as `retry OR backoff`.

**`coverage | warn`.** Some of your sessions are not getting Cyber's memory. The row names the first open gap and the command that fixes it, for example `coverage 94% of 212 sessions; 1 open: client profile: sessions start without memory; fix: cyber hooks install --agent claude-code`. Run `cyber doctor --coverage` for the whole report: the share of sessions that got their block, one row per profile and agent, the 10 latest sessions that did not, and the reason for each ([the reasons](commands.md#the-coverage-report)). Most gaps are a profile made after you installed (run `cyber hooks install` again), a hook whose binary moved (`cyber hooks install` rewrites it), or Codex waiting for you to trust the hooks (`/hooks` in Codex). `coverage: measuring` means fewer than 20 sessions have been seen yet.

**A hook seems to do nothing.** A hook never prints on stderr and always exits 0, so a failure is quiet, but every run leaves a line in the hook log. Open the newest `logs/hooks-<yyyy-mm>.jsonl` in your home (`cyber doctor` shows where it is) and read its last lines.

Each line has an `outcome` and, when it is not `delivered`, a `why`:

- No line at all: the agent did not run the hook (or it ran in a home with no `config.toml` and no `logs/` folder, where it writes nothing). Run `cyber hooks status` to see whether the profile's file has Cyber's entries (`installed`), whether another file or setting takes its place (`plugin`, `broken`, `missing`), and, for Codex, whether you have trusted the hooks (`/hooks` in Codex). A profile made after the install has none until you run `cyber hooks install` again. An agent started with settings of its own may not load its user file.
- `skipped`, `no-config`: no `config.toml` for the home the agent's environment names (run `cyber`; if you set `CYBER_HOME` in your shell, an agent started from the Dock reads the default folder instead).
- `skipped`, `excluded`: the agent's whole transcript folder is in `exclude_roots`, so Cyber stays out of it.
- `skipped`, `hooked-elsewhere`: the plugin or the old rules-only hook stood down because the full hook is installed, or cursor-agent ran the Claude Code hook (its line reads `cursor`).
- `skipped`, `claimed`: a second copy of the hook took the start; look for the line of the other copy.
- `empty`: the hook ran and had nothing to give: no rules kept yet and no workspace notes in scope.
- `error`: `why` names the category, `input` (the hook's JSON was missing or too large), `config`, `home`, `budget` (the block did not fit), `timeout` (the session's folder took over a second to read, a sleeping volume), `io` or `panic`. A project's `.cyber/cyber.toml` that fails to load shows as `config`.
- `engine-too-old`: the home was written by a newer Cyber than the one on the hook's path. Update Cyber.

To try a hook by hand, give it a session in a folder, and read the line it wrote:

```sh
echo '{"session_id":"test-1","cwd":"'"$PWD"'"}' | cyber hook session-start
```

It prints the block, or nothing. In the workspace it also writes a declared session record for `test-1`.

**A hook names a binary that is gone (`broken` in `cyber hooks status`).** Cyber was moved or removed after it installed its hooks, and each session start, prompt and end tries to run a program that is not there. Run `cyber hooks install`: it rewrites each entry to the path Cyber has now. If Cyber is gone for good, run it before you remove it next time (`cyber hooks uninstall --all`); with no Cyber left, [remove the entries by hand](install.md#removing-cyber).

**`warning ... is written through a link into the git repository ...`.** A settings file Cyber wrote is a link into a repository, a dotfiles repository's for example, so Cyber's entries sit in a file you may commit. They hold the absolute path of your `cyber`, which another machine pulling that file does not have, so every agent session there shows a hook error. Keep Cyber's entries out of the committed file (give each machine its own `settings.json`), or run `cyber hooks uninstall --all` before you commit.

**A project's `.claude/settings.local.json` still has Cyber's hooks.** An older Cyber put them there. `cyber hooks install` removes an exact copy from the workspace's file, and lists the others with why it kept them: edited by hand, another binary or home (it may give a second block), or a profile that has no hook yet. Remove a copy yourself with `cyber hooks uninstall --workspace <folder>`.
