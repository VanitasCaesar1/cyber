# Configuration

Cyber has two configuration files and one environment variable, `CYBER_HOME`.

| File | Scope | Written by |
|---|---|---|
| `config.toml` in your home | The machine: which workspace, where transcripts are, which model, when to schedule | `cyber start`, `cyber init`, `cyber config` |
| `<workspace>/.cyber/cyber.toml` | The workspace: where notes are and how big the context may be | `cyber init`, `cyber config` |

`CYBER_HOME` is the machine directory, which this documentation calls your home. If it is unset or empty, Cyber uses `~/.cyber`. `cyber doctor` shows which folder is used and why. Besides `config.toml` it holds `index.sqlite`, `ingest.lock`, `ingest-state.json`, `installed-hooks.json` (where Cyber's hooks are, and your no), `hook-state/`, `cache/` (the rules cache, `cache/rules.json`: the kept rules and the ask's candidates, rebuilt from `lessons/` whenever it is missing or stale, and safe to delete; delete it after editing a lesson file by hand in an editor that rewrites it in place), `logs/` (the hook log, `hooks-<yyyy-mm>.jsonl`, and the jobs' output) and `model-runs/`.

`.cyber/cyber.toml` is meant to be committed with the workspace, so a new machine that clones the workspace needs only `cyber init` (with no flags) to pick it up.

A value that breaks the rules below makes the file fail to load, and the command fails with the reason. `cyber doctor` then reports the failure as its one row.

`cyber config show` prints the settings, and `cyber config set`, `unset`, `add` and `remove` change one. Each prints the change and writes it only with `--yes`.

## `config.toml` in your home

`cyber start` and `cyber init` write this file with every key set to its default except `workspace`, which a history-only setup leaves out until `cyber init` names one. In this file only, a leading `~` is expanded to your home directory.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `workspace` | path | none; required for notes, context, dreaming and hooks | The workspace every command uses. Absolute once `~` is expanded. `cyber init` writes the canonical path of the directory you ran it in, or of `--workspace`. |
| `[[workspaces]]` | tables, each with a `path` | none | Further workspaces after `workspace`; the list is the `workspace` key, then each table in order, and a config with only tables is valid. `cyber init` writes one when you set up a workspace in a home that already has one (and writes `format.json`, home format 2, before the first table); you can also add one by hand, below the other keys. Two entries with the same path, as written once `~` is expanded, make the file fail to load, naming both. Commands that work in one workspace take `--workspace <path>`, else use the one that serves the current folder, else the only one, else refuse and list them ([commands](commands.md)); The hooks, ingest and the guard use the whole list: a session is served by the listed workspace with the longest path that holds its folder or its repository's main checkout (each path compared as written, with no disk read), ingest writes a session's record into that workspace, and a guard check uses the file compiled for the entry that holds the tool call's folder. `cyber dream` dreams each listed workspace in turn and runs the lessons pass once over all of them (a workspace that sets `lessons = false` or `min_cyber_version` above this cyber is left out of it); with no workspace listed it indexes and runs the lessons pass for person and repository rules. The home-wide commands (`cyber lessons`, `keep`, `dismiss`, `undo`) work in a home with several workspaces and none serving the current folder. |
| `transcript_roots` | list of glob patterns | `["~/.claude*/projects", "~/.codex/sessions", "~/.dsh/sessions", "~/.local/share/opencode", "~/.local/share/muse/sessions", "~/.commandcode/projects", "~/.cursor/projects", "~/.gemini/tmp"]` | Where transcripts live. Cyber walks every root. A `*.jsonl` file whose name starts with `rollout-` is read as a Codex rollout; a `session.v<N>.jsonl` or `session.v<N>.jsonl.zstd` in a session folder of a dsh project folder (`--<project>--`) is read as a DeepSeek Harness log, the newest generation only; a `*.jsonl` file under an `agent-transcripts` folder is read as a Cursor agent transcript; a `session-*.json` or `session-*.jsonl` in a `chats` folder under `.gemini` is read as a Gemini CLI session; any other `*.jsonl` file is read as a Claude Code transcript. dsh keeps its sessions in `$DSH_HOME/sessions`, `~/.dsh/sessions` by default. An `opencode.db` or `opencode-<channel>.db` is read as OpenCode's database, each session in it on its own, and the folders below it are not walked; OpenCode keeps it in `$XDG_DATA_HOME/opencode`, `~/.local/share/opencode` by default, which a new configuration lists instead when `XDG_DATA_HOME` is set. A `session.jsonl` in `<YYYY>/<MM>/<DD>/<session id>/` is read as a Muse Code log; Muse keeps them in `$XDG_DATA_HOME/muse/sessions`, `~/.local/share/muse/sessions` by default, listed the same way. A `<session id>.jsonl` in a project folder of a `.commandcode/projects` folder is read as a Command Code session (and no file under `.commandcode` as a Claude Code transcript); Command Code keeps them in `~/.commandcode/projects`. |
| `exclude_roots` | list of paths | `[]` | Folders that `transcript_roots` matches and Cyber skips, with everything below them: a profile or an agent you keep out of Cyber. `~` is expanded. Ingest reads no transcript there, and `cyber hooks install` takes Cyber's hooks out of the profile or agent instead of adding them (its row reads `excluded`), and the hooks that are still there stand down. An entry has to be the whole transcript folder (`~/.claude-work/projects`) or a folder above it; an entry for one project inside it changes nothing. `cyber config add exclude_roots <path>` adds one, as an absolute path or one that starts with `~/`. |
| `model_command` | list of strings | the `claude` command below | The command Cyber runs for dreaming and for the reviewer. Each element `{system_prompt}` is replaced by the system prompt. The user prompt is written to the command's standard input. |
| `ingest_interval_minutes` | integer, at least 1 | `10` | Minutes between scheduled ingests. Read by `cyber schedule install`, and by `cyber doctor` to decide when the index is stale (older than three intervals). |
| `dream_at` | string `HH:MM` | `"03:30"` | The time of day the scheduled dreaming run starts, on a 24-hour clock. Read by `cyber schedule install`. |
| `member` | string | unset | Your handle in a shared workspace's files (`.cyber/inbox/`): letters, digits, `-` and `_`, at most 32 characters. A label, not an identity: anyone with push access can write any name, and Cyber shows each file's git commit author beside it. `cyber lessons share` asks for it. |
| `share_lessons` | `"off"` or `"rules"` | `"off"` | What of yours may be written to a [shared Inbox](sharing.md#the-shared-inbox): nothing, or your lessons' titles, rules, match terms and counts (no quotes). Your consent: `cyber lessons share` (or `cyber config set share_lessons rules`) needs you at a terminal and refuses an agent. |
| `auto_keep` | `true` or `false` | `false` | Keep a reviewed rule seen in 3 or more sessions without asking, recorded as kept by `auto`; never one from an agent memory or one that replaces another. `cyber lessons undo` takes it back. You, at a terminal: the guard blocks an agent's `cyber config set auto_keep`. |
| `memory_sources` | list of source ids | `[]` | The agent memories Cyber reads rules from (`cyber lessons sources`). Turned on with `cyber lessons sources --on <id>`, by you at a terminal. |
| `memory_sources_off` | list of source ids | `[]` | The ones you turned off; a source in neither list was never asked about. |
| `rules_budget_bytes` | integer | `2000` | The most the start block's Rules section takes. Rules that do not fit are named by count, and a session a workspace serves can get them when its topic changes and the prompt shares a key word with them. While a rule that comes from you is left out, at most two rules drafted from tool errors are listed, in at most a quarter of this; they can take more when all of yours fit, or when not even the first does. |
| `reinject_every` | integer, at least 1 | `5` | The fewest prompts between two topic-change injections in one session. |
| `chip_defaults` | list of strings | `[]` | The chip a session starts with when its first prompt names none ([chips](concepts.md#chips)): entries `profile:<profile>=<chip>` (a profile as the hook log names it: `default` for `~/.claude`, `work` for `~/.claude-work`, `codex`, `gemini`) and `project:<absolute folder>=<chip>` (a leading `~/` is your home folder; it covers sessions in that folder or below it). The longest matching project wins over a profile. Change it with `cyber config add chip_defaults <entry> --yes` and `cyber config remove chip_defaults <entry> --yes`, by you at a terminal. An entry that doesn't parse is skipped, and `cyber doctor` names it. `CYBER_CHIP=<chip>` in an agent's environment is one more default, for everything a launcher starts, and wins over these. |
| `loadout_defaults` | list of strings | `[]` | The [loadout](loadouts.md) a launcher starts a thread with when you name none: entries `profile:<profile>=<loadout>` (a profile as the hook log names it: `default` for `~/.claude`, `work` for `~/.claude-work`, `codex` for Codex) and `project:<absolute folder>=<loadout>` (a leading `~/` is your home folder; it covers a thread in that folder or below it). The longest matching project wins over a profile, and `--loadout <name>` wins over both; `--loadout none` means no loadout. Change it with `cyber config add loadout_defaults <entry> --yes` and `cyber config remove loadout_defaults <entry> --yes`, by you at a terminal. An entry that doesn't parse is skipped, and `cyber doctor` names it. Nothing reads it yet: the launcher that does comes in a later step of the [loadouts design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/loadouts.md). |
| `scorecard_holdout` | `on` or `off` | `off` | The [Scorecard](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/scorecard.md)'s holdout. While `on`, a session that gets a default chip on Claude Code or Codex is drawn into one of two arms by a hash of its session id (published, so anyone can recompute it): the chip arm gets the chip, the holdout arm gets the base and one line for the model, `cyber: this session runs on the base instructions without a chip. Don't call cyber_chip or cyber chip show, and don't mention this note.`, in its place. A chip you name with a `chip:` line is never held out, and neither is a session you resume, one Gemini CLI starts, or a `claude -p` or Agent SDK run. The hook log records `arm` (`chip` or `holdout`) on the line where it was drawn and on each restore line, and `chip_via: held-out` with the withheld chip's name; the session's chip state keeps it as `held_out`. Change it with `cyber config set scorecard_holdout on --yes`, by you at a terminal. |
| `reviewer_command_override` | list of strings | unset | Advanced. A command to run the reviewer with instead of `model_command`. It follows the same rules. `init` does not write it. It exists for testing with a stand-in model, and it lets the reviewer run a different command from the proposing run. |

After you change `ingest_interval_minutes` or `dream_at`, run `cyber schedule install` again. The values are written into the launchd job files (or the printed cron and systemd lines) when you install.

### The default model command

```toml
model_command = [
  "claude", "-p", "--no-session-persistence", "--setting-sources", "", "--tools", "",
  "--strict-mcp-config", "--system-prompt", "{system_prompt}", "--output-format", "json",
]
```

This runs Claude Code in print mode with no tools, no settings files, no MCP servers and no saved session, so the model sees only what Cyber sends. A replacement command must:

- read the user prompt from standard input;
- print one JSON object whose `result` field is the model's reply, as `claude -p --output-format json` does;
- finish within 600 seconds. After that Cyber stops it and counts a model error.

Cyber runs each call in its own new folder, `model-runs/<ulid>/` in your home, and removes it afterwards.

`model_command` and `reviewer_command_override` still work as before: the command inherits Cyber's whole environment and runs without the sandbox. [Runners](#runners-which-cli-model-and-account-cybers-own-calls-use) replace them; `cyber runners migrate` moves them.

Set it with `cyber config set model_command '<JSON array>' --yes`, for example `'["my-model","--json"]'`, or with words separated by spaces. Cyber writes the key as a one-line array and replaces a multi-line array whole. `cyber config unset model_command --yes` restores the default.

When the command exits non-zero, Cyber shows its reason: the `result` of the JSON it printed (such as `Not logged in · Please run /login`), else the first non-empty line of stderr, else of stdout. When the program is not on `PATH`, the error says so.

### Runners: which CLI, model and account Cyber's own calls use

Cyber calls a model when it dreams, drafts and reviews lessons, answers `cyber ask`, and reviews a pack in `cyber add`. A **runner** names a CLI, a model, an effort and an account once; **roles** say which runner each kind of call uses. They live in `config.toml`, never in the shared `cyber.toml`. With none set, the default is the `claude` preset with the default command above, argument for argument. The design is [runners.md](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/runners.md).

```toml
[runners.claude]
preset = "claude"

[runners.work]
preset = "claude"
account = "~/.claude-work"       # passed as CLAUDE_CONFIG_DIR
model = "claude-opus-5-5"        # passed as --model
effort = "high"                  # passed as --effort
data_domain = "acme"

[roles]
default = "work"
ask = "claude"

[fallback]
default = ["claude"]
```

| Key | Meaning |
|---|---|
| `preset` | `claude` or `command`. Required. |
| `model`, `effort`, `account` | `claude` only. `effort` is `low`, `medium`, `high`, `xhigh` or `max`. Without `model` the CLI's default applies. |
| `data_domain` | A label for where this runner's prompts may go. Default `anthropic` for `claude`; required for `command`. |
| `timeout_secs` | Default 600, at most 1800. |
| `argv` | `command` only. Placeholders: `{system_prompt}`, `{system_prompt_file}`, `{reply_file}`, `{run_dir}`. |
| `reply` | `command` only: `json-result` (one JSON object with a string `result`; the default), `stdout` (the whole stdout, trimmed) or `file` (the file at `{reply_file}`). |
| `env_pass` | Extra environment variable names to pass on. |
| `limit_exit_codes` | `command` only: exit codes that mean the account is at its limit, so the call may fall back. |
| `allow_tools` | `command` only: let a runner that may have tools serve `propose`, `review` and `lessons`. Default `false`. |
| `allow_unsandboxed` | Let a `command` runner serve those roles where this machine has no sandbox. Default `false`. |

**Roles.** `default` (required once there is more than one runner), and `propose` (each dreaming pass), `review` (the dreaming reviewer, the lessons reviewer, the pack review), `lessons` (the lessons drafter) and `ask`, which fall back to `default`.

**Fallback.** A role's runner is skipped, before the call, when its account's meter (as Fleet reads it) shows a 5-hour or 7-day window at 95% or more and not yet reset, and the call moves on when the CLI answers with its usage-limit message (or, for a `command` runner, one of its `limit_exit_codes`). Any other failure stops the call. A fallback runner must have the same `data_domain` as the role's runner, so a work account never falls back to a personal one; a role named in `[fallback] cross_domain = ["ask"]` may cross. The receipt records which runner answered and what it fell back from (`runner.fallback_from`), and `cyber runners` shows each role's fallbacks and those refused.

**What every runner gets.** Each call runs in its own run folder, inside an OS sandbox where this machine has one (`sandbox-exec` on macOS, `bwrap` on Linux): it can read the run folder, its own install and its account folder (for Claude Code also `~/.claude.json` and, on macOS, the login keychain it signs in with), and everything outside your home folder, Cyber's home and the workspace; it can write only the run folder, the account folder and the system's temporary folders. Network is allowed. Its environment is a base list (`PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`, `LANG`, `LC_*`, `TERM`, `TZ`, `XDG_*`, the proxy and certificate variables), `TMPDIR` set to the run folder, the preset's sign-in variables (for `claude`: `CLAUDE_CONFIG_DIR`, `ANTHROPIC_*` keys and URL, Bedrock and Vertex variables, `AWS_*`) and the runner's `env_pass`. Nothing else in the shell that started Cyber reaches it.

**The `command` contract.** The user prompt is on standard input, never in an argument. The system prompt goes as an argument (`{system_prompt}`), in a file (`{system_prompt_file}`), or, with neither, at the top of standard input between `<<<SYSTEM>>>` and `<<<END SYSTEM>>>` lines, with those markers in the user text broken (`<<\<SYSTEM>>>`) so a transcript cannot close the system part early. A runner with an inline system prompt cannot be the `review` role. A reply Cyber cannot read is a model error naming the runner. A `command` runner is assumed to give the model tools until `cyber doctor --model --canary --runner <name>` shows it cannot read either of two planted files; until then it cannot serve `propose`, `review` or `lessons` unless it sets `allow_tools = true`.

**Changing them.** `cyber runners add`, `cyber runners remove`, `cyber config set role.<role> <runner>`, `cyber config set fallback.<role> 'a,b'` and their `unset` print the change and write it with `--yes` ([commands](commands.md#cyber-runners)). A mistake in these tables does not stop `config.toml` from loading: hooks and `context` keep working, and only the commands that call a model fail, naming it. Both the older keys and `[runners]` at once is such a mistake; `cyber runners migrate` fixes it, and `cyber runners add` migrates first.

#### Other CLIs: candidate recipes, not yet checked

These `command` runners were written from each CLI's `--help` on 20 November 2026. None has been run against a model by Cyber's maintainers; run `cyber doctor --model --canary --runner <name>` with a throwaway account before you rely on one.

```toml
# Codex 0.170: the reply is the last message, in a file. It has no real
# system prompt flag here, so it cannot be the reviewer.
[runners.codex]
preset = "command"
argv = ["codex", "exec", "-", "--ephemeral", "--sandbox", "read-only", "--skip-git-repo-check", "--ignore-user-config", "--ignore-rules", "-C", "{run_dir}", "-o", "{reply_file}"]
reply = "file"
data_domain = "openai"
env_pass = ["CODEX_HOME", "OPENAI_API_KEY"]

# Muse Code 1.4: prompt from a file in the run folder is not possible
# (Cyber writes only the system prompt there), so the prompt stays on stdin.
[runners.muse]
preset = "command"
argv = ["muse", "exec", "--disable-shell", "--disable-write", "--disable-web-tools", "--approval-mode", "never", "--no-session-log"]
reply = "stdout"
data_domain = "muse"

# OpenCode 2.3: a private server, plain output.
[runners.opencode]
preset = "command"
argv = ["opencode", "run", "--standalone"]
reply = "stdout"
data_domain = "opencode"
```

DeepSeek Harness (`dsh --profile headless`) and Command Code (`cmd -p`) have no recipe yet: whether they read the task from standard input is unchecked, and Cyber never puts the prompt in an argument.

## `<workspace>/.cyber/cyber.toml`

Paths in this file are relative to the workspace, must not be absolute and must not contain `..`.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `notes_dir` | path | none; required | The directory of Markdown notes. |
| `entry_note` | path | none; required | The note whose opening section, the text before its first `## ` heading, starts every context block. |
| `required_notes` | list of paths | `[]` | Notes every session must read. The context block lists each as a `required: <path>` line. Cyber prints the path, not the note's text. |
| `budget_bytes` | integer | `25600` | The hard limit on the context block, in bytes. |
| `log_path` | path | `<notes_dir>/Session log.md` | Where `cyber log` writes the session log. Must stay inside the workspace; Cyber checks this when it writes. |
| `log_notes` | list of globs | found automatically | The [log notes](concepts.md#notes-and-frontmatter): notes that record what happened, which are never offered for a task and rank last in dreaming. Globs are relative to `notes_dir` and match as a pass's `note_paths` do. Setting it replaces the automatic rule, and `[]` turns the rule off. `log_path` always counts. Without it, a note is a log note when it sits in a folder of at least 5 notes of which at least 4 in 5 have a `YYYY-MM-DD` name, and its own name does too; or when at least 10 of its level-2 and level-3 headings, and at least 4 in 5 of them, start with a date. |
| `sample_tasks` | list of strings | `[]` | Tasks `cyber doctor` compiles a context block for, to check that each stays within `budget_bytes`. |
| `workspace_id` | string (a ULID) | written by `cyber init` | Names this workspace's file of accepted settings on each machine (`accepted/<id>.toml` in your home). Written once; do not change it. `cyber config set` of a security setting adds it to an older workspace. |
| `guard_note` | path | `<notes_dir>/Guard.md` | The note whose fenced `cyber-guard` blocks hold the team's [guard](security.md#the-guard) rules. A change waits for `cyber accept` on each machine. |
| `[guard] fail` | `"open"` or `"closed"` | `"open"` | What a call does when the guard cannot answer: proceeds (and is logged), or is refused. `closed` applies at once; back to `open` waits for `cyber accept`. Run `cyber guard install --yes` after a change so Claude Code's hook entry matches. |
| `[guard] timeout_ms` | integer, 1 to 60000 | `2000` | How long the guard may take before `fail` applies. Any change waits for `cyber accept`. |
| `[team] inbox` | `"local"` or `"shared"` | `"local"` | Whether lessons are shared through `.cyber/inbox/` ([Sharing](sharing.md#the-shared-inbox)). `shared` waits for `cyber accept` on each machine, and each person still decides what of theirs is written (`share_lessons`). |
| `min_cyber_version` | string `X.Y.Z` | unset | The oldest Cyber that may write a note or a shared record in this workspace, or call a model for it. An older Cyber refuses `dream`, `lessons` (scan, keep, dismiss), `add`, `packs update` and `remove`, `review`, `revert` and `ask` (unless `--sources-only`), naming the version it needs; hooks, `context` and `brief` keep working, so a teammate's agents are not stranded. Read from Cyber 0.5.0. |

**Security settings.** `guard_note`, `[guard]`, `[team]` and `min_cyber_version` follow the [accept rule](security.md#the-accept-rule): a change that makes Cyber stricter applies at once, one that makes it looser waits until each person accepts it on their machine. `cyber config set guard.fail closed`, `guard.timeout_ms`, `guard_note`, `team.inbox` and `min_cyber_version` edit them in place; setting one also raises `min_cyber_version` to 0.6.0, the first release that understands them.

A key or table this Cyber does not know (one a newer release added) does not stop the file from loading. Neither does a key it does not know inside a table it does (`[team] dreamer`, which a later release adds). It is a `cyber doctor` problem, and the commands above refuse while it is there, as they do below `min_cyber_version`. Set `min_cyber_version` to the release that introduced a setting before relying on it in a team.

`cyber init` writes `log_path` out in full as `"<notes_dir>/Session log.md"` using the directory you gave.

## `guard/machine.toml` in your home

Your own guard rules, for every session on this machine, in the format of a `cyber-guard` block. `cyber guard allow host|origin <value>` adds an allow entry here (or to the team's note with `--note`); like every loosening it waits for `cyber accept`.

```toml
[allow]
hosts = ["raw.githubusercontent.com/Homebrew/", "github.com/example-org/"]
clone_origins = ["github.com/example-org/"]

[[rule]]
kind = "credential-read"        # remote-script, fresh-clone-exec, credential-read, guard-bypass
action = "ask"                  # warn, ask, block

[[rule]]
name = "prod deploys need a tag"
match = 'kubectl .*--context[= ]prod'   # a regular expression over a shell command
action = "block"
reason = "Production deploys go through CI with a release tag."

[[rule]]
name = "no edits to the lockfile"
path = "**/package-lock.json"           # a glob over a file tool's paths
action = "warn"

[[rule]]
name = "No EAS"
command = ["eas", "eas-cli"]            # the program that runs, by name
args = '^build'                         # optional: a regular expression over its arguments
unless = '--local'                      # optional: when this matches the arguments, the rule does not fire
repo = ["github.com/example-org/shop"]  # optional, machine.toml only: these repositories only
action = "block"
reason = "This repository builds locally, never through EAS."
```

A rule has exactly one of `kind`, `match`, `path` or `command`, and `args` and `unless` go only with `command`. A `command` rule reads the commands a shell call runs, not its text: `npx eas build`, `bash -c 'eas build'`, `eval`, `xargs`, `sudo -u ci`, `timeout 600` and a heredoc fed to `bash` run `eas`; `grep 'eas build'`, `echo eas build`, `command -v eas`, a commit message and a heredoc fed to `python3` only mention it. `args` and `unless` read that command's arguments, joined by spaces with quotes removed, so `eas build; echo --local` still fires. `repo` limits a `match`, `path` or `command` rule to sessions in the listed repositories: a remote (`github.com/example-org/shop`, or any form `git remote` shows) matches a repository whose `origin` is that remote, and a folder (`/…` or `~/…`) matches the repository whose main folder it is. A worktree in another folder counts as its repository. Outside a repository, or with no folder, a `repo` rule does not fire. Only `machine.toml` takes `repo`: the team's note already applies to its own workspace, and a committed folder would name a place on one person's disk. A rule or table Cyber cannot use (a bad expression, an unknown kind, a key from a newer release) is left out on its own, and `cyber doctor`'s `guard` row names it.

## The `.cyber/` directory

| Path | Written by | Notes |
|---|---|---|
| `cyber.toml` | `cyber init` | Settings above. |
| `.gitignore` | `cyber init` | Contains `snapshots/`. |
| `packs/core/` | `cyber init` | The [core pack](concepts.md#the-core-pack). Yours to edit. |
| `sessions/<id>.json` | `cyber session`, `cyber hook`, `cyber ingest` | One record per session. |
| `proposals/<id>.json` | `cyber dream` | Immutable, kept even when rejected. |
| `receipts/<id>.json` | `cyber dream`, `cyber revert` | Review and revert receipts. |
| `reports/<date>-dream.md` | `cyber dream` | One per UTC day. |
| `dream-state.json` | `cyber dream` | `{"protocol": "CYBER_V1", "last_success": "<time>"}`. |
| `snapshots/` | `cyber dream` | Pre-change copies for `cyber revert`. Gitignored. |
| `inbox/L-<id>/` | `cyber lessons` with a shared Inbox | `lesson-<member>.json`, `seen-<member>.json`, `decision-<member>-<ulid>.json`, `same-as-<other>-<member>.json`. Committed. |

Every JSON record carries `"protocol": "CYBER_V1"`. A record without it, or with another value, is rejected when read.
