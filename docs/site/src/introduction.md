# Cyber

**Correct an agent once. Every agent you use starts its next session knowing it.**

Cyber reads the sessions your coding agents leave on your machine. When you had to correct an agent, it drafts a rule from the correction, and a second model checks the rule against what happened before you see it. Each new session then starts with the notes and the rules it needs. It runs on your machine, is written in Rust and is MIT licensed.

Start with [Install](install.md) and the [Quick start](quick-start.md): one command installs it, and `cyber setup` sets up a project.

## What it does

- **Reads every agent's sessions.** `cyber ingest` keeps one local, searchable index of what your agents did, with secrets redacted by pattern before anything is indexed. [`cyber recall`](commands.md#cyber-recall) searches every turn, and [`cyber ask --sources-only "flaky upload test"`](commands.md#cyber-ask) tells you whether an agent already solved something.
- **Learns rules from your corrections.** Each night, [`cyber dream`](commands.md#cyber-dream) asks a model to draft note fixes and rules from the day's sessions. A second model with a fresh context must confirm each one against the turns it cites. Rules wait in an Inbox, [`cyber lessons`](commands.md#cyber-lessons), until you keep or dismiss them.
- **Starts each session ready.** A new session gets the entry note, the required notes, the notes its task needs and your kept rules, under a hard size limit (25,600 bytes by default). [`cyber brief --task "album export"`](commands.md#cyber-brief) shows one.
- **Flags risky commands.** Without a model, it flags an agent piping an installer from the internet, reading a credential file or running a fresh clone's code. [`cyber incidents`](commands.md#cyber-incidents) lists these after the fact, and [`cyber guard`](commands.md#cyber-guard) can check calls before they run.
- **Undoes what it changed.** Every applied change has a receipt and a snapshot. [`cyber revert <receipt>`](commands.md#cyber-revert) puts the note back.

## Who it is for

You run one or more AI coding agents, and you keep correcting them about the same things. You keep project knowledge in Markdown notes, or you are willing to start. You want agents to start with the right notes and rules, to search what earlier sessions found, and to stop trusting notes that later sessions proved wrong.

Cyber does not replace your agent's own instruction files. It supplies context alongside them.

## Which agents

| | Agents |
|---|---|
| **History read and notes given** | Claude Code, Codex, Gemini CLI, DeepSeek Harness (dsh), Cursor, OpenCode |
| **History read, no notes yet** | Muse Code, Command Code |
| **Notes only, through `cyber mcp`** | Any other MCP client ([Any MCP client](mcp.md)). Its history is not read. |

## How it works

Cyber works in four layers, after the model in Anthropic's article *The components of agent memory*:

```text
transcripts  ->  notes  ->  wiki  ->  injected context
       ^            ^         ^           ^
       +--------- dreaming (offline, verified) ---+
```

- **Transcripts.** The index of every agent's sessions. Secrets are redacted before anything enters it.
- **Notes.** Plain Markdown files with a little frontmatter. They live in your workspace, and you keep editing them as you do now.
- **Wiki.** The links between notes (`[[Note name]]`). Cyber uses them to find the notes a session touched and to count broken links.
- **Injected context.** `cyber context` compiles a block of text for the start of a session, under a hard size limit. Hooks in your agents print it, with your kept rules, into every session.
- **Dreaming.** The night pass. It checks your notes against what the sessions actually did and drafts rules from your corrections. A **fresh-context reviewer**, a second model run that has seen none of the first run's reasoning, must confirm each change before Cyber writes it.

The reviewer idea comes from the Elephant-Goldfish Model: the run that proposes a change never grades its own work. [Concepts](concepts.md) explains each layer in full, and [Architecture](architecture.md) says how the code is built.

Packs add passes to the night pass: text Cyber copies into your workspace and never runs ([Packs](packs.md), [The registry](registry.md)). Theme packs restyle Cyber's web pages ([Themes](themes.md)).

## Is it safe?

Cyber installs hooks in your agents and runs a model at night. [Security and privacy](security.md) says what it does with your transcripts, and [Is it safe?](https://github.com/VanitasCaesar1/cyber/blob/main/docs/is-it-safe.md) lists every hook, MCP tool, program it starts and host it can reach, kept in step with the code by a test.

- Cyber's own code has no HTTP client and sends nothing.
- Data leaves your machine only through programs you already use: the model command for the night pass and written answers (by default `claude -p`, under your own login, with no tools), `git` when you fetch a pack, and `curl` when you install.
- It never commits, pushes or adds files to git. A confirmed change edits a note in your notes folder, with a receipt.
- `cyber hooks uninstall --all` removes its hooks.

## Status

This is version 1.0.0. It is one person's project, used daily on macOS on Apple silicon. The test suite passes on Linux in CI, but Linux is not used day to day. Each release is in the [changelog](https://github.com/VanitasCaesar1/cyber/blob/main/CHANGELOG.md).

**Whether Cyber makes agents better is not measured.** On the repository's eval set ([Measuring with cyber eval](eval.md)), the night pass fixed 3 of 7 planted errors and damaged 0 of 8 correct notes; that set is small and invented. [`cyber stats repeats`](commands.md#cyber-stats) counts how often you correct an agent about something you already corrected, so you can check your own history.

Not built yet: reading a registry index by URL, and history for agents other than the eight above. Every pack so far is by the project's author; packs by others are welcome ([Submit a pack](registry.md#submit-a-pack)). This documentation describes only what the code does today. [Limits and known gaps](limits.md) lists what to watch for, and the [Roadmap](roadmap.md) what comes next.
