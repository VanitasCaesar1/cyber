# Install

Cyber is one binary. Install it with the script, with Cargo, or build it from a checkout.

Cyber was called hippo. The binary is still named `hippo`, and every install makes `cyber` beside it, a symbolic link to it, so either name runs the same program. This documentation shows `cyber`; `hippo` does the same. Nothing in your agents' settings changes when you upgrade: the hooks, the guard and the MCP entries keep naming `hippo`.

## With the install script

On macOS (Apple silicon or Intel) and Linux (x86_64 or arm64):

```sh
curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/hippo/main/install.sh | sh
```

The script picks the binary for your machine from the latest [release](https://github.com/VanitasCaesar1/hippo/releases), checks it against the release's published SHA-256 (and installs nothing when it does not match), and copies it to `~/.local/bin`, without `sudo`, then makes the `cyber` link beside it. It records the binary's path and checksum in `install.json` in your home (`cyber doctor` shows where it is), which `cyber doctor` checks the binary against later, and the path in `bin-path` there, which the plugins run (both 0600; `CYBER_HOME` moves your home). If that folder is not on your `PATH`, it prints the line that adds it. Set `CYBER_INSTALL_DIR` to install somewhere else, or `CYBER_VERSION` to pick a release. The `HIPPO_INSTALL_DIR` and `HIPPO_VERSION` forms still work. The Linux binaries are static (musl), so they need no system libraries.

On macOS, when it replaces a binary that one of Cyber's launchd jobs runs, it reloads that job (`launchctl bootout`, then `bootstrap`), and prints the two commands when it cannot: a job left on a replaced binary can be refused by macOS (`spawn failed`, `OS_REASON_CODESIGNING`), and the night pass stops.

## With Cargo

With Rust 1.89 or later and a C compiler (Cyber builds SQLite from source; on macOS the Xcode command line tools provide one):

```sh
cargo install --locked --git https://github.com/VanitasCaesar1/hippo hippo
```

This puts the `hippo` binary in `~/.cargo/bin`. Cargo cannot make a link, so for the `cyber` name run `ln -s hippo ~/.cargo/bin/cyber` after the install. From a checkout of the repository, `cargo install --locked --path crates/hippo` does the same, and `cargo build --release -p hippo --locked` builds `target/release/hippo` without installing it.

On macOS, if the schedule runs that binary, reload its jobs after `cargo install` replaces it, or macOS can refuse to start them: `cyber schedule install` does it. `cyber doctor`'s `launchd` row names a job launchd could not start and the step that reloads it.

Check it:

```sh
cyber --version
hippo --version
```

Each prints the version, under the name you ran it as:

```text
cyber 1.0.0
hippo 1.0.0
```

## In Claude Code

The repository is also a Claude Code plugin marketplace. In a Claude Code session, run:

```text
/plugin marketplace add VanitasCaesar1/hippo
/plugin install hippo@hippo
```

Then `/hippo:setup` does the first run with no terminal: it installs the binary with the script above if it is missing (after asking you), shows what [`cyber setup`](commands.md#cyber-setup) will do (the notes folder, Cyber's hooks in each agent's own settings, the first index) and runs it on your yes, and offers the nightly schedule, which it adds only on a yes. Then a new session in the project starts with Cyber's start block. `/hippo:ask <question>` asks whether an agent already solved something, and `/hippo:day [date]` shows a day's work. Once you have a notes folder (`cyber init`), the plugin gives every session in that workspace the start block, and every other session your machine-wide rules. It stands down where Cyber's own hook is installed (which `cyber setup` does for every profile), so a session gets the block once. The plugin's hook runs the binary named in `bin-path` in your home, and looks on `PATH` only when that file is missing.

## In Codex

The repository is also a Codex plugin marketplace. In the Codex app, open **Plugins**, choose **Add a marketplace**, enter `VanitasCaesar1/hippo` as the source (leave the Git ref empty), then click **+** on Cyber and start a new chat. From a terminal:

```sh
codex plugin marketplace add VanitasCaesar1/hippo
codex plugin add hippo@hippo
```

The app and the CLI share their plugins. The plugin adds one skill, `$hippo`: ask it to *set up Cyber for this project* and it installs the binary with the script above if it is missing (after asking you), creates the notes folder, adds Cyber's Codex hooks, indexes the history already on the machine, and offers the nightly schedule, which it adds only on a yes. Codex lists the new hooks for review at its next start; they run once you trust them there (or with `/hooks`). The same skill asks past sessions (*has any agent already solved this?*), prints a brief for a task, and walks the Inbox. The plugin carries no hooks or MCP server of its own. To update it: `codex plugin marketplace upgrade hippo`; to remove it: `codex plugin remove hippo@hippo` and `codex plugin marketplace remove hippo`. The plugin's id stays `hippo@hippo` and its slash commands and skill stay `/hippo:…` and `$hippo`.

## In Cursor, Gemini CLI and other agents

Install the binary as above, then give the agents Cyber's notes:

```sh
cyber hooks install                           # every agent on this machine: Claude Code (every profile), Codex, Gemini CLI, Cursor
cyber hooks install --agent gemini            # or one agent: Gemini CLI's start block and first-prompt notes
cyber hooks install --agent cursor            # Cursor: the start block in each new chat
cyber mcp install --client cursor --write     # any MCP client: Cyber's tools (prints the entry without --write)
```

`cyber hooks install` writes into each agent's own settings, so it works from any folder. [`cyber hooks`](commands.md#cyber-hooks) lists every file it touches. `cyber mcp install` takes `cursor`, `claude-desktop`, `gemini`, `windsurf`, `zed`, `vscode` or `claude-code`; [Any MCP client](mcp.md) lists each client's file and what the tools return. Restart the agent afterwards.

OpenCode and dsh have plugins that ask Cyber for the start block at each session start; they need no hook file. See [`plugins/opencode`](https://github.com/VanitasCaesar1/hippo/blob/main/plugins/opencode/README.md) and [`plugins/dsh`](https://github.com/VanitasCaesar1/hippo/blob/main/plugins/dsh/README.md).

## Requirements

- For dreaming, and for `cyber ask`'s written answers, a model command. The default is the `claude` CLI (Claude Code), signed in. You can set another command; see [Configuration](configuration.md).
- Every command is meant to run on macOS and Linux; [Limits](limits.md) says how far Linux is tested. Scheduling installs launchd jobs on macOS. Elsewhere `cyber schedule install` prints cron and systemd lines for you to copy.

## The desktop app

Cyber 1.0 has a new desktop app (Home, Search, Settings and the Loadout, where a chip is edited; [design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/desktop.md)). It is a download on the release page, `Cyber-<version>-aarch64-apple-darwin-unsigned.zip` (holding `Cyber.app`) with a `.sha256`, for macOS on Apple silicon only. It is signed ad hoc and not notarised, so macOS stops it: open it once, then allow it in System Settings › Privacy & Security › Open Anyway. It needs the CLI installed as above, and `install.sh` and `hippo app` do not fetch or update it.

### The first app, retired

Earlier versions had a desktop app, Hippo.app, installed with `hippo app install` or `install.sh --app`. It is retired: Cyber no longer builds, downloads or updates it, and `install.sh --app` installs the CLI alone. If you installed it, quit it and drag `~/Applications/Hippo.app` to the Trash; it reads only your files, so nothing else needs undoing.

## macOS notes

`cyber schedule install` writes launchd jobs that run the absolute path of the binary that ran the install. If you later move or reinstall Cyber to another path, run `cyber schedule install` again.

If your workspace or your transcripts are on an external volume, the first launchd run asks for access to "files on a removable volume". See [Scheduling on macOS](scheduling.md) for what that means and how to answer it.

## Going back to 0.9.0

Any downgrade removes the `cyber` link first. A `cyber` left beside an older `hippo` would run 0.9.0's guard, which does not know that `cyber guard uninstall` is the same command as `hippo guard uninstall`. So use the install script from `main`, never 0.9.0's own (it does not know the link). In 1.0 no hook, guard or MCP entry names `cyber`, so nothing in your agents' settings needs undoing, and running sessions keep working.

1. **Check nothing names `cyber`.** `cyber doctor` has a row listing every entry, launchd job, MCP entry and plugin `bin-path` that does. Cyber writes none, so it is empty unless you wrote one by hand; change any it lists back to `hippo` first.
2. **Make your home findable by 0.9.0,** which reads only `HIPPO_HOME`, else `~/.hippo`. An upgraded install has used `~/.hippo` all along and needs nothing. A new install keeps its home in `~/.cyber`, so link `~/.hippo` to it, and stop if something is already there:

   ```sh
   if [ -e ~/.hippo ] || [ -L ~/.hippo ]; then
     echo "~/.hippo already exists; look at it before rolling back" >&2
     exit 1
   fi
   ln -s .cyber ~/.hippo
   ```

   If it stops, `~/.hippo` often holds only what a stale 0.9.0 guard check wrote (`guard/compiled.json`, `accepted/`). Move it aside (`mv ~/.hippo ~/.hippo.aside`) and run the step again. If your home is set by `CYBER_HOME`, set `HIPPO_HOME` to the same folder wherever `CYBER_HOME` is set: your shell profile, and any agent launched with it.
3. **Remove the link, then replace the binary,** in that order:
   - **Script:** `curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/hippo/main/install.sh | CYBER_VERSION=0.9.0 sh`. Given a version before 1.0 it does steps 2 and 3 itself: it links `~/.hippo` (and exits having changed nothing if something is in the way), removes a `cyber` link that points at `hippo`, then replaces `hippo`.
   - **Homebrew:** do step 2 by hand, put 0.9.0's `hippo.rb` back in your tap, and run `brew reinstall $USER/local/hippo`. The older formula has no `cyber`, so Homebrew removes the link.
   - **Cargo:** do step 2 by hand, then `rm -f ~/.cargo/bin/cyber`, then `cargo install --locked --git https://github.com/VanitasCaesar1/hippo --tag v0.9.0 hippo`.
   - **By hand from the archive:** do step 2, then, with `dir` the install folder and 0.9.0's archive unpacked in `/tmp/hippo-0.9.0`:

     ```sh
     rm -f "$dir/cyber"
     mv -f /tmp/hippo-0.9.0/hippo "$dir/.hippo.new.$$" && mv -f "$dir/.hippo.new.$$" "$dir/hippo"
     ```

Afterwards your home is as 1.0 left it; 0.9.0 ignores what it does not know. Going forward to 1.0 again needs no change.

<a id="removing-hippo"></a>
## Removing Cyber

Remove its hooks first, while Cyber still runs, from a terminal:

```sh
cyber hooks uninstall --all
```

It takes Cyber's entries out of every agent's settings, keeps everything else in those files, and records your no in `installed-hooks.json` in your home. It leaves `hippo guard check` entries alone. It also lists any project copy of the hooks it leaves in a project's `.claude/settings.local.json`; `cyber hooks uninstall --workspace <folder>` removes one. Then:

- Remove the guard, if you installed it: `cyber guard uninstall --yes` takes it out of every Claude Code account's `settings.json`. Add `--agent gemini`, `--agent codex` or `--agent cursor` for those agents. Without `--yes` it only lists the files.
- Remove Cyber's MCP server, if you ran `cyber mcp install --write`. There is no `mcp uninstall`: open each client's file from the table below, and delete the `hippo` entry under its servers key (`mcpServers`, or `context_servers` in Zed). For Claude Code, run `claude mcp remove --scope user hippo`. Delete the `*.hippo-backup-*` copies it left beside those files if you don't want them.
- Remove the scheduled jobs: `cyber schedule uninstall`.
- Remove the plugins you added: the Claude Code plugin from `/plugin`, the Codex plugin (`codex plugin remove hippo@hippo`, then `codex plugin marketplace remove hippo`), and the OpenCode and dsh plugins ([OpenCode](https://github.com/VanitasCaesar1/hippo/blob/main/plugins/opencode/README.md), [dsh](https://github.com/VanitasCaesar1/hippo/blob/main/plugins/dsh/README.md) say how).
- Delete the binary (`~/.local/bin/hippo`, or where you installed it), the `cyber` link beside it and, if you want to drop its data, your home folder (`cyber doctor` shows where it is).

**Why the hooks come first.** Each hook runs Cyber by its absolute path. Delete the binary first and every session of every agent you hooked tries to run a program that is gone, at each start, prompt and end. The session carries on without a block and shows a hook error that does not block it, but Cyber is no longer there to remove the entries. A Homebrew or `cargo` uninstall does the same, so run `cyber hooks uninstall --all` before `brew uninstall hippo` or `cargo uninstall hippo`.

**If Cyber is already gone.** Take the entries out by hand. Open each of these files that exists, find the entries whose command ends in `hippo hook session-start`, `hippo hook prompt` or `hippo hook session-end` (with `--agent codex`, `--agent gemini` or `--agent cursor` after it for those agents, or `session-start --rules-only` for the old rules-only entry), and delete them. Leave the rest of the file as it is.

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
| MCP: Claude Code | its own state file, not Cyber's to edit | `claude mcp remove --scope user hippo` |

In Claude Code's and Codex's files an entry looks like this; delete the whole group (`{ "hooks": [...] }`) that holds it, unless the group holds another tool's hook too, in which case delete only Cyber's:

```json
{ "hooks": [{ "type": "command", "command": "/Users/you/.local/bin/hippo hook session-start" }] }
```

`cyber hooks status` shows a row whose entry names a missing binary as `broken`. Cursor's has no group around it: `{ "command": "/Users/you/.local/bin/hippo hook session-start --agent cursor" }`. If a `hooks` list ends up empty, delete it too. Entries that run `hippo guard check` belong to the guard; remove them the same way if you cannot run `cyber guard uninstall`. In the MCP rows, delete only the `hippo` entry under the key and leave the other servers. OpenCode and dsh keep Cyber as a plugin entry, not a hook: remove it as their READMEs say.

## Next

Run `cyber`. It finds the history your agents left on this machine (Claude Code, Codex, DeepSeek Harness, OpenCode, Muse Code, Command Code, Cursor and Gemini CLI), indexes it and shows the last active day. Then go to the [Quick start](quick-start.md).
