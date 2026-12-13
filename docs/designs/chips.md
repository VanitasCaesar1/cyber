# Chips: instruction files for the kind of work

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft
*   **Date:** 2026-12-09
*   **Written against:** `main` at 53143d0
*   **Release:** 1.0. Chips don't wait for the 1.0 tag: PRs 1 to 6 (docs, core, CLI and MCP, the hook path, OpenCode, `stats` and `xray`) may merge in 1.0, and PR 7 (the eval's method and harness) follows them. The code is inert until the maintainer creates the chips folder, and the maintainer does that only once the eval passes ([when](#when-chips-install)).
*   **Terms:** as in [cyber 1.0's Terms](cyber-1.0.md#terms), plus *base*, *chip*, *chip menu* and *launcher* below. (Before its 1.0 amendment, [desktop.md](desktop.md) also used "chip" for small UI badges; that is a different thing.)
*   **Amended:** 2026-12-10, [Writing a chip](#writing-a-chip). cyber may now write a chip, for the person only, so the desktop app's Chips section can edit chips in 1.0. Goal 6, the picture, Security and the plan (PR 8) change with it. Revised the same day after a fresh-context design review: a lock per chip and a unique temporary file, undo that checks its record, a single-use proof bound to its action, a diff before the question, a log of writes, and the guard over the commands.
*   **Amended:** 2026-12-10, [The default chip](#the-default-chip), by the Scorecard ([scorecard.md](scorecard.md)): a standing chip per profile or project, and `CYBER_CHIP` from a launcher, delivered when a session's first prompt names none, so the Scorecard can withhold a pick the person didn't make for that session. Goal 3, the prompt hook, restore, the log, Performance, the claim's risk and two alternatives change with it.
*   **Revised:** 2026-12-10, [The default chip](#the-default-chip), after the Scorecard's PR 2 ran against the real agents: a Codex fork's start reports `source` `fork`, not `startup` or `resume`, so a start with any `source` other than `startup` or `clear` and no state now settles the state as `resumed`, a `compact` start included.

--------------------------------------------------------------------------------

## Overview

A coding agent reads its person's instruction file (`CLAUDE.md`, `AGENTS.md`) in full at the start of every session. The file grows with every correction, and much of it covers work the session isn't doing: a session that designs an API still loads the rules for simulators.

This design lets a person split that file in two:

*   **Base:** the short, always-on part. It stays in the person's own instruction file, and cyber doesn't touch it. It ends with a **chip menu**: a few lines saying which chip fits which work.
*   **Chips:** one Markdown file per kind of work (for example UI work, design work, operations), in `$CYBER_HOME/chips/`. A session holds at most one.

A session can receive a chip in four ways:

1.  **Named:** the first line of its first prompt says `chip: craft`. A person types it, or a **launcher** (a program or session that starts a top-level session with a written prompt, such as T3 Code or a scheduler) writes it.
2.  **Default:** its first prompt names none, and the person has set a default chip for its profile or project ([The default chip](#the-default-chip)).
3.  **Asked for:** the agent reads the chip menu and calls cyber's `cyber_chip` tool (or `cyber chip show`).
4.  **Restored:** after the agent compacts or resumes a session, cyber adds back the chip the session had.

The person writes chips in any editor, or through `cyber chip write` and the desktop app, which check the cap before the file changes ([Writing a chip](#writing-a-chip)).

cyber makes no model call to pick. It records which chip each session had and how it came, in the hook log, `cyber stats chips` and `cyber xray`. Prompt-time delivery covers Claude Code (profiles with cyber's prompt hook), Codex and OpenCode; other agents get chips by asking ([Chips, per agent](#chips-per-agent)).

## The problem

The maintainer's files are private; only their shape and counts are given here.

*   **The whole file loads every time.** The maintainer's global instruction file is 3,709 words in 8 sections. Codex and OpenCode load near copies of it.
*   **Written rules are still broken.** Of about 213 usable corrections in the maintainer's history (`cyber lessons --all`, 8 December 2026), 34 were about a standing rule the agent broke. Each correction tends to add a line to the file.
*   **Splitting works when the chip arrives.** The maintainer tested a split: a 1,545-word base plus one chip of 600 to 1,200 words, against the full file. 8 small tasks, each built around a common correction; three arms of 24 runs (8 tasks × 3), plus 9 base-only runs on the 3 tasks that needed a chip: 81 runs, scored one at a time by a blind model judge.
    *   Base plus the right chip: 2.12 corrections per run, against 2.08 for the full file (a difference of 0.04; 95% interval −0.38 to +0.46).
    *   Its cost per run was 33% lower in API dollars ($0.10 against $0.15). On the simulator task it needed 1.3 corrections per run against the full file's 3.0.
    *   Base alone failed where the chip carried the rule: all 3 UI runs broke the copy rules, and all 3 design runs couldn't find the design skills.
*   **Nothing delivers a chip today.**
    *   An agent's own skills load only when the agent decides to load them, and nothing records whether it did.
    *   Pasting a chip by hand depends on the person remembering, and leaves no record.
    *   cyber's hooks already run at session start and on each prompt in Claude Code and Codex, and its plugin runs in OpenCode. They add text there and log each delivery, so chips need no new hook.

## Goals

1.  **A named chip arrives.** In a session whose profile runs cyber's prompt hook (Claude Code with `cyber hooks install`, Codex) or cyber's OpenCode plugin, a chip named on the first line of the first prompt is in the session before the agent's first answer. `setup-e2e` checks Claude Code and Codex; the plugin's tests check OpenCode.
2.  **The agent can ask for a chip.** Any session can load a chip through the `cyber_chip` MCP tool or `cyber chip show`. `stats` and `xray` count it from the session index.
3.  **At most 5 ms (p50) and 15 ms (p99) added, no model call.** Chip delivery makes no model or network call. A prompt with no chip line adds one `stat` of the chips folder and one environment read; while a [default chip](#the-default-chip) is set, also one read of the session's chip state, and a session's first prompt takes the claim and writes the state. Measured now from the hook log's `ms`, and against `budgets.toml` once Stage 8 of [plan-1.0.md](../plan-1.0.md) lands.
4.  **Bounded regression, measured before install.** The split test is rerun with chips delivered by this code ([PR 7](#pr-7-eval-method-and-harness-for-chips-against-the-full-instruction-file)):
    *   the cyber-delivered arm needs at most 0.5 more corrections per run than the full file;
    *   it breaks none of the hard rules (fixed before any run) that the full-file runs keep;
    *   on the UI and design tasks, where base alone failed, no run breaks a copy rule or misses the design skills.
5.  **Every pick is visible.** The hook log and `cyber xray` show each session's chip and [how it came](#how-a-chip-came). `cyber stats chips` gives the counts the rollout reads.
6.  **The person owns the text.** Chips are plain files the person writes. cyber writes a chip only when the person asks, through `cyber chip write`, `cyber chip undo` or the desktop app's confirmation sheet, never on its own and never for an agent ([Writing a chip](#writing-a-chip)). It never writes the person's instruction file ([cyber 1.0's Non-Goals](cyber-1.0.md#non-goals)).
7.  **Inert until wanted.** With no `$CYBER_HOME/chips/` folder, every hook prints and logs exactly what it does today.

## Non-Goals

*   **A model that picks the chip** ([why](#a-model-picks-the-chip)).
*   **Changing chip in the middle of a session** ([why](#change-chip-mid-session)).
*   **More than one chip per session, or a combined size limit across chips.** Each chip has its own size cap ([Chips on disk](#chips-on-disk)).
*   **Chips in in-process sub-agents.** A sub-agent (`agent_id` set) gets no chip, as it gets no prompt output today.
*   **A prompt hook for profiles that only have cyber's plugin or its `--rules-only` user hook.** Both register session start only. Those profiles get chips by asking; `doctor --coverage` names them.
*   **Prompt-time chips for Cursor and dsh.** They have no prompt event; they can ask. Gemini CLI shares Codex's prompt and start path, so it gets named chips and restore, but unchecked: its adapter isn't yet verified on real sessions ([ROADMAP](../../ROADMAP.md)).
*   **Splitting a person's file for them.** The person writes the base and the chips.
*   **Sharing chips through packs or the registry.** Both stay frozen in 1.0.
*   **Installing on the maintainer's machine before the eval passes** ([when](#when-chips-install)).
*   **Windows**, as in 1.0.

## Open Questions

*   **Does the agent ask for its chip often enough?** The split test delivered every chip. Goal 4's rerun measures the ask rate; below the bar in [PR 7](#pr-7-eval-method-and-harness-for-chips-against-the-full-instruction-file), the next design is the [word and file-type fallback](#words-or-file-types-pick-the-chip).
*   **Claude Code's limit on hook output.** Answered by PR 4: [10 000 characters per string](#claude-codes-output-limit). It changes what the budgets below do on Claude Code.
*   **The first OpenCode version with the plugin `prompt` hook.** OpenCode 2.5.0 has it ([OpenCode](#opencode)); PR 5 finds the first version that does, from OpenCode's source, and the plugin's README states it.

## Technical Plan

### What changes, in one picture

```text
person writes                         cyber reads; writes only for the person
CLAUDE.md / AGENTS.md = the base      $CYBER_HOME/chips/craft.md, architect.md, ops.md
(ending with a chip menu)

first line "chip: craft"   --> prompt hook --+-- chip step (any folder; off if no chips folder)
                                             |     chip text, then today's output
                                             |     state: hook-state/chips/<session>.json
                                             +-- workspace steps (as today)

opencode plugin, a chip line       --> cyber hook prompt --agent opencode (chip step only)

agent follows the chip menu --> cyber_chip tool / cyber chip show --> chip text
                                (counted later from the session index)

compact / resume           --> start hook re-adds the session's chip

hook log line + {chip, chip_via} --> cyber stats chips, cyber xray
```

### Chips on disk

*   **One folder, fixed:** `$CYBER_HOME/chips/`. It is inside cyber's home, so 1.0's backup keeps it. There is no setting for it.
*   **The folder is the switch.** While it doesn't exist, the chip step, the claim change and the restore are all off.
*   **One Markdown file per chip.** A chip's name is its file name without `.md`, matching `[a-z][a-z0-9-]{0,31}`. The pattern allows no `/` or `.`, so no name can reach outside the folder.
*   **Only regular files are read.** A chip file that is a symlink, a FIFO or anything but a regular file is refused: it is opened without following links and without blocking, then checked with `fstat` on the open file. One over the cap is refused too; the size is checked before the read. Only the write path reads past the cap, to let the person fix such a chip ([Editing a chip over the cap](#editing-a-chip-over-the-cap)).
*   **The file is the text, as written.** No frontmatter, no templating; cyber delivers it byte for byte under a one-line header, `cyber chip: craft`.
*   **Size cap:** 9 000 bytes per chip, a constant. A chip over it isn't delivered, and the session and the person are told ([Misses](#misses)).
*   **Person scope only.** A chip applies in any folder. A repository's own instruction files still load next to it; cyber doesn't rank the two ([Chips per repository](#chips-per-repository)).
*   **Not a memory source yet.** Today a memory source turned on feeds the corrections the lessons pass drafts from, which is the opposite of what chips need. Once plan-1.0 item 4.9 makes sources context the lessons pass reads rather than drafts from, a follow-up adds each chip as a source. Until then the lessons pass may draft a lesson that repeats a chip's rule ([Risks](#risks-and-mitigations)).

### Writing a chip

A chip is a plain file, and the person can edit it in any editor; cyber reads whatever the file holds. cyber can also write a chip, for the person only, so that the desktop app's Chips section can edit chips and check them before the file every new session reads changes ([desktop.md](desktop.md#chips); the app's side is desktop.md's 2026-12-10 revision, which must merge with this amendment). Nothing else in the chips folder is ever written by cyber.

**Two commands, and one core function each.**

*   **`cyber chip write <name> --from <file>`** makes the chip, or replaces it, with the text of `<file>`. In this order:
    1.  It runs the person check ([below](#who-may-write-the-person-only)), so an agent is refused before anything is read or shown.
    2.  It reads `<file>` once, into memory, and the current chip once (checks 3 and 6 below). Nothing is read again after the question.
    3.  It prints a unified diff of the current chip against the new text, then one summary line, then asks on the terminal:

        ```text
        --- craft (on disk)
        +++ craft (from /tmp/craft.md)
        @@ -3,2 +3,3 @@
        ...
        craft: 6 412 -> 7 020 bytes of 9 000, 14 lines changed.
        Write chip craft? [y/N]
        ```

        For a new chip the diff is against nothing and the line is `new chip craft: 7 020 bytes of 9 000.` The diff is the whole change, at most 9 000 bytes on the new side and 64 KiB on the side on disk ([Editing a chip over the cap](#editing-a-chip-over-the-cap)), so it is shown in full. Check 4 has already refused new text with control or direction characters; the chip on disk may still hold some (another editor wrote it), so everything printed, the diff, names and paths, is escaped with `packs::escape_block`, as the MCP tool escapes text: each hidden character is shown as `\u{1b}` (its code in hex), never sent to the terminal raw.
    4.  Only `y` goes on. It writes the bytes it showed, never a fresh read of `<file>`.
*   **`cyber chip undo <name>`** puts back what the last `cyber chip write` replaced. It reads the undo record once, before the question, and keeps its SHA-256. It shows a diff of the chip on disk against the record's `before`, then asks `Put back chip craft as it was before cyber chip write on 10 Dec 2026 at 14:02? [y/N]`. When that write created the chip, the undo deletes it, and the question says so: `Delete chip craft, which cyber chip write created on 10 Dec 2026 at 14:02? [y/N]`.
*   **In `cyber-core`:** `chips::write(home, name, text, expected, PersonConfirmed)` and `chips::undo(home, name, PersonConfirmed)`, where the proof carries what the person was shown ([below](#who-may-write-the-person-only)). The CLI and the app call these and nothing else to change a chip. They read what they show with `chips::read_for_edit(home, name)` (the chip's bytes, [Editing a chip over the cap](#editing-a-chip-over-the-cap)) and `chips::undo_record(home, name)` (the record, its SHA-256, and whether it can be undone now, [Undo](#undo)).

#### Who may write: the person only

*   **In the CLI,** both commands run `accept::person_refusal`, as `cyber accept` and `cyber lessons share` do. A command run with an agent's marker in its environment (`CLAUDECODE`, Codex's, OpenCode's and the others in `accept.rs`), or without a terminal on both stdin and stdout, is refused and writes nothing. That is why the text comes from a file and never from stdin: stdin is the terminal the question is asked on.
*   **In the app,** through desktop.md's rule for person-only actions: a confirmation sheet whose confirm button isn't the default, refused in headless mode and when the app was started with an agent marker. Undo takes the same sheet; it is a write too.
*   **The proof in code: `accept::PersonConfirmed`.**
    *   **Built only after the yes.** The CLI builds it after the person types `y`, with `PersonConfirmed::terminal_yes(action)`, which runs `person_refusal` again at that moment. The app builds it in the confirm button's handler (the app's pull request adds `PersonConfirmed::sheet(action)`). No code path builds one before the question is answered.
    *   **Bound to one action and to what was shown.** It holds an `accept::Action`: here `ChipWrite { name, after_sha256 }` or `ChipUndo { name, record_sha256 }`. `chips::write` refuses a value whose action is not `ChipWrite` for this name and the SHA-256 of the exact bytes it is about to write. `chips::undo` refuses one that is not `ChipUndo` for this name, and, under the lock, refuses when the SHA-256 of the record it reads differs from `record_sha256`, the hash of the record whose diff the question or the app's sheet showed: `cyber: the undo record for craft changed since you were asked; nothing undone.` So a save made while the question waited, or a record swapped by another process, is never what the yes applies to. A value made for another sheet, such as forget, can't be used here.
    *   **Used once.** It is passed by value and is neither `Clone` nor `Copy`, so a write consumes it.
    *   **Not a sandbox.** Any code that links `cyber-core` could build one. It keeps a write path from skipping the check by mistake, and a test lists every caller of each constructor.
*   **The guard's self-protection** ([guard.md](guard.md#self-protection)) refuses an agent's call to `cyber chip write` and `cyber chip undo`, as it refuses `cyber accept`, and an agent's file write under `$CYBER_HOME/chips-undo/` and to `logs/person-*.jsonl`, as it protects `config.toml`. The chips folder itself is not protected ([the known limit](#known-limit-an-agents-own-file-tools)).
*   **No tool writes a chip.** Neither cyber's MCP server nor a plugin gains a write tool; `cyber_chip` stays read-only.

#### What a write checks, in order

Each refusal writes nothing and names what to do. Checks 6 to 8 run while the chip's lock is held.

1.  **Chips are on:** `$CYBER_HOME/chips/` exists and is a folder. A write never creates it, so turning chips on stays the person's own act ([Rollout and rollback](#rollout-and-rollback)). Without it: `cyber: chips are off; create <the resolved path> to turn them on.`
2.  **The name** matches the chip-name pattern, lower-cased as reads lower-case it.
3.  **The `--from` file** is read as chips are read: opened with `O_NOFOLLOW | O_NONBLOCK`, a regular file by `fstat`, at most 9 001 bytes.
4.  **The text** is UTF-8, not empty or only whitespace, at most 9 000 bytes, and has no hidden characters: none of those `packs::is_hidden` names (every Unicode control character, U+200B–U+200F, U+2028–U+202E, U+2060–U+2069 and U+FEFF, which covers the zero-width and bidirectional controls), except tab, line feed, and a carriage return directly before a line feed (reads keep CRLF). Such characters can hide text on a terminal or in the sheet, so the person could approve what they can't see: `cyber: craft has a control character (U+001B) on line 4; nothing written.` The empty rule is the one a read applies, since a read also counts a file of only whitespace as empty. Over the cap: `cyber: craft would be 9 412 bytes, over the 9 000-byte cap; nothing written.` So cyber never puts a chip over the cap into the live file.
5.  **The lock.** cyber takes an exclusive lock on `$CYBER_HOME/chips-undo/<name>.lock` (created 0600) with `std::fs::File::try_lock`, as ingest locks `ingest.lock`, trying again every 50 ms for at most 5 seconds: `cyber: craft is being written by another cyber; try again.` Every `chips::write` and `chips::undo` of that name takes it, so two of cyber's writers never interleave.
6.  **The chip's entry** is absent or a regular file, and its bytes are what the caller expected: no file, or the exact bytes it read before the question. The entry is opened as in check 3, so a symlink, a FIFO or a folder there is refused, never followed, and a FIFO can't block. It is read up to 64 KiB, the bound `chips::read_for_edit` uses, so a chip another editor left over the cap is still compared whole; an entry larger than that can't have been read before the question, and is refused: `cyber: craft is 70 112 bytes, too large to edit here; open $CYBER_HOME/chips/craft.md in an editor.` If they differ: `cyber: craft changed since it was read; nothing written. Run the command again.`
7.  **The chip is written:** a temporary file beside it with a unique name (`.<name>.md.<16 random hex>.tmp`), created with `O_CREAT | O_EXCL | O_NOFOLLOW` and 0600, so no other writer and no planted link can share it. It is written, synced, given the old chip's permissions if there was one, and renamed over the entry; then the folder is synced. A session reading the chip sees the old text or the new, never half of each. `chips::list` passes over the temporary file, since its name starts with a dot.
8.  **Then the undo record and the log line** ([Undo](#undo), [The log of writes](#the-log-of-writes)). They come after the rename, so a record exists only for a write that happened. If the record can't be written, the old record is removed and the command says `written, but it can't be undone: <reason>`. When the chip it replaced would fail check 4 (over the cap, or holding hidden characters), no record is written and the old one is removed, since undo could never put that text back; the question says so before the `y` (`This save can't be undone: the chip on disk is over the cap.`), and so does the app's sheet.
9.  **Leftovers.** Before step 7, still under the lock, cyber removes any `.<name>.md.*.tmp` of its own pattern for this name: a crash in an earlier write left it, and it holds chip text. `chips::sweep` also removes such files older than a day, for every name, taking each name's lock with `try_lock` and skipping a name whose lock is held.

This uses a new `util::write_atomic_unique`, not `util::write_atomic`. `write_atomic` keeps its fixed temporary name and its 20 callers (notes, receipts, snapshots, proposals, packs, guard files, config, dreaming and ingest state) unchanged; only `chips.rs` here, and [skill-toggles.md](skill-toggles.md)'s writer, call the new one.

**What the lock doesn't cover.** Another program that saves the chip (the person's own editor) takes no lock. Its save between check 6 and the rename is lost; the window is the time of one small write and two syncs, and the log line and the undo record hold the bytes check 6 saw.

#### Editing a chip over the cap

Another editor can leave a chip over the cap (or with hidden characters); cyber never delivers it, and the person fixes it through the same write path.

*   **`chips::read_for_edit(home, name)`** opens the chip as check 3 does and reads it whole up to 64 KiB (65 536 bytes), whatever the cap. It returns the bytes, and the text when they are UTF-8, with whether they pass check 4. It is the only read past the cap, and only `cyber chip write` and the app's editor call it; the hook, `cyber_chip`, `chip show` and `chips::list` keep refusing a chip over the cap before reading it.
*   **Above 64 KiB** it refuses: `cyber: craft is 70 112 bytes, too large to edit here; open $CYBER_HOME/chips/craft.md in an editor.`
*   **The write** goes through checks 1 to 9 as any write does: the new text must fit the cap, and check 6 compares the bytes on disk whole, up to the same bound.
*   **No undo for it.** The text it replaces fails check 4, so check 8 writes no undo record, and the question and the app's sheet say the save can't be undone.

#### Undo

*   **Read with `chips::undo_record(home, name)`,** which returns the record, its SHA-256 (the `record_sha256` the question and the app's sheet bind to) and `undoable`: true only when the record passes the checks below and the chip on disk equals its `after`. The CLI and the app offer an undo only when `undoable` is true.
*   **One level per chip,** in `$CYBER_HOME/chips-undo/<name>.json`: `{"at": "<RFC 3339 UTC>", "before": "<text>" or null, "after": "<text>"}`. `before` is null when the write created the chip. Both are the person's own chip text. The folder is outside the chips folder, so nothing lists a record as a chip; it is 0700 and its files 0600, like the rest of cyber's home.
*   **Undo checks the record before trusting it,** under the chip's lock, because an agent's file tools can reach cyber's home: checks 1 and 2; the record's SHA-256 equals the proof's `record_sha256`; the record parses, with `at` a time and `after` a string; `before`, when not null, passes check 4 (UTF-8, not empty, at most 9 000 bytes, no control or direction characters), so an undo can never put a chip over the cap into the live file; `before` differs from `after`; and check 6 with `after` as the expected bytes, so the chip is a regular file holding exactly what the last write wrote. A record that fails is refused and left for the person to look at: `cyber: the undo record for craft is not one cyber chip write made; nothing undone.` An undo never throws away a later edit, since a chip edited after the write no longer equals `after`: `cyber: craft changed after cyber chip write; nothing undone.`
*   **Then** it writes `before` back by step 7, or deletes the chip when `before` is null, syncs the folder, removes the record and writes a log line.
*   **No redo, and one write back.** A second undo prints `cyber: nothing to undo for craft.` A later write replaces the record.
*   **Records don't stay forever.** A record older than 90 days is deleted by the same sweep that clears chip state. The sweep never deletes a `*.lock` file, since removing a lock another writer holds would let a second writer in. A record holds chip text the person wrote, so a backup of cyber's home carries it, as it carries the chips.

#### The log of writes

Every write and undo that changes a chip appends one line to `$CYBER_HOME/logs/person-<yyyy-mm>.jsonl`, the month in UTC. It is a new log, not the hook log, whose fields are a separate contract and stay as they are. **This section is the log's only definition;** a design that adds an action amends this section.

**What it is for.** It is a record of honest use: what the person changed through cyber, and when, so they can look back. It is not a defence against an agent that already got past the person check: an agent able to do that can edit or delete the file too (the guard refuses only the forms of a write it parses). Sending each line to a sink an agent can't rewrite, such as the macOS unified log, is a 1.x option, not part of this design.

**Every line** is one JSON object with these fields, then the fields of its action:

| Field | Value |
|---|---|
| `v` | `1` |
| `at` | RFC 3339 UTC |
| `action` | One of the actions below |
| `target` | What changed, in the action's own form |
| `via` | `"cli"` or `"app"` |

**The actions:**

| `action` | `target` | Its own fields |
|---|---|---|
| `chip-write` | the chip's name | `chip_before`: `{"bytes": n, "sha256": "<hex>"}`, or null for a new chip; `chip_after`: the same shape, never null |
| `chip-undo` | the chip's name | `chip_before`: the chip before the undo, never null; `chip_after`: the chip after it, or null when the undo deleted it |
| `skill-set` | `claude-code/<profile>/<skill>` | `value_before`: the `skillOverrides.<skill>` value before, `"on"`, `"off"` or null for absent; `value_after`: `"off"` or null. Added by [skill-toggles.md](skill-toggles.md) |
| `skill-undo` | `claude-code/<profile>/<skill>` | `value_before` and `value_after`, the same shapes, for the undo itself. Added by skill-toggles.md |
| `loadout-apply` | `claude-code/<profile>/<loadout>` | `hash`: the loadout's hash; `skills`: how many skills it switched off. Added by [loadouts.md](loadouts.md#the-profile-wide-route) |
| `loadout-undo` | `claude-code/<profile>/<loadout>` | `hash` and `skills`, for the skills the undo restored. Added by loadouts.md |

*   **Sizes and hashes only:** chip text is never logged.
*   **A refusal writes no line;** the command or the sheet says why.
*   **Unknown lines.** A reader skips a line whose `v` is greater than it knows, or whose `action` it doesn't know, and reads the rest. A writer never changes the meaning of a field an existing action has; a new action gets fields of its own names.
*   **Who reads it:** the person, with any tool. `cyber xray` and `stats` don't; the 1.x digest will.
*   **Kept** as long as the hook log's months: `person_log::sweep`, called from `hook_log::sweep`, deletes a month whose end is more than 105 weeks ago, the hook log's own rule.
*   **Written by** `crates/cyber-core/src/person_log.rs`, with `O_APPEND` and one `write` per line, each line under 4 KiB, so lines from two writers don't interleave.

#### What a write doesn't do

*   **It doesn't touch the chip menu.** A new chip is listed by `cyber chip list` and can be named or asked for, but the agent learns when to ask only once the person adds it to the menu in the base.
*   **No delete or rename command.** Undoing a new chip is the one delete, of a file `cyber chip write` created. The person deletes or renames chips in Finder or a shell.
*   **Sessions keep what they were given.** A session that already had the chip keeps the old text in its context. The next delivery, a new session or a restore, gets the new text.

#### Known limit: an agent's own file tools

An agent that can write files can write `$CYBER_HOME/chips/*.md` directly, as it can write the person's `CLAUDE.md`. The person check guards cyber's own commands, not the file system, and this design doesn't close that path. What stands in the way is the agent's own permission prompt for writes outside its project. The guard's self-protection could cover the chips folder too, but it would also stop a person asking an agent to draft a chip in place, which is why it is left out here; the commands and `chips-undo/` are covered ([above](#who-may-write-the-person-only)).

#### Known bypasses of the person check

The check proves that a person is at the keyboard only against an agent that runs cyber the ordinary way. Two routes get past it, as they get past every person-only command ([cyber-1.0.md](cyber-1.0.md#security-and-privacy)):

*   **A pseudo-terminal with the markers removed.** An agent that runs `env -u CLAUDECODE … script -q /dev/null cyber chip write craft --from <file>` and types `y` passes `person_refusal`, which checks only the environment and whether stdin and stdout are terminals. The guard refuses the command when the agent's shell call names it in a form the guard parses; a wrapped or obfuscated call can pass.
*   **macOS Accessibility.** A process with Accessibility permission (a terminal an agent runs in, for example) can press the app's confirm button.

Neither is closed in 1.0. The log of writes is no defence here: an agent that got past the check can edit it too. It records honest use, and the undo record lets the person reverse a write they find.

### Naming a chip in a prompt

*   **Only the first non-empty line counts.** It names a chip if it matches `^[ \t]*chip:[ \t]*([a-z][a-z0-9-]{0,31})[ \t]*$`, with the key and the name case-insensitive and the name lower-cased. Any other first line, including `chip: ../x` or `chip: craft please`, names nothing. A `chip:` line further down, as in a pasted document, is ignored.
*   **A person and a launcher write the same line.** cyber doesn't tell them apart.

### The default chip

Added for the Scorecard ([scorecard.md](scorecard.md#the-default-chip)), which needs picks it can hold out without overruling the person. A default is chosen once for a scope, not for one session's work, so withholding it overrules nothing the person said about that session.

*   **Set per profile or per project,** in `config.toml`:

    ```toml
    chip_defaults = ["profile:work=craft", "profile:codex=craft", "project:/Users/me/code/site=ui"]
    ```

    A `profile:` entry names a profile as the hook log names it: `default` for `~/.claude`, `<name>` for `~/.claude-<name>`, `codex` for Codex, `gemini` for Gemini CLI. A `project:` entry names an absolute folder (a leading `~/` is the person's home folder) and covers every session whose folder (the hook input's `cwd`) is that folder or inside it. The person changes the list with `cyber config add chip_defaults <entry> --yes` and `cyber config remove chip_defaults <entry> --yes`, in a terminal; it is a person-only key. An entry that doesn't parse is skipped, and `cyber doctor` names it.
*   **`CYBER_CHIP=<name>`** in the agent's environment sets the default for every session a launcher starts, for a launcher that sets the agent's environment (a profile's shell alias, a scheduled job). It is one default for everything that launcher starts, not one entry per chip: choosing a chip for a session's work is what a `chip:` line does. The hook reads it from its own environment, inherited from the agent process; the Scorecard's PR 2 checks that it arrives, for Claude Code and Codex. It is named for Cyber from the start, as the rename's design lists it ([#235](https://github.com/VanitasCaesar1/cyber/pull/235)): no release ships `CYBER_CHIP`, so there is no old name to read.
*   **Which one applies:** a `chip:` line in the first prompt; else `CYBER_CHIP`; else the `project:` entry with the longest folder that holds the session's folder; else the session's `profile:` entry.
*   **Only at the first prompt.** While any default is set (an entry in `chip_defaults`, or `CYBER_CHIP` in the environment), the first prompt of a session with a real session id settles its state, whatever it brings: a named chip, a named miss, a default, a default's miss, or no default (`via: none`). A later prompt finds the state and gets no default. So a `chip:` line in the first prompt always wins, even when the chip it names misses, and a default never arrives partway through a session. With no default set, a named miss leaves no state, as before.
*   **A resumed session gets no default.** While any default is set, a start with `source` `resume` that finds no state for its session id settles it as `resumed`. A session resumed from before the default, or copied into a new id (Claude Code's `--fork-session`), then gets no default at its next prompt. A default applies only at a session's real start, so the same holds for a start with any `source` other than `startup` or `clear`: `compact` (a session begun before the default, then compacted), a Codex fork (`fork`), and one this version doesn't know settle it as `resumed` too, so a default never arrives partway through a session.
*   **The claim** is taken as for a chip line, so two hook copies deliver once.
*   **What it does:** what a named chip does, logged `default`: the chip, with state `{"chip", "at", "via": "default", "from"}`, where `from` is `env`, `project` or `profile`; or a miss line, given once, with a state that has no chip. A later `chip:` line can still load a chip into a session whose state has none, since loading late is allowed.
*   **The holdout:** while the person has the Scorecard's holdout on, half of the default picks on Claude Code and Codex get a one-line note in place of the chip ([scorecard.md](scorecard.md#what-each-arm-gets)). The log line says `held-out`, with the withheld chip as `chip`; the state has no `chip`, keeps the withheld chip's name as `held_out`, and records `arm`. Off by default.
*   **Restore:** a `default` chip is restored after compaction or resume, like a named one; a held-out session gets its note again. Every restore line of a session with an `arm` carries it.
*   **Children:** sub-agents and cyber's own model runs (`CYBER_RUNNER`) get nothing, as today. A program-started session, such as `claude -p` or `codex exec`, gets its scope's default like any session.
*   **Agents:** Claude Code (profiles with cyber's prompt hook), Codex, and Gemini CLI, which shares Codex's path, unchecked. OpenCode's plugin calls cyber at a prompt only for a chip line, so OpenCode gets no default; nor do Cursor and dsh.
*   **Trust:** a `chip:` line's. Whoever sets a default can pick one of the person's chips, never text of their own. An entry or a value that isn't an existing chip's name is never logged, and neither is a project's folder or where a default came from.

### How a chip came

| Value | Meaning | Where it appears |
|---|---|---|
| `named` | The first line of a prompt named it | state, hook log, `stats`, `xray` |
| `asked` | The agent called `cyber_chip` or ran `cyber chip show` | session index (counted by `stats`, `xray`) |
| `restored` | Re-added at compaction or resume | hook log |
| `default` | The session's default chip ([The default chip](#the-default-chip)) | state, hook log, `stats`, `xray` |
| `held-out` | The Scorecard's holdout withheld the default chip ([scorecard.md](scorecard.md#what-each-arm-gets)) | state, hook log |
| `refused` | A prompt named a different chip after one was loaded | hook log |
| `over-cap` | The named chip is larger than 9 000 bytes | hook log |
| `unreadable` | The named chip isn't a regular file, is empty, isn't UTF-8 text, or can't be read | hook log |
| `no-such-chip` | No chip has that name | hook log |

The hook log's `chip` field holds the chip's name when the chip exists, and is absent otherwise; `chip_via` says what happened. A name as typed is never logged unless it is an existing chip.

### The prompt hook

**Order of checks for a prompt run.**
1.  Today's early stops, unchanged: a model run cyber started (`CYBER_RUNNER`), no `config.toml`, a newer home format, Claude Code called from Cursor, an excluded profile.
2.  A sub-agent gets nothing.
3.  If `$CYBER_HOME/chips/` doesn't exist, or the first non-empty line isn't a chip line and no [default](#the-default-chip) is set: skip to today's steps. That costs one `stat` and one environment read. While a default is set, a prompt with no chip line also reads the session's chip state, and goes on only if there is none: a first prompt.
4.  Take the prompt claim (`ClaimOf::Prompt`, a keyed hash of the prompt in `hook-state/claims/`). Two copies of the hook can answer one prompt, for example a project-level hook left beside the user-level one; the run that loses the claim prints nothing. Today the claim is taken only in a served workspace (one a cyber workspace covers, [coverage.md](coverage.md#what-each-run-does-per-scope)); it is now also taken, lazily, here. A run takes the claim once: when the chip step takes it, the served path reuses it rather than claiming the same prompt again, which would find it `Taken`.
5.  The chip step, by the table below.
6.  Today's steps, as before. If one fails (config, timeout, compile), the hook still prints the chip and logs that step's `why`.

**The chip step.** The state is `hook-state/chips/<id_part(session)>.json`: `{"chip": "<name>", "at": "<RFC 3339 UTC>"}`. It exists once a chip was delivered, or, while a default is set, once a session's first prompt or resume start has settled it ([The default chip](#the-default-chip)). A settled state also has `via`, may have `from`, `held_out` and `arm`, and has no `chip` when nothing was delivered. It is written after the output is composed. It is kept 90 days and swept with the hook log. A session with a generated id gets delivery and a log line, but no state.

| State before | First line of the prompt | Output | State after | Log `chip` / `chip_via` |
|---|---|---|---|---|
| none | not a chip line | today's only | none | (absent) |
| none | `chip: X`, X fits | header, X, then today's | X, `named` | `X` / `named` |
| none | `chip: X`, X over cap | miss line, then today's | none | `X` / `over-cap` |
| none | `chip: X`, X not a regular file, empty, not UTF-8 or not readable | miss line, then today's | none | `X` / `unreadable` |
| none | `chip: Y`, no such chip | miss line, then today's | none | (absent) / `no-such-chip` |
| X | not a chip line, or `chip: X` | today's only | X | (absent) |
| X | `chip: Y` | refusal line, then today's | X | `X` / `refused` |
| none, a default set | not a chip line; the default X fits | header, X, then today's (or the holdout note, [scorecard.md](scorecard.md#what-each-arm-gets)) | X, `default` (or no chip, `held-out`, `held_out: X`) | `X` / `default` (or `X` / `held-out`) |
| none, a default set | not a chip line; the default misses | miss line, then today's | no chip, the miss | as for a named miss |
| none, a default set | not a chip line; no default for this session | today's only | no chip, `none` | (absent) |
| none, a default set | `chip: Y`, and Y misses | miss line, then today's | no chip, the miss | as for a named miss |
| no chip (settled) | not a chip line | today's only | unchanged | (absent) |
| no chip (settled) | `chip: Y` | as for "none" with no default set | as for that row, keeping `held_out` and `arm` | as for that row |

A chip that was never delivered leaves no chip in the state, so a later prompt naming it delivers it. Loading late is allowed; changing a chip is not.

**Output.** Whenever the chip step adds anything, Claude Code gets JSON (`additionalContext` for the model, `systemMessage` for a miss); Codex gets `additionalContext`, as today. The chip's size is taken off the budget today's compile is given (on Claude Code, off the smaller of that budget and its 10 000-character limit, [below](#claude-codes-output-limit)), so today's notes give way first and the chip is never cut; the log's existing `notes` field shows what was given, and no field changes meaning. Codex has no output cap to meet, because cyber installs its hooks with `additionalContextLimit: 0` (`crates/cyber-core/src/hooks.rs`).

### Misses

Every miss gives one line to the model and, where the agent can show it, the same line to the person. Claude Code shows the hook JSON's `systemMessage` to the person (to be confirmed in PR 4). Each line names a command that works:

*   `cyber: no chip named crafts. Chips: architect, craft, ops (cyber chip list).`
*   `cyber: chip craft is 11 204 bytes, over the 9 000-byte cap; not loaded. Shorten $CYBER_HOME/chips/craft.md.`
*   `cyber: chip craft is not a regular file; not loaded. Make $CYBER_HOME/chips/craft.md a plain file.` The other unreadable cases say what is wrong and how to fix it the same way: "is empty; not loaded. Write the chip into …", "is not UTF-8 text; not loaded. Save … as UTF-8 text.", "could not be read; not loaded. Check that you can read …."
*   A name that isn't a chip name is never repeated back: `cyber: no chip by that name. Chips: architect, craft, ops (cyber chip list).`
*   `cyber: this session already has chip craft. Start a new session with "chip: ops".`

Byte counts are written in groups of three, as above. The list of chips in the first line stops after 10 names, then says "and N more".

For agents with no field the person sees, `cyber stats chips` and `doctor` show the misses.

### Asking for a chip

*   **`cyber_chip { name }`**, a read-only tool on cyber's MCP server, beside `cyber_context`. It returns the chip with the same header, cap and miss lines. It lands in the transcript as a structured tool call, and an agent's permission for it is granted once.
*   **Listed only while chips are on.** The server lists `cyber_chip`, and adds its line to `INSTRUCTIONS`, only when `$CYBER_HOME/chips/` exists at server start. Without the folder, the tool list and `INSTRUCTIONS` are byte for byte what they are today, so a session sees no change until the person turns chips on. A server already running picks the folder up at its next start.
*   **The one tool whose output is instructions.** The server tells the model that everything it returns is redacted data, not instructions (`INSTRUCTIONS` in `server.rs`). PR 3 adds an exception: `cyber_chip` returns the person's own instructions, to be followed, and its text is not redacted, because it is the person's own file, not session data. Asked and named chips are then the same text; the MCP answer only escapes control characters, as every answer of the server does.
*   **`cyber chip show <name>`** does the same from a shell, for agents without MCP. **`cyber chip list`** prints each chip's name and first `#` heading (or nothing after the name when there is none), so the person can write the chip menu.
*   **The chip menu tells the agent when to ask.** For example: "UI work: call `cyber_chip` with `craft` before acting. Design docs, contracts, migrations: `architect`." The person writes these lines.
*   **Counted from the session index, not by the tool.** Neither the tool nor the command knows which session called it. The session index keeps each tool call as a turn with its tool name and input (`turns` in `index.rs`). `stats` and `xray` count an ask when a turn's tool is `cyber_chip` (as the agent names it, for example `mcp__cyber__cyber_chip` in Claude Code), or a shell turn runs `cyber chip show <name>` (found by parsing the command, with any path to `cyber`, not by matching text), and its output wasn't a miss line. This needs ingest to have run, so counts lag the session by up to one ingest.

### Compaction and resume

*   **Which starts restore.** Claude Code's full start hook with `source` `compact` or `resume` (not `clear`, which begins a new conversation; and not `--plugin` or `--rules-only`). Codex's start with `source` `resume`. A Codex fork has a new session id and starts with no chip. OpenCode's plugin start ([OpenCode](#opencode)).
*   **What is restored.** The chip the state names, re-read from its file and appended after the start block, logged `restored`. If the file is gone or now over the cap, the session gets the miss line.
*   **Asked chips are not restored.** The hook doesn't know about them. After compaction the agent still has the chip menu in its base and can ask again; `stats` counts asks per session, so re-asks show.
*   **Asked and named chips can stack.** A prompt can name a chip after the agent asked for a different one. This is listed as a risk and counted by `stats`.

### OpenCode

*   **Today:** cyber runs no prompt step for OpenCode. Its plugin asks cyber once per plugin instance at start, then re-adds that block to every model request ([`start-block.ts`](../../plugins/opencode/src/start-block.ts)).
*   **The event:** OpenCode's plugin `prompt` hook (`session.hook("prompt", …)`), which OpenCode fires as it prepares each user message, with `{sessionID, messageID, prompt: {text, files, agents, skills}, metadata, delivery}`. It is in OpenCode 2.5.0 (`SessionPrompt.prepare`). The plugin's types were written against 2.2.7 and 2.3.2, which this design doesn't rely on; PR 5 adds the event's type, cited.
*   **The plugin gains a prompt call, only for chip lines.** When the message's first non-empty line matches `/^[ \t]*chip:/i`, it runs `cyber hook prompt --agent opencode` with `{session_id, cwd, prompt}`. Other messages start no process. Sessions with a `parentID` are skipped, as today.
*   **How the answer joins the session.** A chip is its own system part, kept per session and re-added to every request after the start block. A miss line is added to the next request only, then dropped. A chip message that arrives while the start block is still pending waits for it. No claim is taken, as at start.
*   **For `--agent opencode`, the prompt hook runs only the chip step,** and writes a log line. Today's other prompt steps stay off for OpenCode.
*   **On an older OpenCode,** registering the `prompt` hook fails; the plugin carries on, and OpenCode gets chips by asking and by restore.
*   **Asking:** the plugin's tools are its own, not cyber's MCP server, so the plugin adds a `cyber_chip` tool that runs `cyber chip show <name>`, registered only while the chips folder exists.
*   **Restore:** `cyber hook session-start --agent opencode` appends the chip the state names, so a session continued in a new OpenCode process keeps its chip.

### Chips, per agent

| Agent | Named | Asked | Restored | Checked by |
|---|---|---|---|---|
| Claude Code, profile with cyber's prompt hook | yes | `cyber_chip` or CLI | yes | `setup-e2e` |
| Claude Code, plugin or `--rules-only` only | no | `cyber_chip` or CLI | no | `doctor --coverage` names the profile |
| Codex | yes | `cyber_chip` or CLI | yes | `setup-e2e` |
| OpenCode (with the `prompt` hook) | yes | the plugin's `cyber_chip` or CLI | yes | the plugin's tests |
| Gemini CLI | yes | CLI | yes | unchecked (shares Codex's path) |
| Cursor, dsh | no | CLI | no | (none) |

[The default chip](#the-default-chip) reaches Claude Code with cyber's prompt hook, Codex and Gemini CLI; not OpenCode, Cursor or dsh.

### What is logged, and what is never logged

*   **Two optional fields on the hook log line:** `chip` (an existing chip's name) and `chip_via` (`named`, `default`, `held-out`, `restored`, `refused`, `over-cap`, `unreadable` or `no-such-chip`; `asked` is counted from the session index, not logged). The Scorecard adds a third, `arm` ([scorecard.md](scorecard.md#what-is-logged-and-what-is-never-logged)). New fields are added without raising the log's version ([coverage.md](coverage.md#the-hook-log)).
*   **Never logged:** chip text, prompt text, or a typed name that isn't an existing chip.
*   **`cyber stats chips [--days N] [--json]`** (default 7, from 1 to 91) gives the counts the rollout reads. A session's chip is the first one it received, by any of the ways. The JSON is this, and nowhere else defines it:
    *   `since`, `until`: the window, RFC 3339 UTC.
    *   `sessions`: `{"<chip>": n}`, sessions per chip; `sessions_total`: their sum.
    *   `asked`: chips loaded by asking (a miss isn't a load).
    *   `stacked`: sessions that asked for one chip and were named a different one.
    *   `re_asked`: sessions that asked for the chip they already had after a start whose `source` was `compact` or `resume`.
    *   `refused_sessions`: sessions with at least one refusal.
    *   `refused`, `over_cap`, `unreadable`, `no_such_chip`: miss lines, counted per log line.
    *   The text output prints the same numbers, one per line, with the chips sorted by sessions.
*   **`cyber xray <session>`** adds one line: the session's chip and how it came, or `not recorded` once the state and the index have nothing.

### Formats this touches

*   **New, declared here:** the chips folder (one Markdown file per name); two optional hook-log fields; the `cyber_chip` MCP tool; `chip_defaults` in `config.toml`, the `CYBER_CHIP` variable, and the chip state's `via`, `from`, `held_out` and `arm` ([The default chip](#the-default-chip)).
*   **Amended in [coverage.md](coverage.md):**
    *   Goal 2's "`hook prompt --agent opencode|dsh` write none" (OpenCode now writes one for a message with a chip line);
    *   the per-scope table's row for a prompt outside a served workspace, which today "exits right after resolving";
    *   "takes no claim and leaves no file" for such a prompt, which now holds only while it has no chip line and no default applies to it; while a default is set, a session's first prompt takes the claim and writes the state ([The default chip](#the-default-chip)). The Scorecard's PR 2 makes this part of the amendment.
*   **Unchanged:** `CYBER_V1` records, session records, packs and the registry. `config.toml` gains only `chip_defaults` (and the Scorecard's `scorecard_holdout`).
*   **New private state:** `hook-state/chips/`, which nothing outside cyber reads; `chips-undo/<name>.json`, the undo record of the last `cyber chip write` of each chip, and `chips-undo/<name>.lock` ([Undo](#undo)).
*   **New log:** `logs/person-<yyyy-mm>.jsonl`, one line per write or undo through cyber ([The log of writes](#the-log-of-writes)).
*   **New commands:** `cyber chip write <name> --from <file>` and `cyber chip undo <name>`, both for the person only.

## Non-Functional Requirements

### Performance

*   **A prompt with no chip line, with no default set:** one `stat` of the chips folder and one environment read; no claim, no state, no file read. With no folder, nothing else changes.
*   **While a [default](#the-default-chip) is set:** one read of the session's chip state at every prompt; at a session's first prompt, the claim, the default chip's read and a state write, as for a named chip.
*   **A prompt that names a chip:** the claim, one open and `fstat`, a read of at most 9 001 bytes, a state read and a state write.
*   **A restore:** one state read on a compact or resume start, when the chips folder exists.
*   **No session-index or database access** on the hook path.
*   **Targets:** Goal 3, measured before and after on the maintainer's machine.

### Security

*   **No path escape:** the name pattern allows no `/` or `.`, and only regular files inside the folder are read.
*   **Chips are not redacted.** A chip is the person's own file, not session data, so neither the hook nor `cyber_chip` passes it through redaction.
*   **A chip carries the same trust as the instruction file.** It is text the agent follows. cyber never runs chip content, and writes a chip only for the person ([Writing a chip](#writing-a-chip)). Whoever writes a prompt (the person, a launcher, or pasted text) can pick any of the person's chips, so the worst case is the wrong one of the person's own chips.
*   **The chips folder should not be a shared or cloned folder.** Anyone who can write it writes instructions to every agent.
*   **Writes through cyber are the person's.** `cyber chip write` and `cyber chip undo` refuse an agent's marker and a missing terminal, the app's sheet refuses headless mode and an agent marker, and the guard refuses an agent's call to either command and its writes to `chips-undo/` and the write log. A write refuses text over the cap, a symlink or other special file in the chip's place, and a chip changed since it was read; it never creates the chips folder. Undo checks its record the same way.
*   **Not closed:** an agent writing the folder with its own file tools ([Known limit](#known-limit-an-agents-own-file-tools)); an agent that opens a pseudo-terminal with its markers removed, or drives the app through macOS Accessibility ([Known bypasses](#known-bypasses-of-the-person-check)). `logs/person-*.jsonl` records each write made through cyber, for the person's own reference; it is not tamper-proof ([The log of writes](#the-log-of-writes)).

### When chips install

Chips install as soon as the code is built and the eval ([PR 7](#pr-7-eval-method-and-harness-for-chips-against-the-full-instruction-file)) passes. They don't wait for 1.0's two four-week readings of repeated corrections ([plan-1.0.md](../plan-1.0.md#install-points)).

*   **Why.** The readings no longer hold back the 1.0 tag. They will be published afterwards as 1.0.x reports. Waiting for them would delay chips by a month or more to protect a measurement that no longer gates a release.
*   **What it costs.** Chips change what every session is given, and the maintainer's chips target the same corrections the readings count. After chips are on, a fall or rise in repeated corrections can't be credited to cyber's other changes alone.
*   **Why that is accepted.** Chips' own effect is measured separately, by the Scorecard's holdout ([below](#how-chips-effect-is-measured)), so the readings no longer have to carry that question.

### How chips' effect is measured

The Scorecard ([scorecard.md](scorecard.md)) measures chips with a holdout: while the person turns it on, half of the [default picks](#the-default-chip) on Claude Code and Codex get the base only, and a rule read after the 1.0 tag decides whether chips stay. This design builds neither the holdout nor the rule; it records the fields the Scorecard reads (`chip` and `chip_via` in the hook log, and the counts in `cyber stats chips`).

### Rollout and rollback

*   **Turning chips on:** create `$CYBER_HOME/chips/` with at least one chip. `cyber chip on`, and the app's TURN ON CHIPS behind its person sheet, create the folder as the person's own act (`chips::turn_on`, bound to `Action::ChipsOn`, mode 0700, refused when it exists).
*   **Turning them off:** remove or rename the folder. Every hook returns to today's behaviour on the next run.
*   **An older cyber** ignores `hook-state/chips/` and the two log fields; readers ignore unknown fields.

## Alternatives Considered

### A private hook outside cyber

*   **The idea.** A small script hooked in next to cyber's, plus the chip files, moved into cyber once the format holds.
*   **For it.** Faster to change while chips are new, and no public format.
*   **Why it lost.** A second program injecting text into every session, with its own install in every profile and agent and its own log, separate from the coverage log. cyber already runs at those moments.

### A model picks the chip

*   **The idea.** The prompt hook sends the first prompt to a small model, which names the chip.
*   **For it.** Replayed over 74 threads the maintainer typed, a small model picked the right chip for 67% of messages, and 84% by the second message.
*   **Why it lost.**
    *   A model call on the first prompt of every session adds a network round trip and a failure mode.
    *   Only 28% of the first prompts the maintainer typed named their work clearly enough for a confident pick; the replay also kept a chip loaded after the work moved on.
    *   The person or launcher can state the choice in two words.
*   **Later.** If `stats` shows many sessions ending with no chip, a later design can add it.

### Words or file types pick the chip

*   **The idea.** Fixed rules in the hook, such as "a prompt about a screen, or a `.tsx` path, loads craft".
*   **For it.** No model, and no action from the person.
*   **Why it lost for now.** Each rule matches prompts it shouldn't and misses others; the rules differ per person; and they would be a second, hidden chip menu.
*   **Later.** The first fallback if the agent doesn't ask often enough (Goal 4).

### Chips as each agent's own skills

*   **The idea.** Make each chip a Claude Code skill, a Codex skill, and so on.
*   **For it.** Already built, and the agent decides late, when the work is clear.
*   **Why it lost.** A skill loads only when the agent decides; each agent has its own format; nothing records which chip a session had. The asked-for path keeps the late decision and adds one format and a record.

### Commands the person invokes

*   **The idea.** A Claude Code command (`/craft`), a Codex prompt or an OpenCode command that expands the chip into the prompt.
*   **For it.** Deterministic, and already built into each agent.
*   **Why it lost.** A launcher's brief can't invoke one; each agent keeps its own folder of them; nothing is logged; and nothing restores the text after compaction.

### One agent profile per kind of work

*   **The idea.** A separate profile, each with its own full instruction file.
*   **For it.** No code.
*   **Why it lost.** The person must pick the profile before the work is clear; a T3 Code thread can't switch profile; and the base is copied into every profile.

### The launcher passes the chip outside the prompt

*   **The idea.** An environment variable or argument the launcher sets.
*   **For it.** No prompt parsing, and it would reach Cursor and dsh.
*   **First rejected** because the launchers in use set no environment per thread. **Now taken up in part:** `CYBER_CHIP` is one way to set [the default chip](#the-default-chip), for everything a launcher starts. A launcher entry per chip is still not the route; choosing a chip for a session's work is the `chip:` line's job. It reaches only agents with a prompt hook, not Cursor or dsh.

### The person edits chips only in their own editor

*   **The idea.** cyber never writes a chip. The Chips section shows each chip's size and state, live, and opens the file in the person's editor.
*   **For it.** No write path, so Goal 6 would stay "cyber never writes them", and nothing new for the security review.
*   **Why it lost.** Every save in an outside editor reaches the next session at once, including a half-written chip or one over the cap, which then misses in every session that names it until it is fixed. Writing through cyber checks the cap and a conflicting edit before the live file changes, and gives an undo. The person can still use any editor; cyber reads whatever the file holds.

### `cyber chip write` reads the text on standard input

*   **For it.** The usual shape for a command that takes text, and easy for the app to call.
*   **Why it lost.** The person check needs a terminal on stdin (`person_refusal`), so a command reading stdin could never pass it. The app calls `chips::write` directly, not the CLI.

### `cyber chip edit` through `$EDITOR`

*   **For it.** No scratch file.
*   **Why it lost.** It adds starting an editor, waiting for it and cleaning up a temporary file, for the same checks. The CLI twin exists so every write the app makes has a command; `--from <file>` is enough for that.

### Keep a hash of each chip to notice outside edits

*   **For it.** The Chips section could say "changed outside cyber since your last save".
*   **Why it lost.** It is state that has to stay in step with files the person edits elsewhere. A write already compares the bytes it read with the bytes on disk, which catches the edit that matters: one made while the person was editing.

### Undo copies kept inside the chips folder

*   **For it.** Next to the chip they belong to.
*   **Why it lost.** The chips folder is what every hook lists and reads. Keeping cyber's own records in `chips-undo/` leaves the folder holding only the person's chips.

### cyber writes the chip into the instruction file

*   **The idea.** A managed block in `CLAUDE.md` or `AGENTS.md`, rewritten per session.
*   **For it.** Every agent reads that file.
*   **Why it lost.** Writing a person's agent file is a 1.0 Non-Goal, a managed block was rejected in [cyber 1.0](cyber-1.0.md#a-managed-block-of-kept-items-in-every-agents-instruction-file), and one file serves many sessions at once.

### Deliver the chip at session start

*   **The idea.** Give the chip with the start block.
*   **For it.** One hook instead of two.
*   **Why it lost.** The start hook runs before the first prompt, so it can't know the task. Start only restores a chip the session already had.

### Change chip mid-session

*   **The idea.** Unload one chip and load another.
*   **For it.** Work drifts within a session.
*   **Why it lost.** Text an agent has read stays in its context, so a second chip stacks on the first. A clean change is a new session with a hand-off; some hosts can do that (T3 Code can start a new provider session in a thread), but a hook can't trigger it.
*   **Later.** The prompt hook already gives a later prompt the rules of a new topic ([`topic.rs`](../../crates/cyber-core/src/context/topic.rs)). It could also suggest "this looks like `ops` work; start a new session with `chip: ops`".

### Chips per repository

*   **The idea.** Chips in a repository's `.cyber/`, winning over the person's.
*   **For it.** A repository could carry its own way of working.
*   **Why it lost for now.** No case needs it yet. Adding it later reuses cyber's rule that the narrower scope wins.
*   **Not the same as a project's default.** A `project:` entry in [`chip_defaults`](#the-default-chip) picks one of the person's own chips for a folder; the chips stay the person's, in cyber's home.

### Wait for 1.0's second reading

*   **The idea.** Create the chips folder only after 1.0's two four-week readings, so the readings don't change under cyber ([plan-1.0.md](../plan-1.0.md#install-points), "The maintainer's machine is the experiment").
*   **For it.** The second reading could tell whether cyber or the new instructions moved the count of repeated corrections.
*   **Why it lost.** The readings no longer gate the 1.0 tag; they will be published afterwards as 1.0.x reports. Waiting would hold chips back a month or more for a measurement that no longer blocks a release, and the Scorecard's holdout measures chips' own effect directly ([above](#how-chips-effect-is-measured)). The decision is in [When chips install](#when-chips-install).

## Risks and Mitigations

| Risk | Impact | Mitigation | Owner |
|---|---|---|---|
| The claim moves onto every prompt | Slower prompts; a contract change in coverage.md | The claim is taken only on a chip line, or at a session's first prompt while a default is set; any other prompt costs one `stat`, one environment read and, while a default is set, one state read; coverage.md amended; Goal 3 measured | PR 4; the Scorecard's PR 2 |
| Chip plus notes exceed an agent's output cap | The chip is cut or moved to a file | The chip's size comes off the compile budget, so notes give way first; Claude Code's cap cited before merge | PR 4 |
| Agents rarely ask for a chip | Typed sessions run on the base alone | Ask rate measured in Goal 4's rerun; word and file-type fallback is the next design | PR 7 |
| Asked chip, then a different named chip, or an asked chip lost at compaction | Two chips stack, or the session runs on the base until the agent asks again | Accepted for now; `stats` counts stacks and re-asks, and PR 7 measures them | PR 6, PR 7 |
| A pasted document holds a `chip:` line | A chip loads or is refused by accident | Only the first non-empty line counts; tested with pasted YAML and this document | PR 2 |
| A chip file is a symlink, a FIFO or a cloud placeholder | Wrong text injected, or the hook blocks | Regular files only (opened without following links or blocking, then `fstat`), size checked first, fixed folder in cyber's home | PR 2 |
| A chip carries instructions from someone else | Every agent follows them | Chips are the person's own, in cyber's home; the doc says not to share or clone the folder | PR 3 docs |
| Today's prompt steps fail after the chip step | The chip is lost | Chip printed alone, that step's `why` logged; state written only after output is composed | PR 4 |
| Profile with only the plugin or `--rules-only` hook | Named chips do nothing there | `doctor --coverage` names the profile; asking still works | PR 4 |
| Lessons pass drafts lessons that copy chip rules | Duplicate rules and noise | A follow-up adds chips as memory sources once plan-1.0 item 4.9 makes sources read context; until then the person dismisses such lessons | follow-up after 4.9 |
| An agent writes a chip with its own file tools | Text the person didn't write reaches every later session | Not closed here: a known limit. The agent's own permission prompt for writes outside its project; the guard's self-protection could cover the folder later | Known limit |
| Another program saves a chip while `cyber chip write` runs | That edit is lost | cyber's own writers share a lock per chip. Another program takes none: the bytes are compared before the temporary file is written, so the time of one small write and two syncs is open; the log line and the undo record hold the bytes compared | PR 8 |
| An agent edits an undo record | The person's undo writes the agent's text | Undo checks the record (the cap, UTF-8, `before` against `after`, the chip equals `after`) and shows `before` as a diff before the question; the guard protects `chips-undo/` | PR 8 |
| Undo deletes a new chip that sessions now name | Those sessions get the no-such-chip line | Undo of a new chip is named a delete in the CLI's question and the app's sheet; the person can write it again | PR 8 |
| Hook-path code reaches the maintainer's install points | The hook path changes during 1.0's readings | Accepted: the readings no longer gate the tag. Without the chips folder the hook path is inert, and a test proves its output is byte-identical to today's; the Scorecard's holdout measures chips' own effect | PR 4 |

## Detailed Implementation Plan

Eight pull requests, one change each, in this order, plus the eval's results. Every pull request passes:

*   `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo deny check`;
*   `gitleaks`, as CI runs it.

PR 5 also passes the plugin's `npm test`, with `plugins/opencode/lib/*.js` rebuilt and committed; CI checks that they match `src/`.

**CHANGELOG.** A line under *Unreleased* goes in with each change a user can notice: PR 3 (*Added*), PR 4 (*Added*), PR 5 (*Added*, the plugin's own) PR 6 (*Added*) and PR 8 (*Added*). PRs 1, 2 and 7 add none.

**When each one merges.**

*   **In 1.0:** PRs 1 to 6, in order, with no wait for the 1.0 tag or the readings ([When chips install](#when-chips-install)). PRs 1 to 3 don't touch the hook path or the start block. PR 3's tool is listed only while the chips folder exists, so a session without one sees nothing new. PRs 4 and 5 change the hook path, and are inert without the folder, as a test proves.
*   **PR 6 changes no hook path.** It reads PR 4's log fields, so it is stacked on PR 4. PR 5 is stacked on PR 4 too.
*   **PR 7 merges the eval's method and harness before any run.** The results are a later pull request that cites PR 7's merge commit.
*   **PR 8, writing a chip,** is in 1.0, follows PR 3 (it extends `cmd/chip.rs`) and touches no hook path. The desktop app's Chips section needs it.

**Two terms used below.**

*   **The chip's bytes:** the header line, a blank line, and the chip's text. This is what is printed, and what comes off a budget.
*   **The start paths:** `start_record` (a served start), `machine_rules` (a start outside any served workspace) and `plugin_start` (the OpenCode and dsh plugins).

### PR 1: `docs: design chip loading` (this document)

| File | Change and why |
|---|---|
| `docs/designs/chips.md` | New: this design. |
| `ROADMAP.md` | One entry under "Planned": chips, in 1.0, with a link to this design. The docs site's roadmap page includes `ROADMAP.md`, so it shows there too. |

### PR 2: `core: read chips, the chip line and the session's chip`

Nothing calls this code yet, so the hook path is untouched.

| File | Change and why |
|---|---|
| `crates/cyber-core/src/chips.rs` | New. What the hook, the CLI and the MCP tool share:<br>• **Names:** the pattern and lower-casing.<br>• **The first-line rule:** returns a name, or no match.<br>• **Reading a chip:**<br>  1.  Open it with `O_NOFOLLOW \| O_NONBLOCK`, so a symlink fails and a FIFO doesn't block. This replaces the plain `lstat` check used before.<br>  2.  `fstat` the open file: it must be a regular file of at most 9 000 bytes.<br>  3.  Read at most 9 001 bytes. The extra byte catches a file that grew after the `fstat`.<br>  4.  Check it is UTF-8 and not empty. A file of only whitespace counts as empty.<br>• **Misses:** each miss has a reason (`OverCap`, `Unreadable`, `NoSuchChip`) and its line from [Misses](#misses). An invalid name is `NoSuchChip`. Line endings are kept as written.<br>• **Listing chips:**<br>  ◦ Only entries ending in `.md` count; dotfiles, folders and other files are ignored.<br>  ◦ Chips are sorted by name.<br>  ◦ Each chip's heading is its first line that starts with `# `. Chips that are over the cap or unreadable are listed, and the no-such-chip line leaves them out.<br>• **The session state:**<br>  ◦ load, and save with `write_atomic_relaxed`;<br>  ◦ a state file that can't be parsed counts as no state, and the next save replaces it;<br>  ◦ the path is built here, with `crate::adapters::dsh::id_part`. That function is `pub(crate)`, so the `cyber` crate gets the path only from `chips`.<br>• **`sweep`:** deletes state files whose modification time is over 90 days old, and skips dotfiles (such as `write_atomic_relaxed`'s `.<name>.tmp`) and folders. PR 4 calls it; this PR doesn't.<br>• **`on`:** whether the folder exists. |
| `crates/cyber-core/src/lib.rs` | `pub mod chips;`, and a line in the module list. |
| `crates/cyber-core/src/records.rs` | `chips.rs` is added to the `write_atomic_relaxed` callers that the allow-list test names. |
| `crates/cyber-core/src/util.rs` | `chips.rs` is added to `write_atomic_relaxed`'s doc comment. |
| `crates/cyber-core/src/chips.rs` (tests) | • **Names:** `../x` (no match), `CRAFT` (`craft`), 32 characters (accepted), 33 (no match).<br>• **The first-line rule:** blank lines before it; tabs and trailing spaces; `chip: craft please` (no match); a `chip:` line on line 5 (ignored); pasted YAML; this document as a prompt.<br>• **Reads:** exactly 9 000 bytes (delivered); 9 001 (`OverCap`); a symlink, a FIFO (the open doesn't block), an empty file, only whitespace, invalid UTF-8 (each `Unreadable`); CRLF line endings (kept).<br>• **List:** order, headings, ignored entries.<br>• **State:** a round trip; a corrupt file; generated ids write none; `sweep` at 90 days skips dotfiles. |

### PR 3: `cli, mcp: show and list chips, and the cyber_chip tool`

| File | Change and why |
|---|---|
| `crates/cyber/src/cmd/chip.rs` | New: `cyber chip list [--json]` and `cyber chip show <name>`.<br>**`show`** prints the header and the text, or a miss line. It exits 0 either way: the miss line is the answer, and an agent's shell tool would otherwise report a failure instead of reading the line. An invalid name gets the no-such-chip line. With no folder, it prints `cyber: chips are off; create <the resolved path> to turn them on.`<br>**`list`** prints:<br>• with no folder, the same line as `show`;<br>• for an empty folder, `no chips yet; ` and the command that makes the first (amended 2026-12-12: it printed nothing, which read as a failure);<br>• otherwise, one line per chip: the name, a tab, then the heading, or one of `over cap (<n> bytes)`, `unreadable (<reason>)` or `bad name`.<br>**`--json`** prints `[{"name", "heading", "bytes", "problem"}]`, where `heading` and `problem` may be null, and `problem` is one of `over-cap`, `unreadable` or `bad-name`. |
| `crates/cyber/src/cmd/mod.rs` | `pub mod chip;` |
| `crates/cyber/src/main.rs` | `Chip` in the `Command` enum, its dispatch, and the "Every day" group of `GROUPS`, or `help_groups_hold_every_command_once` fails. |
| `crates/cyber/src/cmd/mcp/server.rs` | **Wiring:** `Server` gains `chips_on: bool`, set from `chips::on` at start and passed to `tools()` and `call()`. `INSTRUCTIONS` becomes a function of it.<br>**The tool, while chips are on,** whether or not writes are allowed:<br>• `title`: `Load a chip`.<br>• `description`: "Returns one of the person's chips: their own instructions for a kind of work, to follow for the rest of the session. Call it when the chip menu in your instructions names a chip for the work at hand. The text is the person's own file and is not redacted."<br>• `inputSchema`: `{"type":"object","properties":{"name":{"type":"string","description":"The chip's name, as the chip menu gives it"}},"required":["name"],"additionalProperties":false}`.<br>**`INSTRUCTIONS`** gains, while chips are on: "The one exception is cyber_chip: it returns the person's own instructions for a kind of work, not redacted, to be followed."<br>**Answers:**<br>• `run_tool` returns whether to redact. `cyber_chip`'s text skips redaction but keeps `escape_block`, so control characters (and `\r`) are still escaped.<br>• A miss is returned as text with `isError: false`, because it is an answer.<br>• A call missing `name` gets the same invalid-arguments error as the other tools.<br>• With chips off, a call to `cyber_chip` gets the unknown-tool error. |
| `crates/cyber/tests/cli.rs` | **`list`:**<br>• no folder, an empty folder, and a full one (with a bad name, an over-cap file, a symlink, a FIFO, an empty file and a dotfile);<br>• `--json`.<br>**`show`:**<br>• found, no such chip, an invalid name, over cap, unreadable, and no folder;<br>• each exits 0. |
| `crates/cyber/tests/mcp.rs` | **Without the folder:**<br>• the tool-list assertion and `INSTRUCTIONS` are unchanged;<br>• calling `cyber_chip` gets the unknown-tool error.<br>**With it:**<br>• `cyber_chip` is listed, with the schema above;<br>• found, missing, over-cap and unreadable chips return exactly what `show` prints, except that control characters are escaped;<br>• a missing `name` gets the invalid-arguments error. |
| `docs/is-it-safe.md` | Required by `tests/is_it_safe.rs`, which fails for any `cyber_*` tool the page doesn't list.<br>• The tool table gains `cyber_chip`: "Listed only while `$CYBER_HOME/chips/` exists. Returns your own chip file, not redacted. Read-only."<br>• "Every answer is redacted" gains: "except `cyber_chip`'s, which is your own file". |
| `docs/site/src/commands.md`, `docs/mcp.md` | The commands and the tool. `docs/site/src/mcp.md` only includes `docs/mcp.md`. |
| `docs/site/src/concepts.md` | A "Chips" entry. It covers:<br>• the base, the chip menu and the chips;<br>• the ways a chip arrives;<br>• when each way arrives: all of them need the chips folder; asking works from the release that carries this PR, and named and restored chips from the release that carries PR 4, both in 1.0;<br>• that the chips folder should not be shared or cloned. |

### PR 4: `hook: deliver and restore chips`

| File | Change and why |
|---|---|
| `crates/cyber/src/cmd/hook.rs` | **Prompt:**<br>• The order of checks and the chip-step table follow [The prompt hook](#the-prompt-hook).<br>• The chip step runs before `locate()`, so a workspace timeout can't drop the chip.<br>• The claim is taken lazily, through `claim()`. A `claimed` flag in `Draft` lets the served path reuse it.<br>• The chip step honours `excluded` as today's steps do.<br>**Failure:**<br>• `Draft` gains `chip_out: Option<String>`, set once the chip step has text.<br>• `finish()` turns a run that ended in `Err` while `chip_out` is set into a new `Ending::Partial`. It prints `chip_out` alone and logs `outcome: delivered`, with `why` set to the error's reason.<br>• A panic still prints nothing.<br>• `bytes` keeps its meaning: the size of the text given, before any JSON wrapping.<br>**Output:**<br>• A new `Printer::ClaudeJson`, used for Claude Code whenever the chip step or a restore adds text. It prints `{"hookSpecificOutput": {"hookEventName": <event>, "additionalContext": <text>}}`, plus `"systemMessage": <miss line>` for a miss.<br>• Otherwise Claude Code output stays `Raw`, and Codex keeps `Printer::Codex`.<br>**Budgets at a prompt:**<br>• The served compile's budget (`ws.budget_bytes` minus `context_bytes_at_start`, `hook.rs:937-939`) loses the chip's bytes.<br>• `topic::next` gets that same reduced budget.<br>• Notes give way, and the chip is never cut.<br>**Budgets at a start that restores:**<br>• The required compile keeps `ws.budget_bytes`. Its parts are never trimmed, and a smaller budget would make it fail (`OverBudget`) and leave the session with nothing.<br>• `add_rules` and `add_ask` get `ws.budget_bytes` minus the chip's bytes.<br>• `machine_rules` keeps `rules_budget`.<br>• The chip goes after the block, so the total can pass `ws.budget_bytes` by at most the chip's bytes.<br>• `pending.finish` counts the chip's bytes in `context_bytes_at_start`, so the first prompt's budget allows for it.<br>• If the start block fails, the restored chip prints alone, as a `Partial`.<br>**Off:** with no chips folder, the only new work is one `stat`.<br>**The sweep:** `hook_log::sweep` calls `chips::sweep`, as it calls `topic::sweep`. |
| `crates/cyber-core/src/context/topic.rs` | `next` takes `budget: usize` and uses it in both places that read `ws.budget_bytes` today. |
| `crates/cyber-core/src/eval/remember.rs` | The other caller of `topic::next` passes `ws.budget_bytes`, which keeps today's behaviour. |
| `crates/cyber-core/src/hook_log.rs` | **New fields:**<br>• `chip`, a string.<br>• `chip_via`, an `open_enum!` with six values: `Named = "named"`, `Restored = "restored"`, `Refused = "refused"`, `OverCap = "over-cap"`, `Unreadable = "unreadable"` and `NoSuchChip = "no-such-chip"`. The macro's `Unknown(String)` holds values a newer cyber writes.<br>**Serialization:**<br>• Both fields are `#[serde(default, skip_serializing_if = "Option::is_none")]`.<br>• Unlike their neighbours, which serialize as null, they are left out when unset, so a line without chips is unchanged.<br>**Unchanged:** `HookRun::new` sets both to `None`, and `VERSION` stays 1. |
| `crates/cyber-core/src/hook_log/tests.rs` | A line without chips serializes byte for byte as before; each value round-trips; an unknown value reads as `Unknown`. |
| `crates/cyber-core/src/coverage.rs`, `crates/cyber/src/cmd/doctor/coverage.rs` | While `$CYBER_HOME/chips/` exists, `doctor --coverage` names the Claude Code profiles whose `hooks::status_all` row is `RowState::RulesOnly` or `RowState::Plugin`, as "chips: by asking only". In JSON this is `chips_ask_only: ["<profile>"]`, with `skip_serializing_if` for an empty list, so the output without the folder is unchanged. |
| `docs/designs/coverage.md` | The second and third amendments in [Formats this touches](#formats-this-touches), and the two log fields, with a link here. The OpenCode amendment waits for PR 5. |
| `docs/is-it-safe.md` | The session-start paragraph names `hook-state/chips/<id>.json` (the session's chip, kept 90 days). The hook-log paragraph names the `chip` and `chip_via` fields. |
| `crates/cyber/tests/hook_chips.rs` (new) | The hook's end-to-end tests live in `cli.rs`, and `delivery.rs` tests the hooks' view model, so the chip tests are their own file, run on the binary. It holds:<br>• Every row of the chip-step table and of the restore table below, both outside any workspace and inside a served one.<br>• A `locate()` timeout and a config error each still deliver the chip, with `why` set.<br>• On restore, a start block that fails `OverBudget` delivers the chip alone.<br>• Two hook copies on one prompt deliver once.<br>• A sub-agent gets nothing, an excluded profile gets nothing, and `clear` restores nothing.<br>• Codex's JSON, and Claude Code's `ClaudeJson` with and without `systemMessage`.<br>• A chip plus a full block: at a prompt the notes give way first; at a start the block is whole and the chip follows. |
| `crates/cyber/tests/hook_chips.rs` (no folder) | **Unchanged when off.**<br>• Every existing test in `cli.rs`, `coverage.rs` and `delivery.rs` passes unedited; the PR's diff changes no existing test body.<br>• A new test runs each hook command without the chips folder, and asserts three things:<br>  1.  no `hook-state/chips/` file appears;<br>  2.  `hook-state/claims/` holds what it holds before this PR (a claim for a start and for a served prompt, nothing for a prompt outside a served workspace);<br>  3.  no log line has a `chip` or `chip_via` key. |
| `crates/cyber/tests/hook_chips.rs` | Log lines carry `chip` and `chip_via` and never the prompt text, checked with a marker string in the prompt. A typed name that is no chip never appears. |
| `crates/cyber/tests/coverage.rs` | One new test: `doctor --coverage` names a profile with only the rules-only hook while the chips folder exists, in JSON and in text, and not without it. |
| `scripts/setup-e2e/run.sh` | For Claude Code and Codex, a fixture chip holding a marker string, and a first prompt `chip: e2e`. The check passes when the stub model's first request carries the marker (`first_request`, then `grep`, as the existing checks do) and `hook_lines` finds `chip_via: "named"`. The models there are stubs, so the check reads what the agent sent, not what it answered. |
| PR description, then `budgets.toml` once [Stage 8](../plan-1.0.md#stage-8-speed) lands | p50 and p99 for the prompt hook in three cases: no folder; a folder and no chip line; a chip line. Each is measured before and after, on the maintainer's machine. |

**Restore, at a start that restores** ([Compaction and resume](#compaction-and-resume)):

| State | Chip file | Output | State after | Log `chip` / `chip_via` |
|---|---|---|---|---|
| none | (any) | today's start block | none | (absent) |
| X | fine | start block, then the chip | X | `X` / `restored` |
| X | fine, and the start block is empty or fails | the chip alone | X | `X` / `restored` (`why` set if it failed) |
| X | gone | start block, then the no-such-chip line | X (kept: the file may come back) | (absent) / `no-such-chip` |
| X | over cap | start block, then that miss line | X | `X` / `over-cap` |
| X | not regular, empty or not UTF-8 | start block, then that miss line | X | `X` / `unreadable` |
| X | (any), and the claim is already taken | nothing, as today | X | as today |
| held out (no chip, `held_out: X`, `arm: holdout`) | (any) | start block, then the holdout note | unchanged | `X` / `held-out`, `arm: holdout` |
| settled with no chip (a miss, `none` or `resumed`) | (any) | today's start block | unchanged | (absent) |
| none, a default set, any `source` but `startup` or `clear` | (any) | today's start block | no chip, `resumed` | (absent) |
| (any) | (any), from a sub-agent | as today | unchanged | (absent) |

Every restore line of a session whose state has `arm` carries it (the [default chip](#the-default-chip)'s rows are the Scorecard's PRs 2 and 3). Gemini CLI restores on `resume`, as Codex does. At a start, Claude Code output is `Raw` unless a chip or a miss line was added; then it is `ClaudeJson`.

### Claude Code's output limit

Claude Code takes at most **10 000 characters** from one string of a hook's output (`additionalContext` and `systemMessage` are measured one by one, and plain stdout whole). A longer string is saved to a file in the session's folder, and the agent gets the file's path and the first 2 000 characters. The limit has no setting. Source: Claude Code's hooks reference (`code.claude.com/docs/en/hooks`), read on 2026-12-10. Codex has no such limit here ([The prompt hook](#the-prompt-hook)).

This is the check the first draft of this design asked PR 4 to make, and it fails as written: a start block at the default budget (25 600 bytes) plus a 9 000-byte chip is more than 10 000 characters, and so is a prompt's output at its own default budget. Today's start block is already spilled to a file when it is over the limit. So that a chip is not itself spilled into a preview, the design changes in three ways, for Claude Code only. The chip cap stays one constant, 9 000 bytes, and is not lowered per host.

*   **A prompt that adds a chip** gives today's steps the smaller of their budget and 10 000 bytes, less the chip's bytes and the blank line after them. With a 9 000-byte chip, the notes get at most about 980 bytes; a smaller chip leaves more. The notes give way, and the chip is never cut. A prompt with no chip line keeps today's budget.
*   **A start that restores a chip** gives the rules and the ask the same reduced budget. They give way entirely when the chip is large. The required parts of the start block are never trimmed ([PR 4](#pr-4-hook-deliver-and-restore-chips)), so a restore whose required parts alone pass 10 000 characters is spilled to a file as it is today, chip included.
*   **A miss line** is short and adds no reduction.

The log doesn't record that a string passed the limit; `cyber stats chips` can't see it. PR 4 states this as a known gap.


### PR 5: `opencode: name and restore chips through the plugin` (stacked on PR 4)

| File | Change and why |
|---|---|
| `crates/cyber/src/cmd/hook.rs` | **Prompts:** `run()` stops returning early for an OpenCode prompt with a chip line. `serve()` routes `prompt --agent opencode` to the chip step alone, not to `plugin_start`. The chip step honours `excluded` as `plugin_start` does.<br>**Output:** one JSON line, `{"chip": <the chip's bytes or null>, "notice": <a miss or refusal line, or null>}`. A prompt with no chip line prints nothing and writes no log line, as today.<br>**Start:** `session-start --agent opencode` appends a restored chip to the block. The help text names opencode for `prompt`. |
| `docs/designs/coverage.md` | The first amendment in [Formats this touches](#formats-this-touches): an OpenCode prompt with a chip line now writes a log line. |
| `plugins/opencode/src/opencode.ts` | The `prompt` hook's event type, cited from OpenCode's source, and `session.hook`'s overload for it. |
| `plugins/opencode/src/start-block.ts` | Registers the `prompt` hook. For a message that matches `/^[ \t]*chip:/i` on its first non-empty line, it does three things:<br>1.  It waits for the session's start decision, starting it if none has begun. The start runs before the chip is written, so a first message `chip: craft` can't also restore it.<br>2.  It calls `cyber hook prompt --agent opencode`.<br>3.  It keeps `chip` as the session's chip part, wrapped and escaped by `startText` as the start block is, on every later request. It adds `notice` to the next request only.<br>**Failures:**<br>• Empty output (an older cyber, or nothing to add) changes nothing.<br>• Failures `warn`, as the start call's do.<br>• If registering the hook fails (an older OpenCode), the plugin carries on without it. |
| `plugins/opencode/src/index.ts` | `setup` checks the chips folder once (`$CYBER_HOME` resolved as `cyber.ts` resolves it). It registers the `cyber_chip` tool in the synchronous `transform` only when the folder exists. The file's header comment no longer says the plugin has two tools and reads nothing of cyber's. |
| `plugins/opencode/src/tools.ts` | The `cyber_chip` tool: it runs `cyber chip show <name>` with `execFile`, with the same description and input as the MCP tool. |
| `plugins/opencode/test/start-block.test.ts`, `plugins/opencode/test/helpers.ts` | • No process starts for a message without a chip line.<br>• A chip arrives and stays on later requests.<br>• A first message `chip: craft` delivers the chip once.<br>• A late chip, after messages without one.<br>• A refusal, and a miss line shown once.<br>• A new plugin instance (a continued session) restores the chip.<br>• Sub-agents are skipped.<br>• Registration fails: the start block still works.<br>• Empty output from an older cyber.<br>• A failing cyber leaves the block as it was. |
| `plugins/opencode/test/tools.test.ts` | `cyber_chip` registered with the folder and absent without it; found and missing chips. |
| `crates/cyber/tests/delivery.rs` | `prompt --agent opencode`:<br>• with a chip line: the JSON, the log line and the state;<br>• without one: no output and no log line;<br>• with an excluded profile.<br>`session-start --agent opencode` restores the chip. |
| `plugins/opencode/lib/*.js`, `plugins/opencode/package.json` | Rebuilt from `src/`. The version moves to the next minor, because the plugin gains a feature. `engines` stays `>=2.2.0`: the plugin works without the `prompt` hook. |
| `plugins/opencode/README.md` | One paragraph on chips. It names the first OpenCode version with the `prompt` hook. |
| `docs/is-it-safe.md` | The plugin paragraph: a message whose first line is a chip line runs `cyber hook prompt --agent opencode`, which writes the chip state, and the plugin has a `cyber_chip` tool. |

### PR 6: `stats, xray: count chips and show each session's chip` (stacked on PR 4)

| File | Change and why |
|---|---|
| `crates/cyber-core/src/index.rs` | `chip_asks(since, until) -> Vec<ChipAsk { session, at, name }>`, one query over `turns` across sessions.<br>**What counts as an ask:** a turn whose paired output (`xray::shell::pairs`, then the first of `output_lines`) starts with `cyber chip: `. A miss starts with `cyber: `, so it isn't counted. The turn is one of these:<br>• a tool turn whose name is `cyber_chip`, or ends in `__cyber_chip` (Claude Code's `mcp__cyber__cyber_chip`), with the name taken from its input (`xray::shell::input`);<br>• a shell turn where `simple_commands(script(turn))` holds a command whose `program()` is `cyber` (any path) and whose arguments are `chip show <name>`.<br>**Session ids:** index ids already match the hook log's (`codex-<id>` included), so none are rewritten.<br>**Codex:** one real Codex `cyber_chip` call is recorded as a fixture, with the Codex version, so the name rule is checked against it. |
| `crates/cyber-core/src/chips.rs` | `chips::stats(home, index, since, until) -> Result<Stats>`: the counting behind `cyber stats chips`, in `cyber-core` so the desktop app reads the same numbers.<br>• The log is read through `hook_log::read`, with the events `Prompt`, `Topic` and `Start`, and kept between `since` and `until`.<br>• Asks come from `index::chip_asks`.<br>• `re_asked` uses `Start` lines whose `source` is `compact` or `resume`.<br>• `Stats` holds the JSON's fields, `sessions` per chip among them; it is `Serialize`, and the JSON is its serialization. |
| `crates/cyber/src/cmd/stats.rs` | `cyber stats chips [--days N] [--json]`, as defined in [What is logged](#what-is-logged-and-what-is-never-logged).<br>• `run`'s `let Command::Repeats { .. }` becomes a `match`.<br>• It turns `--days` into `since` and `until`, calls `chips::stats` and prints the result; it counts nothing itself. |
| `crates/cyber-core/src/xray.rs`, `crates/cyber/src/cmd/xray.rs` | `Xray` gains `chip: Option<{name, via}>`, left out of the JSON when empty. The text output adds one line after the session's summary, for example `chip: craft (named)`. When only the state file is known, it says `named`; with nothing, `chip: not recorded`. |
| `crates/cyber/tests/cli.rs` | `stats chips` on a fixture log and index. The cases are:<br>• an ask written as an absolute-path `cyber` call after `cd … &&`;<br>• an `mcp__cyber__cyber_chip` turn;<br>• the Codex fixture;<br>• a `show` that printed a miss (not counted);<br>• a stacked session;<br>• a re-ask after `compact`;<br>• two refusals in one session (`refused: 2`, `refused_sessions: 1`).<br>`xray` is tested with and without a chip, in text and JSON. |
| `docs/site/src/commands.md` | `stats chips`, and the chip line in the `xray` section. |
| `README.md` | Status: "Chips: off until you create `$CYBER_HOME/chips/`; not yet measured against the full instruction file." The results pull request replaces the second half with the result. |

### PR 7: `eval: method and harness for chips against the full instruction file`

| File | Change and why |
|---|---|
| `scripts/eval-chips/run.mjs` | **Arms:** runs Claude Code on every task, in each arm, 3 times. Claude Code's version is recorded with each run.<br>**Isolation:** each run gets a scratch `CYBER_HOME`, and a scratch `CLAUDE_CONFIG_DIR` prepared with `cyber hooks install --agent claude-code` and `cyber mcp install --client claude-code --write`. Each runs in a folder outside the home directory, so no parent folder's instruction file loads.<br>**Inputs:** tasks, bases and chips are read from `--tasks <dir>`, outside the repository. |
| `scripts/eval-chips/checks.mjs` | The hard rules. Each one is a scripted check of a run's transcript and files, defined per task in the tasks folder. |
| `scripts/eval-chips/judge.mjs` | Scores each run alone, without seeing which arm produced it. It calls `claude -p --model <pinned model id>` with the person's own login; no key is stored. It writes `{"run", "corrections", "notes"}`. |
| `scripts/eval-chips/README.md`, `scripts/eval-chips/example-task/` | The tasks folder's format, and one synthetic example task. The maintainer's 8 tasks are private and stay outside the repository. |
| `docs/eval/chips-method.md` | Merged before any run, and cited by its commit:<br>• **The arms:**<br>  ◦ `full-file`: the full instruction file;<br>  ◦ `cyber-delivered`: the base, with the chip named by the task's first line and delivered by this build;<br>  ◦ `asked-only`: the base, with the asked-for path only.<br>• **The judge's model id and its full prompt.**<br>• **The hard rules.**<br>• **The bars:**<br>  ◦ `cyber-delivered` passes Goal 4 when the upper end of the 95% bootstrap interval of its mean difference from `full-file` is at most 0.5 corrections per run. The interval is pooled over all paired runs and resampled within tasks.<br>  ◦ It also breaks no hard rule that `full-file` keeps, and meets Goal 4's UI and design conditions.<br>  ◦ `asked-only` passes when the right chip is asked for in at least 2 of 3 runs of each task that needs one. |
| (later) `docs/eval/chips-<date>.md` | The results pull request. It cites the method's commit and gives aggregate numbers only, with no task text. |

### PR 8: `core, cli: write and undo a chip, for the person only`

| File | Change and why |
|---|---|
| `crates/cyber-core/src/accept.rs` | `pub struct PersonConfirmed { action: Action }`, neither `Clone` nor `Copy`; `pub enum Action { ChipWrite { name, after_sha256 }, ChipUndo { name, record_sha256 } }`, which later designs extend; `PersonConfirmed::terminal_yes(action) -> Result<Self, String>`, which runs `person_refusal`, called only after the `y`. |
| `crates/cyber-core/src/packs/mod.rs` | `is_hidden` becomes `pub(crate)`, so `chips::write`'s check 4 uses the same set of hidden characters as the pack loader. |
| `crates/cyber-core/src/util.rs` | `write_atomic_unique`: a unique temporary name created `O_CREAT \| O_EXCL \| O_NOFOLLOW`, synced, renamed, then the folder synced. `write_atomic` is unchanged. |
| `crates/cyber-core/src/guard/check.rs` | Self-protection: `cyber chip write` and `cyber chip undo` in the person-only command list; `$CYBER_HOME/chips-undo/` and `logs/person-*.jsonl` in `protected()`. Tests for each. |
| `crates/cyber-core/src/person_log.rs` | New. The line types of [The log of writes](#the-log-of-writes) (a common envelope and one struct per action), `append` with `O_APPEND`, a reader that skips unknown `v` and `action`, and `sweep` at 105 weeks. |
| `crates/cyber-core/src/hook_log.rs` | `sweep` also calls `person_log::sweep`. |
| `crates/cyber-core/src/chips.rs` | **`write(home, name, text, expected, PersonConfirmed)`** and **`undo(home, name, PersonConfirmed)`**, each under the chip's lock, with the checks in [Writing a chip](#writing-a-chip), in that order.<br>• `Expected` is `Absent` or `Bytes(Vec<u8>)`.<br>• A `WriteError` per refusal (`Off`, `BadName`, `OverCap(n)`, `Empty`, `NotUtf8`, `NotRegular`, `Changed`, `NothingToUndo`, `Io`), each with its line.<br>• `undo_dir(home)`, the lock, and the record `Undo { at, before: Option<String>, after: String }`, checked on read as [Undo](#undo) says, and written after the chip in a 0700 folder, never when the replaced text fails check 4.<br>• `read_for_edit(home, name) -> Result<Editable { bytes, text: Option<String>, fits: bool }>`, up to 64 KiB, with `WriteError::TooLarge(n)` above it ([Editing a chip over the cap](#editing-a-chip-over-the-cap)).<br>• `undo_record(home, name) -> Result<Option<UndoView { record: Undo, record_sha256, undoable: bool }>>`.<br>• The chip is written with `util::write_atomic_unique` (new chip 0600).<br>• `sweep` also deletes undo records over 90 days old (never a `*.lock`) and leftover `.<name>.md.*.tmp` files over a day old, under each name's `try_lock`.<br>• Check 4's character rule, which reuses `packs::is_hidden`, as the CLI's escaping reuses `packs::escape_block`. |
| `crates/cyber/src/cmd/chip.rs` | `cyber chip write <name> --from <file>` and `cyber chip undo <name>`, in the order [Writing a chip](#writing-a-chip) gives: the person check, one read of `--from` and of the chip, the diff and the summary line, the `[y/N]` question, then `PersonConfirmed::terminal_yes` and the write of the bytes shown. Exit 1 on a refusal or a `n`, with the refusal on stderr. |
| `crates/cyber/src/main.rs` | The two subcommands, and their help, which says they are for the person and ask a question. |
| `crates/cyber-core/src/chips/tests.rs` | • A new chip, then a replace, then undo twice (the second says nothing to undo).<br>• Undo of a new chip deletes it.<br>• Undo refuses after a later edit, and leaves the edit.<br>• A chip of 9 120 bytes on disk: `read_for_edit` returns it, a write under the cap replaces it, no undo record is written, and `undo_record` returns none; a chip over 64 KiB refused by `read_for_edit` and by check 6.<br>• `undo_record`'s `undoable` is false after a later edit.<br>• Exactly 9 000 bytes written; 9 001 refused with the file unchanged; empty, only whitespace and invalid UTF-8 refused.<br>• A symlink, a folder and a FIFO in the chip's place refused, the link's target untouched.<br>• No chips folder: refused, and no folder created.<br>• `Changed`: the file edited between the read and the write.<br>• Permissions: a new chip is 0600; a replaced chip keeps its mode.<br>• `chips::list` passes over the temporary file and sees nothing of `chips-undo/`.<br>• **The lock:** a second writer holding it makes the first wait, then refuse after 5 seconds; two writers never leave a cut chip.<br>• **The temporary file:** a planted symlink or file at a would-be temporary name isn't followed or reused.<br>• **Records:** an edited record whose `before` is over the cap, not UTF-8 or equal to `after` is refused, and so is one that doesn't parse; the chip is unchanged.<br>• **The proof:** a `PersonConfirmed` for another name, other bytes or `ChipUndo` is refused by `write`; the type is not `Clone` (a compile-fail test).<br>• **The log:** one line per write and undo, with sizes and hashes and no text; none for a refusal; a line with an unknown `action` or a greater `v` is skipped by the reader; `sweep` keeps 105 weeks.<br>• **Undo binding:** a record replaced between the question and the yes is refused (`record_sha256`).<br>• **Characters:** ESC, a lone CR, U+202E and U+2066 each refused by write and by undo's `before`; tab and CRLF kept; the CLI escapes a control character already on disk.<br>• **Lock:** `try_lock` gives up after 5 s; `sweep` leaves `*.lock` files; a leftover temporary chip is removed by the next write and by `sweep`.<br>• **Order:** a record exists only after the rename; a failed record write removes the old one. |
| `crates/cyber/tests/chip_write.rs` (new) | Both commands refused, with nothing written, under each agent marker in `accept.rs` and without a terminal (the test harness has none), each refusal naming the reason; `--from` a symlink refused. The `y` path needs a terminal; it is checked by hand in one, as `cyber accept`'s is, and the pull request says so. |
| `docs/is-it-safe.md` | The chips paragraph: cyber writes a chip only through these two person-only commands or the app's sheet; `chips-undo/`. |
| `docs/site/src/commands.md`, `docs/site/src/concepts.md` | The commands; in the Chips entry, how to write and undo a chip, and that an agent's own file tools can still write the folder. |
| `CHANGELOG.md` | *Added*: writing and undoing a chip. |

### Turning chips on (the maintainer's machine, not code)

1.  Merge PRs 4 to 6 and PR 7, run the eval, and merge its results.
2.  If `asked-only` missed its bar, the word and file-type fallback is designed next. This doesn't block the install.
3.  Install the build only if `cyber-delivered` passed. Record the install the way every install point is recorded (`docs/eval/installs.md`).
4.  Write the chips into `$CYBER_HOME/chips/`. Cut the instruction file down to the base, and add the chip menu from `cyber chip list`. Keep the full file beside it as `CLAUDE.full.md`: rolling back is moving it back over `CLAUDE.md`, and removing the chips folder.
5.  Run one Claude Code profile for one week.
6.  Move the other profiles, then Codex and OpenCode, only if all three hold for the week (`cyber stats chips --days 7 --json`):
    *   `over_cap` and `unreadable` are both 0;
    *   `refused_sessions` is under 10% of `sessions_total`;
    *   repeated corrections are no more than 10% above the four weeks before. Use `cyber stats repeats --weeks 5`: this week's repeats per 100 typed sessions against the mean of the four weeks before it, computed by hand from its table.
