# Install

hippo is one binary. Install it with the script, with Cargo, or build it from a checkout.

## With the install script

On macOS (Apple silicon or Intel) and Linux (x86_64 or arm64):

```sh
curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/hippo/main/install.sh | sh
```

The script picks the binary for your machine from the latest [release](https://github.com/VanitasCaesar1/hippo/releases), checks it against the release's published SHA-256 (and installs nothing when it does not match), and copies it to `~/.local/bin`, without `sudo`. It records the binary's path and checksum in `~/.hippo/install.json`, which `hippo doctor` checks the binary against later, and the path in `~/.hippo/bin-path`, which the plugins run (both 0600; `HIPPO_HOME` moves them). If that folder is not on your `PATH`, it prints the line that adds it. Set `HIPPO_INSTALL_DIR` to install somewhere else, or `HIPPO_VERSION` to pick a release. The Linux binaries are static (musl), so they need no system libraries.

On macOS, when it replaces a binary that one of hippo's launchd jobs runs, it reloads that job (`launchctl bootout`, then `bootstrap`), and prints the two commands when it cannot: a job left on a replaced binary can be refused by macOS (`spawn failed`, `OS_REASON_CODESIGNING`), and the night pass stops.

## With Cargo

With Rust 1.89 or later and a C compiler (hippo builds SQLite from source; on macOS the Xcode command line tools provide one):

```sh
cargo install --locked --git https://github.com/VanitasCaesar1/hippo hippo
```

This puts a `hippo` binary in `~/.cargo/bin`. From a checkout of the repository, `cargo install --locked --path crates/hippo` does the same, and `cargo build --release -p hippo --locked` builds `target/release/hippo` without installing it.

On macOS, if the schedule runs that binary, reload its jobs after `cargo install` replaces it, or macOS can refuse to start them: `hippo schedule install` does it. `hippo doctor`'s `launchd` row names a job launchd could not start and the step that reloads it.

Check it:

```sh
hippo --version
```

```text
hippo 0.8.6
```

## In Claude Code

The repository is also a Claude Code plugin marketplace. In a Claude Code session, run:

```text
/plugin marketplace add VanitasCaesar1/hippo
/plugin install hippo@hippo
```

Then `/hippo:setup` does the first run with no terminal: it installs the binary with the script above if it is missing (after asking you), shows what [`hippo setup`](commands.md#hippo-setup) will do (the notes folder, hippo's hooks in each agent's own settings, the first index) and runs it on your yes, and offers the nightly schedule, which it adds only on a yes. Then a new session in the project starts with hippo's start block. `/hippo:ask <question>` asks whether an agent already solved something, and `/hippo:day [date]` shows a day's work. Once you have a notes folder (`hippo init`), the plugin gives every session in that workspace the start block, and every other session your machine-wide rules. It stands down where hippo's own hook is installed (which `hippo setup` does for every profile), so a session gets the block once. The plugin's hook runs the binary named in `~/.hippo/bin-path`, and looks on `PATH` only when that file is missing.

## In Codex

The repository is also a Codex plugin marketplace. In the Codex app, open **Plugins**, choose **Add a marketplace**, enter `VanitasCaesar1/hippo` as the source (leave the Git ref empty), then click **+** on hippo and start a new chat. From a terminal:

```sh
codex plugin marketplace add VanitasCaesar1/hippo
codex plugin add hippo@hippo
```

The app and the CLI share their plugins. The plugin adds one skill, `$hippo`: ask it to *set up hippo for this project* and it installs the binary with the script above if it is missing (after asking you), creates the notes folder, adds hippo's Codex hooks, indexes the history already on the machine, and offers the nightly schedule, which it adds only on a yes. Codex lists the new hooks for review at its next start; they run once you trust them there (or with `/hooks`). The same skill asks past sessions (*has any agent already solved this?*), prints a brief for a task, and walks the Inbox. The plugin carries no hooks or MCP server of its own. To update it: `codex plugin marketplace upgrade hippo`; to remove it: `codex plugin remove hippo@hippo` and `codex plugin marketplace remove hippo`.

## In Cursor, Gemini CLI and other agents

Install the binary as above, then give the agents hippo's notes:

```sh
hippo hooks install                           # every agent on this machine: Claude Code (every profile), Codex, Gemini CLI, Cursor
hippo hooks install --agent gemini            # or one agent: Gemini CLI's start block and first-prompt notes
hippo hooks install --agent cursor            # Cursor: the start block in each new chat
hippo mcp install --client cursor --write     # any MCP client: hippo's tools (prints the entry without --write)
```

`hippo hooks install` writes into each agent's own settings, so it works from any folder. [`hippo hooks`](commands.md#hippo-hooks) lists every file it touches. `hippo mcp install` takes `cursor`, `claude-desktop`, `gemini`, `windsurf`, `zed`, `vscode` or `claude-code`; [Any MCP client](mcp.md) lists each client's file and what the tools return. Restart the agent afterwards.

OpenCode and dsh have plugins that ask hippo for the start block at each session start; they need no hook file. See [`plugins/opencode`](https://github.com/VanitasCaesar1/hippo/blob/main/plugins/opencode/README.md) and [`plugins/dsh`](https://github.com/VanitasCaesar1/hippo/blob/main/plugins/dsh/README.md).

## Requirements

- For dreaming, and for `hippo ask`'s written answers, a model command. The default is the `claude` CLI (Claude Code), signed in. You can set another command; see [Configuration](configuration.md).
- Every command is meant to run on macOS and Linux; [Limits](limits.md) says how far Linux is tested. Scheduling installs launchd jobs on macOS. Elsewhere `hippo schedule install` prints cron and systemd lines for you to copy.

## Hippo.app, retired

Earlier versions had a desktop app, Hippo.app, installed with `hippo app install` or `install.sh --app`. It is retired: hippo no longer builds, downloads or updates it, and `install.sh --app` installs the CLI alone. If you installed it, quit it and drag `~/Applications/Hippo.app` to the Trash; it reads only your files, so nothing else needs undoing. Everything it showed is on the command line. A new desktop app comes with hippo 1.1 ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/desktop.md)).

## macOS notes

`hippo schedule install` writes launchd jobs that run the absolute path of the binary that ran the install. If you later move or reinstall hippo to another path, run `hippo schedule install` again.

If your workspace or your transcripts are on an external volume, the first launchd run asks for access to "files on a removable volume". See [Scheduling on macOS](scheduling.md) for what that means and how to answer it.

## Removing hippo

Remove its hooks first, while hippo still runs, from a terminal:

```sh
hippo hooks uninstall --all
```

It takes hippo's entries out of every agent's settings, keeps everything else in those files, and records your no in `~/.hippo/installed-hooks.json`. It leaves `hippo guard check` entries alone. It also lists any project copy of the hooks it leaves in a project's `.claude/settings.local.json`; `hippo hooks uninstall --workspace <folder>` removes one. Then:

- Remove the guard, if you installed it: `hippo guard uninstall --yes` takes it out of every Claude Code account's `settings.json`. Add `--agent gemini`, `--agent codex` or `--agent cursor` for those agents. Without `--yes` it only lists the files.
- Remove hippo's MCP server, if you ran `hippo mcp install --write`. There is no `mcp uninstall`: open each client's file from the table below, and delete the `hippo` entry under its servers key (`mcpServers`, or `context_servers` in Zed). For Claude Code, run `claude mcp remove --scope user hippo`. Delete the `*.hippo-backup-*` copies it left beside those files if you don't want them.
- Remove the scheduled jobs: `hippo schedule uninstall`.
- Remove the plugins you added: the Claude Code plugin from `/plugin`, the Codex plugin (`codex plugin remove hippo@hippo`, then `codex plugin marketplace remove hippo`), and the OpenCode and dsh plugins ([OpenCode](https://github.com/VanitasCaesar1/hippo/blob/main/plugins/opencode/README.md), [dsh](https://github.com/VanitasCaesar1/hippo/blob/main/plugins/dsh/README.md) say how).
- Delete the binary (`~/.local/bin/hippo`, or where you installed it) and, if you want to drop its data, `~/.hippo`.

**Why the hooks come first.** Each hook runs hippo by its absolute path. Delete the binary first and every session of every agent you hooked tries to run a program that is gone, at each start, prompt and end. The session carries on without a block and shows a hook error that does not block it, but hippo is no longer there to remove the entries. A Homebrew or `cargo` uninstall does the same, so run `hippo hooks uninstall --all` before `brew uninstall hippo` or `cargo uninstall hippo`.

**If hippo is already gone.** Take the entries out by hand. Open each of these files that exists, find the entries whose command ends in `hippo hook session-start`, `hippo hook prompt` or `hippo hook session-end` (with `--agent codex`, `--agent gemini` or `--agent cursor` after it for those agents, or `session-start --rules-only` for the old rules-only entry), and delete them. Leave the rest of the file as it is.

| Agent | File | Where the entries are |
|---|---|---|
| Claude Code | `settings.json` in each profile folder: `~/.claude`, each `~/.claude-*`, and `$CLAUDE_CONFIG_DIR` if you set it | `hooks.SessionStart`, `hooks.UserPromptSubmit` and `hooks.SessionEnd` |
| Claude Code, older versions | `.claude/settings.local.json` in the project (and, before 0.5.0, `.claude/settings.json`) | the same three |
| Codex | `~/.codex/hooks.json`, or `$CODEX_HOME/hooks.json` | the same three, each with `--agent codex` |
| Gemini CLI | `~/.gemini/settings.json` | `hooks.SessionStart`, `hooks.BeforeAgent` and `hooks.SessionEnd`, each named `hippo-session-start`, `hippo-prompt` or `hippo-session-end` |
| Cursor | `~/.cursor/hooks.json` | `hooks.sessionStart` |
| MCP: Cursor | `~/.cursor/mcp.json` | `mcpServers.hippo` |
| MCP: Claude Desktop | `~/Library/Application Support/Claude/claude_desktop_config.json` on macOS, `~/.config/Claude/claude_desktop_config.json` elsewhere | `mcpServers.hippo` |
| MCP: Gemini CLI | `~/.gemini/settings.json` (the same file as its hooks) | `mcpServers.hippo` |
| MCP: Windsurf | `~/.codeium/windsurf/mcp_config.json` | `mcpServers.hippo` |
| MCP: Zed | `~/.config/zed/settings.json` | `context_servers.hippo` |
| MCP: VS Code (Copilot) | `~/.copilot/mcp-config.json`, or `$COPILOT_HOME/mcp-config.json` | `mcpServers.hippo` |
| MCP: Claude Code | its own state file, not hippo's to edit | `claude mcp remove --scope user hippo` |

In Claude Code's and Codex's files an entry looks like this; delete the whole group (`{ "hooks": [...] }`) that holds it, unless the group holds another tool's hook too, in which case delete only hippo's:

```json
{ "hooks": [{ "type": "command", "command": "/Users/you/.local/bin/hippo hook session-start" }] }
```

`hippo hooks status` shows a row whose entry names a missing binary as `broken`. Cursor's has no group around it: `{ "command": "/Users/you/.local/bin/hippo hook session-start --agent cursor" }`. If a `hooks` list ends up empty, delete it too. Entries that run `hippo guard check` belong to the guard; remove them the same way if you cannot run `hippo guard uninstall`. In the MCP rows, delete only the `hippo` entry under the key and leave the other servers. OpenCode and dsh keep hippo as a plugin entry, not a hook: remove it as their READMEs say.

## Next

Run `hippo`. It finds the history your agents left on this machine (Claude Code, Codex, DeepSeek Harness, OpenCode, Muse Code, Command Code, Cursor and Gemini CLI), indexes it and shows the last active day. Then go to the [Quick start](quick-start.md).
