# Install

Cyber is one binary. Install it with the script, with Homebrew, with Cargo, or build it from a checkout.

## With the install script

On macOS (Apple silicon or Intel) and Linux (x86_64 or arm64):

```sh
curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | sh
```

The script picks the binary for your machine from the latest [release](https://github.com/VanitasCaesar1/cyber/releases), checks it against the release's published SHA-256 (and installs nothing when it does not match), and copies it to `~/.local/bin`, without `sudo`. It records the binary's path and checksum in `install.json` in your home (`cyber doctor` shows where it is), which `cyber doctor` checks the binary against later, and the path in `bin-path` there, which the plugins run (both 0600; `CYBER_HOME` moves your home). If that folder is not on your `PATH`, it prints the line that adds it. Set `CYBER_INSTALL_DIR` to install somewhere else, or `CYBER_VERSION` to pick a release. The Linux binaries are static (musl), so they need no system libraries.

On macOS, when it replaces a binary that one of Cyber's launchd jobs runs, it reloads that job (`launchctl bootout`, then `bootstrap`), and prints the two commands when it cannot: a job left on a replaced binary can be refused by macOS (`spawn failed`, `OS_REASON_CODESIGNING`), and the night pass stops.

## With Homebrew

On macOS (Apple silicon or Intel) and Linux (x86_64 or arm64):

```sh
brew install vanitascaesar1/tap/cyber
```

The formula installs the same release binaries the script does, checked against their SHA-256, into Homebrew's `bin`. `brew upgrade cyber` takes the next release once the tap has it. Before `brew uninstall cyber`, run `cyber hooks uninstall --all` ([Removing Cyber](#removing-cyber) says why).

## With Cargo

With Rust 1.89 or later and a C compiler (Cyber builds SQLite from source; on macOS the Xcode command line tools provide one):

```sh
cargo install --locked --git https://github.com/VanitasCaesar1/cyber cyber
```

This puts the `cyber` binary in `~/.cargo/bin`. From a checkout of the repository, `cargo install --locked --path crates/cyber` does the same, and `cargo build --release -p cyber --locked` builds `target/release/cyber` without installing it.

On macOS, if the schedule runs that binary, reload its jobs after `cargo install` replaces it, or macOS can refuse to start them: `cyber schedule install` does it. `cyber doctor`'s `launchd` row names a job launchd could not start and the step that reloads it.

Check it:

```sh
cyber --version
cyber --version
```

Each prints the version, under the name you ran it as:

```text
cyber 1.0.0
cyber 1.0.0
```

## In Claude Code

The repository is also a Claude Code plugin marketplace. In a Claude Code session, run:

```text
/plugin marketplace add VanitasCaesar1/cyber
/plugin install cyber@cyber
```

Then `/cyber:setup` does the first run with no terminal: it installs the binary with the script above if it is missing (after asking you), shows what [`cyber setup`](commands.md#cyber-setup) will do (the notes folder, Cyber's hooks in each agent's own settings, the first index) and runs it on your yes, and offers the nightly schedule, which it adds only on a yes. Then a new session in the project starts with Cyber's start block. `/cyber:ask <question>` asks whether an agent already solved something, and `/cyber:day [date]` shows a day's work. Once you have a notes folder (`cyber init`), the plugin gives every session in that workspace the start block, and every other session your machine-wide rules. It stands down where Cyber's own hook is installed (which `cyber setup` does for every profile), so a session gets the block once. The plugin's hook runs the binary named in `bin-path` in your home, and looks on `PATH` only when that file is missing.

## In Codex

The repository is also a Codex plugin marketplace. In the Codex app, open **Plugins**, choose **Add a marketplace**, enter `VanitasCaesar1/cyber` as the source (leave the Git ref empty), then click **+** on Cyber and start a new chat. From a terminal:

```sh
codex plugin marketplace add VanitasCaesar1/cyber
codex plugin add cyber@cyber
```

The app and the CLI share their plugins. The plugin adds one skill, `$cyber`: ask it to *set up Cyber for this project* and it installs the binary with the script above if it is missing (after asking you), creates the notes folder, adds Cyber's Codex hooks, indexes the history already on the machine, and offers the nightly schedule, which it adds only on a yes. Codex lists the new hooks for review at its next start; they run once you trust them there (or with `/hooks`). The same skill asks past sessions (*has any agent already solved this?*), prints a brief for a task, and walks the Inbox. The plugin carries no hooks or MCP server of its own. To update it: `codex plugin marketplace upgrade cyber`; to remove it: `codex plugin remove cyber@cyber` and `codex plugin marketplace remove cyber`. The plugin's id stays `cyber@cyber` and its slash commands and skill stay `/cyber:…` and `$cyber`.

## In Cursor, Gemini CLI and other agents

Install the binary as above, then give the agents Cyber's notes:

```sh
cyber hooks install                           # every agent on this machine: Claude Code (every profile), Codex, Gemini CLI, Cursor
cyber hooks install --agent gemini            # or one agent: Gemini CLI's start block and first-prompt notes
cyber hooks install --agent cursor            # Cursor: the start block in each new chat
cyber mcp install --client cursor --write     # any MCP client: Cyber's tools (prints the entry without --write)
```

`cyber hooks install` writes into each agent's own settings, so it works from any folder. [`cyber hooks`](commands.md#cyber-hooks) lists every file it touches. `cyber mcp install` takes `cursor`, `claude-desktop`, `gemini`, `windsurf`, `zed`, `vscode` or `claude-code`; [Any MCP client](mcp.md) lists each client's file and what the tools return. Restart the agent afterwards.

OpenCode and dsh have plugins that ask Cyber for the start block at each session start; they need no hook file. See [`plugins/opencode`](https://github.com/VanitasCaesar1/cyber/blob/main/plugins/opencode/README.md) and [`plugins/dsh`](https://github.com/VanitasCaesar1/cyber/blob/main/plugins/dsh/README.md).

## Requirements

- For dreaming, and for `cyber ask`'s written answers, a model command. The default is the `claude` CLI (Claude Code), signed in. You can set another command; see [Configuration](configuration.md).
- Every command is meant to run on macOS and Linux; [Limits](limits.md) says how far Linux is tested. Scheduling installs launchd jobs on macOS. Elsewhere `cyber schedule install` prints cron and systemd lines for you to copy.

## The desktop app

Cyber 1.0 has a new desktop app (Home, Search, Settings and the Loadout, where a chip is edited; [design](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/desktop.md)). It is a download on the release page, a zip holding `Cyber.app` with a `.sha256`, one zip for Apple silicon (`aarch64-apple-darwin`) and one for Intel (`x86_64-apple-darwin`), for macOS 11 or later. The zip's name says what it is, and which chip it is for:

| Name | Signed | Notarised | Opens |
| --- | --- | --- | --- |
| `Cyber-<version>-<chip>.zip` | Developer ID | yes, and stapled | Unzip and open. |
| `Cyber-<version>-<chip>-not-notarised.zip` | Developer ID | no | macOS stops a copy downloaded in a browser: open it once, then allow it in System Settings › Privacy & Security › Open Anyway. |
| `Cyber-<version>-<chip>-unsigned.zip` | ad hoc | no | The same Open Anyway step. |

`<chip>` is `aarch64-apple-darwin` for Apple silicon or `x86_64-apple-darwin` for Intel. A release says in its notes which zips it holds, and if one chip's zip is missing because its build failed, which one. Check the zip against its `.sha256` before you open it. The two ways below install and update the notarised app for you.

### The app with Homebrew

From the first release that ships a notarised app (a release with the plain-named zip above), the app is also a Homebrew cask, for Apple silicon and Intel on macOS 11 or later:

```sh
brew install --cask vanitascaesar1/tap/cyber
brew upgrade --cask cyber
```

The cask downloads the release's notarised zip for your Mac's chip, checks its SHA-256 and moves `Cyber.app` into `/Applications`. A release that does not have a notarised zip for both chips has no cask. Because the tap has a formula called `cyber` too, `brew install cyber` installs the command-line tool; the app needs `--cask`.

### The app with the CLI

Without Homebrew, the CLI installs and updates the app, from an administrator account:

```sh
cyber app install      # the latest notarised release, into /Applications
cyber app update       # a newer release, when there is one
cyber app rollback     # back to the app the last install or update replaced
cyber app status       # version, who installed it, signature, the engine on PATH
cyber app uninstall
```

Or install the CLI and the app in one go:

```sh
curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | sh -s -- --app
```

Before it replaces anything, `cyber app` checks the download's SHA-256, that the app is signed with the Cyber project's Developer ID and notarised, that the engine inside it runs and is new enough for the app, and that the app passes its own self-check. Anything else is refused, and the installed app stays as it was. The app it replaces is kept for one `cyber app rollback`. It asks before it replaces an app it didn't install, before it quits an open Cyber, and before it goes back to an older version; it never touches an app Homebrew installed. Only releases from the first one with the app's self-check onward can be installed this way; an older release says so. `cyber app` downloads with `curl` from `github.com` only when you run `install` or `update` ([Is it safe?](https://github.com/VanitasCaesar1/cyber/blob/main/docs/is-it-safe.md)). The design is [app-install.md](https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/app-install.md).

## macOS notes

`cyber schedule install` writes launchd jobs that run the absolute path of the binary that ran the install. If you later move or reinstall Cyber to another path, run `cyber schedule install` again.

If your workspace or your transcripts are on an external volume, the first launchd run asks for access to "files on a removable volume". See [Scheduling on macOS](scheduling.md) for what that means and how to answer it.

## Removing Cyber

Remove its hooks first, while Cyber still runs, from a terminal:

```sh
cyber hooks uninstall --all
```

It takes Cyber's entries out of every agent's settings, keeps everything else in those files, and records your no in `installed-hooks.json` in your home. It leaves `cyber guard check` entries alone. It also lists any project copy of the hooks it leaves in a project's `.claude/settings.local.json`; `cyber hooks uninstall --workspace <folder>` removes one. Then:

- Remove the guard, if you installed it: `cyber guard uninstall --yes` takes it out of every Claude Code account's `settings.json`. Add `--agent gemini`, `--agent codex` or `--agent cursor` for those agents. Without `--yes` it only lists the files.
- Remove Cyber's MCP server, if you ran `cyber mcp install --write`. There is no `mcp uninstall`: open each client's file from the table below, and delete the `cyber` entry under its servers key (`mcpServers`, or `context_servers` in Zed). For Claude Code, run `claude mcp remove --scope user cyber`. Delete the `*.cyber-backup-*` copies it left beside those files if you don't want them.
- Remove the scheduled jobs: `cyber schedule uninstall`.
- Remove the plugins you added: the Claude Code plugin from `/plugin`, the Codex plugin (`codex plugin remove cyber@cyber`, then `codex plugin marketplace remove cyber`), and the OpenCode and dsh plugins ([OpenCode](https://github.com/VanitasCaesar1/cyber/blob/main/plugins/opencode/README.md), [dsh](https://github.com/VanitasCaesar1/cyber/blob/main/plugins/dsh/README.md) say how).
- Delete the binary (`~/.local/bin/cyber`, or where you installed it), and, if you want to drop its data, your home folder (`cyber doctor` shows where it is).

**Why the hooks come first.** Each hook runs Cyber by its absolute path. Delete the binary first and every session of every agent you hooked tries to run a program that is gone, at each start, prompt and end. The session carries on without a block and shows a hook error that does not block it, but Cyber is no longer there to remove the entries. A Homebrew or `cargo` uninstall does the same, so run `cyber hooks uninstall --all` before `brew uninstall cyber` or `cargo uninstall cyber`.

**If Cyber is already gone.** Take the entries out by hand. Open each of these files that exists, find the entries whose command ends in `cyber hook session-start`, `cyber hook prompt` or `cyber hook session-end` (with `--agent codex`, `--agent gemini` or `--agent cursor` after it for those agents, or `session-start --rules-only` for the old rules-only entry), and delete them. Leave the rest of the file as it is.

| Agent | File | Where the entries are |
|---|---|---|
| Claude Code | `settings.json` in each profile folder: `~/.claude`, each `~/.claude-*`, and `$CLAUDE_CONFIG_DIR` if you set it | `hooks.SessionStart`, `hooks.UserPromptSubmit` and `hooks.SessionEnd` |
| Claude Code, older versions | `.claude/settings.local.json` in the project (and, before 0.5.0, `.claude/settings.json`) | the same three |
| Codex | `~/.codex/hooks.json`, or `$CODEX_HOME/hooks.json` | the same three, each with `--agent codex` |
| Gemini CLI | `~/.gemini/settings.json` | `hooks.SessionStart`, `hooks.BeforeAgent` and `hooks.SessionEnd`, each named `cyber-session-start`, `cyber-prompt` or `cyber-session-end` |
| Cursor | `~/.cursor/hooks.json` | `hooks.sessionStart` |
| MCP: Cursor | `~/.cursor/mcp.json` | `mcpServers.cyber` |
| MCP: Claude Desktop | `~/Library/Application Support/Claude/claude_desktop_config.json` on macOS, `~/.config/Claude/claude_desktop_config.json` elsewhere | `mcpServers.cyber` |
| MCP: Gemini CLI | `~/.gemini/settings.json` (the same file as its hooks) | `mcpServers.cyber` |
| MCP: Windsurf | `~/.codeium/windsurf/mcp_config.json` | `mcpServers.cyber` |
| MCP: Zed | `~/.config/zed/settings.json` | `context_servers.cyber` |
| MCP: VS Code (Copilot) | `~/.copilot/mcp-config.json`, or `$COPILOT_HOME/mcp-config.json` | `mcpServers.cyber` |
| MCP: Claude Code | its own state file, not Cyber's to edit | `claude mcp remove --scope user cyber` |

In Claude Code's and Codex's files an entry looks like this; delete the whole group (`{ "hooks": [...] }`) that holds it, unless the group holds another tool's hook too, in which case delete only Cyber's:

```json
{ "hooks": [{ "type": "command", "command": "/Users/you/.local/bin/cyber hook session-start" }] }
```

`cyber hooks status` shows a row whose entry names a missing binary as `broken`. Cursor's has no group around it: `{ "command": "/Users/you/.local/bin/cyber hook session-start --agent cursor" }`. If a `hooks` list ends up empty, delete it too. Entries that run `cyber guard check` belong to the guard; remove them the same way if you cannot run `cyber guard uninstall`. In the MCP rows, delete only the `cyber` entry under the key and leave the other servers. OpenCode and dsh keep Cyber as a plugin entry, not a hook: remove it as their READMEs say.

## Next

Run `cyber`. It finds the history your agents left on this machine (Claude Code, Codex, DeepSeek Harness, OpenCode, Muse Code, Command Code, Cursor and Gemini CLI), indexes it and shows the last active day. Then go to the [Quick start](quick-start.md).
