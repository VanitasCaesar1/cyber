<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/cyber-mark-dark.svg">
  <img src="brand/cyber-mark-light.svg" width="80" alt="Cyber">
</picture>

# Cyber

**One brain, many agents.**

Correct an agent once. Every agent you use starts its next session knowing it.

**[Website](https://cyber.vestapowered.in/)** · [Docs](https://cyber.vestapowered.in/docs/introduction.html) · [Live demo](https://cyber.vestapowered.in/demo.html) · [Install](#install) · [Releases](https://github.com/VanitasCaesar1/cyber/releases)

[![Tests](https://img.shields.io/github/actions/workflow/status/VanitasCaesar1/cyber/ci.yml?branch=main&style=flat-square&label=tests)](https://github.com/VanitasCaesar1/cyber/actions/workflows/ci.yml)
[![Version](https://img.shields.io/github/v/release/VanitasCaesar1/cyber?style=flat-square&label=version&color=111)](CHANGELOG.md)
[![License: MIT](https://img.shields.io/badge/license-MIT-111?style=flat-square)](LICENSE)

</div>

You tell Claude Code not to run `npm` in a `pnpm` repo. Tomorrow Codex does it anyway, because Codex never saw that session. Cyber closes that gap.

It reads the sessions your coding agents already save on your machine. When you corrected an agent, it drafts a rule from the correction, and a second model checks the rule against what actually happened before you see it. You keep the rules you agree with, and every new session, in every agent, starts with them. Where a rule can be enforced instead of read, Cyber offers that too: a guard rule that stops the command, or a check in your repository.

Everything runs on your machine. Cyber is written in Rust and MIT licensed.

<img src="docs/assets/readme/night-report.png" alt="cyber view morning in a terminal: last night's rules, applied changes and the rejected ones with reasons" width="100%">

<p align="center"><sub>The night pass's report (<code>cyber view morning</code>), on the synthetic demo home in this repository. <a href="https://cyber.vestapowered.in/demo.html">Try the live demo in your browser.</a></sub></p>

## Install

**Homebrew**, on macOS and Linux:

```sh
brew install vanitascaesar1/tap/cyber
```

**Or the install script.** No `sudo`. It checks the release's SHA-256 and installs into `~/.local/bin`.

```sh
curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | sh
```

Then, in your project:

```sh
cyber setup --yes          # a notes folder, hooks in your agents' settings, the first index
cyber schedule install     # index every 10 minutes, run the night pass at 03:30
```

Run `cyber setup` without `--yes` to see each step before it happens.

**Inside an agent.** No terminal needed. Each plugin installs the binary if it is missing, after asking you.

Claude Code:

```text
/plugin marketplace add VanitasCaesar1/cyber
/plugin install cyber@cyber
/cyber:setup
```

Codex:

```sh
codex plugin marketplace add VanitasCaesar1/cyber
codex plugin add cyber@cyber
```

Then ask Codex to *set up Cyber for this project*. Codex lists Cyber's hooks at its next start; trust them there.

**The Mac app.** Cyber.app (Home, Search, the Loadout and Settings) is a zip on each [release](https://github.com/VanitasCaesar1/cyber/releases/latest), for Apple silicon. It needs the CLI installed. It is signed ad hoc, so macOS stops it the first time: allow it in System Settings › Privacy & Security › Open Anyway.

**Other ways.** [Cargo](docs/site/src/install.md#with-cargo) (Rust 1.89 or later), and plugins for [OpenCode](plugins/opencode/README.md) and [DeepSeek Harness](plugins/dsh/README.md). Cursor, Gemini CLI and other MCP clients are covered in [Install](docs/site/src/install.md).

## What it does

- **One index of every agent's sessions.** Claude Code, Codex, Cursor, Gemini CLI, OpenCode and more, in one local, searchable index. Secrets are redacted by pattern before anything is stored. Ask whether an agent already solved something: `cyber ask --sources-only "flaky upload test"`.
- **Rules learned from your corrections.** Each night a model drafts rules and note fixes from the day's sessions, and a second model with a fresh context must confirm each one against the turns it cites. Drafts wait in an Inbox (`cyber lessons`) until you keep or dismiss them. `cyber stats repeats` counts how often you still correct something you already corrected.
- **The right enforcement for each rule.** A rule can be a line the agent reads, a guard rule that catches the command before it runs (`cyber guard add --lesson <id>`), or a repository check such as a lint rule, test or hook. A guard rule is replayed on your last 30 days of calls before it is offered, so it won't block work you do every day.
- **Every session starts ready.** A new session gets your workspace's entry note, the notes its task needs and your kept rules, under a hard size limit (25,600 bytes by default). `cyber brief --task "album export"` shows what one would get.
- **Chips: instructions for one kind of work.** Keep your instruction file short and put the rest in chips: one Markdown file each for design, ops, reviews. A session loads one when its first line is `chip: craft`, when a default applies, or when the agent asks for it (Claude Code, Codex, OpenCode). Off until you run `cyber chip on`.
- **A guard for risky commands.** With no model involved, it flags an agent piping an installer from the internet, reading a credential file or running a fresh clone's code. `cyber incidents` lists these after the fact; `cyber guard install --yes` also checks calls before they run.
- **Every change can be undone.** Each applied change has a receipt and a snapshot, and `cyber revert <receipt>` puts the note back.

### Which agents

| | Agents |
|---|---|
| **History read and notes given** | Claude Code, Codex, Gemini CLI, Cursor, OpenCode, DeepSeek Harness |
| **History read, no notes yet** | Muse Code, Command Code |
| **Notes only, through `cyber mcp`** | Any other MCP client: Windsurf, Zed, VS Code, Claude Desktop and others. Their history is not read. |

## Is it safe?

Cyber installs hooks in your agents and runs a model at night, so [Is it safe?](docs/is-it-safe.md) lists every hook, MCP tool, program it starts and host it can reach. A test fails when the code gains one the page doesn't name.

- Cyber's own code has no HTTP client and sends nothing.
- Data leaves your machine only through programs you already use: the model command for the night pass and written answers (by default `claude -p`, under your own login, with no tools), `git` when you fetch a pack, and `curl` when you install.
- It never commits, pushes or adds files to git. A confirmed change edits a note in your notes folder, with a receipt.
- `cyber hooks uninstall --all` removes its hooks.

## Status

**1.0.0, released 12 December 2026.** Cyber is one person's project, used every day on macOS on Apple silicon. The tests pass on Linux in CI, but Linux isn't used day to day.

**Whether Cyber makes agents better is not proven yet.** On the repository's eval set, the night pass fixed 3 of 7 planted errors and damaged 0 of 8 correct notes; that set is small and invented. Reports on real use come after the tag and are published whatever they say: whether repeats fall, whether chips beat one long instruction file, and whether rules held by the guard repeat less than rules given as prose. Your own numbers are one command away: `cyber stats repeats`.

Rough edges: Cyber.app is signed ad hoc, not notarised. Scheduling uses launchd on macOS; elsewhere `cyber schedule install` prints cron and systemd lines. No pack by another author exists yet. The full list is in [Limits and known gaps](docs/site/src/limits.md).

## What's next

- **1.1: one memory and the first ten minutes.** Every profile and agent in one home, a daily digest instead of a growing Inbox, one command from install to your first kept rule, and a notarised app with a menu-bar item.
- **1.2: instincts, loadouts and a hub.** Group skills into instincts, give each chip the instincts it needs, and start a thread with only its loadout's skills. A hub to share instincts, chips and loadouts, each reviewed on your own machine before it installs. Being designed; nothing is built.

Details and what comes after are in the [roadmap](ROADMAP.md).

## Links

| | |
|---|---|
| [Quick start](docs/site/src/quick-start.md) | From nothing to a briefed session |
| [Install](docs/site/src/install.md) | Every agent, the plugins, removing Cyber |
| [Commands](docs/site/src/commands.md) | Every command and flag |
| [Concepts](docs/site/src/concepts.md) and [Architecture](docs/site/src/architecture.md) | How it fits together |
| [Sharing in a team](docs/site/src/sharing.md) | One brain through git |
| [Any MCP client](docs/mcp.md) | Cyber's tools for agents it has no hooks for |
| [Packs](docs/site/src/packs.md) | Night-pass passes you copy and own |
| [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) | What changed, what is next |

[Contributing](CONTRIBUTING.md) · [Code of conduct](CODE_OF_CONDUCT.md). Report a security problem privately, through the Security tab (*Report a vulnerability*), never in a public issue: [SECURITY.md](SECURITY.md). Licence: [MIT](LICENSE). The Cyber mark is © Vanitas Caesar and may be used to refer to this project.
