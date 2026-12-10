# Cyber

Cyber is a memory engine for AI coding agents. It is written in Rust, licensed under MIT, and runs on your machine. It reads the transcripts your agents leave behind, keeps your notes honest against them, and gives each new session a small block of context to start from.

Cyber was called hippo. The `hippo` command and everything it wrote keep working: your notes, your agents' hooks, the workspace's `.hippo/` folder and `hippo.toml`, and the file formats are unchanged. `cyber` runs the same program, and this documentation shows it; `hippo` does the same.

## Who it is for

You run one or more AI coding agents against one workspace, and you keep project knowledge in Markdown notes. You want agents to start with the right notes, to search what earlier sessions found, and to stop trusting notes that later sessions proved wrong.

Cyber does not replace your agent's own instruction files. It supplies context. Your instructions still have to tell agents to use it.

## Status

Cyber is early, and used and tested on macOS on Apple silicon. Each release is in the [changelog](https://github.com/VanitasCaesar1/hippo/blob/main/CHANGELOG.md). Install it with the install script, the Claude Code plugin or Cargo ([Install](install.md)).

What is built today:

- the core library and the command line: ingest, recall, context, sessions, hooks, the session log, doctor and the core set of dreaming passes;
- dreaming with the `verify` and `consolidate` passes, the isolated reviewer, proposals, receipts, snapshots and revert;
- the two macOS launchd jobs (`cyber schedule`), and printed cron and systemd lines elsewhere;
- the overview, `fleet`, `incidents` and `xray`, which read your agents' day from the index;
- `cyber eval`, which measures context, recall and dreaming on a synthetic question set;
- packs: the pack format, note filters, Cyber's own reviewer for passes outside the core pack, `cyber add` with a review, `cyber packs check`, `test`, `list`, `diff`, `update` and `remove`, and 23 first-party pass packs ([Packs](packs.md));
- the registry: entries, a fresh-context review of each listed pack, and the `hippo-registry` tool that checks them and builds an index and a static site on your machine. All 26 first-party packs are listed ([The registry](registry.md));
- three theme packs and the web theme contract they follow ([Themes](themes.md));

What is not built: reading a registry index by URL, and adapters for tools other than Claude Code, Codex, dsh, OpenCode, Muse Code, Command Code, Cursor and Gemini CLI (any MCP client can still use Cyber through `cyber mcp`). Every pack so far is by the project's author; packs by others are welcome. This documentation describes only what the code does today. [Limits and known gaps](limits.md) lists what to watch for.

## What it does

Cyber works in four layers, after the model in Anthropic's article *The components of agent memory*:

```text
transcripts  ->  notes  ->  wiki  ->  injected context
       ^            ^         ^           ^
       +--------- dreaming (offline, verified) ---+
```

- **Transcripts.** `cyber ingest` indexes the transcripts of Claude Code, Codex, DeepSeek Harness (dsh), OpenCode, Muse Code, Command Code, Cursor and Gemini CLI into one local search index. `cyber recall` searches every turn. Secrets are redacted before anything enters the index.
- **Notes.** Plain Markdown files with a little frontmatter. They live in your workspace, and you keep editing them as you do now.
- **Wiki.** The links between notes (`[[Note name]]`). Cyber uses them to find the notes a session touched and to count broken links.
- **Injected context.** `cyber context` compiles a block of text for the start of a session, under a hard size limit. Hooks in your agents can print it into every session.
- **Dreaming.** `cyber dream` is a run you schedule, usually at night. It asks a model to check your notes against what the sessions actually did and to propose changes. A second model run, a **fresh-context reviewer** that has seen none of the first run's reasoning, must confirm each change before Cyber writes it. Every change gets a receipt and a snapshot, and `cyber revert` undoes it.

The reviewer idea comes from the Elephant-Goldfish Model: the run that proposes a change never grades its own work.
