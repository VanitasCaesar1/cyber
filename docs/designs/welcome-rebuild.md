# Welcome, rebuilt: a first run that works end to end

*   **Author:** Chakravarthi Chintapatla
*   **Status:** In review
*   **Date:** 2026-12-13, revised the same day after a fresh-context review (zoom out, inventive catalyst, comprehension, design, structure, style, implementation readiness, codebase details)
*   **Written against:** `main` at 16dcc23e, after the fixes in [#394](https://github.com/VanitasCaesar1/cyber/pull/394) to [#401](https://github.com/VanitasCaesar1/cyber/pull/401) merged
*   **Parent:** [The desktop app](desktop.md) ([Welcome](desktop.md#welcome) and [The engine the app uses](desktop.md#the-engine-the-app-uses)), and the `onboard` face in [cyber 1.0](cyber-1.0.md#install-and-the-first-ten-minutes-first-runmd) (its 2026-12-12 amendment). [What this amends](#what-this-amends) lists every rule this document changes.

--------------------------------------------------------------------------------

## Overview

Welcome is the app's first run: it installs the engine, reads the person's agent sessions, drafts rules with their model, lets them keep the good ones and installs the hooks that deliver them. On a real Mac with an older `cyber` in the terminal it could not be finished, and an audit found about twenty breaks behind that one. The breaks a person hits are fixed and merged. This document plans the rest in two projects, in this order:

1.  **Welcome works.** The app tells engines apart by a contract number, carries its own engine, and every step sits in one frame with a fixed footer. It ends when a signed build, on a Mac with no `cyber`, reaches Home with rules kept and hooks working, and an end-to-end test proves the same.
2.  **Welcome shows more.** Four additions to what `onboard` prints, so a person sees what Cyber removed, what it will send, what it will write and how big the start block gets, plus Back on every step, Keep remaining and Hello's moving agent name.

Project 2 starts after project 1 ships.

## The problem

**A person with an older `cyber` can't start.** The app drives `cyber onboard`, which an engine built before December does not have, and every engine prints `cyber 1.0.0`, so the app can't tell an old one from a new one. On launch the app opened Home without a word; **Run Welcome again** looped on "Agents didn't load". The app bundle carries no engine ([bundle.sh](../../app/scripts/bundle.sh)), so Install installs nothing, and `bin-path` can name a stale `~/.cargo/bin/cyber` ahead of a newer one ([run.rs](../../app/cyber-app/src/run.rs), `resolve_in`).

**The step that shows what Cyber found didn't appear.** With every agent kept on a history older than 30 days, the engine sent the 30-day result before the confirm and never again, while the app waited for one after it. The three corrections a person repeats most never showed. Fixed in #396.

**Smaller breaks in the same audit, all fixed:**

| Where | What happened | Fixed in |
|---|---|---|
| CLI, `draft --estimate` | Its help said it writes nothing; it rebuilt the rollup and deleted the pending marker. Its `command` could name a different program than the calls ran | #397 |
| CLI, `read` | A confirm on a finished home moved it back to in progress | #398 |
| CLI, `deliver`, `skip`, usage errors | `--agent opencode` passed the parser, then failed; `skip` left scratch behind under a running read; a usage error printed no `error` line | #398 |
| App, Index, Install, Deliver, Keep, Draft, keys | A failed resume hung on "Starting to read."; **Skip drafting** before the estimate skipped the wrong thing; a second schedule could start; "Cyber is installed." with no engine; a wrong sentence flashed after delivery; a resumed Keep said the wrong thing; the Draft resume was unreachable; ⌘ keys and Esc were swallowed; **Restore a backup** named a command that doesn't exist | #399 |
| App, agent sessions | Return pressed a greyed Primary, so an agent session could confirm a read; Welcome hid the "Opened by …" band; renders made from an agent session showed every button greyed | #400 |
| View, morning | The waiting days of a pending rule came from the wall clock, not the night's clock, and a test turned red on 2026-12-13 | #401 |

What is left is the cause of the first problem (no contract, no bundled engine) and the review of the prototypes: one structure and alignment across every step, the website's look, and more substance on each step.

## Goals

1.  A person with any engine on the Mac, or none, reaches Home with rules kept and hooks working, or is told exactly what to do.
2.  Every step uses one frame: step bar, the words, a facts table, the evidence, and a footer whose buttons never move.
3.  Before anything leaves the Mac, the person sees what goes, to which commands, and how many calls.
4.  Before a hook is written, the person sees the exact entries; on the last step, they see every file Welcome wrote and the commands that undo each.
5.  Every branch has a screen with one way forward, and an end-to-end test drives each.

## Non-goals

*   An account, telemetry, or anything required to reach Home.
*   Notifications and a menu-bar item. [desktop.md](desktop.md) rules out the first and defers the second.
*   Backup and restore. There is no `cyber restore`; #399 removed the line that named it.
*   Rule checks ([rule-replay.md](rule-replay.md), in review). Welcome shows their result once they exist.
*   Proof inside Welcome that the hooks work. The proof is Home's coverage line after the person's first real session; a test in [onboard_preview.rs](../../crates/cyber/tests/onboard_preview.rs) already shows the preview equals what the hook prints.
*   Leaving out one project inside an agent, a settings backup, a sent-calls ledger and a closing Done screen: the review found each costs more than it gives, and [Alternatives considered](#alternatives-considered) says why.
*   Importing lines from `CLAUDE.md` or `AGENTS.md` as rules. [routes.md](routes.md#agent-written-lines-are-support-not-evidence) decided those lines are support, not evidence; this plan only marks a draft already in such a file.

## What the person sees

### Step names

The screens use plainer names than the engine. The engine's names, the `onboard` subcommands and the code are unchanged.

| On screen | `onboard` step | Subcommand |
|---|---|---|
| Hello | none | `detect` (D3 B) |
| Install | `install` | `status`, `install` |
| Agents | `detect` | `detect`, then `read` starts |
| Read | `index` | `read` |
| Draft | `draft` | `draft --estimate`, `draft --calls` |
| Keep | `keep` | `keep`, `preview` |
| Hooks | `deliver` | `deliver` |
| Nightly | `schedule` | `schedule` |
| You're set | none | none; it reads what the earlier steps already hold |

### The frame, on every step

```text
┌ CYBER ─── Install · Agents · Read · Draft · Keep · Hooks · Nightly ─────────────────────┐
│                                                                                         │
│  Reading your sessions.              ┌───────────────────────────────────────────────┐  │
│  187 corrections so far.             │ 187 corrections   864 sessions   12 repos     │  │
│                                      │ ▮▮▮▮▮▮▮▮▮▮▮▮▮▮▮▮▮▮▮▮▮▮▯▯▯▯▯▯▯▯  480 of 864      │  │
│  Read 480 of 864 sessions.           │ Quotes so far                                 │  │
│                                      │ "no, run the migrations first"     11 times   │  │
│  ─────────────────────────           │ "use pnpm here, never npm"          7 times   │  │
│  READS   Sessions of 3 agents        │ Removed before indexing: 4 keys, 2 emails     │  │
│  WRITES  The index                   └───────────────────────────────────────────────┘  │
│  UNDO    Back, per agent                                                                │
│                                                                                         │
├─────────────────────────────────────────────────────────────────────────────────────────┤
│  ‹ Back  esc   Quit any time. Cyber picks up here.          [ Skip drafting ] [ Draft ] │
└─────────────────────────────────────────────────────────────────────────────────────────┘
```

*   **The brand and the versions.** At the left of the top bar: the mark, the word CYBER and one square hairline chip in two parts, `APP 1.0.0 │ ENGINE 1.0.0`, in uppercase mono, the labels in the muted colour and the values in the text colour. APP is the app's own version. ENGINE is the version of the `cyber` the app will use, the one the Install step's "Where" line names, read with `--version` each time Welcome opens and again after Add to terminal or Update engine puts a new engine in place (each answer is matched to the question that asked it, so a late answer about the old file never shows as the new one). It is never the bundled engine's version unless that engine is the one in use. The engine part says: its version while a read is awaited as `···`, held at the width of a five-character version so the chip does not move when the answer arrives; `NOT INSTALLED` when there is no `cyber` on this Mac yet; its version in the warning colour when the engine is older than the app can use (`OLD` when the version is not known); `UNKNOWN` when it answered its status but not `--version`. The chip carries one accessible name, such as "Cyber app 1.0.0, engine 1.0.0", "…, engine not installed", "…, engine being checked" or "…, engine 0.9.2, older than this app can use". It shows only from 1 000 points wide, and the step bar moves right rather than sit under it.
*   **Step bar.** The seven steps, sentence case; a finished one carries a dot, the current one the bright underline. Hello and You're set hide it.
*   **The words.** A headline of at most five words on two lines (the outcome, then a grey line), at most one sentence, then the facts table.
*   **The facts table.** At most three rows, from one set of labels: READS, SENDS, WRITES, NEEDS, UNDO. A step that writes nothing has none.
*   **The evidence.** The step's one group of controls and the proof behind it, in the person's own words and numbers.
*   **The footer.** Fixed, 72 points high, full width, the same on every step. Leading: **Back** with `esc` on every step after Hello, then the resume line. Trailing: the leave button, then the Primary. A disabled Primary says why in the sentence.
*   **Keys.** Return presses the Primary on Hello, Install, Agents, Keep and You're set. On Hello and Draft the ← and → keys switch the panel's two tabs; on Keep they move between the waiting drafts, ⌫ dismisses the draft on screen and **E** edits it (none of them while a text field or the edit sheet has the keys). On Read, Hooks and Nightly, whose Primary sends data, writes hooks or installs a schedule, Return presses nothing: [desktop.md's rule](desktop.md#welcome), unchanged.
*   **The grid (D1 B).** Twelve columns, 24-point gutters. From 1 100 points wide, 48-point margins; the words take the leading five columns and the evidence the trailing seven, both from the same top line. At the minimum, 880 × 600, 32-point margins: the words keep 300 points and the evidence takes the rest, about 480; the hook entries wrap there. The words never scroll; the evidence scrolls inside its panel. Hello uses six columns for the words.

### Step by step

| Step | Headline | Evidence | Facts | Primary · leave |
|---|---|---|---|---|
| **Hello** | Over the headline, the one label Welcome has: "SETUP · ABOUT THREE MINUTES". "Correct an agent once." / "*Claude Code* remembers." Then the lede: "Cyber reads the sessions your coding agents leave on this Mac and turns **what you keep correcting** into rules. A second model checks each one, and **every new session starts with the rules you keep**. Nothing leaves this Mac until you press Start drafting.", and a chip for each of Claude Code, Codex, Cursor and OpenCode | An example in a panel headed "What you said" / "An example", with two tabs, **What you said** (three made-up quotes, each with its agent, project and day, and under them the rule they make: rule, from, and the check with its green dot) and **The rule** (the rule block alone), switched by click or ← →; a caption says the words are made up | none | **Set up Cyber** · **Skip setup** |
| **Install** | "Add Cyber to your terminal." / "Version 1.1, checked." | A short log in the console's style, one line each for where the engine goes, its version and its path, each with a state dot (and the older-than-this-app note when it applies); the `PATH` line when `~/.local/bin` is not on it | WRITES `~/.local/bin/cyber` · UNDO delete that file | **Add to terminal** · **Skip setup** |
| **Agents** | "Found 4 agents." (it counts the rows below, one per agent and profile) / "Cyber only reads them. Press an agent to leave it out." | One row per agent and profile with the agent's own mark, its sessions and date span; a row you press is left out, drawn quiet and marked "Left out" | READS session folders · WRITES a scratch index, deleted unless you press Read · UNDO untick | **Read 864 sessions** · **Skip setup** |
| **Read** | "Reading your sessions." / "187 corrections so far." | Three tiles (corrections, sessions read, agents; repositories when the engine counts them), one full-width progress meter, then a "Repeated most" table ("Quotes so far" while reading) with a bar and a count per quote; "Removed before indexing: 4 keys, 2 emails" as a quiet line under it | Sessions N · Agents N · Leaves this Mac: Nothing | **Draft** · **Skip drafting** |
| **Draft** | "Draft with a model." / "See what's sent first.", and the lede "Cyber sends only the turns around each correction, with keys and personal data taken out." | Before the press there is one view, a compact "What's sent" panel (no tabs). Once a call has run the panel head carries two tabs, **What's sent** and **Drafting**, Drafting first, and the person can flip back to what was sent; the head's right side says "N calls", or "Call K of N" while calls run. The panel (each group's redacted quotes in a dark field, then one line each for the action, profile and project and the notes), the two commands in a two-column table, and desktop.md's warning, "Drafts can be wrong, and redaction is pattern matching." During: a log with one row per group, "Drafting 1 of 3" and the quote, then the reviewer's verdict with its state dot | Model (the draft command) · Calls About N · Checked by A second call | **Start drafting** · **Skip drafting**; while calls run, the leave button is **Stop drafting** |
| **Keep** | "Keep these rules?" / "You decide each one." | One draft card (quotes, title, rule, verdict, "already in your CLAUDE.md" when true) with ✕, **Edit** and **Keep**; above it `‹ 2 of 3 ›`, two arrows that move between the waiting drafts without writing anything (Keep, Edit and ✕ act on the draft shown); the queue as chips; **Keep all 3**, the footer's secondary button before the primary (it counts the drafts still waiting, the one on screen too, and keeps its confirm and stopped lines above the footer); the start block with its size against the cap sits in a panel under the headline, where the facts table was | none (the start block panel stands in); the footer's line is "← → to move · ⌫ dismiss · E edit" | **Review hooks** · none |
| **Hooks** | "Start with one agent?" / "Two entries change." | A table with one row per agent and profile ("Claude Code", "Claude Code, work"), each with a square tick box, the agent's mark (the name stays on one line at full size), its file and its state (New, Replaced, Unchanged, Left out, and after the press Written, Removed or Taken out), the most used agent ticked; each row's exact entries added, replaced or removed sit one quiet, small **Show N entries** line away under its file, so a collapsed row is about 50 points tall, the event name over its command, paths shown as `~/…` | WRITES the files listed · UNDO `cyber hooks uninstall --agent NAME` | **Install hooks** · **Skip hooks** |
| **Nightly** | "Learn while you sleep." / "Each night Cyber reads the day's sessions and drafts what's new. They wait in Needs you." | The time as a field with ▲ and ▼ that move it by 15 minutes, and the Mac's time zone beside it, over the day strip; no other block | WRITES a launchd job · NEEDS this Mac awake · CHANGE LATER Settings › Schedule (the pane is named Schedule) | **Run nightly** · **Skip nightly** |
| **You're set** | A green-dot "SET UP" line, then "You're set." / "Correct once, from now on." | Three tiles from state already held, never a new read: the rules kept, the agents hooked, the nightly time (or Off); then a short list of what to do next (the last item: "Change anything in Settings. Agents, hooks and the nightly time.") | none | **Open Cyber**, with **Read the docs** before it, which opens the quick start on the docs site · none |

Both Nightly buttons open **You're set**, the end of the flow; its one button opens Home, which shows the kept rules and the start block's first line, as desktop.md's rule 8 says. When the nightly run was skipped, Home shows the toast "The nightly run is off" as it opens. You're set has no Back, since the step before it has already written what it was asked to and Home is where each of those is undone; it writes nothing, so a person who quits there resumes on Home.

Welcome shows each agent by its own mark, from LobeHub Icons (MIT), vendored with their licence in `app/cyber-app/icons/agents/`, in ink colour at the size of the row; an agent with no mark gets a two-letter one.

### Back on every step (D4 B)

**Back** and Esc go back one step on every step after Hello, with the existing undo commands rather than a new undo contract. A step whose effect is done opens in a done state that shows what it did, with its undo as a Quiet action in the evidence. Going back never undoes anything by itself: the person presses the undo.

| Done step | Done state | Undo, through an existing command |
|---|---|---|
| Agents and Read | The agents read, each with its sessions | **Leave out from now on**, per agent: `cyber config add exclude_roots <folder>`. The sessions already read stay in the index; the row says so ("Its 210 sessions stay in the index"). Forgetting them is desktop.md's flow F10, not built |
| Keep | Each rule decided | A kept rule: **Undo**, `cyber lessons undo <id>` then `cyber lessons restore <id>`, which returns it to waiting. A dismissed one: **Restore**, `cyber lessons restore <id>` |
| Hooks | The agents hooked; once a session has started with one of them, a confirmation row under it, "A new session started with your 2 rules. · just now" (C7), shown only from that evidence | **Remove hooks**, per agent: `cyber hooks uninstall --agent NAME` |
| Nightly | The time set | **Remove schedule**: `cyber schedule uninstall` |

Draft has no undo: drafts wait until they are kept or dismissed. After an undo the step can be done again; that is the step, not a redo, and there is still no redo command ([desktop.md decision 8](desktop.md#decisions)).

### Branches, each with one way forward

| Branch | Screen |
|---|---|
| No engine | Install: "Add Cyber to your terminal." with the bundled engine |
| Engine too old (no `onboard`, or a contract below the app's) | Install: "Cyber needs an update." with the path and version found, and **Update engine** |
| Engine broken (`onboard status` fails for another reason) | Install: "Cyber didn't start." with the error behind Details, and **Try again** |
| App run from Downloads | Install: "Move Cyber to Applications." The Primary waits until it is moved |
| No agents found | Agents: the folders looked in, **Look again** |
| No corrections | Read: "No repeated corrections yet." The Primary becomes **Review hooks**, since the start block still helps |
| No model command | Draft: the commands Cyber looks for, and **Skip drafting**; Home lists "Add a model to draft rules" |
| A model call fails, or the usage limit is hit | Draft: the error, the drafts kept so far, **Try again** |
| Every draft rejected | Keep: "No rule passed the check." with the reasons, and **Review hooks** |
| Opened by an agent | Every write is off, including Install's copy, the undos and Keep remaining; the "Opened by …" band shows inside Welcome |

**A quit at any step** reopens at that step on the next launch. Most steps redraw from a command: Install from `status`, Agents from `detect`, Draft from `draft --estimate`, Keep from `keep --list`, Hooks from `deliver --plan`, Nightly from `status`. Read shows less: its totals and its removed line come back (from the index), but "Quotes so far" doesn't, and the groups of the estimate stand in for the three repeated most.

## Technical plan

### What `onboard` prints, and the contract number

Every output change is additive: a new field or event that an older app ignores. Inputs are not additive in the other direction: `read`'s stdin refuses unknown fields ([face.rs](../../crates/cyber/src/cmd/onboard/face.rs), `deny_unknown_fields`) and a new flag exits 2 on an older engine. So the app needs to know what the engine accepts.

*   **C0. The contract number.** `onboard status` gains `engine: {version, contract}`, where `contract` is an integer. An engine that has `onboard` but no `engine` field is contract 1; this plan makes it 2. Each later pull request that adds an output the app reads or an input it sends raises it by one, and the app pull request that uses it requires that number. On start the app tells three cases apart:
    *   **Too old:** `status` exits 2 with a usage error (no `onboard`), or `contract` is below the app's. Install shows "Cyber needs an update."
    *   **Broken:** `status` fails any other way. Install shows the error and **Try again**.
    *   **Newer:** `contract` is above the app's. The app goes on, sending only inputs from its own contract and reading only the fields it knows.

    This is a different check from the home's format. `format.json` (`HOME_FORMAT`, [config.rs](../../crates/cyber-core/src/config.rs)) says which engine wrote the home's files, and a home newer than the engine stays desktop.md's "Engine too old" state on Home. `contract` says which `onboard` face an engine speaks. The app's error is named `OnboardTooOld`, next to `AppTooOld` in [ui/error.rs](../../app/cyber-app/src/ui/error.rs), because the hook log already has an `EngineTooOld` reason ([hook.rs](../../crates/cyber/src/cmd/hook.rs)).

    On a finished home, an engine too old for `onboard` doesn't open Welcome: Home opens with desktop.md's existing Needs-you line for an older engine, whose action is **Update engine**.
*   **C1. Redaction counts.** `read`'s `count` event gains `removed`: a count per kind of what redaction removed from the sessions read so far, summed from the index's `redactions` table ([index.rs](../../crates/cyber-core/src/index.rs)), so a resumed Read shows it too. Counts only, never an example.
*   **C2. What's sent, in the estimate.** Each group in `draft --estimate` gains `evidence`: the redacted turns its draft call carries, plus the other fields the prompt holds (the action, the profile, the project, candidate note paths and headings, and the rule a draft would replace). `command` becomes `commands: {draft, review}`, since review runs on its own runner, which can be a different program (`Role::Review`, `reviewer_command_override`). The person's consent is already bound to the estimate (`Consent::to`, [drafting.rs](../../crates/cyber-core/src/onboard/drafting.rs)); it now binds both commands. No new subcommand and no call.
*   **C3. The exact hook entries.** `deliver --plan` adds, per file, `lines` (the hook entries Cyber adds or replaces, as JSON text, not the whole file) and `removes` (the user-level entries Claude Code's plan takes out). The text comes from each `SettingsPlan` before it is applied: `install_with` ([hooks/all.rs](../../crates/cyber-core/src/hooks/all.rs)) keeps it, and `AllReport`, which today keeps only paths, carries it. The plan writes nothing, and the writer is still `SettingsPlan::apply`, so [Invariant 7](../site/src/architecture.md) is unchanged.
*   **C4. The start block for a set of rules.** `preview --rules id,id` takes waiting or kept rule ids and prints the block a session outside any workspace would get with them, plus `bytes` and `budget` (the home's rules budget). An unknown id prints an `error` line naming it. It uses `preview_of` ([preview.rs](../../crates/cyber-core/src/onboard/preview.rs)), which already takes a rule set. A workspace's own `budget_bytes` shows in Memory, not here.
*   **C5. Already in an instruction file (D6 A).** `keep --list` adds `already_in: [{file, line}]` per draft, from the match each group already records (`MemoryRef` and `has_memory`, [groups.rs](../../crates/cyber-core/src/lessons/groups.rs)). It covers user-level instruction files only, and is empty unless the person turned memory sources on, which is off by default.
*   **C6. Repositories read.** `read`'s `count` event gains `repositories`: the number of distinct repositories among the sessions read so far, from the index's `session_scopes` table ([index.rs](../../crates/cyber-core/src/index.rs)), so a resumed Read shows it too. A repository is what Home's map counts as one ([coverage/report.rs](../../crates/cyber-core/src/coverage/report.rs), `repository_of`): a scope of kind `repository-remote` (keyed by the `origin` remote, so two clones count once) or `repository-path` (keyed by the main checkout, so a worktree counts with its repository). A bare folder or a session with no folder counts for none. A number only, never a name or a path.
*   **C7. A hook seen working.** `onboard status` gains `hooks_seen: [{agent, profile, at, rules}]`: for each agent and profile whose hooks Hooks installed, the latest session start the hook log recorded after they went in. It reads only what the engine already writes: [the hook log](../../crates/cyber-core/src/hook_log.rs) (`logs/hooks-YYYY-MM.jsonl`), keeping lines whose `event` is `start` or `rules-only`, whose `outcome` is `delivered`, whose `agent` and `profile` match and whose `at` is not before the install time. `at` is that line's time and `rules` is the number of rule ids on it, which is the kept rules the start block carried; with a hundred or more rules a line is cut to fit its 4,096-byte limit and the count is lower. It is empty until a session has started, and nothing waits for it. Asking writes nothing. The install time is new: `onboard-state.json` gains `hooked: [{agent, profile, at}]`, written only by `deliver`, one entry per agent and profile it chose (`profile` is the Claude Code profile's name, and the agent's own name for the others). A file `deliver` finds already in place keeps the time an earlier `deliver` recorded, so a session that started in between still counts; a `deliver` replaces the list, so an agent no longer chosen stops being watched. A record's shape changes here, so this is a design change: a state file without `hooked` reads as no hooks watched, and no other writer touches the field. The session itself is the evidence, not the file on disk: an installed hook that never ran shows nothing.
*   **The engine places itself.** `onboard install --to <dir>` copies the running binary into `<dir>` as a new file (bytes written, not cloned, so no extended attribute travels with it), sets it to 0755 and renames it into place, runs `--version` on the copy, then writes `bin-path` (`hooks::write_bin_path`, [hooks.rs](../../crates/cyber-core/src/hooks.rs)) and `install.json` with the copy's path and sha256, in the keys `install.sh` writes. Without the new record, `cyber doctor` would read the replaced binary as tampered with ([doctor/security.rs](../../crates/cyber-core/src/doctor/security.rs), `install_check`). It refuses a target that is a Homebrew path or that `install.json` doesn't record and isn't empty, using `install.sh`'s folder rule. It is the only new writer, it runs as a CLI child, and it is refused under an agent marker like every write.

Each new output and input also gets its terminal face and a parity case ([cyber-1.0.md](cyber-1.0.md#install-and-the-first-ten-minutes-first-runmd): "the same in every face"):

| Change | The terminal (`cyber` with no arguments) | Parity case in `onboard_cli.rs` |
|---|---|---|
| C0 | Prints nothing new | `status` carries `engine` |
| C1 | One line after the read: "Removed before indexing: …" | The counts match the table |
| C2 | Before the consent prompt: the two commands, the calls and the first group's evidence, with "Show all" | The evidence equals what the stub model receives |
| C3 | The Deliver prompt lists the entries per file | `lines` equals what `deliver` wrote into scratch settings |
| C4 | Not used | `--rules` output equals `preview_of` for the same set |
| C5 | Keep's prompt adds "already in CLAUDE.md" | `already_in` is empty with memory sources off |
| C6 | The summary adds "across N repositories" | Sessions in two repositories, one with two clones, count 2; a plain folder counts 0 |
| C7 | Deliver adds "A new session started with your 2 rules." when one has, and never waits for one | After `deliver` and a real session-start hook, `hooks_seen` holds one entry with the agent, the profile, a time after the install and the rule count; a start from before the install does not count; asking writes nothing |
| `install` | Not used; `install.sh` does this job | A copy, its mode, `bin-path`, and a clean `cyber doctor` |

### The engine in the app (D2 A)

*   **Built and placed.** `bundle.sh` builds `cyber` from the root workspace for `aarch64-apple-darwin` (the app's only architecture; the binary lands in `target/aarch64-apple-darwin/release/cyber`), or takes a built one with `--engine <path>`, and places it at `Contents/Helpers/cyber`. `cyber-sync` is not bundled: no crate builds it yet, and it comes with the backup design.
*   **Signed.** The helper is signed first, then the app, each with the hardened runtime and a timestamp; `codesign --verify --strict --deep` checks the bundle. Pull-request and CI builds sign both ad hoc (`-s -`), and the same verify must pass. Notarising stays a manual step after CI, as today (decision E4): the release build is unsigned, and the maintainer signs, notarises and staples it. [app-download.md](app-download.md) lists the order. Signing in CI ([desktop.md decision 6](desktop.md#decisions)) is a separate change that needs signing secrets in CI.
*   **Found.** The app finds its engine at `current_exe()`'s `../Helpers/cyber`. A test passes the path in instead, and a build without a helper (`cargo run`) falls back to today's lookup.
*   **Installed.** Install compares contracts, not versions, following desktop.md's list: no engine at `~/.local/bin`, or an older copy that `install.json` records, gets the bundled one through `onboard install`; a newer or equal one is used as it is; an older Homebrew engine gets the `brew upgrade cyber` line, since Homebrew owns its files.
*   **Kept current.** After an app update, a copy the app placed that is older than the bundle shows Needs you's older-engine line, with **Update engine**, which runs the same `onboard install`. Nothing is replaced without that press.
*   **Hooks and the schedule follow.** Deliver and Schedule run from the copy at `~/.local/bin`, and both name the running binary (`hooks::chosen_binary`, `job_binary()` in [schedule.rs](../../crates/cyber/src/cmd/schedule.rs)), so they name the stable path, never the bundle.
*   **Not from Downloads.** A translocated app (its path under `AppTranslocation`) asks to be moved to Applications before Install goes on, as desktop.md already says.

### The app

*   **The frame (D1 B)** is built by adjusting the frame functions already in [welcome_view.rs](../../app/cyber-app/src/welcome_view.rs). A step supplies its words, facts and evidence; the frame places the footer's buttons. A split of that file comes later, if at all, and into a `welcome_view/` folder (a `welcome/` folder would become submodules of the state machine).
*   **The new commands the app runs** are `Ask`s in [run.rs](../../app/cyber-app/src/run.rs), each added to its pinned list: `onboard install --to`, `config add exclude_roots`, `lessons undo`, `lessons restore`, `hooks uninstall --agent`, `schedule uninstall`. `Step::Install.writes()` becomes true once Install copies the engine, so #400's refusal covers it.
*   **Motion** keeps desktop.md's three moves and adds one, Hello's agent name (D3 B), with its own Reduce Motion row. There is no shared-element move.

```text
 app (Welcome)                cyber onboard                         cyber-core
 ─────────────                ─────────────                         ──────────
 Hello    ─ detect ─────────► agents                         ◄───── detect, listing
 Install  ─ status ─────────► engine{version, contract} (C0) ◄───── onboard::state
          ─ install --to ───► bin-path, install.json        ──────► hooks, doctor record
 Agents   ─ detect, read ───► agents, scratch parts          ◄───── read, scratch
 Read     ─ read ───────────► count{removed (C1)}, thirty_days ◄─── read, events, index
 Draft    ─ draft --estimate► groups{evidence}, commands (C2) ◄──── drafting (no call)
          ─ draft --calls ──► drafted, verdict               ◄───── runners
 Keep     ─ keep, preview ──► queue{already_in (C5)}, block{bytes, budget} (C4)
 Hooks    ─ deliver --plan ─► files{lines, removes} (C3)     ◄───── hooks::all
          ─ status ─────────► hooks_seen{agent, profile, at, rules} (C7) ◄── hook log
 Nightly  ─ schedule --at ──► the launchd job                ◄───── schedule
```

## Risks and Mitigations

| Risk | Effect | Mitigation |
|---|---|---|
| The copied engine is quarantined or fails Gatekeeper | Every hook fails to run | `onboard install` writes a new file rather than cloning one, runs the copy before writing `bin-path`, and the end-to-end run is repeated on a downloaded, notarised build |
| A copy the app placed goes stale after an app update | Hooks and the nightly job run an older engine | Contract compared at every launch; Needs you's older-engine line with **Update engine** |
| Engine skew: Homebrew or Cargo engine elsewhere on the Mac | The terminal and the app run different engines | Hooks and the schedule name the stable path; Install never writes over Homebrew's files and shows `brew upgrade cyber` |
| An engine is refused and the person has no way out | Welcome stops at Install | The too-old screen always offers the copyable update line, **Check again** and **Skip setup**; PRs 8 and 9 merge back to back, with no release between |
| `cyber doctor` reads a replaced binary as tampered with | A false alarm about the machine's safety | `onboard install` rewrites `install.json` with the new sha256 |
| `draft --estimate` with evidence is large | A slow first paint of Draft | Evidence is what each prompt already carries, capped by the prompt's own budget; the app draws the first group and the rest when opened |
| A resumed step shows less than before the quit | A person is unsure what happened | Each step redraws from a command; Read's lost list is stated in [Branches](#branches-each-with-one-way-forward) |
| An agent session drives the app | A write the person never pressed | Every write, now including Install, the undos and Keep remaining, is refused under an agent marker, and a test covers each |
| More is shown on screen | A redacted secret is shown to the person | Every new field is built from already-redacted text or counts; no field carries an unredacted example |

## Rollout

The work lands as a stack of small pull requests, each with one revert. Project 1's pull requests ship together in one release, after PRs 8 and 9 and the end-to-end test have merged; no tag is cut between PR 8 and PR 9, because after PR 8 the app refuses every released engine until it carries its own. An app built for contract N bundles an engine of contract N, so skew can only come from an engine installed some other way. In project 2, each app pull request merges after the engine pull request whose contract it requires; a revert goes in the opposite order, app first.

## Alternatives considered

*   **Tell engines apart by version, a features list or probing (C0).** Every engine prints `1.0.0`, and a version would have to change with each pull request. A list of features is more flexible, but every check becomes a lookup and every face has to keep the list. Probing a subcommand is slow and can have side effects. One integer is the smallest thing that works.
*   **Show the full prompt in What's sent (C2).** The system prompt is Cyber's, the same for everyone, and it buries the person's own words. The docs link to it.
*   **A new `onboard undo <step>`.** It needed a way to remove a folder's sessions from the index, which doesn't exist, and duplicated undos that do. Back uses the existing commands instead.
*   **Leave out one project inside an agent.** A new ingest filter on the session-record path, with `detect` parsing every session to list projects. `exclude_roots` already leaves out Claude Code's per-project folders.
*   **A settings backup before each hook write, and a Try it button.** `uninstall_file` already removes only Cyber's entries, a copy of `settings.json` could copy tokens with it, and Try it would write to the hook log; the preview test covers the same ground.
*   **A ledger of every call sent, and a Done screen with a receipt.** The ledger covered only onboarding's calls and had no rotation; the receipt can be built from current state, and Nightly shows it. Done duplicated Home and changed rule 8.
*   **Polish the old Welcome without the contract.** The old engine still hangs the flow under a new look.
*   **One large pull request.** The engine changes, the bundling and the app each need their own review and revert.

## Decisions

Taken by the author on 2026-12-13, then narrowed after the review (E1 to E4, the same day).

### D1. Layout: B, the prototype's frame

Words leading (five of twelve columns), evidence trailing (seven), a full-width footer for the buttons. The alternative kept desktop.md's frame (evidence leading two thirds, the buttons at the foot of a 300-point column), which wraps long headlines to four lines.

### D2. How the engine reaches the Mac: A, bundled

Bundled and installed by the engine itself; see [The engine in the app](#the-engine-in-the-app-d2-a). The alternatives were a separate install the app checks for, which fails people without a terminal habit, and a download on demand, which breaks desktop.md's "the app opens no network connection".

### D3. Hello's motion: B, the agent's name

Hello runs `onboard detect` as it opens; it writes nothing, from the bundled engine or, before PR 9, the one found. The second line types the name of each agent found, most sessions first, at most three, so it names the person's own agents; with no result yet it uses Claude Code, Codex and Cursor. It cycles until a press and pauses while the window is not key. The headline, sentence and buttons arrive once and never move.

| Move | Motion | Reduce Motion |
|---|---|---|
| Hello's agent name | 55 ms a letter in, holds 1.6 s, 26 ms a letter out, then the next name | "Your agents remember.", still, no caret; VoiceOver reads the same line |

Rule 2 becomes "The first screen waits for the person: only the agent's name moves, and nothing else changes until a press." The alternative kept rule 2 as it is.

### D4. Back: B, on every step

Through the done states and existing undos in [Back on every step](#back-on-every-step-d4-b). The alternative kept desktop.md's limits (Esc never back past Read, Draft, Hooks or Nightly once done).

### D5. Keep remaining: B, added

**Keep the other 3**, a Quiet action under the queue, keeps every confirmed draft still waiting. Pressed, it shows a line over the footer listing every title ("Keep 3 rules: pnpm, small diffs, Makefile tabs") with **Keep 3** and **Cancel**. Each rule goes through `keep <id> --keep` in turn; if one fails, it stops there and shows which were kept, the error and **Try again** for the rest. The alternative kept one at a time only.

### D6. Rules already in an instruction file: A, mark only

C5. The alternative, offering those lines as rules, needs routes.md amended.

### E1 to E4, after the review

*   **E1:** leaving out a project, the settings backup and Try it, the sent ledger and a new undo contract are cut.
*   **E2:** Back uses the existing undo commands, with the Read narrowing stated.
*   **E3:** Welcome ends on Home; there is no Done screen.
*   **E4:** notarising stays manual; PR 9 makes the bundle signable and documents the order.

## Detailed implementation

Every code pull request runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked`; app pull requests run the same three in `app/` (as `app.yml` runs them), plus `app/scripts/render.sh`, which runs `app/scripts/check-renders.py`. A pull request a user would notice adds a line under *Unreleased* in `CHANGELOG.md`. Paths are from the repository root; C is Create, M is Modify.

### Project 1: Welcome works

**Merged:** #394 to #401, listed in [The problem](#the-problem).

**PR 6, `docs/welcome-rebuild`: this document.** M `docs/designs/desktop.md`, `docs/designs/cyber-1.0.md`, `docs/designs/app-system.md`, `docs/designs/README.md`: an amendment note at each place [What this amends](#what-this-amends) lists. No code.

**PR 7, `onboard/contract`: C0.** Why: the app can't tell engines apart.
*   M `crates/cyber-core/src/onboard/state.rs` (the contract constant), `crates/cyber/src/cmd/onboard/face.rs` (`engine` in `status`), `crates/cyber/tests/onboard_cli.rs`.
*   Test: `status` prints `engine.version` and `engine.contract == 2`.

**PR 8, `app/engine-check`: too old, broken and newer.** Why: an old engine hung Welcome. Merge right before PR 9.
*   M `app/cyber-app/src/onboard.rs` (parse `engine`), `welcome.rs` (the three cases, the launch rule), `welcome_view.rs` (the Install screens), `ui/error.rs` (`OnboardTooOld`), `home.rs` (the Needs-you line on a finished home), `scenes.rs` (`welcome-engine-old`, `welcome-engine-broken`), `app/scripts/render.sh` (its render count), `app/cyber-app/tests/welcome.rs`.
*   Tests, with the fake engine already in `tests/welcome.rs`: an engine without `onboard` lands on "Cyber needs an update."; contract 1 the same; a failing `status` lands on "Cyber didn't start." with **Try again**; a finished home with an old engine opens Home with the line.
*   Before PR 9, **Update engine** shows the `install.sh` or `brew upgrade cyber` line and **Check again**.

**PR 9a, `onboard/install`: the engine places itself.**
*   C `crates/cyber-core/src/onboard/install.rs`; M `crates/cyber-core/src/onboard.rs`, `crates/cyber-core/src/doctor/security.rs` (a writer for the install record, in `install.sh`'s keys), `crates/cyber/src/cmd/onboard/steps.rs`, `face.rs`, `crates/cyber/tests/onboard_cli.rs`, `docs/designs/cyber-1.0.md` (the subcommand in the amendment's list).
*   Tests: a copy into a scratch folder is 0755 and runs; `bin-path` names it; `install.json` holds its sha256 and `cyber doctor`'s install check passes; a Homebrew target and a folder with an unrecorded `cyber` are refused; under an agent marker it refuses.

**PR 9b, `app/bundle-engine`: the app carries it.** Merge after 9a.
*   M `app/scripts/bundle.sh` (build or `--engine`, place at `Contents/Helpers/cyber`, sign the helper then the app), `.github/workflows/release.yml` (the app job builds the engine for `aarch64-apple-darwin`), `.github/workflows/app.yml` (run `bundle.sh` on pull requests and verify the bundle), `app/cyber-app/src/run.rs` (the bundled path, an `Ask` for `onboard install --to`, its pinned list), `welcome.rs` (Install uses the bundle; `Step::Install.writes()` true; translocation), `welcome_view.rs`, `home.rs` (**Update engine** runs the install), `scenes.rs` (`welcome-install-brew`, `welcome-install-translocated`), `app/scripts/render.sh`, `app/cyber-app/tests/welcome.rs`, `docs/designs/app-download.md` (the signing order and the manual notarisation).
*   Tests: the bundle check in `app.yml` finds an executable helper whose `onboard status` prints the app's contract, and `codesign --verify --strict --deep` passes; an app test with an injected bundle path installs it over an older recorded copy and not over a Homebrew one; Install under an agent marker refuses.

**PR 10, `app/welcome-frame`: the frame (D1 B).** Why: the steps drifted apart.
*   M `app/cyber-app/src/welcome_view.rs` (grid, words, facts table, footer, no label over the headline), `welcome.rs` (the Read step's new Primary label), `scenes.rs`, `app/scripts/check-renders.py` (the footer's button names, "Setup steps"), `app/scripts/render.sh`, `app/cyber-app/tests/welcome.rs`.
*   Renders in both themes at 1 280 × 760 and 880 × 600, the sizes `check-renders.py` requires.
*   Tests: the footer's buttons sit at the same frame on every step; at 880 × 600 no word wraps past the column. `escape_goes_back_…`, `return_presses_the_primary_…` and `return_presses_nothing_…` stay as they are: Return's rule doesn't change, and Esc changes in PR 16.

**PR 11, `app/welcome-e2e`: the end-to-end test.** Why: Goal 5, and proof before project 1 ships.
*   C `app/cyber-app/tests/welcome_e2e.rs`; M `.github/workflows/app.yml` (a macOS step that builds `cyber` and runs it).
*   It drives the in-process `Runtime`, as `tests/welcome.rs` does, with `Person::present()`. `--script` and `--video` can't do this, because they are headless and turn writes off. It uses a real built `cyber`, an empty `CYBER_HOME` (as `scripts/first-run-check.sh` makes), scratch `HOME`, `CLAUDE_CONFIG_DIR` and `CODEX_HOME` holding fixture transcripts, a stub `launchctl` on `PATH`, and a `model_command` wrapping `fixtures/stub-model/model.sh` that also logs each prompt.
*   It walks Hello to Nightly and each branch in the table, then checks the files written against `deliver --plan` and the logged prompts against the estimate's evidence. Nothing touches the real home, launchd or an agent's settings.

**The person's run.** C `app/scripts/scratch-run.sh`: it makes the same empty scratch home and opens the installed app against it, so a person clicks through a signed, notarised build. Then a run on a real home.

**The cut line.** Project 1 is done when that run reaches Home on a Mac with no `cyber`, with rules kept and hooks working, and PR 11 passes in CI.

### Project 2: Welcome shows more

Each engine pull request raises the contract by one; each app pull request merges after the engine pull request it needs.

| PR | Branch | Files | Why | Tests |
|---|---|---|---|---|
| 12 | `onboard/removed-counts` | M `crates/cyber-core/src/onboard/read.rs`, `events.rs`, `crates/cyber-core/src/index.rs` (a sum by kind), `crates/cyber/src/cmd/onboard/terminal.rs`, `crates/cyber/tests/onboard_cli.rs` | C1: what was removed, before anything is sent | Counts per kind match the table after a read of seeded secrets; no event carries an example; a resumed read reports the same counts |
| 13 | `onboard/estimate-evidence` | M `crates/cyber-core/src/onboard/drafting.rs`, `crates/cyber/src/cmd/onboard/face.rs`, `terminal.rs`, `onboard_cli.rs`, `crates/cyber-core/src/onboard/draft_tests.rs` | C2: see what goes, and to which commands | The evidence equals what the stub model receives; a review override shows in `commands.review`; consent refuses a run whose commands changed |
| 14 | `hooks/plan-lines` | M `crates/cyber-core/src/hooks/all.rs`, `crates/cyber-core/src/onboard/deliver.rs`, `deliver_tests.rs`, `face.rs`, `terminal.rs`, `onboard_cli.rs` | C3: see the exact entries | `lines` equals what `deliver` writes into scratch settings, per agent; Claude Code's `removes` lists what it took out |
| 15 | `onboard/preview-rules` | M `crates/cyber-core/src/onboard/preview.rs`, `crates/cyber/src/cmd/onboard/steps.rs`, `face.rs`, `crates/cyber/tests/onboard_preview.rs` | C4: the block's size as rules are kept | `--rules` equals `preview_of` for the same set; `bytes` counts the block; an unknown id prints an `error` line |
| 16 | `app/welcome-read-draft` | M `app/cyber-app/src/onboard.rs`, `welcome.rs`, `welcome_view.rs`, `scenes.rs`, `app/scripts/render.sh`, `app/scripts/check-renders.py`, `app/cyber-app/tests/welcome.rs` | Read's tiles and removed line; Draft's What's sent, the consent and the warning moved to Draft, **Stop drafting** while calls run | The removed line matches the event; **Start drafting** stays disabled until the estimate lands; Return presses nothing on Draft |
| 17 | `app/welcome-keep-hooks` | M `onboard.rs`, `welcome.rs`, `welcome_view.rs`, `run.rs`, `scenes.rs`, `render.sh`, `tests/welcome.rs` | Keep's queue, block size and **Keep the other 3** (D5 B); Hooks' entries | Keep remaining lists every title and keeps through `keep --keep` in turn; a failure in the middle stops and names the rest; the block size follows each keep |
| 18 | `app/welcome-back` | M `welcome.rs`, `welcome_view.rs`, `run.rs` (the undo `Ask`s and the pinned list), `scenes.rs` (a done-state scene per step), `render.sh`, `tests/welcome.rs` | Back on every step (D4 B); Nightly's What Cyber changed | Esc from Hooks opens Keep's done state; each undo runs its command and nothing runs without a press; `escape_goes_back_…` now asserts Esc goes back from every step after Hello |
| 19 | `app/welcome-hello` | M `welcome.rs`, `welcome_view.rs`, `app/cyber-app/src/tokens.rs` (the move's durations), `scenes.rs`, `tests/welcome.rs` | Hello's agent name (D3 B) | The name cycles the agents `detect` found; Reduce Motion shows the still line; nothing else moves before a press |
| 20 | `onboard/already-in` | M `crates/cyber-core/src/onboard/keep.rs`, `face.rs`, `terminal.rs`, `onboard_cli.rs`, then `app/cyber-app/src/welcome_view.rs` and `tests/welcome.rs` | C5, last, since it is empty by default | Empty with memory sources off; with a matching user-level file, the card says "already in your CLAUDE.md" |

## What this amends

In [desktop.md › Welcome](desktop.md#welcome):

*   Rule 1 and **The frame**: the buttons move from the foot of the decision column to the full-width footer, and the layout becomes the grid above (D1 B).
*   Rule 2: only the agent's name moves before a press (D3 B).
*   The step names shown on screen: Detect becomes Agents, Index becomes Read, Deliver becomes Hooks, Schedule becomes Nightly. The engine's names stay.
*   **Draft sends nothing earlier**: the consent note moves from Index to Draft, with its warning kept word for word; Index's Primary becomes **Draft**, which opens Draft and sends nothing, and Draft's **Start drafting** is the press that sends.
*   **Keys and focus**: Esc goes back one step on every step after Hello (D4 B). Return's rule is unchanged.
*   Keep's sentence "a dismissed draft is not asked again" gains "unless you restore it with Back".
*   **Motion**: a fourth move, Hello's agent name, which also amends [decision 26](desktop.md#decisions).

In desktop.md elsewhere:

*   [The engine the app uses](desktop.md#the-engine-the-app-uses): the bundle carries `cyber` only, at `Contents/Helpers`, placed by `onboard install`, compared by contract, not version.
*   [Decisions](desktop.md#decisions) 1 and 17: `cyber-sync` comes with the backup design, not with the bundle.
*   [Decision 8](desktop.md#decisions): Back's undos are undos; there is still no redo.

In [cyber-1.0.md](cyber-1.0.md#install-and-the-first-ten-minutes-first-runmd), the 2026-12-12 amendment: `status`'s `engine` field, `onboard install --to`, `read`'s `removed` and `repositories`, the estimate's `evidence` and `commands`, `deliver --plan`'s `lines` and `removes`, `preview --rules` with `bytes` and `budget`, and `keep --list`'s `already_in`. "The app writes nothing itself" stands: the engine places itself.
In [cyber-1.0.md](cyber-1.0.md#install-and-the-first-ten-minutes-first-runmd), the 2026-12-12 amendment: `status`'s `engine` field, `onboard install --to`, `read`'s `removed`, the estimate's `evidence` and `commands`, `deliver --plan`'s `lines` and `removes`, `preview --rules` with `bytes` and `budget`, `keep --list`'s `already_in`, and `status`'s `hooks_seen`. "The app writes nothing itself" stands: the engine places itself.

In [app-system.md](app-system.md): the list of what the app's runner runs gains `onboard`'s subcommands, `config add exclude_roots`, `lessons undo`, `lessons restore`, `hooks uninstall --agent` and `schedule uninstall`.

## What is not verified by this plan

*   How long Read takes on a large real history. No measurement of it exists yet; the screen is the same if it is slower.
*   Cursor and Gemini hook behaviour on a real Mac: `scripts/setup-e2e` doesn't cover them.
*   Whether a copied helper passes Gatekeeper on every macOS this app supports. The end-to-end run on a downloaded, notarised build checks one.
*   Whether Rune draws a blurred text layer at 60 frames a second for Hello's arrival; desktop.md's fallback stands.
