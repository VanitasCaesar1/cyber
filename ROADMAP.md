# Roadmap

This is version 0.9.0. hippo is one person's project, so there are no dates here. "Planned" means I intend to do it and know roughly how. "Idea" means it is not designed yet and may not happen.

The text lives in `ROADMAP.md` at the root of the repository, and the docs site shows the same file. How the built parts work is in [Architecture](https://vanitascaesar1.github.io/hippo/docs/architecture.html); what is missing or rough today is in [Limits and known gaps](https://vanitascaesar1.github.io/hippo/docs/limits.html).

## What is built

- The core and CLI: an index of Claude Code, Codex, Cursor, Gemini CLI, DeepSeek Harness (`dsh`), OpenCode, Muse Code and Command Code transcripts, `recall` and `ask`, the overview, `fleet`, `incidents` and `xray`.
- An adapter for DeepSeek Harness (`dsh`): its session logs, compressed or not, with sub-agents and forks ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/dsh-adapter.md)).
- An adapter for OpenCode: OpenCode 2's SQLite database, read-only and session by session, with sub-agents and forks ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/opencode-adapter.md)).
- An adapter for Muse Code: its session logs, as Muse 1.4.18 writes them ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/muse-adapter.md)).
- An adapter for Command Code: its version 3 session files ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/command-code-adapter.md)).
- An adapter for Cursor: its agent transcripts, from the editor and `cursor-agent`, with sub-agents ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/cursor-adapter.md)).
- An adapter for Gemini CLI: its saved sessions in both the older JSON and the newer JSON Lines form, with sub-agents ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/gemini-adapter.md)).
- An MCP server, `hippo mcp`, so any agent that speaks MCP can ask hippo for the start block, past sessions, the day and incidents, and `hippo mcp install` for seven clients ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/mcp-server.md), [docs](https://github.com/VanitasCaesar1/hippo/blob/main/docs/mcp.md)).
- Notes, context, and hooks for Claude Code, Codex and Gemini CLI, and a start hook for Cursor, each running hippo by its absolute path from per-person files.
- Runners: which CLI, model, effort and account hippo's own model calls use, per role, with fallback inside a data domain, each call in an OS sandbox with a limited environment ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/runners.md)).
- The guard's incidents after the fact: remote scripts, a fresh clone's code run, credential reads and changes to hippo's hooks, read from every agent's transcripts ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/guard.md)).
- A guard before the fact, warn-only and machine-wide: `hippo guard check` in Claude Code's, Gemini CLI's, dsh's and OpenCode's pre-tool hooks, team rules in a note, machine rules, self-protection, `guard test` over your own history ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/guard.md#part-b-before-the-fact-a-guard-in-the-agent)).
- The accept rule: a shared security setting that makes hippo stricter applies at once, one that loosens it waits for `hippo accept` on each machine ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/common.md#rule-3-tightening-takes-effect-at-once-loosening-needs-a-local-accept-on-each-machine)).
- A shared Inbox for teams: lesson identities and decisions through git, per-person opt-in, no quotes, markers on kept bullets ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/team-brain.md)).
- Secrets that reached a model, from redaction rows that name the kind and the turn, never the value ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/secrets.md)).
- A private `$HIPPO_HOME` (0700 folders, 0600 files), a version floor for shared workspaces, and an install script that records the checksum it checked ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/common.md)).
- Dreaming with a fresh-context reviewer, receipts, snapshots and revert, and its schedule: launchd on macOS, printed cron and systemd lines elsewhere.
- Rules that are learned once and given everywhere: corrections grouped by meaning across the whole history, rules from agent memories you turn on, reversals that retire the older rule, kept rules in every start block (machine-wide ones outside the workspace too) and again when a long session changes topic, an in-session question for pending rules, and `hippo stats repeats` ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/remember.md)).
- Brain arranged by hand: folders dragged between columns or moved with ⌥-arrows, saved per person, Reset layout with Undo, and links routed around cards at every zoom ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/brain-arrange.md)).
- Brain links you can read: the links of the card you point at, with arrows for direction and counts, a drag that moves the real card, and an overview that fills the window ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/brain-links.md)).
- `hippo eval` with a synthetic question set.
- Packs: `hippo add` and `hippo packs`, the registry tool and its static site, and 26 first-party packs (23 pass packs and 3 theme packs), all reviewed and listed in the registry.
- A Claude Code plugin and a Codex plugin that set hippo up with no terminal (`hippo setup`, [design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/setup.md)), an install script, release binaries for macOS and Linux, and a Homebrew formula attached to the release.
- A DeepSeek Harness (`dsh`) plugin, installed from GitHub: the start block in each new session, and `hippo_ask` and `hippo_day` as tools ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/dsh-plugin.md)).
- An OpenCode plugin, installed from GitHub: the start block in the system prompt of each top-level session, and `hippo_ask` and `hippo_day` as tools ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/opencode-plugin.md)).

## Next: 1.0

1.0 is designed, and the design was revised on 10 December 2026. In 1.0, hippo is renamed Cyber and keeps every feature. 1.0 is local only: one person, one machine, no hub and no sign-in. Its first stage is built, though no machine has yet run the 14 days its 99% target is measured over, and most of the removals are done (the community feed, the first desktop app and `card`); the rest is not built. [The design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/hippo-1.0.md) makes hippo the memory of one person's coding agents, across every profile, agent and repository, and says how each goal is measured. Each part gets its own design, reviewed before its code. [The 1.0 plan](https://github.com/VanitasCaesar1/hippo/blob/main/docs/plan-1.0.md) gives the order, the pull requests and the proof for each part, and where each stands.

1. **Every session gets its memory.** Built: every hook run logged, hooks for every profile and agent (`hippo hooks install --all`), each session resolved to its repository, and `hippo doctor --coverage` reporting how many sessions got their start block. The target is 99% over any 14 days; no real machine has been measured against it yet.
2. **A repeats audit.** A hand-labelled check that `hippo stats repeats` counts real repeats, before anything else is built on it.
3. **Chips and the Scorecard.** A short base in every session, with named chips of instructions a session loads when it needs them. The Scorecard holds chips back from a share of sessions and counts whether sessions with chips get fewer corrections; if they don't get at least 20% fewer after four weeks, chips go back to a text file ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/scorecard.md)).
4. **One memory per person, and the rename.** One home for every profile and agent, with repositories as scopes; today's separate homes merged into `~/.cyber`, with a dry run and an undo, in the same step that renames hippo to Cyber.
5. **Rules that don't pile up, the first part.** A daily digest; a rule you ask for in a session ("remember this") kept there, once a second model confirms it against your own words; and one set of verbs, `keep`, `dismiss` and `undo`, for everything.
6. **The first ten minutes.** One command from install to the first kept rule, drafted from the history already on the machine.
7. **Cuts.** The community feed, the first desktop app (Hippo.app) and the `card` command are removed; packs and the registry are frozen.
8. **A desktop app.** A small app on Rune, signed and notarised: Welcome, Home with the Scorecard, Memory (rules), the Loadout where chips are edited, Settings and search. Every change it makes is also a CLI command ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/desktop.md)).

### After 1.0

- **The readings, as 1.0.x reports.** Whether repeats went down, after the delivery fix and again after 1.0, and the Scorecard's verdict on chips, each published either way. They no longer hold up the tag.
- **In 1.x:**
  - backup and restore: an encrypted backup in the restic format, in a folder or a bucket you own, with a recovery key you keep, `hippo forget` that reaches the backup, and a restore drill in CI;
  - speed: a measured baseline and budgets that CI holds;
  - memory beyond corrections: facts, decisions and open work, each with its own gate; nightly upkeep that finds duplicates, contradictions and facts the code has outgrown; proposed fixes to `CLAUDE.md`, `AGENTS.md` and the agents' own memory, which only you apply;
  - rules kept without waiting: a rule a second model confirms, backed by your own words in three sessions and naming nothing safety-related, kept and shown in the digest with its undo;
  - the app's Activity screen and menu-bar item; the timed first run, the Homebrew tap and an `npx` package; `hippo view` and the site's live demo removed;
  - teams and a hub.

## Planned

- **Chips, in 1.0.**
    - A person keeps a short base in their instruction file, plus one file per kind of work (UI, design, operations).
    - hippo gives a session the chip named on the first line of its first prompt (`chip: craft`), or the one the agent asks for, restores it after compaction, and records which one it had.
    - Off until `$HIPPO_HOME/chips/` exists; the maintainer creates it once the eval against the full instruction file passes ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/chips.md)).
- **The guard's `ask` and `block`.** Once `hippo guard test` counts on real history show which defaults are quiet enough; then `unknown-egress` and `command-from-fetched` ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/guard.md#rollout)).
- **The shared Inbox in a desktop app,** with who saw and who decided, and the Share dialog. Sharing comes back with teams in 1.x.
- **`[secrets]` references** and the guard's secrets rules ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/secrets.md#rollout)).
- **More runner presets.** Codex, Muse and OpenCode as checked `command` recipes, then presets; a reviewer on another vendor ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/runners.md#rollout)).
- **The org brain.** One brain for an organisation's people and agents: team and shared brains on a hub, plans that reach running sessions, shared files in an S3-compatible bucket, and access between teams by request. For use inside the maintainer's own organisation first; not released ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/org-brain.md)).

- **Checking the Cursor and Gemini CLI adapters on real sessions.** Cursor's transcripts were confirmed by their structure only, and Gemini CLI's format comes from its source; both need a run against real history, as Codex's hooks had.
- **History from more agents.** Windsurf, Zed and other MCP clients use hippo's tools but their own sessions are not read. An adapter needs a redaction test before it lands.
- **Measuring whether dreaming helps.** `hippo eval` measures a small invented set. It does not show whether the nightly pass makes an agent's work better on real notes. I want a measurement that does, before claiming it. 1.0's repeats audit and its two readings are the first step.
- **Packs by other authors.** The registry takes outside entries today ([`registry/README.md`](https://github.com/VanitasCaesar1/hippo/blob/main/registry/README.md)). None exists yet.
- **Signed and notarised macOS builds.** The 1.0 desktop app is signed and notarised; the CLI binaries follow in 1.x if backup needs them signed. Today the release binaries are not signed with a Developer ID or notarised; `install.sh` fetches them with curl, so they run.

## Ideas

- **Hosted dreaming and private packs.** Not designed in public yet.

To suggest something, open an issue. A new feature or contract starts as a design doc in [`docs/designs/`](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/README.md) before any code.
