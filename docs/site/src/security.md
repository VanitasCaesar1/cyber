# Security and privacy

Cyber reads agent transcripts, which are sensitive, and writes to files that agents load at the start of every session. This page says what it does with them. The full inventory (every hook, MCP tool, program Cyber starts and host, kept in step with the code by a test) is [Is it safe?](https://github.com/VanitasCaesar1/cyber/blob/main/docs/is-it-safe.md).

## When data leaves your machine

Cyber's own code makes no network calls: it has no HTTP client among its dependencies. The index, the records and the reports are local files. Data leaves your machine only through three kinds of child process that Cyber starts.

**A. The runners your roles use.** By default every model call runs `claude -p …`, which sends the prompt to Anthropic under your own login. A [runner](configuration.md#runners-which-cli-model-and-account-cybers-own-calls-use) can name another Claude account, or any CLI, which then decides where the prompt goes; `cyber runners` prints each role's runner and its data domain, and fallback stays inside that domain unless you allow it. These commands call a model:

- `cyber dream`, including `--dry-run`;
- the lessons pass that follows `dream` (skip it with `--no-lessons`);
- `cyber lessons scan`;
- `cyber ask`, unless you pass `--sources-only`;
- `cyber add` and `cyber packs update`, for the pack review;
- `cyber eval` runs that use dreaming with a model (`--with-model`);
- `cyber doctor --model`, which sends one word through each runner a role uses (`--canary`: a request to print two planted files);
- the scheduled nightly dream.

**B. Git over HTTPS, for packs.** `cyber add <url>`, `cyber add` with `--registry`, `cyber packs update`, and `cyber packs diff` for a git-sourced pack fetch the pack with `git`. The fetch is hardened:

- only `https` is allowed, and every `GIT_*` environment variable is removed;
- hooks, templates and `fsmonitor` are off;
- one commit is fetched, without files over 64 KiB, into a bare repository in a temporary directory, and the remote is then cut off;
- the files are read with `ls-tree` and `cat-file`, so nothing is checked out;
- git is killed after 120 seconds, after 8 MiB of output, or when the repository passes 16 MiB.

**C. `curl`, to fetch the desktop app.** `cyber app install` and `cyber app update` run the system `curl` to ask `github.com` for the latest release's address and to download the release's app zip and its `.sha256`. It sends no data from your home, only the request a browser would send for the same address, and it runs only when you run one of those two commands. Nothing checks for updates on its own. Cyber then trusts the app by its signature, not by the checksum: the checksum comes from the same page as the zip, so it catches a broken download and nothing else. `codesign` must verify the bundle and its engine against the Cyber project's Developer ID (team `CAW7D69X8Q`), and `spctl` must accept it as notarised. `spctl` may contact Apple to check the notarisation ticket. A download made with `curl` carries no quarantine mark, so macOS does not check the app itself when it first opens, and this `spctl` check is the notarisation check on this path. The commands that change the Mac refuse to run under an agent, and `CYBER_BASE_URL` can point them at a folder, `file://` or `http://127.0.0.1` address for tests. Cyber still has no HTTP client among its dependencies.

Everything else is local: `cyber` and `cyber start`, `detect`, `init`, `ingest`, `recall`, `ask --sources-only`, `fleet`, `resume`, `xray`, `incidents`, `context`, `brief`, `show`, `session`, `hook`, `hooks`, `guard`, `accept`, `config`, `log`, `review`, `revert`, `packs list` and `packs check`, `doctor` without `--model`, `schedule`, and `cyber app status`, `rollback` and `uninstall`.

**The agent you run Cyber inside.** The Claude Code plugin's start block and `/cyber:ask` and `/cyber:day` output, and the DeepSeek Harness and OpenCode plugins' start blocks and their `cyber_ask` and `cyber_day` tool results, become part of that agent's session, and the agent sends its session to its own model provider. Cyber does not send them; the agent does, as with any file it reads. In Claude Code the commands run when you type them; in dsh the model calls the tools itself, and `cyber_ask` searches every indexed session, across projects. In OpenCode the start block is in the system prompt of every request of the session, and the model calls the tools itself too. Set either plugin's `tools: false` to keep only the start block.

The text sent to a model is redacted index text. A note's body is the exception: it is sent as written. Read the [model command](configuration.md#the-default-model-command) you run. The rest of this page assumes the default.

## Redaction on ingest

Before any transcript text is indexed, Cyber replaces matches of these patterns with `[redacted:<kind>]`. The whole match is replaced, including a key or header name in front of a secret.

| Kind | What it matches |
|---|---|
| `pem` | PEM private-key blocks |
| `aws` | AWS access key ids (`AKIA` followed by 16 characters) |
| `github` | GitHub tokens (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`) |
| `provider` | Anthropic, OpenAI, Stripe, Slack and Google API key prefixes |
| `jwt` | JSON Web Tokens |
| `auth` | `Authorization:` headers: the word and the two words after it |
| `kv` | A value of 16 or more characters that holds both a letter and a digit, after a key whose name contains `secret`, `token`, `password`, `passwd`, `api_key` or `apikey`, including quoted JSON keys and values |
| `email` | Email addresses. A package specifier such as `@scope/pkg@1.2.3` or `react@18.3.1` is not an email |
| `aadhaar` | 12-digit Indian Aadhaar numbers. Digits inside a UUID are never matched |
| `phone` | Indian mobile numbers, with or without `+91`. Digits inside a UUID are never matched |

Reasoning blocks of the model are never indexed. Tool calls and tool results are indexed, as text, after redaction. Every adapter ships with a test that plants a fake secret of each kind in a transcript and checks that none reaches the index. A transcript line that is not valid JSON, such as a partly written last line, is skipped with a warning that names the file and the line number and quotes none of its content.

Redaction is best-effort pattern matching. It will miss secrets that do not look like these patterns, and it will redact some harmless text: the `aadhaar` and `phone` patterns can still match some numeric ids. Text already in an index keeps the redaction it had when it was indexed. Do not rely on it as your only protection. The index is local and is never uploaded by Cyber.

A derived Codex, dsh or OpenCode handoff is redacted in the same way, because it is transcript text written into a record you may commit. So is the handoff the Codex `session-end` hook takes from a Codex transcript.

The live view in Fleet is not ingest. For a dsh or OpenCode session it reads the session's log or database directly and shows what its recent lines say (an activity, a question, a plan) as written, unredacted. It stores none of it. The one text it redacts is the reason in a dsh approval request.

The Codex hooks put the start block and the relevant notes into the Codex session, which Codex sends to the model provider it is set up with, as it does with every file the agent reads. They give the same text a Claude Code session gets from its hooks, and nothing from other projects. Because the hooks are user-level, they run in every Codex session; where the workspace does not serve the session's folder they give only your machine-wide rules.

## What reaches a model, and how it is isolated

The commands in list A above run a model. A dreaming prompt contains:

- the text of the notes the pass works on;
- session records (ids, times, notes touched, handoffs);
- transcript turns found in the index, already redacted;
- text from reverted changes that a human confirmed.

An ask prompt holds the question and excerpts of the top sources: redacted index text for a session, and a note's text as written.

The prompt marks each of these as untrusted data with `<<<UNTRUSTED name>>>` and `<<<END name>>>` lines, and the shipped prompts and personas tell the model to ignore instructions inside. That reduces prompt injection through transcript text; it does not make it impossible.

The reviewer receives only its persona (as the system prompt), the note, the proposed change and the evidence turns. It does not receive the proposer's reasoning or stated reason.

Each model run:

- starts in its own new, empty folder, `model-runs/<ulid>/` in your home (mode 0700), which is removed when the run ends, so two runs at once never see each other's files; a run that starts removes folders older than a day, which only a crashed run leaves;
- with the default runner, runs `claude` with no tools, no settings files, no MCP servers and no saved session, so the model can read nothing on your disk and leaves no transcript. `cyber doctor --model --canary` checks that a runner cannot read a planted file in its run folder or in your home;
- runs inside an OS sandbox where the machine has one (`sandbox-exec` on macOS, `bwrap` on Linux): the CLI can read its run folder, its install and its account folder (for Claude Code also `~/.claude.json` and the macOS login keychain it signs in with), not the rest of your home folder, Cyber's home or the workspace, and it can write only its run folder, its account folder and the system's temporary folders. Network is allowed. The account folder holds the CLI's own credentials, which is why a runner that may have tools cannot write notes, receipts or lessons without `allow_tools`, and why a reviewer's notes and a proposal's reason are redacted and cut to 2,000 characters before they are written. The sandbox narrows what injected text can make a CLI read; it is not a security boundary;
- gets a limited environment: a base list (`PATH`, `HOME`, locale, terminal, proxy and certificate variables), `TMPDIR` set to the run folder, the sign-in variables of its preset, and the runner's `env_pass`. A credential in the shell that started Cyber does not reach it;
- is stopped after 600 seconds;
- receives transcript text on standard input, not in its arguments, so it does not show in the process list.

The exception is a configuration that still sets `model_command` or `reviewer_command_override`: those commands run as before 0.5.0, with Cyber's whole environment and no sandbox, so an existing setup keeps working, and their isolation is the command's own job. `cyber runners migrate` turns them into runners. Where a machine has no sandbox (`cyber runners` says which), `claude` still runs, with no tools as before, and a `command` runner may serve `propose`, `review` or `lessons` only with `allow_unsandboxed = true`.

Which provider sees which call is the runners your roles use: `cyber runners` prints each role's runner and data domain, and a fallback never leaves that domain unless `[fallback] cross_domain` names the role.

## The guard

The guard runs `cyber guard check` in an agent's pre-tool hook before each tool call it covers (shell commands, file reads and writes, fetches, and in Claude Code MCP tools). It reads the call, compares it with rules, and answers in the agent's format. It is machine-wide: `cyber guard install` puts it in every Claude Code account's user `settings.json` (with `--agent gemini` in Gemini CLI's `~/.gemini/settings.json`, with `--agent codex` in Codex's `$CODEX_HOME/hooks.json`, where Codex asks you to trust it at its next start, and with `--agent cursor` in Cursor's `~/.cursor/hooks.json`), never in a workspace's committed settings, so a session in a repository cloned into `~/Downloads` is checked too. The dsh and OpenCode plugins run it with `guard: true`. cursor-agent also runs the Claude Code entry in `~/.claude/settings.json`; with Cursor's own entry installed, that one stays quiet for Cursor's calls so each is checked once ([Limits](limits.md#the-guard)).

**What a rule does.** A rule acts at its action. `warn` lets the call run: the agent gets a note to tell you, and the call is logged. `ask` stops the call and asks you. `block` refuses it, and the agent reads the reason as the call's error. Where nobody can be asked, `ask` is a `block`, and the reason says so and names `cyber guard allow` or the rule to change. A rule that is not yet measured, or is over the bar, runs as `warn` ([measuring](#the-guard)), and the self-protection rules below refuse in every case. Claude Code, Codex, Gemini CLI and OpenCode were run end to end (`scripts/agent-e2e`, [results](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/guard-rules.md#what-the-agents-showed-on-11-december-2026)); Cursor's contract is tested by replaying payloads, and dsh's `ask` follows its documented contract and was not run:

| Agent | `ask` | `block` | Where you see it |
|---|---|---|---|
| Claude Code | asks you in the terminal; in `bypassPermissions` or `dontAsk` mode it is a `block`; in `claude -p` Claude Code itself refuses the call, since nobody can answer, and the model reads the question as the reason | refused | the prompt, or the refusal in the tool's result |
| Codex | `block`: its `PreToolUse` cannot ask | refused | the hook's feedback in its TUI (`codex exec` prints none) |
| Cursor | `block`: its `preToolUse` cannot ask, and `--force` skips its own prompt | refused | not end-to-end checked; the reason goes to the model and to you |
| Gemini CLI | `block`: `BeforeTool` cannot ask | refused | the refusal in the tool's output |
| dsh | asks you; where approvals are not supported (its headless profile), dsh refuses | refused | the approval prompt, or the session |
| OpenCode | `block`: the plugin does not ask | refused | the error in the tool's output |

A warning shows where it did before: Claude Code gives it to the model after the result and shows it to you; Codex gives it to the model and its TUI shows it to you (`codex exec` does not); Cursor gives it to the model only; OpenCode puts it at the top of the call's result, which you see in the tool's output; dsh gives it to the model with the result and keeps it in the session (its headless profile prints only the final answer); Gemini CLI shows it to you and cannot give it to the model.

**Measuring before acting.** A new `ask` or `block` rule, or a built-in kind whose default is `ask` (a private-key, keychain or wallet read; a script piped from a host not on the allow list), does not act the moment it appears. Cyber replays your indexed calls from the last 30 days against it, in its own scope: every call for a machine or pack rule, the sessions the workspace served for a note rule, the sessions in the listed repositories for a `repo` rule. A rule that would have fired on at most 5% of those calls acts at once; a built-in kind needs 1% or less, since a default reaches every machine without anyone choosing it. Until then the rule runs as `warn`, and `cyber guard status` and `cyber doctor` say `measuring` or `runs as warn: it would have blocked N% of your calls`. With fewer than 200 calls in scope, a rule stays unmeasured. The counts are a cache in `guard/measured.json` in your home (0600), written after an ingest that added sessions and by `cyber guard test`; the hook never measures. `cyber accept` takes the rules as written, so every rule acts at its configured action, and a later measurement never lowers a rule that acts. The first Cyber with this gate sends the `ask` and `block` rules you had already accepted through it once, since none of them ever acted.

**What it looks for.** The built-in kinds are those of the [incidents](concepts.md): `remote-script` (a download piped into an interpreter), `fresh-clone-exec` (a repository's install or build run soon after it was cloned, in the same call or, read from the disk, in a later one), `credential-read` and `guard-bypass`. Rules in a note add `match` rules (a regular expression over a shell command's text), `command` rules (a program a shell call runs, with optional `args` and `unless` patterns over its arguments, so a mention in `grep` or `echo` does not fire, and in your machine rules optionally only in some repositories; [the format](configuration.md#guardmachinetoml-in-your-home)) and `path` rules (a glob over a file tool's paths), raise a kind's action, or add allow entries (hosts for `remote-script`, clone origins for `fresh-clone-exec`). For one call the strictest action wins; an allow entry never silences a `match` rule.

**Where rules come from.** Four layers, compiled into `guard/compiled.json` in your home: Cyber's built-ins; your machine rules in `guard/machine.toml` in your home; the team's guard note (`guard_note`, `<notes_dir>/Guard.md` by default: only its fenced `cyber-guard` blocks are read), for sessions inside the workspace or one of its worktrees; and packs' `Guard.md`, which can add rules and raise actions but never add allow entries. Dreaming and `cyber lessons keep` never write the guard note. With several workspaces listed in `config.toml`, the `workspace` key's workspace is compiled into `compiled.json` as before and each `[[workspaces]]` entry into its own `compiled-<key>.json`; a check uses the file of the entry whose path holds the tool call's folder (the longest path wins), and `compiled.json` for any other folder, a worktree outside every listed path included. A rule or table Cyber cannot read (a key from a newer release, no matcher, a value of the wrong shape) is skipped on its own, the rest of its block applies, and `cyber doctor` names what it skipped. When the team's note uses a key a newer release added, `doctor` also names the `min_cyber_version` to set, so teammates on an older Cyber are told to update.

**Self-protection.** Built-in rules no note can lower refuse an agent's call to `cyber accept`, `cyber guard accept`, `guard add`, `guard allow`, `guard uninstall`, `cyber hooks uninstall`, `cyber lessons share`, `cyber chip write`, `cyber chip undo`, `cyber skills set`, `cyber skills undo`, `cyber add <loadout>` (a bare name, with no `--registry`), `cyber loadout remove`, `cyber loadout apply` (with or without `--undo`), `cyber review --ok`, and `cyber config set|unset` of a key in the accept table or `share_lessons`; and an agent's write (by a file tool, or a shell redirect, `cp`, `mv`, `tee`, `sed -i` and the like) under `guard/`, `accepted/`, `chips-undo/`, `skills-undo/`, `installed/`, `lessons/`, `hook-state/` or `state/` in your home, or to `groups.json`, `config.toml`, `lessons-asked.json` or `logs/person-*.jsonl` in your home. The lessons folder and `groups.json` are there so that an agent cannot plant a lesson whose guard rule you then add with `cyber guard add`; Cyber's own writes to them are not an agent's tool calls and are not stopped. Only this install's real files count: the hook's own home and both default folders (`~/.cyber` and `~/.cyber`), by their real paths. A path built from a variable (`$CYBER_HOME` or `$CYBER_HOME` in an agent's script, whose value the guard cannot know) or a `~` in a script that sets `HOME` itself does not, so an agent testing Cyber in a scratch home is not stopped. An agent never needs to accept a loosening for you, so these never stop legitimate work.

**The installed layer.** A session the launcher starts with an installed loadout (`CYBER_INSTALLED` set in the guard's environment, inherited from any ancestor) is guarded harder, from its first call. The layer is applied while the call is checked, outside the compiled rules, so `cyber accept`'s hash of your rules does not change, and it does not wait for the 30-day measurement above: you chose to start that session, and `unknown-egress` would never pass a 1% bar, since every fetch or push to a new host counts. In such a session the guard asks (and where nobody can be asked, refuses) before these calls, and names each hit `installed:<kind>`:

| Kind | Fires on |
|---|---|
| `credential-read` | the places it already covers, plus a project's `.env` and `.env.*` files |
| `remote-script`, `fresh-clone-exec` | as above |
| `guard-bypass` | any write to the files it already covers, not only one that mentions hooks or Cyber |
| `unknown-egress` | `WebFetch` of a host not on the allow list; `curl` or `wget` to such a host with any method; `git push`, `git remote add` and `git remote set-url` (unless the call names an allowed host); `gh` commands that write (`create`, `edit`, `comment`, `gist`, and `api` with `-X`, `-f`, `-F` or `--input`); `scp`, `rsync`, `sftp` and `nc` to a remote. Hosts on your allow list (`cyber guard allow host`, which waits for `cyber accept`) and loopback addresses do not fire |
| `agent-persist` | a write, by a file tool or by a redirect, `tee`, `cp`, `mv`, `ln` or `sed -i`, to an agent's skill folder, an instruction file (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`), an agent's settings or memory, a shell start-up file, `.git/hooks/`, `crontab`, `~/Library/LaunchAgents/`, `~/.config/systemd/user/`, or `instincts/` and `loadouts/` in your home |
| `agent-spawn` | a shell call that runs `claude`, `codex`, `gemini`, `cursor-agent`, `opencode`, `cyber claude` or `cyber codex` |
| `installed-exec` | a shell call that runs, or names as an argument, a file under `installed/` in your home |

The agent sees `cyber guard asks: <kind> in an installed session: <what matched>`. Every way the guard can fail refuses the call in an installed session: a timeout, rules that will not load, and a call it cannot read. If `cyber` is missing or crashes, Claude Code's hook entry decides, and it allows the call unless the guard was installed with `fail = "closed"`; `cyber doctor` names a Claude Code profile that has installed loadouts and an entry that allows calls on failure. `cyber guard status` names the layer and says whether it is in force in the current session, and `cyber guard test`, run with `CYBER_INSTALLED` set, replays your history through it and lists its most repeated reasons. Writes under `installed/` in your home are refused in every session. The layer reads one call at a time, as text, so it narrows what an installed skill can do unasked and does not contain one written to cause harm. It misses a command put together at run time (decoded text passed to `eval`, or one held in a variable); an interpreter one-liner (`python -c`, `node -e`), or a script the agent writes outside `installed/` and then runs; data sent through an allowed host, through any MCP tool, or in a DNS lookup; a language runtime that edits the files `agent-persist` lists; a `` !`command` `` line in a skill, which Claude Code runs when the skill loads without a `PreToolUse` call (so `cyber add` refuses any loadout that holds one); and anything you allow when asked.

**When the guard fails.** If Cyber is missing, crashes, or does not answer within `[guard] timeout_ms` (2,000 by default), the call proceeds and the failure is logged in `guard/failures.jsonl` in your home; `cyber doctor` counts the last day's. With `[guard] fail = "closed"` the call is refused instead: the guard's own watchdog refuses a slow call, Claude Code's hook entry gets `onFailure: "block"` for a missing or crashing Cyber (run `cyber guard install --yes` after changing `fail`; `doctor` says when the two differ), and the plugins read `fail` themselves. Gemini CLI and Codex have no such setting, so a missing Cyber there fails open. In an installed session (above) every failure the guard itself answers refuses, whatever `fail` says.

**What it keeps.** A call that matches a rule is a line in `guard/log.jsonl` in your home (0600): time, agent, session, tool, rules, decision and the command after redaction, cut to 400 characters, and in an installed session the loadout's name (`installed`). Other calls only add to a per-day count. The compiled rules hold no transcript text. The answer goes to the agent, and so to its model provider, as any tool result does; it quotes only a host or path made of plain characters, otherwise `(host not shown)`.

**It is not a security boundary.** It reads a call's text, not what the call does. A script written to a file and then run, a command decoded from base64, or an edit through a language runtime pass unseen, and anything that controls the machine can remove the hook. It makes the common agent paths to these mistakes visible, and the injected-by-text case fail visibly.

## Unattended nodes

An unattended node is a machine where agents run with nobody watching, one you applied a fleet bundle to with `cyber fleet apply --unattended` ([commands](commands.md#cyber-fleet)). The guard there fails closed and acts at once:

- **A failure refuses the call.** When the guard cannot load its rules, or a check fails or times out, the call is refused, whatever `[guard] fail` says. A `fleet/node.toml` that cannot be read counts as unattended. `cyber guard install` writes each agent's own fail-closed setting (Claude Code's `onFailure: "block"`) when it can; Codex and Gemini CLI have none, so a missing Cyber still fails open there.
- **`ask` is a `block`.** Every call on an unattended node is treated as one nobody can answer.
- **Built-in kinds act from the first call.** The 200-call measurement that holds a new rule at `warn` on your own machine needs history a fresh node does not have. A rule from the fleet acts as published: it was measured on the primary before it went out.
- **The stricter action wins.** Each call is checked against the fleet's rules and against the node's own, and the stricter answer stands.

Self-protection grows to cover what these settings rest on. The guard refuses an agent's call to:

- read or write the fleet folder in your home (`fleet/`), which holds the node's pins and copy;
- run a fleet command meant for a person: `cyber fleet mark`, `apply --replace`, `apply --remove` and `leave`, and the others the design reserves (`stop`, `settings`, `primary`, `key`, `keys`, `revoke`, `sign`, `override`, `recover`, `init`, `hooks install` and `hooks uninstall`);
- run a `cyber-sync` subcommand other than `run`, `send` and `join`;
- write the managed files on any machine: the node map under `/opt/cyber/`, Claude Code's managed-settings drop-in for Cyber, and Codex's `/etc/codex/hooks.json` and `requirements.toml`.

A person-only command also needs a terminal and refuses when an agent's marker is set. dsh, Muse Code and Command Code set no marker, so the guard's refusal is what stops them there. This keeps out mistakes and misled agents. It does not contain an agent with a shell running as you, which can still reach these files by a path the guard cannot resolve from the call's text; see [what the count does not see](limits.md#the-unguarded-count) for what goes unseen.

## The accept rule

Shared settings in `.cyber/cyber.toml` have many writers: every teammate with push access, and every agent that can edit files in the workspace. So a setting that makes Cyber stricter applies at once, and one that makes it looser waits until you accept it on your machine.

| Setting | Applies at once | Waits for `cyber accept` |
|---|---|---|
| The guard rule set, from every layer | a rule added; an action raised; an allow entry removed | an allow entry added; an action lowered; a rule removed; any edit to a `match` rule (a removal and an addition) |
| `guard_note` | | any change |
| `[guard] fail` | `open` → `closed` | `closed` → `open` |
| `[guard] timeout_ms` | | any change |
| `[team] inbox` | `shared` → `local` | `local` → `shared` |
| `min_cyber_version` | raised | lowered |

Each machine keeps what it accepted in `accepted/<workspace-id>.toml` in your home (0600), with the hash of the guard rules in force. Until you accept, the value you accepted last stays in force, and `doctor`'s `accept` row and `cyber accept --list` say "loosening waiting". A workspace you just cloned starts from the defaults, so its loosenings wait too.

To accept, run `cyber accept` yourself: it shows the list and asks. It needs a terminal on stdin and stdout and refuses when an agent's marker is set in its environment (Claude Code, Codex, OpenCode, Gemini CLI, Cursor and others set one in the commands they run); there is no `--yes`. dsh, Muse and Command Code set no marker Cyber knows, so there only the terminal check applies. An agent with a shell runs as you and can get around all of this; the rule stops the casual and the injected-by-text cases and leaves a trace in the transcript (`guard-bypass`). `cyber config set` of a setting in the table also raises `min_cyber_version` to 0.6.0, so a teammate's older Cyber refuses to write rather than ignore it.

## What limits a write

Dreaming can only change a note through one code path, and that path needs a receipt from a reviewer's confirmation:

- Every proposal is checked before review: the note must be a visible `.md` file inside `notes_dir` (symbolic links are resolved and must still lead there), the evidence must exist in the index, and a `replace` must quote evidence word for word and may not exceed half the note.
- A write happens only if the note is byte-identical to what went into the prompt.
- Before the write, the note is copied to `.cyber/snapshots/`. `cyber revert` restores it.
- `cyber revert` refuses a receipt that is not an applied confirmation, a snapshot outside `.cyber/snapshots/`, or a snapshot whose hash does not match.

A confirmed change is still a model's work, reviewed by a model. Read the reports.

Pass and persona files are text, and Cyber never executes anything a pack contains. The loader refuses symbolic links, files over 64 KiB and duplicate pass names, so a pack cannot point the model at a file elsewhere on your disk.

## What is written where

| Where | What |
|---|---|
| `index.sqlite` in your home | Redacted transcript turns. Built from the transcripts, but can hold the only copy of deleted ones: do not delete it. Never committed. |
| Your home, other files | `config.toml`, `ingest.lock`, `ingest-state.json`, `logs/`, `model-runs/<ulid>/` (one per model call, removed when it ends), `runners/<name>.canary` (a runner's last canary result) |
| `index.sqlite` in your home, table `file_stats` | Per transcript path: its size, modification time, inode, the hash ingest stored for it and the parser revisions it was judged with. Lets a tick skip a file that has not changed without reading it. No transcript text. |
| `index.sqlite` in your home, table `session_scopes` | Per indexed session: the scope ingest resolved for its folder when it first indexed it (a repository's normalised remote or main checkout path, or the folder), the folder, the repository's main checkout and when it was resolved. Paths and a remote's address, read from the folder's own git files; no transcript text. Removed with its session. |
| `index.sqlite` in your home, table `redactions` | One row per match redaction replaced in an indexed turn: the session, the turn, its role (your message, the agent's reply, a tool call or result), the kind, whether it is a published example key, and for a tool result the call that produced it. Never the value, a hash of it or its length. `secret-to-model` is built from it. Written for text ingested by Cyber 0.5.0 or later. |
| `usage.sqlite` in your home | For the last 8 days: weighted token counts per Claude Code profile, the clients' limit messages with the reset times they name, and Codex's rate-limit figure when a rollout carries one, as numbers, with the transcript paths and how far each was read. No transcript text. Derived: safe to delete. Cyber also reads one key, `cachedUsageUtilization`, from each Claude Code profile's `.claude.json`, to show the client's own usage meter and to move a runner to its fallback when that account is near its limit; it skips every other key and never writes that file. |
| `bin-path` in your home | The absolute path of the `cyber` binary, written by `cyber init`, `cyber hooks install` and `install.sh`. The Claude Code, dsh and OpenCode plugins run that path, and look on `PATH` only when the file is missing |
| `install.json` in your home | Written by `install.sh` after it checked the release against its published checksum: the version, the binary's path and its sha256. `cyber doctor` compares the binary, and the ones the hooks run, against it |
| `<account>/settings.json` (`~/.claude`, `~/.claude-*`, `$CLAUDE_CONFIG_DIR`), `~/.codex/hooks.json` (`$CODEX_HOME`), `~/.gemini/settings.json`, `~/.cursor/hooks.json` | Cyber's session hooks (three for Claude Code, Codex and Gemini CLI, one for Cursor), running Cyber by its absolute path, after `cyber hooks install`. Everything else in the file is kept. Cyber writes nothing to a project's shared `.claude/settings.json` |
| `<workspace>/.claude/settings.local.json` | Only after `cyber hooks install --workspace <dir>`: Cyber's three Claude Code hooks, running Cyber by its absolute path. Per person: Cyber adds nothing to the shared `.claude/settings.json` |
| `installed-hooks.json` in your home | The files Cyber's hooks are in and when each was installed or removed, and where you said no (`cyber hooks uninstall`). Paths and times only, no session data |
| `logs/hooks-<yyyy-mm>.jsonl` in your home | One line per hook run: the session id, agent, profile name, event, the scope's kind (repository, workspace or person), the outcome, the rule ids and note paths given and the time it took. Never a prompt, a folder or a repository's address. Months over 105 weeks old are deleted |
| `cache/rules.json` in your home | The kept rules and the ask's candidates, copied from `lessons/` so a hook need not read every lesson; derived, safe to delete |
| `hook-state/` in your home | A running session's topic state (removed after 14 days), `claims/`, which stop two copies of a hook answering one start (removed after a day), and `<session>.prompts`, the last 20 prompts you typed in an interactive Claude Code or Codex session, redacted, none older than 24 hours (the file is removed after a day) |
| `<account>/settings.json` (`~/.claude*`), `~/.gemini/settings.json` | The guard's `PreToolUse` (`BeforeTool`) entry, after `cyber guard install --yes` |
| `accepted/<workspace-id>.toml` in your home | The security settings this machine accepted, and the hash of the guard rules in force |
| `guard/` in your home | `machine.toml` (your rules), `compiled.json` (the rules in force and what waits; `compiled-<key>.json` for each `[[workspaces]]` entry), `measured.json` (the replay counts), `log.jsonl` (calls a rule matched, redacted), `failures.jsonl`, `calls/<day>` (a count, deleted after 14 days) |
| `<workspace>/.cyber/inbox/` | With a shared Inbox: each person's wording of a lesson, their counts and their decisions. No quotes, no session ids. Committed |

Everything Cyber creates in your home is private: folders 0700, files 0600, the index included. Cyber runs with a umask of 077, so files it writes elsewhere (notes, `.cyber/` records, hook files) are created 0600 too; a file that exists keeps its mode. A command that finds your home itself open to other accounts makes it 0700 and says so once; `cyber doctor` lists anything inside still readable by others, and `cyber doctor --fix-permissions` tightens it.

Proposals, receipts, review marks, pack reviews and lessons carry `cyber_version`, the version of the Cyber that wrote them. A workspace's `cyber.toml` can set `min_cyber_version`: an older Cyber then refuses to write notes or records there, or to call a model for it, and so does a Cyber that finds keys in `cyber.toml` it does not know ([Configuration](configuration.md)).
| `<workspace>/.cyber/` | Settings, the core pack, session records, proposals, receipts, reports, dream state; `snapshots/` is gitignored |
| `<notes_dir>/` | Your notes, changed only by confirmed dreaming changes or by you |
| `log_path` | The generated session log |
| `~/Library/LaunchAgents/` | The two job files, on macOS, if you run `cyber schedule install`. Elsewhere it writes nothing |

Session records, proposals and reports can hold note text, handoffs and quoted transcript text. If you commit `.cyber/` to a shared repository, treat it as you would the notes.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting on the Cyber repository (the Security tab, then "Report a vulnerability"). Do not open a public issue for a security problem. You get an acknowledgement within three days. Confirmed issues are fixed before public discussion, and reporters are credited unless they prefer not to be.

In scope: anything that gets secrets or personal data past redaction into the index, anything that lets dreaming write without a recorded review, and anything that lets a pass read or write outside its declared permissions. Vulnerabilities in the agents themselves, such as Claude Code or Codex, belong to their vendors.
