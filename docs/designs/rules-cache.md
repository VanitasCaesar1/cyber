# Rules cache

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft
*   **Date:** 2026-12-09
*   **Parent:** [hippo 1.0](hippo-1.0.md), performance budget in `docs/plan-1.0.md`
*   **Terms:** as in [hippo 1.0's Terms](hippo-1.0.md#terms)

--------------------------------------------------------------------------------

## Overview

The start hook should answer in 20 ms (p50). On the maintainer's Mac it takes 69 ms. This design adds one private, derived file that lets a start skip reading the lesson records. It changes no record format and no command.

It replaces the "compiled start block" of plan item 8.4 (`cache/start/<scope>.txt`) as the first step: a rules-only cache is enough, because a start with an empty `lessons/` already takes 1 ms. Plan 4.2 (one ask per day) and 9.6 (facts) add their own derived entries to the same `cache/` folder later; plan-1.0's item 8.4 says so.

## The problem

A start needs the kept rules. `lessons::kept_rules` gets them through `lessons::list`, which opens and decodes every record in `$HIPPO_HOME/lessons/`. A start that serves a workspace does it twice, because `lessons::ask` lists the folder again. The maintainer's home holds 378 records and 37 of them are kept; the other 341 are rejected, declined, pending or dismissed, and a start throws them away after decoding them.

Measured on a copy of that home, with the real home and its hook log untouched:

*   Cold page cache (the usual case: a start comes more than a minute after the last file read): 55 to 90 ms. The same start with an empty `lessons/`: 1 ms.
*   Warm: about 10 ms per pass over the folder.
*   Every slow start in the maintainer's hook log came 26 seconds or more after the one before it, and every fast start came within about 70 seconds of one. That is page-cache eviction on a machine short of memory.

`hippo-bench` does not show this: it has no lessons and no hook timing.

## The cache

*   **Where.** `$HIPPO_HOME/cache/rules.json`, the home's Cache class (derived, not backed up, no sweep), next to `cache/scopes.json`. Not inside `lessons/`: writing there would change the folder's mtime. `cache/` is created on first write. A missing `lessons/` means no cache and no write.
*   **What it holds.** The result of the part of `kept_rules` and `ask` that depends only on `lessons/`:
    *   the kept rules, already filtered (not superseded, text present, scope known) and sorted: id, one-line text, machine or workspace, session count, terms, and for a workspace rule its target note path, marker and the rule's line;
    *   the offerable pending lessons, newest first, with the build-time filters applied (pending, `links.source` empty so memory and shared-inbox lessons are out, rule not empty): id, one-line rule, sessions, and, resolved from the lessons they supersede of any status, `replaces_shared: bool` and `replaces: [title...]`.

    It is JSON. It holds nothing that `lessons/` does not already hold, and `hippo forget` should delete it with the other derived stores (future work: the forget and backup designs are not written yet; stage 6 of the plan adds it to their lists).
*   **The stamp.** Cache format number, hippo version plus build id, and for `lessons/`: `dev`, `ino`, `ctime` and `mtime` (seconds and nanoseconds) and the entry count. The file also records the wall-clock time just before the stamp was taken. The cache is used only when the stamp matches a stat and a directory count now, and `lessons_mtime + 3 s < the time the stamp was taken` (the racy rule: 3 s because FAT rounds to 2 s). A save after the stamp was taken then always changes the stamp or falls inside the window, however long the build takes, so it is rebuilt.
*   **Invalidation on write.** `Lesson::save` and every delete in `lessons/` remove `cache/rules.json` after writing, so a keep, dismiss or undo never depends on a file system updating directory mtime. The stamp is a second check for hand changes that add, remove or rename a lesson file and for tools that restore files (`rsync -a`, `tar x`, restic, `home merge`).
*   **Who reads and writes.** Only hook processes (start and prompt) read through `lessons::rules_view`. `kept_rules`, the CLI and the MCP server keep today's full read and never touch the cache, so an old MCP server or a second binary cannot make caches fight. The eval reaches it only through `topic::next`, which reads and never writes. Only the start hook writes on a miss; the prompt hook, on a miss, does the full read and writes nothing, so its 30 ms p99 never pays for a rebuild it did not need to. The first start more than 3 s after a change rebuilds it. Nothing rebuilds it earlier: a cache written right after a save would fall inside the racy window and never be served.
*   **Read time.** What depends on the clock (`lessons-asked.json`, `now`) and on the workspace (does the rule's bullet still stand in its note) is decided at read time. Target notes are still read on every call, but each distinct note only once.
*   **Write.** Atomic. `write_atomic_relaxed` is limited to named callers (`util.rs`, enforced by `the_relaxed_write_has_only_its_named_callers` in `records.rs`); this design adds the cache to that list and the test, since the file is disposable. Errors are ignored. The start reads the stamp before listing, so a save in between leaves it stale and the next start rebuilds.
*   **Without it.** A hook with no usable cache does today's full `list`. The cache is never required and nothing is recovered from it.

## What does not change

*   Lesson files, their frontmatter and shape, and how they are saved (`Lesson::save` renames, which moves the folder's mtime).
*   The CLI, the start block, the ask text and the order of rules.
*   Every `HIPPO_V1` file. The cache is not one of them: it is derived, per machine, not backed up, and may be deleted at any time.
*   Redaction, the no-exec rule for packs, and `notes::apply(&Confirmed)`.

## Failure modes

*   **Stale.** A save or delete removes the file. A hand edit that renames or adds a file (most tools that restore files, `sed -i`) shows through the stamp (mtime, ctime, inode, count) after the racy window. An edit in place (VS Code, `vim` with `backupcopy=yes`, `cat >`) changes none of those: delete `cache/rules.json` after editing a lesson by hand. Stat-ing every lesson file would catch it, at a cost this design does not take.
*   **Unwritable `cache/`.** The write fails and is ignored. The hook still prints its block and exits 0 (`coverage.md`, invariant 7). Every start then does the full read, as today.
*   **Upgrade or downgrade.** The version, build id and format number are in the stamp, so a cache from another build, including a dev build, is rebuilt, not served.
*   **Torn or foreign file.** A cache that does not decode is a miss.

## Alternatives not taken

*   Moving the 341 closed records out of `lessons/` would also fix the cost, but it changes a `HIPPO_V1` layout and every reader of closed records.
*   Listing once for both `kept_rules` and `ask` halves only the warm cost.

## Tests and measurement

*   400 generated lessons, 10% kept: a start with a warm cache decodes none (counted through `Lesson::load`); a save, a delete and a version change each cause one rebuild.
*   Fixture lessons: a pending lesson that supersedes a shared kept rule (never offered, and a non-shared one shows its `replaces` text) and a memory lesson (never offered).
*   The block and the ask from the cache are byte-identical to those from `list` on the same fixture home, including a workspace rule whose bullet was removed from its note.
*   A cache whose mtime is inside the racy window is rebuilt; an unwritable `cache/` still exits 0; a stamp taken inside the window is a miss even when the cache file is old; a missing `lessons/` writes nothing; a stamp with a changed inode or ctime is a miss; a prompt-hook miss does not write.
*   Timing, on a copy of the maintainer's home with `HIPPO_HOME` pointing at it, never the real one: run `hippo hook session-start --agent claude-code` after evicting the page cache with `purge`. The logged `ms` should fall from about 60 to under 5 cold (the maintainer's home has N distinct workspace target notes, still read cold; the count is recorded with the result), and from about 13 to under 5 warm; p50 over a day's starts reaches 20 ms and p99 stays at or under 80 ms, the plan's start budget. The 1 ms empty-`lessons/` figure is to be re-measured cold.

## Not in this design

Reading the records in parallel and changing how `decode` parses are separate changes. They are not needed once the cache serves the start, and they touch readers many record types share.

## Review notes

*   Accepted: all findings except those below.
*   Rejected, fix `hippo-1.0.md:362` (hook-state kept 30 days vs 14): moot, the cache no longer lives in `hook-state/`; the claims there use 30 days on purpose. The `rules.cache` mention in the Per-machine row is reverted.
*   Rejected, "every `kept_rules` caller reads the cache" (review 2): chose the other option offered, hooks only.
*   Done in the code change: `plan-1.0.md` item 8.4. Open: the forget design's derived-store list, once that design exists.
