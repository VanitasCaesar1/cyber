<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/cyber-mark-dark.svg">
  <img src="brand/cyber-mark-light.svg" width="80" alt="Cyber">
</picture>

# Cyber

**Correct an agent once. Every agent you use starts its next session knowing it.**

**[Website](https://vanitascaesar1.github.io/cyber/)** · [Docs](https://vanitascaesar1.github.io/cyber/docs/introduction.html) · [Install](#install) · [Releases](https://github.com/VanitasCaesar1/cyber/releases)

[![Tests](https://img.shields.io/github/actions/workflow/status/VanitasCaesar1/cyber/ci.yml?branch=main&style=flat-square&label=tests)](https://github.com/VanitasCaesar1/cyber/actions/workflows/ci.yml)
[![Version](https://img.shields.io/github/v/release/VanitasCaesar1/cyber?style=flat-square&label=version&color=111)](CHANGELOG.md)
[![License: MIT](https://img.shields.io/badge/license-MIT-111?style=flat-square)](LICENSE)

</div>

Cyber reads the sessions your coding agents leave on your machine. When you had to correct an agent, it drafts a rule from the correction, and a second model checks the rule against what happened before you see it. Each new session then starts with the notes and the rules it needs. It runs on your machine, is written in Rust and is MIT licensed.

<img src="docs/assets/readme/night-report.png" alt="cyber view morning in a terminal: last night's rules, applied changes and the rejected ones with reasons" width="100%">

<p align="center"><sub>A night pass's report (<code>cyber view morning</code>), on the synthetic demo home in this repository. <a href="https://vanitascaesar1.github.io/cyber/demo.html">Try the live demo in your browser.</a></sub></p>

## Install

**In a terminal.** macOS or Linux, no `sudo`. The script checks the release's SHA-256 and installs into `~/.local/bin`.

```sh
curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | sh
```

Then, in your project:

```sh
cyber setup --yes          # a notes folder, hooks in your agents' settings, the first index
cyber schedule install     # index every 10 minutes, run the night pass at 03:30
```

Run `cyber setup` without `--yes` to see the steps first.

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

**On the Mac.** Cyber.app (Home, Search, Settings and the Loadout) is a zip on each [GitHub release](https://github.com/VanitasCaesar1/cyber/releases/latest), for Apple silicon and Intel. From the first release that ships it notarised, `brew install --cask vanitascaesar1/tap/cyber` or `cyber app install` installs it and `cyber app update` updates it ([how](docs/site/src/install.md#the-desktop-app)). Until then it is signed ad hoc, so macOS stops it once: allow it in System Settings › Privacy & Security › Open Anyway. The Intel build is new and has not been tried on an Intel Mac.

**Other ways.** [Cargo](docs/site/src/install.md#with-cargo) (Rust 1.89 or later), plugins for [DeepSeek Harness](plugins/dsh/README.md) and [OpenCode](plugins/opencode/README.md). Cursor, Gemini CLI and other MCP clients are covered in [Install](docs/site/src/install.md).

With Homebrew, on macOS and Linux:

```sh
brew install vanitascaesar1/tap/cyber
```

## What it does

- **Reads every agent's sessions.** One local, searchable index of what your agents did, with secrets redacted by pattern before anything is indexed. Ask it whether an agent already solved something: `cyber ask --sources-only "flaky upload test"`.
- **Learns rules from your corrections.** Each night a model drafts note fixes and rules from the day's sessions. A second model with a fresh context must confirm each one against the turns it cites. Rules wait in an Inbox (`cyber lessons`) until you keep or dismiss them. On `main`, not yet released, the night pass also drafts for repositories no notes folder serves, as person or repository rules, and runs over every notes folder you list.
- **Starts each session ready.** A new session gets the entry note, the required notes, the notes its task needs and your kept rules, under a hard size limit (25,600 bytes by default). `cyber brief --task "album export"` shows one.
- **Flags risky commands.** Without a model, it flags an agent piping an installer from the internet, reading a credential file or running a fresh clone's code. `cyber incidents` lists these after the fact; `cyber guard install --yes` also checks calls before they run.
- **Undoes what it changed.** Every applied change has a receipt and a snapshot. `cyber revert <receipt>` puts the note back.

### Which agents

| | Agents |
|---|---|
| **History read and notes given** | Claude Code, Codex, Gemini CLI, DeepSeek Harness, Cursor, OpenCode |
| **History read, no notes yet** | Muse Code, Command Code |
| **Notes only, through `cyber mcp`** | Any other MCP client: Windsurf, Zed, VS Code, Claude Desktop and others. Their history is not read. |

## Is it safe?

Cyber installs hooks in your agents and runs a model at night, so [Is it safe?](docs/is-it-safe.md) lists every hook, MCP tool, program it starts and host it can reach. A test fails when the code gains one that the page does not name.

- Cyber's own code has no HTTP client and sends nothing.
- Data leaves your machine only through programs you already use: the model command for the night pass and written answers (by default `claude -p`, under your own login, with no tools), `git` when you fetch a pack, and `curl` when you install.
- It never commits, pushes or adds files to git. A confirmed change edits a note in your notes folder, with a receipt.
- `cyber hooks uninstall --all` removes its hooks.

## Status

This is version 1.0.0. It is one person's project, used daily on macOS on Apple silicon. The test suite passes on Linux in CI, but Linux is not used day to day.

**Whether Cyber makes agents better is not measured.** On the repository's eval set, the night pass fixed 3 of 7 planted errors and damaged 0 of 8 correct notes; that set is small and invented. Chips, the Scorecard, the routes for learned rules and the night pass on real work are reports after the 1.0 tag, each published whatever it says. Chips are off until you turn them on (`cyber chip on`, or Turn on chips in the app). `cyber stats repeats` counts how often you correct an agent about something you already corrected, so you can check your own history.

One memory per person is being built on `main`: a home can list several workspaces, `cyber init` adds one, and the nightly pass runs over all of them and with none. Merging today's separate homes into one is still being built, and none of this is in a release.

Loadouts, which start an agent with only the skills one kind of work needs, are new and not yet in a release: `cyber claude --loadout <name>` works with Claude Code only, and the five first-party loadouts (web, ios, backend, data and writing) are written from other people's open-licensed skills and reviewed, but nobody has measured that they make an agent better. Cyber.app is new and narrow: every release so far ships it signed ad hoc and not notarised; the release notarises it once its signing secrets are set, and `cyber app install` installs only a notarised one. Scheduling is launchd on macOS; elsewhere `cyber schedule install` prints cron and systemd lines. No pack by another author exists yet. The full list is in [Limits and known gaps](docs/site/src/limits.md); what comes next is in the [roadmap](ROADMAP.md).

The fleet work of 1.3.0 is on `main`, not yet in a release. 1.3 promises one set of rules and one stop for every machine your agents run on, whoever makes the agents, and a count of what ran without the guard; containment is your sandbox's job. 1.3.0 is the part that needs no hub: mark rules for the fleet on your own machine, write them to a bundle, and apply it on a machine nobody watches, where the guard fails closed and acts at once; `cyber fleet status` and `cyber fleet flush` count the calls that ran without the guard. `sudo cyber fleet hooks install` is the root step that keeps the guard and start block in every automated run on a node, whatever the agent's own settings say. There is no hub or stop yet, and the managed hooks have not yet been run end to end in a container or on a Mac. The guard checks the text of a call and is not a boundary: in the bypass set, 8 of 21 scripted ways around it went unseen, and Muse and Command Code have no guard hook ([what the count does not see](docs/site/src/limits.md#the-unguarded-count)).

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

[Contributing](CONTRIBUTING.md) · [Code of conduct](CODE_OF_CONDUCT.md). Report a security problem privately, through the Security tab (*Report a vulnerability*), never in a public issue: [SECURITY.md](SECURITY.md). Licence: [MIT](LICENSE). The cyber mark is © Vanitas Caesar and may be used to refer to this project.
