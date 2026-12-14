# Is it safe?

Cyber puts hooks in your agents, can serve an MCP server, runs a binary on a schedule if you ask, and runs a model at night. This page lists exactly what each of those does, so you can decide. It is kept true by a test, `crates/cyber/tests/is_it_safe.rs`, which fails when the code gains a hook, an MCP tool, a program it starts or an outbound host that this page does not name.

Short version: Cyber's own code has no HTTP client and opens no network connection. Everything it writes is under your home (`cyber doctor` shows where it is), your project's `.cyber/` and notes folder, and the agent settings files listed below. Data leaves your machine only through the model command you configure (by default your own `claude -p`, with no tools), `git` when you fetch a pack, and `curl` when you install Cyber or run `cyber app install` or `cyber app update`.

## Hooks

Hooks are added only by commands you run (`cyber setup --yes`, `cyber hooks install`, `cyber guard install --yes`) or by installing the Claude Code plugin. By default they go in each agent's own user-level settings, not in a project's, and `cyber hooks uninstall --all` removes them. The one opt-in that writes into a project is `cyber hooks install --workspace <dir>`, which writes `<dir>/.claude/settings.local.json` (personal, not committed). Every hook runs the binary, `cyber`, by its absolute path, never a bare name from `PATH`, and a hook never fails your session: on any error it prints nothing, exits 0 and leaves a line in the hook log. No hook calls a model.

### Session hooks (`cyber hooks install`, `cyber setup`)

The hooks are installed everywhere at once: `cyber hooks install` (`--all`, which a bare install means) writes them to every Claude Code profile and to each other agent's file that exists on the machine, `--agent <name>` limits it to one, and `cyber hooks uninstall --all` removes them. It also writes `installed-hooks.json` (the files Cyber wrote to, when, and where you said no) and `bin-path` in your home. It removes an exact copy of the old project hooks from the workspace's `.claude/settings.local.json`, asking first on a terminal, and lists any other it finds without touching it. Cyber never adds a hook to a project's shared `.claude/settings.json`; `--workspace --yes` only takes Cyber's old entries out of it.

| Agent | File | Event | Runs |
|---|---|---|---|
| Claude Code | `settings.json` of every profile: `$CLAUDE_CONFIG_DIR`, `~/.claude`, each `~/.claude-*` that has a `settings.json` or `projects/` | `SessionStart` | `cyber hook session-start` |
| | | `UserPromptSubmit` | `cyber hook prompt` |
| | | `SessionEnd` | `cyber hook session-end` |
| Codex | `$CODEX_HOME/hooks.json` (`~/.codex/hooks.json`); runs only once you trust it in Codex's review | `SessionStart` | `cyber hook session-start --agent codex` |
| | | `UserPromptSubmit` | `cyber hook prompt --agent codex` |
| | | `SessionEnd` | `cyber hook session-end --agent codex` |
| Gemini CLI | `~/.gemini/settings.json` | `SessionStart` | `cyber hook session-start --agent gemini` |
| | | `BeforeAgent` | `cyber hook prompt --agent gemini` |
| | | `SessionEnd` | `cyber hook session-end --agent gemini` |
| Cursor | `~/.cursor/hooks.json` | `sessionStart` | `cyber hook session-start --agent cursor` |
| Claude Code, rules only (written by an earlier `cyber hooks install --user`; `cyber hooks install` replaces it with the full hook) | `$CLAUDE_CONFIG_DIR/settings.json` (`~/.claude/settings.json`) | `SessionStart` | `cyber hook session-start --rules-only` |
| Claude Code plugin | `plugin/hooks/hooks.json`, inside the plugin | `SessionStart` | `cyber hook session-start --plugin` (the binary named in `bin-path` in your home) |

What they read and write:

- **session-start** reads the hook's JSON on stdin (session id, working directory), your notes and your home. It prints the start block (the entry note, the required notes, the rules you kept) for the agent to add to the session. For Claude Code, Codex and Gemini CLI it writes one session record, `<project>/.cyber/sessions/<id>.json`, which is ignored by git, and a small state file, `hook-state/<id>.json` in your home (prompt count, the words of recent prompts, what was given; removed after 14 days). The hook reads the session's folder, by reading files (it runs no `git`), to decide whether the workspace serves the session. For a session outside Cyber's workspace it prints only your machine-wide rules and writes no record. The old `--rules-only` entry does the same, and stands down when the full hook is in the profile.
- **prompt** on the first prompt prints the notes relevant to the task and adds the task to the same record. On a later prompt it prints something only when the topic changed (new words, at least 5 prompts since the last time): the notes and kept rules for the new topic not given yet.
- **Chips**, only while `chips/` in your home exists. A prompt whose first line is `chip: <name>` prints that chip (one of your own files, not redacted) or one line saying why it can't, and the hook writes `hook-state/chips/<id>.json` in your home (the session's chip, removed after 90 days). A session start after a compaction or resume prints the chip the session had. A prompt with no chip line does one `stat` of the folder and one read of the `CYBER_CHIP` environment variable, and nothing more, until you set a default: a chip for a profile or a folder in `chip_defaults` in `config.toml` (which only you, at a terminal, can change with `cyber config add chip_defaults`), or `CYBER_CHIP`. Then a session's first prompt that names no chip gets that chip, one of your own files, and the state file also records how the chip came (`default`) and where the default came from (`env`, `project` or `profile`); a session whose first prompt or resume settled without a chip leaves a state file with no chip and no more. Whoever sets a default can pick one of your chips, never text of their own. While you have turned on `scorecard_holdout` (only you, at a terminal, can), one default pick in two on Claude Code and Codex, chosen by a hash of the session's id, gets one line for the model in place of its chip (it says the session runs without a chip and asks the agent not to mention that); the state file then keeps the withheld chip's name as `held_out` and the arm as `arm`. A chip you name with a `chip:` line is never withheld.
- **Writing a chip**, only for you. Cyber writes a chip through `cyber chip write` and `cyber chip undo` (each refuses an agent's marker and a missing terminal, shows the whole change as a diff, and asks before it writes) or the desktop app's confirmation sheet, and never on an agent's say-so; it never creates the chips folder. It keeps one undo copy of the last write of each chip in `chips-undo/<name>.json` in your home (your own chip text; removed after 90 days) and one line per write or undo in `logs/person-<yyyy-mm>.jsonl` in your home (the chip's name, sizes and hashes, never its text; months that ended more than 105 weeks ago are deleted). The guard refuses an agent's call to either command and an agent's write to `chips-undo/` or the write log. It does not stop an agent writing the chips folder with its own file tools, as it can write your `CLAUDE.md`; and the check is no defence against an agent that runs the command in a pseudo-terminal with its markers removed, so the write log is a record for you, not proof.
- **Installing a first-party loadout**, only for you. `cyber add <name>` and `cyber loadout remove <name>` (each refuses an agent's marker and a missing terminal, and `add` shows every file's name and size, every skill's description, every flagged line and every file that isn't Markdown or plain text in full before you type the loadout's name) write only inside `installed/loadouts/` in your home: a read-only copy of a loadout carried in the binary, with a receipt (`origin.json`), made through a temporary folder and a swap under a lock at `installed/.lock`. Each install, update and removal adds one line to `logs/person-<yyyy-mm>.jsonl` in your home (the loadout's name and the content hashes). Cyber fetches nothing and writes nothing into an agent's skill folder or settings. The review sends the loadout's own files to your review runner and nothing of yours. This release lists no loadout, delivers none to an agent, and does not yet make the guard stricter for a session that has one; the guard doesn't yet refuse an agent's call to either command, so those two commands rely on their own refusal of an agent's marker and a missing terminal.
- **Turning a Claude Code skill on or off**, only for you. `cyber skills set <name> on|off --agent claude-code` and `cyber skills undo` (each refuses an agent's marker and a missing terminal, shows the one key it changes and the file it lands in, never the rest of the file, and asks before it writes), or the desktop app's confirmation sheet. Cyber writes one key in a Claude Code profile's `settings.json`: `skillOverrides.<name>`, set to `"off"` or removed, and nothing else in that file; it never writes `"name-only"` or `"user-invocable-only"`, a permission rule or any other key, and it refuses a file that isn't strict JSON, a Claude Code older than 2.1.129, a name that isn't one of your own skills, and a file that changed since it was read. It takes the same per-profile lock that `cyber hooks install` and the Repair plans take. It keeps one undo record per profile, `skills-undo/claude-code-<profile>.json` in your home (the one value, no path and none of the file; removed after 90 days), and adds one line per write or undo to `logs/person-<yyyy-mm>.jsonl` in your home (the profile, the skill's name and the two values). The guard refuses an agent's call to either command and an agent's write to `skills-undo/`. It does not stop an agent editing `settings.json` with its own file tools, as it can edit your `CLAUDE.md`, and the check is no defence against an agent that runs the command in a pseudo-terminal with its markers removed.
- **Every run**, whether it gave a block or nothing, adds one line to the month's hook log, `logs/hooks-<yyyy-mm>.jsonl` in your home: the session id, the agent, the profile's name, the event, the kind of scope (repository, workspace or person), the outcome and why, which rules and notes it gave, its size and its time, and, for a chip, its name and how it came (`named`, `default`, `held-out`, `restored`, `refused`, `over-cap`, `unreadable` or `no-such-chip`), and, for a session drawn into an arm of the holdout, the arm (`chip` or `holdout`). Never your prompt, the folder, a default's folder or where it came from, or a repository's address. A short-lived file under `hook-state/claims/` in your home (removed after a day) keeps a second copy of a hook from answering the same start. Months that ended more than 105 weeks ago are deleted at a session start. Cyber used to write `logs/injections.jsonl` in your home; it still reads that file and deletes it 105 weeks after its last write.
- **session-end** marks the record ended. For Codex and Gemini CLI it reads the session's transcript (read only) to keep the last answer as the handoff.
- **The Cursor hook and the plugin's hook** print the start block (outside the workspace, the machine rules) and write only the hook log line. The plugin's hook stands down when the session's profile or a project's settings file already runs Cyber's own hook, so a session gets the block once.

### The guard (`cyber guard install --yes`)

Off until you install it. A rule warns, asks or blocks at its action once it is measured on your own history; until then it only flags. It always refuses calls that would switch the guard itself off. Where an agent cannot ask you, an `ask` is a refusal.

| Agent | File | Event | Runs |
|---|---|---|---|
| Claude Code | each account's `settings.json` (`$CLAUDE_CONFIG_DIR`, `~/.claude`, `~/.claude-*`) | `PreToolUse` | `cyber guard check --agent claude-code` |
| Codex | `$CODEX_HOME/hooks.json` | `PreToolUse` | `cyber guard check --agent codex` |
| Gemini CLI | `~/.gemini/settings.json` | `BeforeTool` | `cyber guard check --agent gemini` |
| Cursor | `~/.cursor/hooks.json` | `preToolUse` | `cyber guard check --agent cursor` |

`guard check` reads the tool call on stdin and the compiled rules, answers within its time limit, uses no model, and writes only under `guard/` in your home (its log, failures and per-day call counts). It keeps a command and a path, never a secret's value. The OpenCode and DeepSeek Harness plugins can run the same check if you turn `guard` on in their settings.

### Managed hooks on a shared machine (the fleet node install)

For an unattended node, an administrator can have Cyber's hooks written once for every user of the machine, in the places the agents read as managed policy. This is the one thing Cyber does as root, and it is a step an administrator runs with `sudo`. The writer is in the code and a test covers it; no released command runs it yet, so nothing below is written on your machine today.

| Agent | File (root-owned, mode 0644) | Event | Runs |
|---|---|---|---|
| Claude Code | `managed-settings.d/50-cyber-fleet.json` in Claude Code's managed folder (`/etc/claude-code/`, or `/Library/Application Support/ClaudeCode/` on macOS), and the plugin `cyber-node` under `/opt/cyber/claude` (a marketplace file, `plugin.json` and `hooks/hooks.json`) | `SessionStart` | `cyber hook session-start --agent claude-code --managed` |
| | | `UserPromptSubmit` | `cyber hook prompt --agent claude-code --managed` |
| | | `SessionEnd` | `cyber hook session-end --agent claude-code --managed` |
| | | `PreToolUse` | `cyber guard check --agent claude-code --managed` |
| Codex | `/etc/codex/hooks.json`, Cyber's entries only; other entries are kept | `SessionStart` | `cyber hook session-start --agent codex --managed` |
| | | `UserPromptSubmit` | `cyber hook prompt --agent codex --managed` |
| | | `SessionEnd` | `cyber hook session-end --agent codex --managed` |
| | | `PreToolUse` | `cyber guard check --agent codex --managed` |

- **Who they act for.** `/opt/cyber/managed.toml`, the node map the same step writes last, lists the users whose rules apply, by numeric uid, with each one's Cyber home and whether the node is unattended. Its path is fixed in the binary; no flag or variable changes it. A `--managed` hook run by a user who is not in the map, or on a machine with no map, prints nothing and exits 0, so a person's own sessions are untouched.
- **What they do for a listed user.** Before anything else runs, the process sets its own `HOME` to the user's home from the password database and `CYBER_HOME` to the mapped home, and removes `CODEX_HOME`, so a variable the agent sets cannot point the rules elsewhere. The user's own hooks and `cyber guard check` without the flag take the same home. The guard then treats every call as headless and fails closed, whatever the user's `node.toml` says, and its time limit is no longer than the map's. A broken map or a mapped home with no `node.toml` blocks calls in `guard check` and leaves the start-block hooks silent.
- **What the step writes besides the files above.** `/etc/codex/requirements.toml` with only `[features] hooks = true`, and only when that file does not exist; the folders `/opt/cyber/claude` and `/etc/codex` if missing; and `/opt/cyber/managed.toml`. It reads no file in any user's home, replaces only files whose bytes it wrote, and removes only what it wrote when it is undone.
- **What it reads to report.** `cyber hooks status` adds one row per managed agent, derived when it runs and never written into a home: whether the files match the node map, and whether an administrator's policy lets them run. The policy check reads the managed-settings files above, `/etc/codex/requirements.toml`, a user's `.codex/config.toml`, and, on macOS, the managed-preferences plists through `plutil` (see Programs Cyber starts). It runs `sudo -n` only to say whether an agent user could change root-owned files (see the same table).

### The other plugins

- **Codex plugin** (`plugins/codex`): one skill, no hooks and no MCP server. The skill runs Cyber's own commands and asks before installing or scheduling anything.
- **OpenCode and DeepSeek Harness plugins**: no hook file; each runs `cyber hook session-start --agent opencode` (or `dsh`) at a session start and prints what it returns. That run is read-only except for its line in the hook log; an older Cyber gets `cyber context` instead. They run `cyber ask --sources-only` and `cyber show day` as tools, with `execFile`, never a shell. While you have a chips folder, OpenCode's plugin also runs `cyber hook prompt --agent opencode` for a message whose first line is `chip:` (and for no other), which writes that session's chip state (`hook-state/chips/`) and one line in the hook log, and gives the model a `cyber_chip` tool that runs `cyber chip show <name>`; the plugin itself reads only whether the chips folder exists.

## The MCP server (`cyber mcp`)

JSON-RPC over stdio: it listens on no port. `cyber mcp install --client <client>` prints the configuration; with `--write` it adds it to that client's file and keeps a backup copy.

| Tool | Does |
|---|---|
| `cyber_context` | The start block. Read-only. |
| `cyber_recall` | Searches indexed turns. Read-only. |
| `cyber_ask` | Ranked past sessions and notes, with no model call. Read-only. |
| `cyber_day` | A day's sessions. Read-only. |
| `cyber_incidents` | What went wrong. Read-only. |
| `cyber_chip` | Listed only while `chips/` in your home exists. Returns your own chip file, not redacted. Read-only. |
| `cyber_note_correction` | Listed only with `--allow-write`. Drafts a lesson from a correction you report and runs the lesson reviewer (one model call); it lands in your Inbox, never straight in a note. |

Every answer is redacted before it is sent to the client, except `cyber_chip`'s, which is your own file. Its control characters are still escaped.

## Programs Cyber starts

Cyber starts no program from a hook except itself. The commands below start other programs, each for the reason given.

| Program | Started by | For |
|---|---|---|
| The model command (`claude` by default) | `cyber dream` (also `--dry-run` and the scheduled one), `lessons scan`, `lessons propose`, `ask` without `--sources-only`, the pack review in `add` and `packs update`, the loadout review in `add`, `eval --with-model`, `doctor --model`, MCP `cyber_note_correction` | The night pass, rule drafts, their reviews and written answers |
| `sandbox-exec` (macOS) or `bwrap` (Linux) | the model command | A file sandbox around it (see below) |
| `git` | `cyber add` and `packs update` from a URL, and `cyber add` updating a first-party loadout (for the diff); `doctor`; team lessons | Fetching a pack over https with hooks off (`init --bare`, `fetch --depth 1`, `ls-tree`, `cat-file`, `diff --no-index`); `rev-parse`, `ls-files`, `check-ignore` for checks; `log -1` and `config user.email` to say who shared a lesson; `remote get-url` |
| `launchctl`, `id` | `cyber schedule install`, `uninstall`, `status`; `cyber doctor`; `install.sh` | Loading and unloading the two launchd jobs, `dev.cyber.ingest` and `dev.cyber.dream`, for your user; `doctor` reads each installed job's state (`launchctl print`); `install.sh` reloads a job that runs the binary it replaced |
| `plutil` | `cyber add`, `install.sh`; the fleet hooks policy check (`policy.rs`, in `fleet/managed/`) | Reading which binary the scheduled night pass runs; reading an administrator's managed-preferences plists for Claude Code and Codex, with a 2-second timeout |
| `curl`, `codesign`, `spctl`, `plutil`, `ditto`, `osascript`, `ps`, `sysctl` | `cyber app install`, `update`, `rollback`, `status` and `uninstall` (macOS only), all started by absolute path from one place (`tools.rs`, in `app_install/`) | `curl` fetches a release from `github.com` (see Network); `codesign --verify` and `spctl --assess` check the downloaded app is signed by the Cyber project's Developer ID and accepted as notarised (`spctl` may ask Apple about the app's ticket); `plutil` reads the app's `Info.plist`; `ditto` unpacks the zip and copies the previous app; `osascript` asks Cyber.app to quit, only after you say yes; `ps` finds whether Cyber.app is open or a lock's process is alive; `sysctl` tells Apple silicon from Intel |
| `sudo` | the fleet hooks check for an agent user that can use `sudo` without a password (`sudo.rs`, in `fleet/managed/`) | `sudo -n true` as that user, or `sudo -n -l -U <user>` as root; the output is parsed and nothing else is run |
| `claude` (found at a fixed path, or by your login shell's `command -v claude`) | `cyber skills`, `skills set` and `skills undo`, and the desktop app's skills page | `claude --version`, with a 2-second timeout, to check the version supports the skill switch; the login shell runs `command -v claude` only when no fixed path holds it. Nothing is sent, and a failure leaves the skills read-only (`claude.rs`, in `skills/`) |
| `claude` and `codex` (the first executable of that name on `PATH` that is not Cyber's own binary) | `cyber claude` and `cyber codex` | The agent itself: Cyber replaces its own process with it (`exec`), with your arguments, and with a loadout's `--settings` or `-c` flags added when one applies. Nothing is sent by Cyber, and nothing is kept running (`launch.rs`) |
| `claude --version`, `codex --version` | `cyber doctor`, only when you have loadouts or a default | Checks the agent on `PATH` is new enough for the launcher, with a 2-second timeout (`claude.rs`, in `skills/`) |
| Cyber itself | `cyber setup` (`init`, `hooks install`, `ingest`) | Running Cyber's own steps |

Programs Cyber starts by a name it does not hard-code: the model command and any `[runners]` you configure (`model.rs`), the Cyber binary (`setup.rs`), the copy `cyber onboard install` places, run once with `--version` before it is recorded (`install.rs`, in `onboard/`), the programs `cyber app` starts (`tools.rs`, in `app_install/`), `plutil` for the fleet hooks policy check (`policy.rs`), `claude --version` and the login shell (`claude.rs`, in `skills/`), and the agent `cyber claude` and `cyber codex` start (`launch.rs`).

### The model call

By default the night pass and written answers run:

```text
claude -p --no-session-persistence --setting-sources "" --tools "" --strict-mcp-config --system-prompt <Cyber's prompt> --output-format json
```

under your own Claude login: no tools, no MCP servers, none of your settings, nothing saved to your history. The prompt goes in on stdin and marks every piece of transcript and note text as untrusted data. The environment is cleared to a short list (`PATH`, `HOME`, locale, proxy and certificate variables, and for `claude` its own login and provider variables). On macOS it runs inside `sandbox-exec`, which denies reading your home folder, Cyber's home and the workspace and writing anywhere but its run folder, temporary folders and Claude's own account files; on Linux inside `bwrap` when available. The sandbox narrows what an injected instruction could reach; it is not a security boundary, and network stays open because the model needs it. A model command you set yourself in the older `model_command` key runs without the sandbox and with your whole environment, as before 0.5.0; `[runners]` sandbox a `command` runner unless you set `allow_unsandboxed`.

What the model is sent: excerpts of the day's sessions (redacted at index time, by pattern: keys, tokens, emails and more; best effort) and the notes being checked.

## Network

Cyber's own code opens no connection; none of the CLI's crates depend on an HTTP client. Through the programs above:

- **The model command** reaches its provider (Anthropic for `claude`), under your login.
- **`git`** reaches the pack's host over https only (`protocol.allow=never`, `https` allowed).
- **`curl`**, in `install.sh` and in `cyber app install` and `cyber app update`, reaches `github.com` (and `raw.githubusercontent.com` from `install.sh`). `cyber app` asks `github.com` for the latest release's address and downloads the release's app zip and its `.sha256`, only when you run one of those two commands. It sends no data from your home, only the request a browser would send for the same address. `CYBER_BASE_URL` can point it at a folder, `file://` or `http://127.0.0.1` for tests. **`spctl`** may ask Apple whether the downloaded app's notarisation ticket is valid.

Hosts that appear in Cyber's code: `github.com` (release downloads and pack and pull-request links), `www.apple.com` (the doctype line of a launchd plist; never fetched), `127.0.0.1` (the loopback address `CYBER_BASE_URL` may name for tests), and `example.com` in placeholders. There is no telemetry, no crash reporting and no update check: `cyber app install` and `update` fetch a release only when you run them, and nothing checks on its own.

## Agent memories Cyber can read

`cyber lessons sources` lists the rules files and memories of your agents that Cyber finds by name: each Claude Code account's `CLAUDE.md` and its auto-memory files, `$CODEX_HOME/AGENTS.md`, `~/.cursor/rules/`, `~/.gemini/GEMINI.md`. Listing them reads folder names only. Cyber reads a source's files only after you turn it on (`cyber lessons sources --on <id>`, in a terminal; the guard blocks an agent's attempt), never writes them, and sends their rule lines, redacted, only to your lessons and review runners, as it sends transcript quotes ([remember.md](designs/remember.md#rules-from-where-they-already-live)).

## Files written outside your home and your project

- The hooks files above, merged with what is there (written atomically; a file that is not a JSON object is refused and left alone). `cyber hooks uninstall` removes only Cyber's entries.
- The managed hook files above (`/etc/claude-code/`, `/opt/cyber/`, `/etc/codex/`), by an administrator's `sudo` step only.
- `~/Library/LaunchAgents/dev.cyber.ingest.plist` and `dev.cyber.dream.plist`, by `cyber schedule install` only.
- MCP client files, by `cyber mcp install --write` only, with a backup.
- `~/.local/bin/cyber`, by `install.sh`.
- `/Applications/Cyber.app` and `/Applications/.cyber-staging/` (its work folder, removed when a command ends), by `cyber app install`, `update`, `rollback` and `uninstall` only; they refuse under an agent. The record and the previous copy are under `app/` in your home. A download made with `curl` carries no quarantine mark, so `spctl` is the notarisation check on this path.
- `cyber stats repeats --sample <n> --out <path>` writes two new files, 0600, and only where you point `--out`: the sample at `<path>` and the key beside it as `<name>.key.json`. The sample holds redacted quotes of your own corrections; the key holds ids, times, causes and the group's rule, no quotes of yours. It never replaces a file, creates no folder, and refuses a folder inside a git work tree or your workspace.
- In your project, by `cyber init` (and `cyber setup`): the notes folder and a starter entry note if missing, `.cyber/` with its own `.gitignore`, one line in `.gitignore` and one in `.gitattributes`.

## Checksums

`install.sh` checks the downloaded release against its published `.sha256` before installing, then records in `install.json` in your home (mode 0600) the version, the binary's path and its sha256, and the asset's sha256. `cyber doctor` compares it with what is on disk (its `install` row), and warns when a hook or `bin-path` names a different binary.

To check by hand:

```sh
shasum -a 256 ~/.local/bin/cyber            # compare with "sha256" in ~/.cyber/install.json
curl -fsSL https://github.com/VanitasCaesar1/cyber/releases/download/v<version>/cyber-<version>-<target>.tar.gz.sha256
cyber doctor
```

## What Cyber never does

- It never runs `git commit`, `git push`, `git add` or `git pull`, and never commits your notes for you.
- It never writes into an agent's transcript or session; it reads them.
- It never schedules anything you did not run `cyber schedule install` for, and `cyber setup` never does.
- It never changes a file's quarantine attribute or other extended attributes. Nothing a person runs needs `sudo`; the only use of `sudo` is an administrator's own step that writes the managed hook files above (and `sudo -n` to check whether an agent user has it).
- It never sends telemetry or checks for updates.
- No hook calls a model, and no change reaches a note without a second model's confirmation recorded as a receipt.
- It never writes an agent's memory or rules files (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, Cursor rules, auto-memory).
- It never writes Codex's `config.toml` or the trust Codex keeps for hooks: trusting Cyber's hooks is your decision in Codex.

Found something this page gets wrong? Report it privately: [SECURITY.md](../SECURITY.md).
