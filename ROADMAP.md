# Roadmap

This is version 1.0.0. hippo is one person's project, so there are no dates here. "Planned" means I intend to do it and know roughly how. "Idea" means it is not designed yet and may not happen.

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
- Skill switches for Claude Code: `hippo skills` lists the skills each profile and Codex has, and `hippo skills set` and `undo` turn a personal Claude Code skill on or off, for you only, at a terminal ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/skill-toggles.md)).

## 1.0

1.0 is tagged on 12 December 2026. In 1.0, hippo is renamed Cyber and keeps every feature, and gains chips. 1.0 is local only: one person, one machine, no hub and no sign-in. [The design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/hippo-1.0.md) says what 1.0 is and how each goal is measured; [the 1.0 plan](https://github.com/VanitasCaesar1/hippo/blob/main/docs/plan-1.0.md) gives the order of the pull requests, what gates the tag, and what drops first if time runs out. Each part has its own design, reviewed before its code.

What 1.0 holds, and what is built in 1.0.0:

1.  **Every session gets its memory.** Built and released in 0.9.0: every hook run logged, hooks for every profile and agent (`hippo hooks install --all`), and `hippo doctor --coverage`. Its 99% target over 14 days is measured on the maintainer's machine and reported after the tag.
2.  **Chips.** A short base in your instruction file, and one chip per kind of work that a session loads when it names one or the agent asks ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/chips.md)). Built in 1.0.0: `hippo chip list`, `show`, `write` and `undo`, the `hippo_chip` MCP tool, loading and restoring in Claude Code, Codex and OpenCode, and `hippo stats chips`. Off until you create the chips folder. A command only you can run saves a chip.
3.  **The Scorecard's code.** Default chips per profile or project (`chip_defaults`, or `CYBER_CHIP` from a launcher), and a holdout that, while you turn it on, gives one default pick in two the base alone and records its arm; a chip you name is never held out ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/scorecard.md)). Built in 1.0.0: the method, default chips, the holdout and each session's arm in the hook log. **Not built:** `hippo stats scorecard`, which counts by arm and by chip, and the app's Scorecard counts that read it; they come in a 1.0.x release before any window opens. The holdout is off until you turn it on.
4.  **A desktop app** on Rune, for macOS: Home, Search, Settings, and the Loadout where chips are edited ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/desktop.md)). Built in 1.0.0: Home, Search, Settings (with the page for your instruction files, chips and default chips) and the Loadout with its editor, as Cyber.app, a download for Apple silicon, ad-hoc signed and not notarised; notarised in 1.x.
5.  **The rename's first phase.** The docs, the app and the brand say Cyber, and `cyber` is a command beside `hippo`. An existing `~/.hippo` stays where it is; a new install uses `~/.cyber`. Built in 1.0.0, with a `cyber` link in the install script, the release archive and the Homebrew formula. No hook, guard or MCP entry changes, so nothing an agent runs changes; the binary itself is renamed in 1.x ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/rename.md)).

The cuts are done: the community feed, the first desktop app and the card command are gone, and packs and the registry are frozen.

### After 1.0

- **Reports, after the tag,** each published whatever it says: Goal 1's 14 days; whether repeats went down after the delivery fix; chips against the full instruction file (which decides whether chips turn on); and the Scorecard's verdict on chips, once its window has run. Too few sessions means no verdict, and the report says so.
- **In 1.x, in this order:**
  1. one memory per person: every profile and agent in one home, with repositories as scopes, and today's separate homes merged with a dry run and an undo (and, if that design keeps it, `~/.hippo` moved to `~/.cyber`);
  2. the rename's second phase: the binary itself becomes `cyber`, with `hippo` linked to it, and hooks and MCP move to the new name by an explicit command;
  3. rules that don't pile up: a daily digest, "remember this" kept from your own words after a second model confirms it, and one set of verbs;
  4. the first ten minutes: one command from install to the first kept rule, and the app's Welcome and Memory screens;
  5. the app notarised, with the CLI bundled, a Homebrew cask, Activity and a menu-bar item;
  6. backup and restore: an encrypted backup in the restic format, a recovery key you keep, and `forget` that reaches the backup;
  7. memory beyond corrections: facts, decisions and open work, with nightly upkeep;
  8. rules kept without waiting, when a second model confirms them from your own words in three sessions;
  9. speed budgets that CI holds;
  10. an `npx` package.
- **Then:** teams and a hub.

## Planned

- **The guard's `ask` and `block`.** Once `hippo guard test` counts on real history show which defaults are quiet enough; then `unknown-egress` and `command-from-fetched` ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/guard.md#rollout)).
- **The shared Inbox in a desktop app,** with who saw and who decided, and the Share dialog. Sharing comes back with teams in 1.x.
- **`[secrets]` references** and the guard's secrets rules ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/secrets.md#rollout)).
- **More runner presets.** Codex, Muse and OpenCode as checked `command` recipes, then presets; a reviewer on another vendor ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/runners.md#rollout)).
- **The org brain.** One brain for an organisation's people and agents: team and shared brains on a hub, plans that reach running sessions, shared files in an S3-compatible bucket, and access between teams by request. For use inside the maintainer's own organisation first; not released ([design](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/org-brain.md)).

- **Checking the Cursor and Gemini CLI adapters on real sessions.** Cursor's transcripts were confirmed by their structure only, and Gemini CLI's format comes from its source; both need a run against real history, as Codex's hooks had.
- **History from more agents.** Windsurf, Zed and other MCP clients use hippo's tools but their own sessions are not read. An adapter needs a redaction test before it lands.
- **Measuring whether dreaming helps.** `hippo eval` measures a small invented set. It does not show whether the nightly pass makes an agent's work better on real notes. I want a measurement that does, before claiming it. 1.0's repeats audit and its two readings are the first step.
- **Packs by other authors.** The registry takes outside entries today ([`registry/README.md`](https://github.com/VanitasCaesar1/hippo/blob/main/registry/README.md)). None exists yet.
- **Signed and notarised macOS builds.** The desktop app is notarised in 1.x; the CLI binaries are signed too if backup needs it. Today the release binaries are not signed with a Developer ID or notarised; `install.sh` fetches them with curl, so they run.

## Ideas

- **Hosted dreaming and private packs.** Not designed in public yet.

To suggest something, open an issue. A new feature or contract starts as a design doc in [`docs/designs/`](https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/README.md) before any code.
