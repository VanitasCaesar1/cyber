---
name: cyber
description: Use cyber, the local memory for this machine's coding agents. Set cyber up for this project, ask whether an agent already solved something (from past Codex, Claude Code and other sessions), print the start brief for a new task, or go through the rules waiting in cyber's Inbox. Use when the user names cyber, asks what an earlier session found or did, or asks for a brief or the Inbox.
---

# cyber

cyber is a local program. It indexes the sessions coding agents leave on this machine into `~/.cyber`, keeps a notes folder true overnight, and gives each new session a start block. Nothing here sends anything anywhere except where a step says so.

Keep messages short. Show cyber's own output where a step says to; its errors name the next command to run.

## Find the binary

Run `command -v cyber`. If that finds nothing, try, in order: the first line of `~/.cyber/bin-path`, `~/.local/bin/cyber`, `~/.cargo/bin/cyber`. Use the first that exists, by its full path, for every later command. If none exists, cyber is not installed: go to **Set up**, step 1.

cyber keeps its files in `~/.cyber` and the project's `.cyber/` folder. Commands that write there (`setup --yes`, `lessons keep`, `lessons dismiss`) may need to run outside Codex's sandbox: when Codex asks to run one with more access, say which command it is and why.

## Set up

When the user asks to set cyber up, or a command says cyber is not set up:

1. **Install, if missing.** Tell the user cyber is not installed, then show the one-line install:

   ```sh
   curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | sh
   ```

   Say what it does: it downloads the release for this machine from GitHub, checks its SHA-256 against the published one, copies the binary to `~/.local/bin` without `sudo`, and records the checksum in `~/.cyber/install.json`. Ask whether to run it, and run it only on a yes (it needs the network). On a no, stop and mention `cargo install --locked --git https://github.com/VanitasCaesar1/cyber cyber` as the other way. Afterwards use `~/.local/bin/cyber` if `cyber` is still not on `PATH`.

2. **The notes folder.** cyber keeps a folder of Markdown notes in the project, with an entry note every session reads first. If the project already has one (`notes/`, `docs/notes/`, Markdown the user keeps for agents), ask whether to use it and pass it as `--notes-dir <folder>`. Otherwise the default is `notes/` with `notes/START HERE.md`, created if missing.

3. **The plan.** From the project's root, run `cyber setup --agent codex` (with `--notes-dir` if the user chose a folder). It prints the steps and writes nothing: `cyber init` (skipped when cyber is already set up here; it writes `~/.cyber/config.toml` and the project's `.cyber/`, and adds `.cyber/` lines to `.gitignore` and `.gitattributes`, committing nothing), `cyber hooks install --all --agent codex` (Codex's user-level hook: three hooks in `~/.codex/hooks.json`, which Codex runs for sessions in any folder; they give the workspace's notes where the workspace serves the folder, and your kept rules elsewhere), and `cyber ingest` (the agent history already on this machine, into `~/.cyber`; nothing is sent anywhere). Show the steps and ask whether to go ahead.

4. **Run it** on a yes: `cyber setup --agent codex --yes` (with the same `--notes-dir`). It writes outside the project, so Codex may ask to run it with more access. If it stops, show what it printed; cyber's errors name the next command to run.

5. **Nightly, only on a yes.** Ask whether cyber should run on a schedule: ingest every 10 minutes and the night pass at 03:30, which calls the user's own `claude` CLI to draft note fixes and rules and a second call to check each one. Run `cyber schedule install` only if they say yes. Without it, nothing runs on its own.

6. **Done.** Tell the user: Codex lists cyber's three hooks for review the next time it starts; trust them there (or with `/hooks`), then start a new Codex session in this workspace or any repository it serves and it begins with cyber's start block.

## Ask

"Has any agent already solved this?", "what did the last session find about …":

Run `cyber ask --sources-only '<question>'`, with the question as one shell-quoted argument. `--sources-only` ranks past sessions and notes without calling a model. Answer from those sources alone and cite each one you use by its session id and date as printed; `cyber show session <id>` prints more of one. If the sources do not answer it, say so and suggest other words to try.

## Brief

"Brief a new session on …", "what would an agent start with for …":

Run `cyber brief --task '<task>'` and show the block as printed: the required notes, the notes picked for the task, past sessions and kept rules, and its size against the budget.

## Inbox

"What's in my Inbox?", "any rules waiting?":

Run `cyber lessons`. Each pending lesson is a rule cyber drafted from corrections or repeated failures, with its evidence and the note it would go into. Show each one: the rule, where it came from, the target note. Then ask the user what to do with each. Run `cyber lessons keep <id>` (or `--text '<edited rule>'`), or `cyber lessons dismiss <id>`, only for the ones the user names. Never keep or dismiss a lesson on your own. A kept rule prints a receipt; `cyber revert <receipt>` undoes it.
