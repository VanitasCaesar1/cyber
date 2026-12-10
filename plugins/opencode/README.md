# opencode-plugin-hippo

[Cyber](https://github.com/VanitasCaesar1/hippo) (renamed from hippo; the plugin, its id and the `hippo` command keep their names) for [OpenCode](https://github.com/anomalyco/opencode) 2, the way Cyber's Claude Code plugin is for Claude Code:

- **A start block.** A top-level OpenCode session gets the block Cyber's session-start hook gives, as a Claude Code session does: in a folder Cyber's workspace serves, your entry note and required notes, under Cyber's byte budget; elsewhere, the rules you kept for every folder. A sub-agent gets none, and when Cyber has nothing to give, nothing is added. The plugin asks `hippo hook session-start --agent opencode`, which reads the session's folder and adds a line to Cyber's hook log; a Cyber too old to know that form is asked the old way (`hippo context`), without a log line.
- **Two tools the model can call.** `hippo_ask` answers "has an agent on this machine already solved this?" from `hippo ask --sources-only`, with each source's session id. `hippo_day` shows what the agents did today, or on a date, from `hippo show day`.
- **Chips, while you have a chips folder.** A message whose first line is `chip: craft` puts that chip, one of your own instruction files in the `chips/` folder of your home, into the session's system prompt from the next request on, after the start block. A chip that can't be loaded, or a second chip in the same session, is answered with one line, added to the next request only. A session you continue in a new OpenCode process gets its chip back with its start block. The model also gets a `hippo_chip` tool, which runs `hippo chip show <name>`, for the chip menu in your instructions. A message with no chip line starts no process, and there is no default chip in OpenCode: a chip comes from a `chip:` line, the tool or restore ([chips](../../docs/designs/chips.md#opencode)). It needs a Cyber with `hippo hook prompt --agent opencode` (the release after 0.9.0); an older one prints nothing for that call, and the rest works. The `prompt` hook it uses is in OpenCode from 2.0.0 (read from OpenCode's source at tags v2.0.0, v2.2.0 and v2.5.0, where the same event is triggered; tried by hand only against OpenCode 2.5.0), so every OpenCode this plugin loads in has it. If registering it ever fails, the plugin warns once and carries on without naming chips.

The plugin only runs the `hippo` binary (or `cyber`, the link to it, when no `hippo` is on `PATH`). Its one look at Cyber's files is whether the chips folder exists (so it adds `hippo_chip` only then). It writes nothing itself (the `hippo` it runs adds its line to the hook log, and a `chip:` line writes the session's chip state), and opens no network connection. Design: [`docs/designs/opencode-plugin.md`](../../docs/designs/opencode-plugin.md). MIT.

## Install

You need Cyber installed and set up (`cyber start`, then `cyber init --notes-dir <folder> --entry-note "<folder>/START HERE.md"` in your workspace for the start block), and OpenCode 2.2 or later. OpenCode 1 plugins and this one do not load in each other's versions.

The plugin is not on npm. Add it to `plugins` in `~/.config/opencode/opencode.json` (every project) or in a project's `opencode.json`, pinned to a release of this repository:

```json
{
  "plugins": [
    { "package": "github:VanitasCaesar1/hippo#v0.9.0::path:plugins/opencode", "options": { "tools": true } }
  ]
}
```

`::path:` is npm's syntax for a package in a subfolder of a git repository; OpenCode fetches it into its cache (`$XDG_CACHE_HOME/opencode`) on the next start. The repository holds the built plugin (`lib/`), and its `package.json` has no `build`, `prepare` or install script, so OpenCode installs it without running anything. (npm's installer runs `npm install` in a git dependency that has one of those scripts, and inside OpenCode's single binary that step fails.) From a clone of this repository, use the folder instead: `"plugins": ["/path/to/hippo/plugins/opencode"]`.

Remove the entry to remove the plugin. To say you don't want Cyber in OpenCode, run `cyber hooks uninstall --agent opencode`: it records your no, and `cyber doctor --coverage` stops opening a gap for OpenCode; it does not remove the plugin. Its sessions still count as `hooks off` misses in the coverage rate; to stop counting new ones, add OpenCode's transcript folder to `exclude_roots` (`cyber config add exclude_roots <path>`). Sessions Cyber has already read stay in the rate until they are older than its 14-day window. The plugin runs the path in `bin-path` in your home (`cyber doctor` shows where it is), which `cyber init`, `cyber hooks install` and the installer write, so another program named `hippo` earlier on `PATH` is not the one that runs. Without that file it looks for `hippo`, then `cyber`, on `PATH`, then in `~/.local/bin` and `~/.cargo/bin`, and `cyber doctor` says so.

## What reaches the model

Cyber sends nothing for these commands. But the start block (and a chip, once named) is in the system prompt of every model request of the session, and each tool result becomes part of the session, and OpenCode sends all of these to the model provider it is set up with. A chip is your own file, and is not redacted. `hippo_ask` searches every session Cyber indexed on this machine, across projects, and the model calls it on its own. If you do not want that, set `"tools": false`: the start block stays, the tools go (`hippo_chip` too; a `chip:` line still names a chip).

## Options

| Option | Default | Meaning |
|---|---|---|
| `command` | `hippo` | The Cyber binary (still named `hippo`): a name looked up as above, or an absolute path |
| `timeoutMs` | `10000` | How long one Cyber command may run |
| `tools` | `true` | Add `hippo_ask` and `hippo_day`, and `hippo_chip` while the chips folder exists |
| `guard` | `false` | Run `hippo guard check` before every tool call ([the guard](https://vanitascaesar1.github.io/hippo/docs/security.html#the-guard)) |

A wrong or unknown option is reported in OpenCode's log, and its default is used.

**The guard.** With `"guard": true` the plugin runs `hippo guard check --agent opencode` from OpenCode's `execute.before` hook with the tool's name, input and the session's folder. In Cyber 0.6 only its self-protection rules refuse a call (the plugin throws, which refuses it, and the model reads the reason as the call's error). Every other rule warns: the call runs, and the plugin's `execute.after` hook puts the warning at the top of the call's result, so the model reads it and you see it in the tool's output. When Cyber cannot answer, the call goes on, unless `fail = "closed"` is in force. OpenCode does not document these hooks; they were read from OpenCode's source at tag v2.3.2 (`packages/plugin/src/promise/tool.ts`, `packages/core/src/tool.ts`) and checked against a running OpenCode 2.3.2 by `scripts/agent-e2e` in the repository.

## What it does not do

- It gives the start block (and a chip), not the notes relevant to your first prompt (which Cyber's own Claude Code hooks add).
- A chip line is asked about only in a top-level session, and only when the chips folder exists; the plugin does not see a chips folder made while OpenCode runs, for the `hippo_chip` tool, until it next starts.
- It records only that the session started, as one line in Cyber's hook log, which `cyber doctor --coverage` counts; the session itself reaches Cyber when it next ingests, through its OpenCode adapter.
- A session is decided once per OpenCode location, at its first request: moving it to another folder later does not change its block.
- `hippo_day` knows the day as of Cyber's last ingest.
- Not tried on Windows.

## Developing

```sh
cd plugins/opencode
npm ci
npm run typecheck
npm test          # Node's test runner, with a fake hippo on PATH (test/bin/hippo)
npm run check-lib # rebuilds lib/ and fails if it differs from what is committed
```

`lib/` is what users run: commit it with any change to `src/`.

The end-to-end check runs a real `opencode` against a canned OpenAI-compatible server and a hippo binary (Cyber's real binary), all in a temporary `HOME` with its own `XDG_*` folders, so your own OpenCode configuration and data are not touched. No model and no key are used:

```sh
plugins/opencode/e2e/run.sh "$(command -v opencode)" /path/to/hippo
plugins/opencode/e2e/run.sh "$(command -v opencode)" /path/to/hippo "github:VanitasCaesar1/hippo#v0.9.0::path:plugins/opencode"
```

It writes an `opencode.json` with the canned provider and the plugin, makes a chip, runs one task whose first line is `chip: craft` and whose canned model calls both tools, and checks that every model request held the start block once and the chip once, both in its system prompt, that `hippo_chip` was offered, that both tool results came back, and that Cyber kept the session's chip and logged the line that named it. Then it ingests the database OpenCode wrote and must find the session. The second form installs the plugin from GitHub (it needs the network). Run it before a release that changes the plugin and after a new OpenCode minor version.
