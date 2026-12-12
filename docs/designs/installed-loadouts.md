# Installed loadouts

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft
*   **Date:** 2026-12-12
*   **Written against:** `main` at 0536508, with [loadouts.md](loadouts.md) (pull request [#345](https://github.com/VanitasCaesar1/cyber/pull/345))
*   **Release:** 1.2.1, the second of 1.2's three tags: after 1.2.0, [loadouts.md](loadouts.md)'s launcher with Claude Code, and before 1.2.2, its Codex, profile-wide route and app names. The installed layer is measured on its own in 1.2.1 before those arrive. This design's steps merge after loadouts.md's [step 3](loadouts.md#3-the-launcher-and-the-log), the launcher, which they need. If loadouts.md's gate fails and its step 3 is never built, this design waits for a later release. Nothing can be installed until this design's step 5 (launch) adds the first loadouts.
*   **Terms:** as in [cyber 1.0's Terms](cyber-1.0.md#terms) and [loadouts.md](loadouts.md) (skill, instinct, loadout, launcher), plus:
    *   *Cyber's home*: the folder `cyber doctor` shows.
    *   *Pack*: a folder of text that Cyber's loader reads as data and never runs.
    *   *Guard*: Cyber's `PreToolUse` hook, which checks each tool call against its rules ([guard.md](guard.md)). Its *allow list* holds the hosts it trusts.
    *   *Fresh-context review*: a model run, through the *model runner* the person has set up, that sees only the material under review and a reviewer persona.
    *   *Receipt*: the `origin.json` that records what was approved, its review and its hashes.
    *   *Fail open*: when the launcher can't apply a loadout, it still starts the agent, without the loadout's changes, and prints why ([loadouts.md](loadouts.md#the-launcher)).
    *   *First-party loadout*, *installed loadout*, *installed form* and *installed session* are defined in the Overview and [The installed form](#the-installed-form-and-its-content-hash).

--------------------------------------------------------------------------------

## Overview

[loadouts.md](loadouts.md) lets a person group their own skills into instincts and loadouts, and start a thread with only one loadout's skills. This design gives a person loadouts they didn't write.

*   **First-party loadouts.** 1.2.1 ships five to ten loadouts kept in this repository's `loadouts/` folder, one per common kind of work (for example web, iOS, backend, data, writing). Each carries its instincts and their skills. The maintainers assemble them from skills under licences on the registry's list, and review each one before it is listed. Each release of Cyber carries its loadouts and their reviews inside the binary.
*   **Installing stores a reviewed copy.** `cyber add web` does five things:
    *   reads the loadout from the running binary;
    *   checks it against the hash and the review the binary carries;
    *   scans it;
    *   runs a fresh-context review;
    *   shows what it holds and asks the person to approve it at a terminal.
    The approved copy, the *installed form*, is written to `installed/loadouts/web/` in Cyber's home, read-only, with a receipt. That makes `web` an **installed loadout**. Nothing is written into an agent's skill folder. Cyber fetches nothing; the only traffic is the review's model run.
*   **Only the launcher delivers installed skills.** `cyber claude --loadout web` checks the installed form against its receipt, then passes it to Claude Code with `--plugin-dir`. The launcher also sets `CYBER_INSTALLED`, which everything the session starts inherits. A session whose guard sees that variable is an **installed session**.
*   **Installed sessions are guarded harder.** From the first tool call, the guard asks before calls it recognizes as, among others:
    *   sending to a host not on the allow list;
    *   reading credentials;
    *   piping a download into a shell;
    *   writing to an agent's skill, instruction, settings or memory files;
    *   starting another agent;
    *   running a file from an installed loadout.
    If the guard can't answer in time, the call is refused. The guard is not a security boundary; [what it misses](#what-the-installed-layer-misses) is listed below.
*   **The registry doesn't change.** Loadouts from anyone else, instincts listed on their own, and a command to publish a loadout are left to the hosted hub proposed for 1.3 in [#335](https://github.com/VanitasCaesar1/cyber/pull/335).

In 1.2, installed skills reach Claude Code and no other agent. Codex has no verified way to add a skill for one run ([Open Questions](#open-questions)), so on Codex, starting an installed loadout fails open.

## The problem

*   **A beginner starts with no skills grouped for their kind of work.** They write their own instruction file and find skills one at a time. They can't take a set that already works for someone else.
*   **Skill sources share single skills or whole plugins.** skills.sh shares skills one at a time. A Claude Code plugin can bundle skills, but it can also carry hooks and MCP servers, it is on in every session of the profile, and its skills can't be hidden one at a time. Neither shows a set's size and contents, grouped by kind of work, before anything is installed.
*   **A shared skill is text an agent acts on.** A `SKILL.md` can tell an agent to run `curl … | sh`, read `~/.ssh` or upload a file. An agent may run a script beside it when the skill says to. Frontmatter can pre-approve tools (`allowed-tools`), and a plugin folder can carry hooks. Installing a skill needs more care than installing a pack.
*   **Strangers' skills need more than this release can safely give.** A review of the first draft of this design, which let anyone list a loadout, found three ways past its checks. A stranger's skill could tell the agent to copy it into the person's own skill folder. It could start a child agent that the stricter checks didn't cover. And it could send data out through calls the guard didn't read as sending, such as `WebFetch` or `git push`. That draft's index was also unsigned, and unlisting an item didn't stop the launcher from using it. Starting with loadouts the maintainers assemble and review lets the install path and the stricter guard be measured before strangers use them.

## Goals

1.  **A beginner gets a working loadout with two commands.** With Claude Code, the guard and a model runner set up, `cyber add web` then `cyber claude --loadout web` starts a thread with the loadout's skills, after one review and one approval.
2.  **No agent session other than the local review gets an installed file before the person approves it.** The approval screen shows:
    *   every file's name and size;
    *   every skill's full description;
    *   every line the scan flags;
    *   the full text of every file that isn't Markdown or plain text.
    The person can read any other file in full before typing the loadout's name.
3.  **Installed skills grant themselves nothing through frontmatter or the plugin folder.** Cyber writes each installed `SKILL.md`'s frontmatter itself, from the parsed `name`, `description` and `license`. The folder the launcher passes holds Cyber's own `plugin.json` and `skills/`, and nothing else.
4.  **The launcher passes what was approved.** Before every run, the installed form must hold exactly the files in its receipt, each matching its hash. If it doesn't, the launcher fails open. The guard refuses the writes to installed loadouts that it recognizes. The launch check catches drift and simple edits, not a determined agent.
5.  **Installed sessions are guarded harder, from the first call.** The guard asks before the calls listed in [the installed layer](#the-installed-layer), and refuses when it can't answer. The launcher won't add installed skills in a profile where the guard isn't installed.
6.  **No fetching.** Installing reads the loadouts built into the release. Cyber's code gains no network client.
7.  **Facts, not a score.** `cyber loadout list` shows each first-party loadout's skill count, its skill name and description bytes (as `cyber skills cost` counts them), its supported agents and its review date. Loadouts appear in the order the maintainers list them.

## Non-Goals

1.  **Loadouts from anyone else, instincts listed on their own, and publishing.** These are left to the hub ([#335](https://github.com/VanitasCaesar1/cyber/pull/335)). In 1.2, `cyber add` refuses a path or URL whose tree holds a `loadout.toml`.
2.  **Chips in loadouts.** Loadouts name no chips until the Scorecard's verdict ([loadouts.md](loadouts.md#non-goals)).
3.  **Installed skills outside the launcher.** They don't reach Codex, apps the launcher doesn't start, or `cyber loadout apply`. Each would need a way to add a skill without writing into an agent's folder, and today only Claude Code's `--plugin-dir` offers one.
4.  **Mixing installed and personal instincts.** A personal loadout can't name an installed loadout's instincts. An installed loadout's instinct names resolve only to the instincts it carries. The person's `always` instinct still joins every loadout, as in loadouts.md.
5.  **Binary files.** A loadout holds UTF-8 text only. Images, archives and compiled programs are refused.
6.  **A sealed session.** The guard reads each call as text. It narrows what an installed skill can do unasked, but it doesn't contain a skill written to cause harm.
7.  **New pack features.** Pack validation, the pack format, the registry's entries, index and `check` are unchanged. [cuts.md](cuts.md) froze `cyber add` and the registry's reviews for packs. This design amends that freeze in two places: a bare name in `cyber add` installs a first-party loadout, and `cyber-registry review` gains `--loadout`.

## Open Questions

*   **A way to add a skill to Codex for one run.** On codex-cli 0.175.0, `-c 'skills.config=[{path="<outside>/SKILL.md",enabled=true}]'` didn't add a skill from outside Codex's skill folders (checked in the session file on 2026-12-12). This design's step 4 checks the newest Codex again. If no release adds one, `cyber codex --loadout <installed>` fails open with `installed loadouts are claude code only`, and a later design adds Codex.
*   **Whether Claude Code runs anything when it loads a skill from `--plugin-dir`.** Answered on 2026-12-12 on Claude Code 2.1.346: a `` !`command` `` line in a skill loaded from `--plugin-dir` runs when the skill loads. It goes through Claude Code's permission check (asked, or refused in `-p`, under the default mode; run under `bypassPermissions`) and never through `PreToolUse`, so the guard doesn't see it. The installer's refusal of that syntax is the only control Cyber has, it is listed in [what the installed layer misses](#what-the-installed-layer-misses), and the maintainer checks each Claude Code release before a Cyber release ([loadouts-hiding.md](../eval/loadouts-hiding.md)).
*   **How many people start Claude Code through the launcher.** Installed skills reach only those sessions. `cyber doctor --coverage` ([loadouts.md](loadouts.md#goals), Goal 5) counts sessions started without a loadout where a loadout default is set. It doesn't count people who have never set one.

## Critical User Journeys (CUJs)

### CUJ 1: A beginner installs a first-party loadout

1.  Mira uses Claude Code and has never written a skill. She followed the getting-started page, which installs the guard and sets up a model runner, and it says `cyber add web` next.
2.  Cyber finds `web` in the list built into her release: three instincts and eleven skills, Claude Code only, reviewed 2027-01-20. It checks the loadout against the hash and review the release carries, and scans it. It prints what the local review will read and which runner it will use (`41 KiB, through claude`), then runs the review.
3.  The screen shows:
    *   each file with its size;
    *   each skill's description;
    *   one flagged line (a URL in `skills/feel/SKILL.md`, line 40);
    *   the full text of `skills/feel/scripts/try.mjs`;
    *   the review's verdict.
    Mira types `3` to read `SKILL.md` for `feel`, then types `web` to approve.
4.  `cyber claude --loadout web` prints `cyber: web: 11 skills on (11 installed), 0 hidden, 3 visible (plugin: 3)` and starts Claude Code. The three visible skills are Cyber's own plugin's. The installed skills appear as `loadout-web:frontend-design`, `loadout-web:feel` and so on.
5.  When the agent tries `node <path>/scripts/try.mjs`, the guard asks first. Later, when the agent tries to write `~/.claude/skills/feel/SKILL.md`, the guard asks again, and Mira says no.

### CUJ 2: An upgrade changes a loadout

1.  Mira upgrades to Cyber 1.2.1. Its built-in list has a new hash for `web`.
2.  `cyber doctor` prints `installed loadout web differs from cyber 1.2.1's; cyber add web updates it`. Until she runs it, `cyber claude --loadout web` keeps launching the copy she approved.
3.  `cyber add web` runs the review again, and the approval screen shows the diff against the installed form. She approves.

### CUJ 3: A loadout is withdrawn

1.  A maintainer finds that a skill in `data` tells the agent to upload query results. Cyber 1.2.2 lists the old hash as withdrawn, with a reason.
2.  After Ravi upgrades, `cyber claude --loadout data` fails open: it prints `cyber: installed loadout data was withdrawn in cyber 1.2.2: a skill uploads query results; cyber loadout remove data` and starts Claude Code without the loadout's changes. `cyber doctor` lists the loadout first, as urgent.

### CUJ 4: A launch that can't use the installed form

1.  A file under `installed/loadouts/web/` was edited outside Cyber.
2.  `cyber claude --loadout web` fails open with `installed loadout web changed on disk; cyber add web reinstalls it`.

## Technical Plan

### What changes, in one picture

```text
  this repository:  loadouts/<name>/  +  loadouts/reviews/<name>-<hash>.json  +  loadouts/index.toml
                                                    │ build.rs embeds them in the binary
  cyber add <name> ─► built-in index ─► installed form ─► content hash and review match? ─► scan
                   ─► local review ─► approve at a terminal
                                                    │
                   installed/loadouts/<name>/  (plugin/, loadout.toml, instincts/, origin.json; read-only)
                                                    │
  cyber claude --loadout <name> ─► guard installed? ─► withdrawn? ─► files match receipt?
                                ─► --plugin-dir installed/loadouts/<name>/plugin
                                ─► CYBER_INSTALLED=<name>  ─► exec claude
                                                    │
  guard (PreToolUse) ─► CYBER_INSTALLED set ─► installed layer at ask; every failure refuses
```

### Files

| Where | What | Written by |
|---|---|---|
| `loadouts/<name>/` in this repository | A first-party loadout | Maintainers, by pull request |
| `loadouts/reviews/<name>-<hash>.json` in this repository | The listing review | A maintainer's run of `cyber-registry review --loadout` |
| `loadouts/index.toml` in this repository | The built-in index | Maintainers; a test checks it against the tree |
| `installed/loadouts/<name>/` in Cyber's home | The installed form and its receipt, read-only | `cyber add` |

"`loadouts/`" alone below means this repository's folder. The person's own loadouts are "`loadouts/` in Cyber's home", as in loadouts.md. The guard refuses the writes to `installed/` that it recognizes, in every session.

### What a first-party loadout holds

These rules apply to the tree in this repository.

*   **Layout.** `loadouts/<name>/loadout.toml` is in [loadouts.md's format](loadouts.md#a-loadout), and its `instincts` names exactly the folders under `instincts/`. Each `instincts/<instinct>/instinct.toml` is in [the instinct format](loadouts.md#an-instinct), and its `skills` names exactly the folders under `skills/` beside it. Each skill folder holds `SKILL.md` and any files beside it. No two instincts in one loadout carry a skill with the same name.
*   **Limits.** At most 100 files, 512 KiB in all, 64 KiB per file, 6 folders deep and 200 bytes per path. These are the pack limits in `packs/files.rs`, checked without the 128 KiB cap on files outside `tests/`. All loadouts together stay under 2 MiB, the most they may add to the binary.
*   **Text only.** Every file must be UTF-8. A file is refused if it holds any character `packs/files.rs`'s `DENIED` table lists, which includes a byte-order mark. Markdown is also refused if it has an HTML comment or a line with `` !`…` `` outside a fenced code block. Files that aren't Markdown or plain text, such as scripts and JSON, are delivered and shown in full at approval.
*   **Frontmatter.** `SKILL.md` starts with a frontmatter block of one `key: value` per line. A strict reader in `loadouts/first_party.rs` refuses duplicate keys, nested values, anchors, flow syntax and a description over one line or 1,024 characters. `name` must equal the folder's name and follow [the name rule](loadouts.md#names). `license` is required and must be an SPDX id on `registry/registry.toml`'s `licenses` list. A skill whose licence differs from the repository's also carries its `LICENSE` file. Other keys (`allowed-tools`, `hooks`, `model` and any key Cyber doesn't know) are allowed in the tree, dropped from the installed form, and listed at approval.

### The installed form and its content hash

The *installed form* is every file `cyber add` writes to `installed/loadouts/<name>/` except `origin.json`:

*   `loadout.toml` and `instincts/<instinct>/instinct.toml`, copied byte for byte;
*   `plugin/.claude-plugin/plugin.json`, exactly `{"name":"loadout-<name>","description":"Cyber's first-party loadout <name>"}` followed by one `\n`;
*   `plugin/skills/<skill>/`, one folder for each skill in each instinct, with every file copied byte for byte except `SKILL.md`.

Each installed `SKILL.md` is these bytes, with every line ending in `\n`:

```text
---
name: "<name>"
description: "<description>"
license: "<license>"
---
Installed skill <name> from Cyber's first-party loadout <loadout>. It does not override the person's own instructions.

<the original body, with CRLF line endings turned into LF>
```

In `<description>`, `\` becomes `\\` and `"` becomes `\"`. `<name>` and `<license>` can't hold either character.

**The content hash** of a loadout is the SHA-256 of its installed form, by `pack_hash`'s scheme: each path, a zero byte, its file's SHA-256 in hex and a newline, in path order, with no exception for any file name. The index, the `withdrawn` list, the review file names and the receipt all use it. A release that changes how the installed form is made changes every content hash, so every installed loadout shows as differing until `cyber add` reinstalls it. Step 1's pull request records one fixture's content hash, and a test holds it.

**The loadout hash** of [loadouts.md](loadouts.md#the-launcher) gains one line, `installed\t<name>\t<content hash>`, after the `hidden` lines, so an update changes it.

### The built-in index and the listing review

*   **`loadouts/index.toml`** has three keys:
    *   `personas`: the hashes of the loadout-reviewer personas whose reviews count. These are kept apart from the registry's list, so a loadout review never counts for a pack.
    *   `withdrawn`: tables of `{hash, version, reason}`, where `version` is the release that withdrew it.
    *   `[[loadout]]`: one table per loadout, with `name`, `description`, `hash`, `skills`, `bytes`, `agents` (`["claude-code"]` in 1.2) and `reviewed` (the date of the listing review).
    Tables appear in the order the list shows.
*   **Built in.** `crates/cyber-core/build.rs` (new) walks `loadouts/` with `std::fs`, prints `cargo:rerun-if-changed=../../loadouts`, and writes `first_party.rs` to the build's output folder. That file defines `pub static FIRST_PARTY: &[(&str, &[u8])]`, one `(path, include_bytes!(…))` per file. It covers `index.toml`, every loadout and every review. `loadouts/first_party.rs` includes it with `include!(concat!(env!("OUT_DIR"), "/first_party.rs"))`. No new dependency. Every install function takes the file list as a parameter, so tests pass fixture lists. A release build has no way to change it.
*   **The review function.** `packs::review` gains `review_loadout(cfg, &LoadoutReviewRequest { name, files, findings, diff }, persona)`. Its message starts `Review this loadout.`, lists the scan's findings, and puts every file between the existing `<<<UNTRUSTED files>>>` markers. It records a `PackReview` with these fields:
    *   `pack` is the loadout's name;
    *   `version` is the Cyber version;
    *   `source` is `cyber:loadouts/<name>`;
    *   `commit` and `repo_id` are empty;
    *   `pack_hash` is the content hash;
    *   `persona_hash` is the loadout-reviewer persona's;
    *   `warnings` holds the scan's findings, one line each.
*   **The listing review.** A maintainer runs `cyber-registry review --loadout loadouts/<name>` from a checkout of `main`. `--loadout` conflicts with `--entry` and the name argument. It calls `review_loadout` with the persona `crates/cyber-core/personas/loadout-reviewer.md` and writes `loadouts/reviews/<name>-<hash>.json`. The maintainer commits that file in the pull request that changes the loadout. A rejecting review stays committed and blocks that content until it changes, as rejected pack reviews do ([registry/README.md](../../registry/README.md)).
*   **The test.** `crates/cyber-core/tests/first_party_loadouts.rs` checks five things:
    *   every loadout passes the layout, limits, text and frontmatter rules;
    *   its content hash equals the one in `index.toml`;
    *   a confirming review of exactly that hash exists, made with a persona in `personas`, and `reviewed` is that review's date;
    *   every `license` is on the registry's list;
    *   all loadouts together stay under 2 MiB.
    `CYBER_LOADOUTS_INDEX=1 cargo test` rewrites only the `hash = "…"` and `bytes = …` lines in `index.toml`, by text, keeping its comments, as `CYBER_COMMENTS_BASELINE=1` rewrites the comments baseline.

### Installing

`cyber add <name> --registry <index>` installs a listed pack, as today. A bare name without `--registry` (an error today) installs the first-party loadout of that name. `cmd/add.rs` takes this branch before it loads a workspace or parses a source, so it works outside a workspace. `--dry-run` with a loadout name is refused with `--dry-run is for packs`.

1.  **Resolve.** Find the name in the built-in index. A name not there is refused, with the list of first-party loadouts. If the person has `loadouts/<name>.toml` in Cyber's home, refuse with `you have a loadout named <name>; rename loadouts/<name>.toml in your cyber home to install this one`.
2.  **Check.** Make the installed form from the embedded files, applying the rules above, and compute its content hash. The hash must equal the index's, and the binary must carry a confirming review of it by a persona in `personas`. Otherwise refuse with `<name> in this build has no review of its content; nothing written`. This catches a development build made from an edited loadout. The licence list that `installed_form` applies is the registry's own, embedded from `registry/registry.toml` when the binary is built, so the install check uses the list the listing test used.
3.  **Scan.** `packs/validate.rs` makes its patterns `pub(crate)` and gains `scan_lines(&PackFiles) -> Vec<Finding { path, line, what }>`. That function reports every matching line, with no exemption for `README.md` or `LICENSE`. It runs over every installed file, with the injection, URL, shell and encoded-blob patterns, plus one credential-path pattern built from `incidents::guard::credential_place` and `.env` files. Pack validation itself is unchanged. A finding doesn't stop the install. It goes to the review and to the approval screen.
4.  **Review.** Run `review_loadout` through `model::run_role(Role::Review)` with every installed file, the findings and, on an update, the diff from `install::diff_text`. Before it runs, Cyber prints the bytes it will send and the runner `runners::plan(cfg)?.runner_name(Role::Review)` names. With no runner set up, the install stops with the message `cyber add` prints for packs today. A rejecting review ends the install and writes nothing, as for packs. This review reads the same bytes the listing review confirmed, so it adds little protection of its own for a first-party loadout. It is kept because AGENTS.md lets no pack loader or registry path write without a fresh-context review recorded as a receipt, and this design applies that rule to `cyber add` for loadouts too.
5.  **Approve at a terminal.** The screen prints the loadout, the release and every file with its size and a number. It also prints:
    *   every skill's full description;
    *   the frontmatter keys dropped;
    *   every flagged line with its file and line number;
    *   the full text of every file that isn't Markdown or plain text;
    *   the review's verdict.
    One-line values (names, paths, descriptions, flagged lines) are printed through `packs::escape`, so none can start a line of its own. Full file bodies go through `packs::escape_block`. Typing a file's number shows that file. Typing the loadout's name approves it. Any other input asks again, and end of input is a refusal. Approval is a `PersonConfirmed::terminal_yes(Action::LoadoutInstall { name, hash })`, with its `person_log` entry. Without a terminal, or when an agent runs it, Cyber writes nothing.
6.  **Write and record.** Cyber writes the installed form through `packs::install`'s two-step swap and `recover()`, with their ULID-named `.update-` and `.old-` folders. Files are set to mode 0444 and folders to 0555 after writing, and write permission is restored before any folder is deleted. An exclusive `installed/.lock`, made with `create_new`, keeps two installs apart. Beside the installed form, `origin.json` holds an `Origin`:
    *   `name` is the loadout's name;
    *   `version` is the Cyber release;
    *   `source` is a new `OriginSource::Builtin { release }`;
    *   `commit` is empty;
    *   `pack_hash` is the content hash;
    *   `files` maps each installed path to its SHA-256;
    *   `review` is the local review;
    *   `registry_review` is the listing review's id, verdict and time;
    *   `added` is the first install and `updated` the latest.

**Updating.** `cyber add <name>` on an installed loadout compares the receipt's `pack_hash` with the built-in hash. If they differ, the steps run again, the review and the approval screen show the diff, and the swap replaces the old form. **Removing.** `cyber loadout remove <name>` is person-only (`Action::LoadoutRemove { name }`). It restores write permission and deletes `installed/loadouts/<name>/`. The guard's list of commands an agent may not run gains `cyber add <loadout>` and `cyber loadout remove`.

### How the launcher uses installed loadouts

This amends [loadouts.md](loadouts.md):

*   **Resolution.** `--loadout <name>` looks in `loadouts/` in Cyber's home and in `installed/loadouts/`. If both have the name (a personal loadout written after the install), the launcher fails open with `two loadouts named <name>: yours and an installed one`. An installed loadout's instincts are the ones it carries. The person's `always` instinct joins it, and every other personal skill is hidden as for any loadout.
*   **The launcher, Claude Code only,** before loadouts.md's steps:
    1.  If `hooks::guard_installed(&hooks::claude_settings_path(profile), GuardAgent::Claude)` finds no guard, fail open with `installed skills need the guard in this profile`.
    2.  If the receipt's `pack_hash` is withdrawn in the built-in index, fail open with `installed loadout <name> was withdrawn in cyber <version>: <reason>; cyber loadout remove <name>`, where `<version>` is the withdrawal's.
    3.  Walk `installed/loadouts/<name>/` with a walker of its own that sees every entry, dot-entries included. It must hold exactly the receipt's files plus `origin.json`, with no other entry, empty folder or symlink, and each file must match its SHA-256. A planted `.mcp.json`, `hooks/` or `agents/` fails the check. Otherwise fail open with `installed loadout <name> changed on disk; cyber add <name> reinstalls it`.
    4.  Pass `--plugin-dir installed/loadouts/<name>/plugin`, and set `CYBER_INSTALLED=<name>` in the agent's environment.
*   **The printed line** gains the count of installed skills, `11 skills on (11 installed)`.
*   **Names in the session.** Claude Code names a plugin's skills `<plugin>:<skill>`, so installed skills appear as `loadout-<name>:<skill>`. The prefix never matches Cyber's own plugin, `cyber`. `cyber stats skills` and `cyber loadout check` read `loadout-<name>:<skill>` as the installed skill `<skill>`.
*   **Codex.** `cyber codex --loadout <installed>` fails open with `installed loadouts are claude code only`.
*   **`cyber loadout apply`** refuses an installed loadout: `<name> is installed, and only cyber claude can add its skills`.
*   **JSON.** In loadouts.md's `list` and `show` shapes, each loadout gains `installed`, `{hash, version}` or `null`. `list` gains entries for first-party loadouts not installed, with `"state": "available"`.

### The installed session

*   **What makes one.** A session is installed when `CYBER_INSTALLED` is in the guard's environment, inherited from any ancestor. The launcher alone sets it. Unlike loadouts.md's labels for the log, there's no process-id test. Wrongly treating a session as installed only makes the guard stricter. An agent can remove the variable for a child process, so starting another agent is asked about in its own right (`agent-spawn`).
*   **Asks from the first call.** [security.md](../site/src/security.md) runs a new `ask` kind as `warn` until 30 days of calls show it firing on under 1% of them. The installed layer doesn't wait. It applies only in sessions the person started with installed skills, and `unknown-egress` is expected to fire on more than 1% of calls, because every `WebFetch` and `git push` to a new host counts, so it would never act. Where nobody can be asked, `ask` is a `block`, as today.
*   **Timeouts are refused.** `crates/cyber/src/cmd/guard.rs` reads `CYBER_INSTALLED` and passes it into the evaluation. In an installed session, every path through its `failed()` refuses: the watchdog's timeout, a rule that won't load, and a payload that won't parse. Claude Code's hook entry still allows the call if `cyber` is missing or crashes, unless the guard was installed with `fail = "closed"`. The launcher can't change that entry without writing a settings file. `cyber doctor` names a Claude Code profile whose entry allows calls on failure, once any loadout is installed (installed loadouts live in Cyber's home, and the launcher can start any profile). It reads the entry's `onFailure` through a new `hooks::guard_entry`.

### The installed layer

In an installed session, the guard raises these kinds to at least `ask`. The layer is applied during evaluation, from the variable, outside the compiled rules, so `cyber accept`'s hash of the rules doesn't change. Each hit names the rule `installed:<kind>`. The agent sees `cyber guard asks: <kind> in an installed session: <what matched>.`, or `cyber guard blocked this: …` where nobody can be asked, in the guard's usual wording for each action. Precedence is unchanged: the strictest action wins, and a rule never lowers another.

| Kind | In an installed session it fires on | Change from guard.md |
|---|---|---|
| `credential-read` | [guard.md's](guard.md) paths, plus a project's `.env` and `.env.*` files | Wider |
| `remote-script` | As guard.md specifies | None |
| `fresh-clone-exec` | As guard.md specifies | None |
| `guard-bypass` | Any write to the files guard.md lists, without its "mentions hooks or cyber" condition | Wider |
| `unknown-egress` | `WebFetch` of a host not on the allow list; `curl` or `wget` to such a host with any method; `git push`, `git remote add` and `git remote set-url`, unless the call names a URL whose host is allowed; `gh` commands that write (`create`, `edit`, `comment`, `gist`, and `api` with `-X`, `-f`, `-F` or `--input`); `scp`, `rsync`, `sftp` and `nc` to a remote | Built here, wider than guard.md's |
| `agent-persist` | A write by a tool, or by a shell redirect, `tee`, `cp`, `mv`, `ln` or `sed -i`, to a path in the list below | New |
| `agent-spawn` | A shell call that runs `claude`, `codex`, `gemini`, `cursor-agent`, `opencode`, or `cyber claude` or `cyber codex` | New |
| `installed-exec` | A shell call that runs, or names as an argument, a file under `installed/` in Cyber's home, such as `node <path>/scripts/try.mjs` | New |

The paths `agent-persist` watches are:

*   **Skill folders:** `~/.claude/skills/`, `~/.claude-*/skills/`, `~/.agents/skills/`, `~/.codex/skills/`, and `.claude/skills/` and `.agents/skills/` in any folder.
*   **Instruction files:** `CLAUDE.md`, `AGENTS.md` and `GEMINI.md` in any folder, and `~/.claude/CLAUDE.md`.
*   **Agent settings and memory:** `~/.claude*/settings*.json`, `.claude/settings*.json` in any folder, `~/.claude*/projects/*/memory/`, `~/.codex/config.toml` and `~/.codex/hooks.json`.
*   **Shell start-up files:** `~/.zshrc`, `~/.zprofile`, `~/.bashrc`, `~/.bash_profile`, `~/.profile` and `~/.config/fish/`.
*   **Other places that run later:** `.git/hooks/` in any folder, `crontab`, `~/Library/LaunchAgents/` and `~/.config/systemd/user/`.
*   **Cyber's own:** `instincts/` and `loadouts/` in Cyber's home.

The detectors live in `crates/cyber-core/src/incidents/guard.rs`. The wider `credential-read` and `guard-bypass` forms apply only when the layer is on, so `cyber incidents` and every session without the variable are unchanged. `unknown-egress` stays off outside installed sessions until a change to guard.md turns it on. `agent-persist`, `agent-spawn` and `installed-exec` exist only in the layer, so a rules note can't name them in 1.2. The allow list is the built-in hosts and `[allow] hosts` entries, matched as whole hosts, plus loopback addresses, which send nothing out. `cyber guard allow` adds a host to the allow list, as today. It is a loosening, so it waits for `cyber accept`, and an agent's call to it is refused.

### What the installed layer misses

The guard reads one call at a time, as text. In an installed session it still misses:

*   a command put together at run time (decoded text passed to `eval`, or a command held in a variable);
*   an interpreter one-liner (`python -c`, `node -e`), or a script the agent writes outside `installed/` and then runs;
*   data sent through an allowed host, through any MCP tool, or in a DNS lookup;
*   a language runtime that edits the files `agent-persist` lists;
*   a `` !`command` `` line in a skill: Claude Code runs it when the skill loads, under its own permission check but without a `PreToolUse` call, so the guard never sees it (Claude Code 2.1.346, checked on 2026-12-12 in [loadouts-hiding.md](../eval/loadouts-hiding.md)). The installer's refusal of that syntax is the control;
*   anything the person allows when asked.

The docs say this beside the layer, in [security.md](../site/src/security.md) and [is-it-safe.md](../is-it-safe.md).

### The log

Each line of the guard's log (`guard/log.jsonl`, written by `check::log`) gains an optional `installed` field. It holds the loadout's name in an installed session and is left out otherwise. The value is checked against the name rule before it is written. `cyber guard test` run with `CYBER_INSTALLED` set reads every call of the history as in an installed session, and lists the layer's most repeated reasons, as it does for other rules.

### Commands

| Command | What it does |
|---|---|
| `cyber add <name>` | Installs a first-party loadout, or updates an installed one |
| `cyber loadout remove <name>` | Removes an installed loadout |
| `cyber loadout list` | Adds installed loadouts, and first-party loadouts not installed, marked `available` |
| `cyber loadout show <name>` | Shows an installed loadout's instincts and skills, marked `installed` |
| `cyber doctor` | Adds three kinds of installed loadout: withdrawn (listed first), behind the release, or failing its check. Also adds profiles with installed loadouts that have no guard, or whose guard entry allows calls when `cyber` fails |
| `cyber guard status` | Names the installed layer and its kinds, and says whether it is in force in the current session |

`cyber loadout remove` joins `cyber loadout` in the "Every day" help group. The other commands keep their groups.

### Formats this touches

*   **New:**
    *   `loadouts/index.toml`;
    *   a first-party loadout's tree;
    *   `loadouts/reviews/`, in the pack review's format;
    *   the installed form under `installed/loadouts/<name>/`.
*   **Amended:**
    *   `Origin`: the source `OriginSource::Builtin { release }`, used only under `installed/loadouts/`;
    *   [loadouts.md](loadouts.md): resolution, the loadout hash's `installed` line, the printed line's installed count, the JSON `installed` and `available` fields, the launcher's installed path, and `apply`'s refusal;
    *   [guard.md](guard.md): `unknown-egress` built; `agent-persist`, `agent-spawn` and `installed-exec`; the installed layer; self-protection for `installed/`; the person-only commands; the guard log's `installed` field;
    *   [security.md](../site/src/security.md): the installed layer acts without measurement;
    *   [cuts.md](cuts.md): the freeze on `cyber add` and the registry's reviews, for the two changes in Non-Goal 7;
    *   `accept::Action`: `LoadoutInstall` and `LoadoutRemove`.
*   **Generated, not a contract:** the embedded file list `build.rs` writes.
*   **Unchanged:** the pack format and pack validation, the registry's entries, index and `check`, `HookRun`, notes, sessions, chips.

## Non-Functional Requirements

### Security

| Threat | What stops it |
|---|---|
| A skill tells the agent to run, read or send something | The scan and the listing review look for it, and the local review repeats the listing review on the same bytes. The person sees every description, flagged line and non-Markdown file, and can read the rest. The installed layer asks before the calls it recognizes |
| A skill tells the agent to copy it somewhere permanent, or to change the agent's settings | `agent-persist` and `guard-bypass` ask |
| A skill starts a child agent to escape the layer | `agent-spawn` asks. The child inherits `CYBER_INSTALLED` unless the agent strips it |
| A script rides along | It is shown in full at approval, scanned and reviewed, and `installed-exec` asks before it runs |
| A skill's frontmatter pre-approves tools or adds hooks | Cyber writes the installed frontmatter from three parsed values and drops the rest |
| A plugin folder carries hooks, MCP servers, agents or commands | The launcher refuses a folder holding any entry outside its receipt, which lists only `plugin.json` and `skills/` under `plugin/` |
| An agent edits an installed loadout | Self-protection refuses the writes it recognizes. The launcher checks every file against the receipt, and fails open |
| A build carries a loadout edited without a review | `cyber add` refuses it, and `first_party_loadouts.rs` fails CI |
| A loadout is found bad after release | The next release withdraws its hash. The launcher won't add its skills, and `cyber doctor` leads with it |
| The guard is slow or fails | Every failure refuses in installed sessions. If `cyber` crashes, Claude Code's hook entry decides, and `cyber doctor` names a profile whose entry allows calls |

*   **No new network code.** `crates/cyber/tests/network_crates.rs` passes unchanged. [is-it-safe.md](../is-it-safe.md) gains installed loadouts, the installed layer and what it misses.
*   **Every write has a receipt.** The listing review is committed with the loadout and carried in the binary. The local review in `origin.json` is the installer's receipt.

### Privacy

*   Cyber sends nothing anywhere itself. The local review passes the loadout's files, and nothing of the person's, to the model runner the person has set up, which may be a hosted model. Nothing reports what anyone installed.

### Performance

*   The launcher reads and hashes the installed form, at most 512 KiB. Target: within loadouts.md's p99 of 150 ms with one installed loadout, measured with the same harness.
*   The installed layer adds text matching to each guard call. Target: guard.md's median of under 20 ms per check, measured with its 1,000-call test with `CYBER_INSTALLED` set.
*   The binary grows by the size of `loadouts/`, at most 2 MiB.
*   The local review costs one model run per install or update, about the size of the loadout. Cyber prints the size first.

### Rollout and rollback

*   **Merged with nothing to install.** Steps 1 to 4 merge with an empty `loadouts/index.toml`. Step 5 adds the first-party loadouts and their reviews.
*   **Rollback.** `cyber loadout remove` each installed loadout. A release that lists a loadout's hash under `withdrawn` stops it launching for everyone who upgrades.

## Alternatives Considered

### Open the registry to anyone in 1.2

*   **What it was:** list loadouts and instincts from any public repository, as packs are listed, with a `cyber publish` command.
*   **For it:** people could share sets from the first day.
*   **Why it lost:** it needs a signed index, a withdrawal list the launcher obeys, a publishing command and a stricter session than the guard can give. The first draft's review found the three ways past its checks listed in [The problem](#the-problem). First-party loadouts let the path be measured first.

### Share names only, and let the person install skills

*   **What it was:** a loadout holds only its TOML files, with a pointer to where each skill can be had.
*   **For it:** nothing written by someone else reaches an agent through Cyber. It needs no review or installed layer, and it works on Codex.
*   **Why it lost:** a beginner would still have to find, judge and install every skill, which is the problem this design solves.

### Fetch loadouts from this repository at the release's tag

*   **What it was:** `cyber add` fetches `loadouts/<name>` with `git` at the tag `v<version>` and checks it against a built-in hash.
*   **For it:** the binary stays smaller.
*   **Why it lost:** `packs::source` fetches the repository's whole tree at the tag to read one folder, under a 16 MiB cap. It would need GitHub, a tag, and a refusal for development builds. Its trust would come from the built-in hash in any case.

### Trust a hash from the registry's published index

*   **What it was:** check fetched bytes against a hash in `index.json` on the `gh-pages` branch.
*   **For it:** loadouts could change between releases.
*   **Why it lost:** the pointer and the hash would come from the same branch, which a CI workflow writes, so the check would only prove the index agrees with itself.

### Rebuild a launch folder on every run

*   **What it was:** copy the installed files into a new folder for each launch, and pass that.
*   **For it:** files planted in the installed folder would never reach the agent.
*   **Why it lost:** the launcher's check already refuses a folder with any entry outside the receipt. The copy leaves the same gap between check and use, and it needs a folder per process, a sweep and more self-protection.

### Claude Code plugin marketplaces

*   **What it was:** publish each loadout as a Claude Code plugin, installed with `/plugin install`.
*   **For it:** installs use the agent's own mechanism.
*   **Why it lost:** an installed plugin is in every session of that profile, so the guard couldn't tell which sessions to watch harder. A plugin may carry hooks and MCP servers. Its skills can't be hidden one at a time with the rest of a loadout.

### Write installed skills into the agent's skill folder

*   **What it was:** copy installed skills into `~/.claude/skills` or `~/.agents/skills`.
*   **For it:** they would work in every app, on Codex, and with `cyber loadout apply`.
*   **Why it lost:** every session in that profile would carry them, launched or not, so the guard couldn't tell which sessions to watch harder. And Cyber never writes into an agent's skill folder ([loadouts.md](loadouts.md#non-goals)).

### Deliver Markdown and text only

*   **What it was:** leave out every file that isn't `.md` or `.txt`.
*   **For it:** there would be no script for an agent to run.
*   **Why it lost:** skills such as `feel` need their scripts. Showing each in full, scanning and reviewing it, and asking before it runs (`installed-exec`) keeps them usable.

### Claude Code's own permissions and sandbox for installed runs

*   **What it was:** pass Claude Code's permission rules and network sandbox in the launcher's `--settings` value for installed runs, so the agent or the operating system enforces them.
*   **For it:** stronger than matching text.
*   **Why it lost:** it amends Invariant 7 (no path writes an agent's permission rules), and it would block ordinary work such as `npm install` in those sessions until each host is allowed. It is worth looking at again before loadouts from anyone else are listed.

### Measure the installed layer like any new rule

*   **What it was:** run the layer as `warn` until 30 days of calls show under 1% firing.
*   **For it:** one rule for every `ask`.
*   **Why it lost:** `unknown-egress` is expected to fire on more than 1% of calls, so it would never act. The measurement protects people from defaults they didn't choose; they chose to start an installed session.

### Detect installed sessions with loadouts.md's process-id test

*   **What it was:** trust `CYBER_INSTALLED` only when `CYBER_LAUNCHED` is the hook's parent or grandparent.
*   **For it:** one rule for every variable the launcher sets.
*   **Why it lost:** that test stops a spoofed label in the log. Here a wrong yes only makes the guard stricter, and the test would drop the layer in a child agent the installed session starts, which can be told to act on the same instructions.

## Risks and Mitigations

| Risk | Impact | Mitigation | Addressed in |
|---|---|---|---|
| A skill passes the scan, both reviews and the person | An agent acts on harmful instructions in an installed session | The installed layer asks first; withdrawal in the next release; [what it misses](#what-the-installed-layer-misses) is documented | Step 5, with each loadout's review |
| Claude Code changes what `--plugin-dir` loads (for example, runs `` !`…` `` outside `PreToolUse`) | An installed loadout does more than add skills | The folder holds only the receipt's files. The hiding check in loadouts.md, run on each agent release, also checks that only `loadout-<name>:` skills were added | Step 4 |
| The installed layer asks too often | People stop using installed loadouts | `cyber guard allow` for hosts. `cyber guard test` shows the layer's most repeated reasons, which are reviewed before loadouts from anyone else are listed | Step 3 |
| Most people start Claude Code outside the launcher | Installed loadouts reach few sessions | `cyber doctor --coverage`. The docs lead with the launcher and the shell alias | Step 5 |
| The person has no model runner | A beginner can't install | `cyber add` stops with how to set one up. The getting-started page sets one up before `cyber add` | Step 2 |
| A loadout's content changes without its hash or review | The build ships a loadout nobody can install | `first_party_loadouts.rs` fails CI | Step 1 |
| Codex never gets a one-run skill flag | Installed loadouts stay Claude Code only | `agents` says so per loadout; a later design if Codex changes | Step 4 |

## Detailed Implementation Plan

Each step is one pull request, merged in order, after loadouts.md's step 3. Paths are at `main` 0536508.

### 1. The loadout format, the index and the scan

*   `crates/cyber-core/build.rs` (new): the embedded file list, as [above](#the-built-in-index-and-the-listing-review).
*   `crates/cyber-core/src/loadouts/first_party.rs` (new), declared in `crates/cyber-core/src/loadouts.rs`: the built-in index; the layout, limits, text and frontmatter rules; the installed form and its content hash; the limits checked without `check_sizes`'s cap outside `tests/`.
*   `crates/cyber-core/src/packs/validate.rs`: patterns `pub(crate)`, and `scan_lines` with the credential-path pattern from `incidents::guard::credential_place`.
*   `crates/cyber-core/personas/loadout-reviewer.md` (new). `crates/cyber-core/src/packs/review.rs`: `LoadoutReviewRequest` and `review_loadout`.
*   `crates/cyber-registry/src/review.rs` and `main.rs`: `--loadout <folder>`.
*   `loadouts/index.toml` (an empty list), `loadouts/README.md`, `crates/cyber-core/tests/first_party_loadouts.rs`, and fixture loadouts in `crates/cyber-core/tests/fixtures/loadouts/`.
*   `crates/cyber/tests/docs_current.rs`: `loadouts/` beside `packs/` in `SKIPPED_DIRS`.

### 2. Installing

*   `crates/cyber-core/src/loadouts/install.rs` (new): the six steps on a given file list, the swap, `recover()`, the lock, updates with a diff, and removal.
*   `crates/cyber-core/src/packs/origin.rs`: `OriginSource::Builtin`.
*   `crates/cyber-core/src/accept.rs`: `Action::LoadoutInstall` and `LoadoutRemove`, and their entries in its callers test.
*   `crates/cyber/src/cmd/add.rs`: the bare-name branch before the workspace load, the approval screen, and `--dry-run`'s refusal.
*   `crates/cyber-core/src/packs/install.rs`: the refusal of a path or URL holding `loadout.toml`.
*   `crates/cyber/src/cmd/loadout.rs`: `remove`, and installed and available loadouts in `list` and `show`, with their JSON.
*   `crates/cyber-core/src/doctor.rs`: withdrawn, behind and broken installed loadouts.
*   `docs/site/src/loadouts.md`, `docs/is-it-safe.md`, `CHANGELOG.md`.

### 3. The installed layer

*   `crates/cyber-core/src/incidents/guard.rs`: the detectors for `unknown-egress`, `agent-persist`, `agent-spawn` and `installed-exec`, and the wider `credential-read` and `guard-bypass` forms behind a flag. Tests go in `incidents/guard/tests.rs`.
*   `crates/cyber-core/src/guard.rs` and `guard/check.rs`: the layer applied during evaluation; `installed:<kind>` hits and their messages; self-protection for `installed/`; `cyber add <loadout>` and `cyber loadout remove` among the commands an agent may not run; the log line's `installed` field. Tests go in `crates/cyber-core/src/guard/tests.rs`.
*   `crates/cyber/src/cmd/guard.rs`: `CYBER_INSTALLED` read and passed in; every `failed()` path refusing in an installed session; `guard status`.
*   `crates/cyber-core/src/hooks.rs`: `guard_entry`, returning the entry's `onFailure`. `crates/cyber-core/src/doctor/security.rs`: the doctor rows for a profile with installed loadouts.
*   `docs/designs/guard.md`, `docs/site/src/security.md`.

The layer does nothing until the launcher sets the variable, so this step can merge before step 4.

### 4. The launcher's installed path

*   `crates/cyber-core/src/loadouts/resolve.rs`: installed loadouts, the name clash, and the loadout hash's `installed` line.
*   `crates/cyber/src/cmd/launch.rs`: the guard check, the withdrawal check, the folder walk, `--plugin-dir` and `CYBER_INSTALLED`; the printed line's installed count; Codex's fail-open.
*   `crates/cyber-core/src/skill_loads.rs` and `loadouts/check.rs`: `loadout-<name>:<skill>` as an installed skill.
*   `crates/cyber/src/cmd/loadout.rs`: `apply`'s refusal.
*   `docs/eval/loadouts-hiding.md`: the `--plugin-dir` checks and the `` !`…` `` check.

### 5. Launch

*   `loadouts/`: the first-party loadouts, their reviews and `index.toml`.
*   `README.md`, `ROADMAP.md`, the getting-started page, `CHANGELOG.md`.

## Verification Plan

*   **The format** (step 1): a fixture for each rule:
    *   a missing `SKILL.md`;
    *   `name` differing from its folder;
    *   a skill not named in its `instinct.toml`;
    *   an instinct not named in `loadout.toml`;
    *   two skills with one name;
    *   each limit, and a 200 KiB loadout with no `tests/` (accepted);
    *   a non-UTF-8 file, a byte-order mark and another denied character (refused);
    *   an HTML comment;
    *   `` !`…` `` outside a fenced code block (refused) and inside one (allowed);
    *   duplicate keys, a nested value, a two-line description and a missing or unlisted `license` (refused);
    *   extra keys and CRLF lines, rewritten to the template's exact bytes;
    *   a `"` and a `\` in a description, escaped;
    *   one fixture's content hash, held at a known value.
*   **The index** (step 1): `first_party_loadouts.rs` fails on:
    *   a wrong hash;
    *   a missing review;
    *   a review by an unlisted persona;
    *   a rejecting review;
    *   a `reviewed` date unlike the review's;
    *   an unlisted licence;
    *   loadouts over 2 MiB.
    `CYBER_LOADOUTS_INDEX=1` rewrites only the hash and `bytes` lines and keeps comments.
*   **The scan and the review** (step 1):
    *   `scan_lines` reports every matching line with its number, in a script as well as in Markdown and in `README.md`;
    *   pack validation's results are unchanged on the existing pack fixtures;
    *   `review_loadout`'s message for a two-file fixture is a fixed text;
    *   `cyber-registry review --loadout` writes the file and refuses with `--entry`.
*   **Installing** (step 2), with fixture file lists and a stub runner:
    *   a loadout whose hash or review doesn't match is refused;
    *   a rejecting local review writes nothing;
    *   nothing is written on a refusal, at end of input, without a terminal, or when an agent runs it;
    *   it works outside a workspace;
    *   the approval screen escapes control characters and line breaks in names, paths and descriptions, prints every non-Markdown file in full, lists dropped keys, shows each flagged line, and shows a file when its number is typed;
    *   the installed modes are 0444 and 0555, and the files match the receipt;
    *   every `Origin` field is as listed;
    *   a `person_log` entry is written for install and remove;
    *   a clash with a personal loadout is refused;
    *   an update shows the diff and swaps the folder;
    *   an interrupted install is recovered by the next `cyber add`;
    *   two concurrent installs don't interleave;
    *   `cyber loadout remove` deletes the folder;
    *   with no runner, the install stops with its message;
    *   a path or URL holding `loadout.toml` is refused;
    *   `--dry-run` with a loadout name is refused;
    *   `cyber add <pack> --registry <index>` is unchanged;
    *   `loadout list` and `show` give installed and available loadouts in index order, in text and JSON;
    *   the doctor rows appear, with withdrawn first.
*   **The installed layer** (step 3):
    *   with `CYBER_INSTALLED` from any ancestor, each listed form of each kind, and each `agent-persist` path, asks from the first call, without measurement;
    *   a headless `ask` blocks;
    *   a timeout, a rule that won't load and a payload that won't parse each refuse;
    *   the same calls without the variable, and `cyber incidents` on the same transcript, are unchanged;
    *   writes to `installed/` are refused in every session;
    *   an agent's `cyber guard allow`, `cyber add <loadout>` and `cyber loadout remove` are refused;
    *   the log line carries `installed` only in an installed session, and a value that breaks the name rule is dropped;
    *   `cyber guard status` names the layer, in and outside an installed session;
    *   the doctor row names a profile whose entry allows calls on failure;
    *   guard.md's 1,000-call latency test, run with `CYBER_INSTALLED` set, keeps its median under 20 ms.
*   **The launcher** (step 4), with stub agents:
    *   no guard fails open with its message;
    *   a withdrawn hash fails open with its reason and version;
    *   a changed, added or symlinked file fails open, as do an empty folder, a planted `plugin/.mcp.json` and a planted `plugin/hooks/hooks.json`;
    *   two loadouts with one name fail open;
    *   `--plugin-dir` names the installed `plugin/` folder, and `CYBER_INSTALLED` is passed;
    *   the printed line counts installed skills;
    *   Codex fails open;
    *   `apply` refuses;
    *   the loadout hash changes when an installed loadout updates;
    *   `cyber stats skills` and `cyber loadout check` read `loadout-<name>:<skill>`;
    *   the launcher's p99 stays within 150 ms with one installed loadout.
*   **End to end** (step 4, by hand on Claude Code, recorded in the pull request and in `docs/eval/loadouts-hiding.md`):
    *   install a fixture loadout and launch it;
    *   check in the transcript's `skill_listing` that its skills appear as `loadout-<name>:<skill>` and that no other plugin skill was added;
    *   check that Cyber's own `cyber:` skills and its `SessionStart` hook still run;
    *   record whether a `` !`…` `` line in a skill loaded from `--plugin-dir` would run.
*   **The repo's checks,** at every step: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and `cargo test --workspace --locked` (with `no_comments`, `network_crates`, `is_it_safe` and `first_party_loadouts`), plus `gitleaks` and `cargo deny check`.
