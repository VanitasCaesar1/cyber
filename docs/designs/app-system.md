# Cyber.app's interface system

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft, reviewed in fresh context (scope, comprehension, design, structure, style, readiness and code accuracy), waiting for the founder
*   **Date:** 2026-12-10
*   **Written against:** `558ee092` (main, 10 December 2026).
*   **Amends:** [app-console.md](app-console.md)'s "The look", "Components" and the map, [desktop.md](desktop.md) in the sections [What changes and what stays](#what-changes-and-what-stays) lists, [chips.md](chips.md) (one new command, `cyber chip on`), and [CONTRIBUTING.md](../../CONTRIBUTING.md)'s "The app's interface". [What changes and what stays](#what-changes-and-what-stays) lists every change.

--------------------------------------------------------------------------------

## Overview

Cyber.app has a defined look: greys, uppercase mono labels, square shapes, colour only on state. What it lacks is one set of rules that every screen follows. Each screen was built against its own section of desktop.md and app-console.md, so the audit found screens that differ on how a button, a row, an empty space or an error looks and behaves.

This document writes those rules once:
1.  [colour roles](#1-colour-roles);
2.  [type](#2-type) and a [spacing scale](#3-space);
3.  [shape](#4-shape-and-corners), including how the window's corners are treated;
4.  [the button hierarchy](#5-buttons-and-controls);
5.  [the states a view can be in](#6-states);
6.  [the error system](#7-the-error-system);
7.  [toasts](#8-toasts);
8.  [rows and tables](#9-rows-and-tables);
9.  [icons](#10-icons);
10. [focus and keys](#11-focus-and-keys);
11. [copy](#12-copy).

It names the few components that implement the rules. It adds a test that fails when a screen breaks a rule a machine can check, with a list of known violations that may only shrink. Every screen is then rebuilt against it, one pull request per screen.

### Terms

Cyber is a command-line engine (`cyber`, built on the `cyber-core` library) that gives coding agents a memory. Cyber.app is its macOS window. The terms this document uses:

*   **Session:** one run of a coding agent (Claude Code, Codex and others) in a folder. An agent's **hook** tells Cyber when a session starts, and hands it what Cyber has learned.
*   **Got its memory / a miss:** a session that received Cyber's context through the hook, or one that should have and didn't. **Coverage** is the share that got it.
*   **Scope:** where a session ran. Cyber resolves it from the disk when it reads the session: `repository-remote` (a git repository with a remote), `repository-path` (a git repository without one) or `folder` (no repository).
*   **The nightly run** (`cyber dream`): reads the day's sessions and proposes **rules**. A rule **waits** until the person KEEPs it (it is written into a **note**, a Markdown file) or DISMISSes it. The code calls rules "lessons"; they are the same thing. A rule's **evidence** names the sessions it came from.
*   **Chip:** a named block of instructions that a new session can start with. The **Loadout** is the screen where chips are made. A **default chip** is the one a folder's new sessions get, from the `chip_defaults` config ([chips.md](chips.md)).
*   **Skill:** an agent's own skill file. **Instincts** is the Settings pane that lists what every session gets: instructions, chips and skills.
*   **The home:** Cyber's data folder (`$CYBER_HOME`), holding the config, the index and the notes.
*   **The engine:** the `cyber-core` library when the app calls it in its own process; the `cyber` binary when the app runs it as a child process.
*   **The person gate (`Person`):** the app's record, made once at start, of whether a person is at it. It is false when an agent started the app (an agent's marker is in its environment) or when it runs without a window. Every write and every run requires it, so an agent that drives the app can read but never change anything ([desktop.md](desktop.md), "Person-only actions").
*   **The founder:** the project's owner, whose reviews of the app on 10 December 2026 started this design. **The audit:** a review of every screen against published guidelines that day ([The Problem](#the-problem)). **A sheet:** a modal card over the dimmed window (`Modal`).
*   **Rune:** the UI toolkit the app is drawn with. `rune-headless` and `rune_kit` are its parts for toasts, dialogs and rendering without a window.
*   **A scene:** a named state of a screen (`lib.rs`) that the headless renderer draws to an image. A scene reads the home `CYBER_HOME` names; `app/scripts/render.sh` points it at scratch homes or the demo home, never the person's. Tests and reviews use scenes.

### Home today

The map of repositories fills the window's body. Over it float:
*   **the left column** (top left): the **detail card** of the selected repository, shown only while a block is selected, over the **status card**, which says whether Cyber is learning and delivering;
*   **the coverage panel** (top right): the share of sessions that got their memory, as a bar;
*   **the zoom buttons**;
*   **the tab strip** (bottom): NEEDS YOU, THIS WEEK, START BLOCK and HOOKS. NEEDS YOU holds the **need cards**, one per thing that wants the person.

Above the body is the **top bar**: the section tabs, the **hooks reading** (whether every agent's hook is installed and working) and the **next step** (the one setup action that matters most, such as SET UP HOOKS). On the left is the **rail**: Search, the bell, and the sections.

On the map, each repository is a **block**: a column whose height says how many sessions ran there, standing on the **ground** grid. Its **marker** is the point on top of it; its **plate** is the name label beside the marker; a **ring** around the marker carries its state. The **leader line** joins the selected block's marker to its detail card. Today the ground also has decorative **streets**.

## The Problem

An audit of every screen and state, in both themes, against Apple's macOS guidelines, Nielsen's heuristics, WCAG, the project's own interface rules and the founder's written standards for empty states, native behaviour and interface copy (shared across the founder's apps, not in this repository), found 54 problems, 17 of them high (the audit was run on 10 December 2026 and is not in the repository). They come from missing rules, not from single mistakes.

*   **There is no error system.** A config error, an index error and a failed nightly run all become "Cyber hit a problem" with `cyber doctor` as the fix, even when doctor can't fix it (a model usage limit). The upstream message is shown word for word. Six other errors are loose red lines of text, which breaks the app's own rule that state colour never goes on text.
*   **Buttons don't do what they say.**
    *   Every fix button reads COPY COMMAND, even though the data holds the real verb ("Review", "Repair", "Run now").
    *   Two switches copy a command instead of switching.
    *   A skill switch opens a sheet about `skillOverrides` and a settings file path.
    *   One copied command does not exist (`cyber doctor --json`).
*   **There is no state component.** Seven empty states are built by hand:
    *   the Loadout's preview chips look real and pressable;
    *   Home shows three empty messages at once;
    *   one Settings pane uses four empty patterns side by side.

    Loading skeletons don't match the loaded layout, so the section tabs move by up to 83 points when data arrives. Nothing shows that a read or a long job is running, or how fresh the data is.
*   **There is no button hierarchy.** One flag (`primary`) is all there is, plus ad-hoc icon buttons. Button words use the same type as panel titles, tabs and pills, so a control looks like a label. Three primary buttons can share a screen.
*   **There are no row or table patterns.** Settings uses four different row shapes. Sizes show as raw bytes ("23 433 B"). Every row carries its own button, and the buttons don't line up from row to row.
*   **There is no spacing scale.** The code uses 14 different gaps and 9 different horizontal paddings.
*   **Shape fights the window.**
    *   The top bar and rail draw corner brackets 4 points inside the window's edge, right where macOS rounds the window's corners.
    *   Home alone draws about 20 bracket strokes, so brackets no longer mark anything as separate.
*   **Colour roles are unwritten.**
    *   A green dot marks a valid chip name.
    *   A black dot stands for a state.
    *   A warn dot sits on a chip that fits.
    *   One chip carries two different dots.
    *   An ok dot repeats on every healthy row.
*   **The map has no job.** It encodes one number per folder (sessions, flattened by a square root) and one yes or no (any miss). The detail card shows both more precisely. Many "repositories" are scratch folders (`report.rs::repository_of` names a scope by its folder when it has no remote). You can't drag anything. A click only refreshes the detail card.

The founder's review kept the visual direction and asked for one set of rules, followed everywhere.

**Where each high finding is fixed.** The audit's 17 high findings, in short, so this document can be checked against them. Numbers are the audit's own; the audit is not published, so this table is its public record.

| # | Finding | Fixed in |
|---|---|---|
| 1 | Brackets collide with the window's rounded corners | [Shape](#4-shape-and-corners) |
| 3 | The section tabs move by up to 83 points as the top bar's reading changes | [What changes](#what-changes-and-what-stays): tabs centred on the window |
| 4 | Three agent counts disagree: agents in the top bar, profiles in Settings, agents learning in coverage | [Copy](#12-copy): a count names its unit |
| 11 | A usage limit reads "Cyber hit a problem", with the raw message and doctor as the fix | [The error system](#7-the-error-system), CUJ 1 |
| 12 | Every fix button says COPY COMMAND | [Buttons and controls](#5-buttons-and-controls) |
| 13 | Need cards show only a title, not what or where | [Screen by screen](#15-screen-by-screen): Home |
| 14 | AUTO-KEEP looks like a switch but copies a command | [What changes](#what-changes-and-what-stays): hidden until automatic keeping ships; every switch that stays switches ([Buttons and controls](#5-buttons-and-controls)) |
| 20 | Panels cover the map's plates | [The map](#13-the-map-triage-by-place): plates avoid the panels |
| 30 | Search rows repeat one title, with raw snippets | [Screen by screen](#15-screen-by-screen): Search |
| 34 | A chip's state marks contradict each other | [Colour roles](#1-colour-roles): one mark per item |
| 39 | The chip save sheet: mixed-case title, raw diff, NOT NOW | [Person-only writes](#person-only-writes) |
| 40 | The over-cap save, which can't be undone, looks like any save | [Screen by screen](#15-screen-by-screen): Loadout |
| 44 | The Loadout's preview chips look real | [States](#6-states): previews tilted, muted and faded |
| 45 | Settings that can't be changed, or that copy a command | [Screen by screen](#15-screen-by-screen): Settings |
| 49 | One Settings pane holds six things over three screens | [Screen by screen](#15-screen-by-screen): Instincts |
| 53 | The skill switch's sheet: raw keys and paths, the knob moves late | [Person-only writes](#person-only-writes) |
| 54 | Four empty patterns on one pane | [States](#6-states): one `StateBlock` per space |

## Goals

*   **One written system.** Every rule a screen needs is in this document. Where a screen differs, the screen is wrong, or this document changes first.
*   **Components that carry the rules**, so a screen can't break them by accident:
    *   `Button`, in four tiers;
    *   `StateBlock` (`ui::state::block`), for empty, error and not-allowed states;
    *   `Notice`;
    *   `Toast`;
    *   `SettingsRow`;
    *   `TableRow`;
    *   the sheet (`Modal`, with one Primary slot);
    *   the spacing tokens.
*   **An error system.** Every error has:
    *   a typed code;
    *   a level (field, action, section, health, blocking);
    *   a plain sentence that says what happened and what it means;
    *   one action that fixes it or tries again;
    *   the raw detail, behind DETAILS only.
*   **Buttons that act.** A button names its result and does it. COPY is a Quiet action inside DETAILS, for people who want the command. A switch switches.
*   **States everywhere.** Every view that loads has the five states of `Loadable` ([States](#6-states)): loading, ready, empty, failed and stale. Controls have their own running and done states ([Buttons and controls](#5-buttons-and-controls)). Skeletons match the loaded geometry, so nothing moves when data lands.
*   **A check that enforces the machine-checkable rules,** as `cargo test`, with a debt list that only shrinks:
    *   banned copy;
    *   COPY COMMAND as a label;
    *   state colour on text;
    *   colour literals outside `tokens.rs`;
    *   empty and error scenes that don't draw a `StateBlock`;
    *   spacing literals outside the scale.
*   **The map earns its place.** See [Decisions](#decisions).
*   **Every high finding of the audit fixed,** as traced in [The Problem](#the-problem).
*   **Every screen rebuilt to the system before 1.0 is published:** Home, Search, Loadout, and each Settings pane.

## Non-Goals

*   **A new visual direction.** The console look stays: greys, uppercase mono labels, square controls, colour only as a mark.
*   **Building Memory.** Its tab stays hidden until Memory is built.
*   **A Settings window separate from the main window, and a full menu bar.** The audit raises both (HIG). They are 1.x work and are listed under Future Improvements.
*   **Changing a record format or the security model.** No file on disk changes shape, and desktop.md's person-only actions stand.
*   **New engine features.** The engine changes in scope are the ones the screens need ([PR 2](#pr-2-the-engine-changes-the-app-needs-corerepository-kind)). On the read side: the coverage report says which scopes are git repositories (a new `repository` key in `cyber doctor --coverage --json`, which readers that don't know it ignore); one shared function classifies a nightly-run failure, and doctor words a usage limit as a warning; doctor's lateness rule becomes a public function, unchanged. `doctor::run_for` lets the app run the checks with the `cyber` binary it found. On the write side: `lessons::restore` with `cyber lessons restore`, so a dismissal can be undone (a dismissed rule goes straight back to waiting, without waiting for `REOPEN_AFTER` more sessions); `chips::turn_on` with `cyber chip on`, so the app can turn chips on behind the person sheet; and `settings::apply` refuses a file changed since it was planned.
*   **Setting default chips from the app, and automatic keeping.** desktop.md puts both in 1.x, and this document keeps them there. The panel shows a repository's default chip; changing it stays in the terminal ([Future Improvements](#future-improvements)).

## What changes and what stays

**Stays as app-console.md sets it:** the frame, Home's arrangement and the map's geometry (except where [The map](#13-the-map-triage-by-place) changes them); the colour tokens and their contrast; motion (the 80 ms fill, the 120 ms leader line, the 180 ms zoom); the bracket geometry (10-point strokes, 1.5 points thick, 4 points outside); one-point hairlines; a zero radius on kit controls; the shadows; the focus ring; accessible names in sentence case; and "↗" after a button that opens something outside the app.

**Changes from app-console.md:**
*   One dot-matrix numeral per screen, not two.
*   The sans `LABEL` (11.5 points, 600) is retired; `TITLE` is the one uppercase mono style, and `ROW`, `FIELD` and `STAT` are added ([Type](#2-type)).
*   `space::GAP` (14) and `MARGIN` are retired for the scale in [Space](#3-space), in PR 7.
*   Brackets leave the top bar, the rail, the inline panels, and the status and coverage cards.
*   The scrim goes from 60% to 78%.
*   Read again moves from the rail to the top bar's READ time.
*   Memory's tab is hidden until Memory is built.
*   The section tabs are centred on the window, not on the space beside the rail, so they no longer move when the rail changes.
*   The chip glyph is retired for a letter in a square ([Icons](#10-icons)).
*   Under Reduce Motion, the spinner and toasts cross-fade instead of appearing at once.
*   Toasts move from the bottom right to the bottom centre.
*   The rail's buttons go from 48 to 32 points square.
*   The map: real repositories only, linear heights, no streets, and the repository panel ([The map](#13-the-map-triage-by-place)).

**Changes to desktop.md:**
*   **"What 1.0 ships":** the AUTO-KEEP switch, which copies a command today, is hidden until automatic keeping ships, as desktop.md's 1.0 table already says.
*   **"States":** search's empty result becomes a `NoResults` block instead of "Nothing found".
*   **"Long jobs" and "What the app reads and writes":** the checks run in the app's process through `doctor::run_for`, not as a child. One runner spawns the engine; in 1.0 that is `cyber dream`, `cyber schedule install` after the nightly run's time changes, and Terminal for `cyber init`. The other long jobs join it when they ship.
*   **"The engine the app uses":** the lookup tries the home's `bin-path` first and `~/.cargo/bin` last, around desktop.md's `~/.local/bin` and Homebrew.
*   **The Loadout's first use:** a `FirstUse` block with TURN ON CHIPS replaces the faint sockets. Turning chips on is person-only, as chips.md has it, so it takes the person sheet and a new engine function, `chips::turn_on`, with `cyber chip on` as its CLI caller.
*   **"Telling chips apart":** the drawn chip glyph is retired.
*   **The 1.0 timeline:** the tag waits for this document's seven pull requests and an empty debt file, rather than desktop.md's two days.
*   **"Person-only actions"** gains turning chips on, which chips.md already leaves to the person. Its sheet gets this document's look ([Person-only writes](#person-only-writes)).
*   **"App preferences":** appearance is stored in the app's macOS preferences domain through `NSUserDefaults`, so no `prefs.rs` file write is needed. Open at login registers the app with `SMAppService`.

## Decisions

The founder answered the open questions on 10 December 2026, asking for the fullest version of each. This document applies the answers as:

*   **The map does triage by place, and shows what Cyber learned in each place.** Three directions were considered: A, the map as the place to act on what needs the person, repository by repository; B, the map as a picture of what Cyber learned and where; C, removing the map for a list. The founder took A, with B's idea brought into the panel's LEARNED HERE. A measurement made during the review (in [The map](#13-the-map-triage-by-place)) showed that today's rules rarely name the place they came from, so 1.0 builds the part of A the data supports: real repositories, misses on the map, and a panel per repository. Rule counts on the plates, lines between places, and setting a default chip by dragging wait for the data and the engine change they need ([Future Improvements](#future-improvements)).
*   **Corners.** Controls stay square. The window's corners belong to macOS, so nothing is drawn in them: no brackets on the top bar or the rail.
*   **Type.** Uppercase Geist Mono is for things you scan for: section tabs, panel and group titles, button words, pills and table headers. Everything you read is in sentence-case Geist: row labels, sentences, states and errors.

## Critical User Journeys (CUJs)

### CUJ 1: The nightly run hit a usage limit

*   **Given:** the nightly run is scheduled for 02:00. Last night's run stopped at Claude's 5-hour usage limit, which reset at 05:00.
*   **When:** the person opens the app at 09:00.
*   **Then:**
    *   The status card's dot is warn, not bad: nothing is broken, and the next run recovers without the person.
    *   It reads "Last night's run stopped at Claude's usage limit". The next line reads "The limit has reset. Cyber runs it again at 02:00 tonight."
    *   The card has one action, RUN NOW. It stays enabled. A dead button is never shown.
    *   Had the person opened the app before 05:00, the line would read "The limit resets at 05:00. Cyber runs it again at 02:00 tonight.", and RUN NOW's tooltip would say a run before 05:00 may stop the same way. If the next scheduled run falls before the reset, the line says so: "Tonight's 02:00 run may stop the same way."
    *   DETAILS shows the model's own message.
    *   SHOW CHECKS stays a quiet action, for the full list.

### CUJ 2: A repository misses its memory

*   **Given:** two of the last 14 days' sessions in `acme/api` started without their memory, because the hook failed.
*   **When:** the person looks at Home.
*   **Then:**
    *   The `acme/api` block has a bad ring; the key line says what the ring means.
    *   The person selects the block, and the panel's NEEDS YOU HERE lists the two sessions: when each ran, the agent, and the reason in plain words ("The hook timed out"), with CHECK HOOKS.
    *   Below them are the rules waiting whose evidence names a session here, each with KEEP and DISMISS. KEEP and DISMISS act at once, and each toast offers UNDO.
    *   LEARNED HERE lists the rules kept from this repository's sessions, each with the note it went into.
    *   DEFAULT CHIP shows the chip new sessions here start with, or "None".

### CUJ 3: Rules wait

*   **Given:** 79 rules are waiting.
*   **When:** the person opens NEEDS YOU in the tab strip.
*   **Then:**
    *   The need card reads "79 rules wait for you" with REVIEW RULES, which opens the Rules waiting sheet, newest first.
    *   Each row has the rule's title and text, where it came from (a repository, or "from Claude Code's memory"), and KEEP and DISMISS.
    *   KEEP of a rule that goes into a note says so in the toast ("Added to your Auth note"), with UNDO, which takes it out of the note and puts it back to waiting.
    *   DISMISS removes the row; its toast's UNDO puts it back.

### CUJ 4: The first open

*   **Given:** a new home with no sessions.
*   **When:** the app opens.
*   **Then:**
    *   Home shows one empty state on the map: a muted preview of three blocks, the headline "Your repositories appear here", the sentence "Each block is a repository your agents work in.", and one action, which is the top bar's next step (for example SET UP HOOKS).
    *   The coverage panel and the tab strip keep their frames, with their own one-line empties.
    *   There is no second headline.

### CUJ 5: A Settings change

*   **Given:** General's "Open at login" is off.
*   **When:** the person presses the switch.
*   **Then:**
    *   The knob moves at once, and the switch shows running until the login item is registered.
    *   If it fails, the knob goes back and the row says, in one sentence, why, with TRY AGAIN.
    *   No command is copied, and no sheet opens.

### CUJ 6: A skill switch

*   **Given:** Claude Code's `design` skill is on.
*   **When:** the person presses its switch in Instincts.
*   **Then:**
    *   A skill's switch is person-only, so the person sheet opens: "TURN OFF design FOR CLAUDE CODE" (the skill keeps its own case), one sentence ("New Claude Code sessions won't load it."), the settings file behind DETAILS, and TURN OFF and CANCEL. Return presses CANCEL.
    *   The knob stays on until TURN OFF is pressed, then moves.
    *   The toast offers UNDO, which opens the undo's own sheet.

## Technical Plan (Architecture)

The rules below are the system. Each names the component that applies it. A screen draws only with these components and the tokens.

### 1. Colour roles

The tokens in `tokens.rs` stay as app-console.md set them. This adds what each colour may be used for:

| Role | Tokens | Where it may appear | Where it may not |
|---|---|---|---|
| Ground and surfaces | canvas, frame, well, raised | Backgrounds, by depth: canvas < frame < raised; well is inset | None |
| Ink | text, muted, faint | Text: text for content, muted for secondary lines, faint for hints and timestamps beside muted text | Faint as the only difference between two items |
| The person and the primary | bright, bright ink | The primary button, the person's marks (kept-rule nodes, the selected block's outline, the leader line), hero numerals, counts on the bell and on plates | Decoration |
| State | ok, warn, bad | One 6-point dot or a 1.5-point ring per item, beside or around the thing it is about | Text, fills, edges of controls, validation, healthy rows |
| Neutral state | faint dot | Off, unknown or not measured | None |

The state rules:
*   **State is shown by exception.** A healthy row has no dot. A list where everything is fine shows no marks, and the section's title may say "All 8 installed".
*   **One mark per item.** When two states apply, the worse one shows, and the words name both.
*   **Never colour alone.** The words beside a mark name the state.
*   **The meanings:**
    *   **ok:** confirmed working, shown only where its absence would be news, such as the top bar's hooks reading.
    *   **warn:** needs attention soon, but nothing is lost: over a budget, a run deferred, a check that warns.
    *   **bad:** something is lost or broken now: a missed session, a failed write, a chip that delivers to nobody.
*   **Validation** is in the text colour, with no mark. A valid value shows nothing at all.

### 2. Type

| Style | Font | Size and weight | Case | Used for |
|---|---|---|---|---|
| `PILL` | Geist Mono | 10, 500, tracked 6% | Upper | Pills and badges |
| `TITLE` | Geist Mono | 11, 500, tracked 6% | Upper | Section tabs, panel, group and sheet titles, button words, table headers, units |
| `READING` | Geist Mono | 11, 500, tabular | As written | A number beside a `TITLE`, as on a meter's row |
| `BODY` | Geist | 13, 400 | Sentence | Sentences, secondary lines |
| `ROW` | Geist | 13, 500 | Sentence | Row labels, list items, the names in tables |
| `NUMBER` | Geist | 13, 500, tabular | As written | Numbers and sizes in rows and tables |
| `LEAD` | Geist | 15, 500 | Sentence | Card and state headlines |
| `FIELD` | Geist | 18, 400 | As typed | The search field |
| `ITEM` | Geist | 20, 600 | As written | The name heading a chip or a repository panel |
| `STAT` | Geist Mono | 22, 500, tabular | As written | Numbers on cards and the coverage bar |
| `MONO` | Geist Mono | 12, 400 | As written | Paths, commands, ids, raw detail |
| Dot matrix | Drawn | Drawn | n/a | At most one hero number per screen (Home's coverage), and only where it is at least 24 points tall. In the compact layout, where it would be smaller, the number is `STAT` |

*   The sans `LABEL` (Geist 11.5, 600 on main; 11 in the parts branch) is retired. Its uses become `TITLE` (a sheet's title) or `ROW`.
*   Every number that changes in place uses tabular digits.
*   Names from the person's files keep their case everywhere, as before.

### 3. Space

One scale, held as `tokens::space`:

| Token | Value | Use |
|---|---|---|
| `XS` | 4 | Inside a control: a glyph to its word |
| `S` | 8 | Between related items: a row's label and its secondary line, between buttons |
| `M` | 12 | Between rows in a list without dividers; padding inside compact controls |
| `L` | 16 | Panel padding; between groups inside a panel |
| `XL` | 24 | Between sections of a page |
| `PAGE` | 20 | The page margin and the floating cards' distance from the edges (app-console's MARGIN). It sits outside the steps above |

*   **Row heights:**
    *   compact 32: a table row with one line;
    *   regular 44: a settings row with one line;
    *   tall 60: a row with a secondary line.
*   **Controls:**
    *   regular 32 tall, horizontal padding 12;
    *   compact 24 tall, horizontal padding 8;
    *   icon buttons 32 square.
*   **The trailing column.** In a group of rows, every trailing control is right-aligned in one column, and controls of one kind share one width, the widest label's.
*   Any other literal spacing is a check failure. The exceptions are drawings, such as the map's cells and the mark, which keep their own geometry.

### 4. Shape and corners

*   **Square** for every control, panel, field and pill. This is unchanged.
*   **The window's corners belong to macOS.** No bracket or corner mark is drawn within 16 points of a window corner, measured along each edge. The top bar and the rail lose their brackets and keep their hairline separators.
*   **Brackets mark the one thing that floats in front.** That is the open sheet or the search dialog, or, on Home while a block is selected, the repository panel the leader line points to. With no block selected, nothing on Home has brackets. Inline panels, the status and coverage cards, the tab strip and toasts have hairlines only.
*   **The cut corner** stays on the bottom tabs. Their outline follows the cut, as fixed in pull request #269.
*   **Shadows** go only under floating cards and sheets. The scrim is the canvas at 78%.

### 5. Buttons and controls

`ui::button::button(t, key, label, Tier)` (the tokens, the element's stable key for tests and focus, the words and the tier) replaces `console::button`'s `primary: bool`. A screen can't pass `Tier::Primary`: that tier is private to `ui`, and a screen sets its one primary through `ui::button::screen_primary` and a sheet through `Modal::primary` ([The check](#14-the-check)). The tiers:

| Tier | Look | Rule |
|---|---|---|
| `Primary` | Bright fill, bright ink | At most one per view (the screen, or a sheet while it is open). It is the Return default in a sheet, except the person sheet. |
| `Secondary` | Outline in the strong edge token (`edge_strong`) | Other actions in a card or sheet |
| `Quiet` | No edge; muted words with an underline on hover; the text colour when pressed | Row actions, COPY, DETAILS, CANCEL in a row, "N MORE" links |
| `Destructive` | `edge_strong` outline with a 6-point bad dot before the words | An action that can't be undone. It is never Primary, and it always confirms once in place |

The rules for every tier:
*   **The label** is a verb and an object, at most three words, in `TITLE` style: RUN CHECKS, TURN ON CHIPS, KEEP, WRITE RULE. COPY COMMAND, OK, YES and NOT NOW are banned. A shortcut goes in the tooltip, never the label.
*   **The states:**
    *   **hover:** raised fill (muted, on Primary);
    *   **press:** the edge turns the text colour within 80 ms;
    *   **disabled:** faint words, an outline in the plain edge token (`edge`), no hover, and a tooltip that says why;
    *   **running:** the label is replaced by RUNNING and a 3-tick spinner, and the button is disabled;
    *   **done:** the label returns. The result shows where the action said it would.
*   **Sizes:** regular, and compact (inside rows).
*   **Placement.** In a sheet's footer and a card's action line, the Primary sits rightmost, then Secondary, then Quiet; Destructive sits apart on the left. In a row, actions sit in the trailing column.
*   **Icon buttons** (`ui::button::icon_button`) are used only on the rail and for the map's zoom. Each has a tooltip with its name and key, and an accessible name.
*   **A switch changes the setting at once,** unless the change is person-only.
    *   The knob moves on press.
    *   The write runs off the UI thread.
    *   On failure the knob goes back and the row shows one sentence, with TRY AGAIN.
    *   The only sheet a switch opens is the person sheet, for a change that is person-only. The knob stays where it was until the person confirms.
*   **Every action does the thing on the person's press,** behind the person gate ([Terms](#terms)):
    *   **Short writes run in the app's process,** through the cyber-core functions the CLI calls. That is desktop.md's rule, and it is unchanged: `chips::write`, `chips::undo`, `skills::set` and `skills::undo`, `lessons::keep_rule`, `lessons::dismiss`, `lessons::undo` and `lessons::restore`, `hooks::install` (SET UP HOOKS, as desktop.md's table has it), and config writes through `settings::plan` and `settings::apply`. Each config write plans from the file's bytes, and applying refuses when the file changed since, so a CLI write in between is never lost; the app then plans again.
    *   **The checks run in the app's process too,** off the UI thread: `doctor::run_for(cfg, ws, cyber)` returns typed rows, so nothing parses doctor's text. It is `doctor::run` with the `cyber` binary the runner found passed in, because in the app's process the current executable is the app, and the scheduled job's binary check would otherwise report a false mismatch.
    *   **The nightly run is a child process** of the `cyber` binary, through one runner. The runner finds `cyber` from the home's `bin-path`, then `~/.local/bin`, then Homebrew's `bin`, then `~/.cargo/bin`, never from `PATH`. The nightly run holds no lock of its own today, so the app refuses only a second start of its own run ("Already running"); a scheduled run starting at the same moment is not detected, and a lock for the nightly run is a Future Improvement. It is never killed for time. Quitting the app leaves it running, and the app reads its report when it next opens.
    *   **The schedule** is reinstalled by the runner after a write to the nightly run's time lands: `cyber schedule install`, with fixed arguments, so the launchd job moves with the setting.
    *   **A command that needs a terminal** (`cyber init`) is opened in Terminal by the runner, through `osascript`. macOS asks the person once to let Cyber control Terminal. If they refuse, a failure toast says Cyber couldn't open Terminal, with TRY AGAIN, and its DETAILS holds the command with COPY.
    *   **What a run leaves:** the runner keeps a run's exit code and the last 4 KB of its standard error, which become the failure's DETAILS. Standard output is discarded. When a run ends, the app reads the home again, so the status card speaks from the run's report, not from the process.
    *   **The runner is the app's only place that starts a process.** `app/clippy.toml` bans `std::process::Command::new` everywhere else in the app, as it already bans file writes. The engine functions the app calls start their own few programs (`git`, `launchctl`, `plutil`, `claude --version` and the login shell), as listed in [Risks and Mitigations](#risks-and-mitigations).
    *   **COPY is a Quiet action inside DETAILS,** never the only action.
#### Person-only writes

desktop.md's "Person-only actions" stands as written. This document changes only how its sheet looks.
*   **Which writes, in 1.0:** turning chips on; saving a chip and undoing a save; a skill's switch and its undo. Turning automatic keeping on and setting a default chip are person-only too, and take this sheet when they reach the app.
*   **What they take:** the person sheet. Its confirm button names the action (TURN ON CHIPS, SAVE CHIP, TURN OFF, UNDO SAVE) and is not the Return default. Only its handler builds `PersonConfirmed::sheet(action, agent, headless)`, after the click, bound to what the sheet showed. A confirm that can't be undone (a save over the cap) is Destructive and sits apart on the left (`Modal::person_only` takes the confirm's tier).
*   **What the sheet shows:** a `TITLE` title naming the action and its target, one sentence on what changes, the change itself where there is one (a chip's diff with added and removed lines marked, from the old text to the new), and CANCEL. Paths, setting keys and commands are behind DETAILS.
*   **After it:** a toast says what changed, with UNDO when an undo exists. UNDO opens the undo's own person sheet, because an undo is a write too; the toast that says it was undone comes only after that sheet's confirm lands.
*   **Turning chips on** (`chips::turn_on`) creates `$CYBER_HOME/chips/`. Its sheet reads "TURN ON CHIPS" and "New sessions can start with a chip you make here, and agents can ask for one by name." It has no undo in the app; turning chips off is removing or renaming the folder, as chips.md's rollback says.
*   **Everything else** is one press: a rule's keep, dismiss and undo, the schedule, appearance and launch at login.


### 6. States

Every view that loads is a `Loadable<T>`:

```text
Loadable<T> = Loading { since } | Ready(T) | Empty(EmptyKind) | Failed(AppError) | Stale(T, AppError)
```

One generic `ui::state::view` decides which state shows for every screen. A screen supplies its skeleton, its empty block and its ready view, and never decides which of them to draw.

**Where the states live.** `State.data: Option<HomeData>` (`lib.rs`) becomes `State.data: Loadable<HomeData>`, and one read still fills every screen. Inside `HomeData`, each screen's part is a `Result<T, AppError>` (the coverage, the lessons, the loadout, the settings, the instincts), so one unreadable part fails only its own screen or panel as `Error(Section)`, while an unreadable home, config or index fails the whole read as `Blocking`. A read again while data is shown makes it `Stale` until the read lands. Search keeps its own `Loadable<Results>`, since it reads per query. PR 3 makes this change.

*   **Loading.** After 200 ms, show a skeleton with the loaded view's geometry: the same frames, the top bar's reading as a skeleton of its loaded width, and no tab movement. Before 200 ms, show nothing new.
*   **Ready.** The view.
*   **Empty.** One `StateBlock`.
*   **Failed.** One `StateBlock` of the error kind.
*   **Stale.** The last good data, with a `Notice` at the top of the view, of the error's level.
*   **`Notice`** (`ui::state::notice(t, tone, sentence, action)`) is one line across the top of the view it is about, under its title: a dot of the tone, one sentence, and at most one Quiet action (TRY AGAIN, DETAILS). It has hairlines above and below, no fill and no brackets. It stays until its cause clears, and it can't be dismissed, because the view is still not current.
*   **Running** is a property of a control, not of a view.
*   **Freshness.**
    *   The top bar shows when the data was last read, "READ 21:04", after the hooks reading. It is a Quiet button, underlined on hover like every Quiet button, so it doesn't pass for a pill.
    *   Pressing it reads again. That is the ⌘R affordance and replaces the rail's refresh button.
    *   While a read runs it shows READING.

`ui::state::block(kind, picture, headline, sentence, action, size)` is the one component for empty, error and not-allowed states. This document calls it `StateBlock`.

*   **Kinds**, after the founder's empty-states standard (a written rule shared across the founder's apps, not in this repository):
    *   `FirstUse`: nothing has happened yet ("Your repositories appear here");
    *   `Cleared`: the person has dealt with everything ("Nothing waits here");
    *   `NoResults`: a search or filter matched nothing;
    *   `Waiting`: something is on its way from someone else, such as the first nightly run;
    *   `NotAllowed`: the person gate refuses the action, as in an agent-started app;
    *   `NotHereYet`: the feature is not built, such as Memory;
    *   `Error(Level)`: the error system's states.
*   **Pictures** (`Preview`) are muted previews built from the app's own pieces, tilted 4°, at 40% ink, behind a fade, so they can't be mistaken for real content:
    *   `Blocks`: three map blocks;
    *   `Chips`: three chip sockets;
    *   `Rows(n)`: settings or table rows;
    *   `Results`: search rows;
    *   `Sheet`.
*   **Copy:**
    *   The headline has 2 to 5 words and invites or states a plain fact. "Nothing yet", "No data", "No results found", "Oops" and "Looks like" are banned.
    *   At most one sentence follows.
    *   There is at most one action, and it does the job right there.
*   **Sizes:**
    *   `Full`: centred in the space it owns;
    *   `Compact`: one line, with a 24-point picture glyph, the headline and a quiet action, for a section inside a page.
*   **One empty state per space.** When a whole screen is empty, its panels show their frames and a compact line, and only the main space shows a full block.

### 7. The error system

Every error the app shows is an `AppError`: a code and the raw detail, shown only behind DETAILS. One presentation table maps each code to its level, tone, headline, sentence and action, and is tested case by case.

**Classified once, in the engine.** A nightly-run failure is classified by a cyber-core function beside the dream report, `dream::report::classify(error, at, offset)`: a usage limit (with its reset time when the message gives one) or another failure. `cyber doctor` and the app both call it, so they say the same thing. Lateness is a different question, answered from the time of the last run and whether a schedule is installed, not from an error. It stays doctor's existing rule (`LATE_HOURS` 26, `FAILED_HOURS` 50), made public as `doctor::lateness(last_success, now, scheduled)`, which answers on time, late (a night missed by a little, warn), missed (a whole night missed, bad) or overdue (no schedule and over 36 hours, warn), and the app calls that, not a new threshold.

**When several apply.** The read collects every code that holds, and the presentation takes the list in this order:
1.  **Blocking,** which replaces the body: `AppTooOld`, then `ConfigUnreadable`, then `IndexUnreadable`.
2.  **Health,** on the status card: `HooksMissing`, `NightlyMissed`, `NightlyFailed`, `NightlyUsageLimit`, `HookFailing`, then `NightlyLate`.

The status card shows the first Health code, and its sentence names the second when there is one ("The hook also failed 3 times today."). The presentation is `ui::error::present(codes, now, next_run)`: `now` decides whether a reset has passed, and `next_run` (the schedule's next time, or none) whether tonight's run comes before the reset.

**When it was classified.** A nightly failure is classified at the report file's modified time, as `doctor`'s `last report` check does, so a reset time without a date is anchored to the night of the run.

**A reset time** comes from the model's message, anchored to when the report was written, in the machine's zone. It is kept as a full time (`resets: Option<OffsetDateTime>`), so a weekly limit names its date, and the sentence says it ("The limit resets on Friday at 09:00."). With no time in the message, the sentence says the limit resets later and RUN NOW's tooltip says a run may stop the same way. The app maps; it never parses a model's message itself.

**Levels:**

| Level | When | Where | Component |
|---|---|---|---|
| Field | A value the person typed is refused | Under the field | `ui::state::field_error`: one sentence in the text colour, no mark |
| Action | The person's own press failed | Where the press was: the control goes back to its state before the press, and one sentence with TRY AGAIN sits beside it. A toast only when that place is gone, such as a closed sheet or a background run | The control's `ui::state::field_error` line, or `Toast::failure`: sentence, TRY AGAIN, DETAILS |
| Section | A panel or screen can't read its data | In that panel's place | `StateBlock` of `Error(Section)`; with data still on screen, `Stale` and a `Notice` |
| Health | Cyber itself is not learning or not delivering | Home's status card; the top bar's reading for hooks | The status card: dot, headline, sentence, one action, DETAILS, SHOW CHECKS |
| Blocking | The app can't work at all: the home is missing, the config or the index is unreadable | The whole body, with the top bar kept | `StateBlock` of `Error(Blocking)`, Full |

**Anatomy:**
*   **The headline** says what happened, in the person's terms: "Last night's run stopped at Claude's usage limit", not "dream failed: error: usage limit".
*   **The sentence** says what it means and what happens next: "The limit has reset. Cyber runs it again at 02:00 tonight."
*   **The action** fixes it, retries it, or runs the next step. SHOW CHECKS and DETAILS are Quiet.
*   **One Primary on Home.** The worst state owns it: a Blocking error, then the status card's Health action, then the top bar's next step. No other action on the screen is Primary. In CUJ 4 the empty state's action is the next step, so the top bar hides its own next-step button while the empty state shows.
*   **DETAILS** opens the raw `detail` in `MONO`, with a Quiet COPY.
*   **The tone:** bad when something is lost or broken; warn when it is deferred or recoverable without the person.

**Codes.** The first set covers every error the app shows today (the audit's list):

| Code | Classified from | Level | Tone | Action |
|---|---|---|---|---|
| `NightlyUsageLimit { resets }` | The engine's classification: a usage limit, with the reset time when the message gives one | Health | warn | RUN NOW, always enabled; the tooltip gives the reset time |
| `NightlyFailed` | Any other dream error | Health | bad | RUN AGAIN |
| `NightlyLate { overdue }` | `doctor::lateness`: late (over `LATE_HOURS`, 26) or overdue (no schedule and over `UNSCHEDULED_HOURS`, 36). The sentence names which | Health | warn | RUN NOW |
| `NightlyMissed` | `doctor::lateness`: missed | Health | bad | RUN NOW |
| `ConfigUnreadable` | `config.toml` doesn't parse | Blocking | bad | OPEN CONFIG (in the editor) |
| `IndexUnreadable` | The index can't be opened | Blocking | bad | SHOW CHECKS (the checks say which file and why) |
| `AppTooOld { by }` | The home's `format.json` was written by a newer Cyber than the engine inside the app (today's check in `data.rs`). Nothing is read, so nothing is shown wrong | Blocking | bad | UPDATE THE APP ↗ (opens the install page) |
| `CoverageUnreadable` | The coverage report can't be built | Section | bad | TRY AGAIN, in the map's place |
| `HooksMissing { agents }` | No agent has the hook | Health | bad | SET UP HOOKS |
| `HookFailing { count, hook }` | At least one `Error` outcome in the hook log's last 24 hours, counted per hook event (today's rule in `data.rs`) | Health | warn | CHECK HOOKS (runs the coverage checks and shows which hook fails and why) |
| `CliNotFound` | The runner can't find `cyber` | Action | bad | INSTALL CYBER (opens the install page) |
| `CommandFailed { args, code }` | A run exits non-zero; DETAILS holds the exit code and the end of its standard error | Action | bad | TRY AGAIN |
| `WriteFailed` | A chip, config or setting write fails | Action | bad | TRY AGAIN |
| `SearchFailed` | Search can't read the index | Section | bad | TRY AGAIN |

A `cyber` binary older than the app is not detected in 1.0: the app runs its own engine in its process, and an old binary shows up as a failed nightly run whose DETAILS say why. Checking the binary's version is a Future Improvement.

Red text goes away. Every place that colours text bad today (the audit found six, among them the chip-name check, the Loadout's save error and the search error) becomes a field error, a toast or a `Notice`.

### 8. Toasts

`ui::toast` is the look only. The queue is `ToastStack`, from Rune's headless parts, which already shows at most three, keeps failures until dismissed (`ToastTimer::Forever`), pauses on hover and announces through a live region. The Loadout's hand-rolled toasts move onto it.

*   **What earns a toast:**
    *   a background action finishing;
    *   a reversible action (with UNDO for 8 seconds; otherwise 4);
    *   an action's failure whose place is gone, such as a closed sheet or a background run (it stays until dismissed).
*   **What never does:** validation, and errors for a section, which stay in place.
*   **Placement.** Bottom centre of the body, above Home's tab strip, never over the controls it refers to.
*   **Undo is per item,** as desktop.md has it. The toast offers the newest; the item keeps its own UNDO after the toast goes (a kept rule's row in LEARNED HERE, the Loadout's UNDO SAVE, the DEFAULT CHIP row). There is no ⌘Z for items; ⌘Z is a text field's own undo.
*   **Undo applies only if the item is still as the action left it.** Otherwise it refuses, with one sentence: "Changed since; nothing undone".
*   **What each undo calls:**

    | Action | Undo calls | The item ends |
    |---|---|---|
    | KEEP a rule | `lessons::undo`, then `lessons::restore` | Out of its note, waiting again |
    | DISMISS a rule | `lessons::restore` (new, with `cyber lessons restore <id>`) | Waiting again |
    | TURN ON CHIPS | None in the app | Chips on |
    | Save a chip | `chips::undo` (one level, person sheet) | The text before the save |
    | A skill's switch | `skills::undo` (one level, person sheet) | The value before |
*   **When half an undo lands.** KEEP's undo is two writes. If `lessons::undo` lands and `lessons::restore` fails, the rule is out of its note but dismissed. The failure toast says so ("Taken out of the Auth note, but still dismissed") with TRY AGAIN, which calls `lessons::restore` alone.
*   **Undo of a person-only write** is `Undo::Sheet(action)` in `ui::toast`: pressing it opens the undo's person sheet, and the toast that says it was undone comes from that sheet's confirm.
*   **Shape.** No brackets. Hairline and shadow.

### 9. Rows and tables

*   **`SettingsRow { label, secondary, control }`.**
    *   The label is `ROW`, the secondary line is `BODY` muted, and the control sits in the trailing column.
    *   Rows sit in a group with a `TITLE` title, hairline separators and no border around the group. A group's footer sentence is optional.
    *   A row that only shows a value puts it in the trailing column in `BODY` muted.
*   **`TableRow { cells, on_press, actions }`.**
    *   Columns have headers when there are three or more.
    *   Numbers and sizes are right-aligned, tabular and human: "23 KB", "1.4 MB", from `ui::rows::bytes_text`, which gives one decimal below 10 of a unit (today it rounds 1,400,000 bytes to "1 MB").
    *   A row that opens something is pressable as a whole, with a chevron. Its row actions are Quiet and show on hover and focus.
    *   Selection is the leading bar.
*   **Paths** are `MONO` muted, truncated in the middle, with the whole path in the tooltip.
*   **Lists longer than 20 rows** get a filter field above them.

### 10. Icons

`ui::icons` holds one drawn set:
*   on a 24-point grid, with a 1.5-point stroke and butt caps;
*   drawn in the ink of the control it sits in;
*   the set is only what the screens draw: search, bell, plus, minus, fit, open (↗), copy, close, chevron. State never gets an icon; it is a dot or a ring.

The rule for icons:
*   An icon stands alone only on the rail and on the map's zoom buttons.
*   Everywhere else, an icon sits beside a word.
*   The chip mark (the small drawn shape beside a chip's name, picked today from a hash of the name, in `ui/chip_mark.rs`) is retired. A chip's token is its first letter in a square, plus its name. PR 6 deletes it, and PR 7 moves Instincts off it.

### 11. Focus and keys

These keys add to app-console.md's, which stay: ⌘=, the arrow keys on the map, and the arrows in the tabs.

| Key | Does |
|---|---|
| ⌘K | Search |
| ⌘1, ⌘3, ⌘4 | Home, Loadout, Settings. ⌘2 stays Memory's and does nothing while Memory is hidden, so no key moves when it ships |
| ⌘R | Read again (the top bar shows READING) |
| ⌘, | Settings |
| Esc | Close the open sheet, popover or search; focus returns to what opened it |
| Return | The Primary button in an open sheet, except the person sheet's confirm |
| ⌘+ ⌘− ⌘0, and ⌘ with scroll, or pinch | Zoom the map, about the pointer for scroll and pinch |

The focus ring stays as app-console.md defines it. Every sheet has a Primary and a Quiet CANCEL (Esc). Return presses the Primary, except in the person sheet.

### 12. Copy

*   **Plain words over Cyber's terms.**
    *   "Chips" and "Loadout" stay, since they are the product's names ([Terms](#terms)).
    *   "Base" becomes "Instructions every session gets".
    *   "Holdout" becomes "Compare with and without chips".
    *   "Start block" becomes "What sessions start with".
    *   "Dream" becomes "the nightly run".
    *   "Repository" means a git repository only.
*   **Outcomes, not commands.** A command appears only inside DETAILS or a tooltip.
*   **A count names its unit.** "4 agents", "8 profiles", "1 agent learning", never a bare number beside a label that could mean either. Where two counts of different units sit near each other, the screen says how they relate ("4 agents in 8 profiles").
*   **No `·` chains of more than two facts.** No backticks, no JSON keys, no raw paths in sentences.
*   **Sentence case, no em dashes, no exclamation marks,** as before.

### 13. The map: triage by place

**What a block is.** A block is a git repository your agents worked in during the last 14 days.
*   **Real repositories only.** Coverage scopes of kind `repository-remote` or `repository-path`; a `folder` scope is not drawn. These kinds exist today: Cyber decides them when it reads a session, by walking up from its folder for a `.git` entry (a folder or, in a worktree, a file), with no `git` call. A worktree resolves to its main repository. The coverage report doesn't say the kind today; it gains a `repository` field ([PR 2](#pr-2-the-engine-changes-the-app-needs-corerepository-kind)).
*   **The name.** The coverage report names a remote by its full URL. The app shortens it (`repository_label` in `data.rs`): it drops the scheme, the host and a trailing `.git`, and keeps the last two path segments (`acme/api`); the full remote is in the tooltip. For a path, the name is the folder's name, with the parent folder added when two repositories share a name. This replaces `Block.label`'s rule today (the name, plus its key on a clash).
*   **Its folder.** A repository's folder is the `root` of the stored scope of its most recent session. A remote with several checkouts or worktrees uses that newest one. With no stored scope, OPEN IN FINDER is not shown.
*   **Folders outside any repository** are counted in the coverage panel ("4 sessions in other folders").

**What a block carries.** The 14-day coverage report decides which blocks exist, and gives each its sessions and misses. Rules are joined by session through `Index::scopes()`, which covers every session whose place is stored, not only the window's. Nothing is matched by folder name.
*   sessions, and how many got their memory;
*   the misses, each with its session and reason;
*   the rules waiting and the rules kept whose evidence names a session here;
*   the notes those kept rules went into;
*   its default chip, as `chips::default_for(entries, profile, folder, None)` computes it, with the folder above and the profile of the repository's most recent session. `env` is `None`: the app has no session's `CYBER_CHIP`, and the row's tooltip says that variable overrides it.

**What the data supports today.** On the founder's own home on 10 December 2026, 79 rules were waiting:
*   50 came from agents' own memory files, with no session in their evidence, so they belong to no place;
*   29 name a project, but their sessions were read before places were stored (492 of 14,494 sessions have one);
*   none matched a repository by session.

So in 1.0 the map is for misses and for what was learned in a place, and rules are triaged in the tab strip's NEEDS YOU, where every rule is. New rules from the nightly run carry sessions whose places are stored, so the panel's rule lists fill from here.

**How a block is drawn.**
*   Height stays sessions, now linear against the busiest repository, so differences read.
*   The marker is drawn in bright (the text colour at full strength), against the muted blocks, so blocks are found by their tops.
*   A bad ring means at least one miss.
*   **The plate** reads the name.
*   **Plates avoid the floating panels.** Label placement treats the left column, the coverage panel, the zoom buttons and the tab strip as taken, as it treats other markers today. A plate with no free place shows only on hover and in the list box.
*   Hovering shows one line: "23 sessions · 22 got their memory".
*   The key, a single line under the coverage panel, reads "Height: sessions in 14 days · ring: a session missed its memory".
*   The decorative streets are removed. The ground keeps its grid.

**The repository panel.** Selecting a block fills the left column's detail card, which becomes this panel and carries the brackets and the leader line. With no block selected, the left column shows the status card alone, as today:
1.  **The header:** the name, the full remote or path (`MONO` muted), and OPEN IN FINDER (Quiet).
2.  **Numbers:** sessions, got their memory, rules kept, as `STAT` with `TITLE` units.
3.  **NEEDS YOU HERE.**
    *   Each missed session as a row: when it ran (`Miss.started`), the agent, the reason in plain words, and the action its reason has. The reason's words come from `Miss.reason`, with `Miss.why` behind DETAILS:

        | `Reason` | Words | Action |
        |---|---|---|
        | `HooksOff` | You turned hooks off for this agent | None; the reason is the answer |
        | `NoHookInstalled` | No hook was installed when it started | SET UP HOOKS |
        | `PluginNotUpdated` | The agent's plugin doesn't call the hook yet | CHECK HOOKS |
        | `HookError` | The hook failed | CHECK HOOKS |
        | `EngineTooOld` | The hook's Cyber was too old | CHECK HOOKS |
        | `NotConfigured` | Cyber had no config yet | SET UP CYBER (opens `cyber init` in Terminal) |
        | `RulesOnly` | Only rules arrived, without the workspace's memory | SET UP HOOKS |
        | `ClaimedNotDelivered` | The hook started but delivered nothing | CHECK HOOKS |
        | `NoHookRun` | The hook was installed but never ran | CHECK HOOKS |

        The words live in the app (`data.rs`), with a test that every `Reason` has a row, so a new reason fails the test.
    *   Each rule waiting from here as a row: the title, the rule, KEEP and DISMISS, as in [CUJ 2](#cuj-2-a-repository-misses-its-memory). KEEP calls `lessons::keep_rule` with `into_note: false`, as `cyber lessons keep` does without its flag: a rule goes where it belongs.
    *   Empty: a compact `Cleared` line, "Nothing waits here".
4.  **LEARNED HERE.** The rules kept from this repository's sessions, newest first, each with the note it went into. Pressing a row opens the note. Empty: a compact `Waiting` line, "Rules learned here appear here".
5.  **DEFAULT CHIP.** The chip new sessions here start with, or "None". It is read-only in 1.0; its tooltip says it is set with `cyber config add chip_defaults`.

**Keyboard and screen readers.**
*   The map stays a list box.
*   An option's name adds its misses.
*   With a block selected, Return moves focus into its panel.

**Empty and errors.**
*   No repositories: `StateBlock(FirstUse, Preview::Blocks)`, as in CUJ 4.
*   Coverage unreadable: `CoverageUnreadable`, an `Error(Section)` in the map's place, with the status card speaking.

### 14. The check

Two layers. The types make the wrong code hard to write, and a test catches what the types can't.

**In the types.**
*   **State colour.** Screens can't reach `ok`, `warn` and `bad` as colours. They pass a `Tone` (`crate::data::Tone`, as today) to `ui::state::dot` and `ui::state::ring`, the only places those tokens are drawn. Text has no `Tone` parameter.
*   **The primary action.** A sheet takes one `primary` action (`Modal::primary`), not a footer of buttons with a flag, and Return presses it. `Tier::Primary` is private to `ui`. A screen sets its primary through one `ui::button::screen_primary` slot. `console::button`'s `primary: bool` goes.
*   **Bracket placement.** `Bracket::Inside` is removed, so a bracket can't be drawn flush with the window.

**In a test.** `app/cyber-app/tests/ui_rules.rs` checks two things.

It reads `src/**/*.rs` as text and fails on:

| Rule | Detects |
|---|---|
| `banned-copy` | String literals that, ignoring case, are "Nothing yet", "Nothing here", "Nothing found", "No data", "No results found", "Empty" or "Cyber hit a problem", or start "Copy command", "Oops" or "Looks like" ("Nothing waits here" is allowed) |
| `colour-literal` | `hex(`, `Color::`, or `.alpha(` on a token, outside `tokens.rs`, `ui/icons.rs` and `ui/map.rs` |
| `spacing-literal` | `.gap(`, `.padding(`, `.px(`, `.py(`, `.h(`, `.w(`, `.height(` or `.width(` with a number literal, outside `tokens.rs` and `ui/` drawings |
| `state-token` | `t.ok`, `t.warn` or `t.bad` outside `ui/state.rs` |
| `scene-coverage` | A screen with no `<screen>-loading`, `-empty` or `-error` scene, counted per screen (read from the scene list in `lib.rs`) |

It also renders every scene headless and walks each element tree. It fails on a banned string in any text or accessible name, which catches labels built at run time; on more than one Primary in one scene; and on a scene whose name says empty or error (`home-empty`, `search-error`) with no element keyed `state/`, which is the key `StateBlock` always gives its root. The `parts` scene, which shows every part in every state, is exempt from the one-Primary rule by name. The screens are `home`, `search`, `loadout` and `settings`; their missing scenes start as `scene-coverage` debt, and each screen's pull request adds its own.

The first run's counts go into `ui-debt.toml` as the starting debt; the four-method spacing rule found 164 literals on main, and the eight methods above find more. The state tokens stay public until PR 7, since 37 uses in seven screen files would otherwise break the build. Screens move to `ui::state::dot` and `ring` one by one, and the `state-token` debt shows what remains. PR 7 merges last; it makes the tokens private to `ui` and retires `space::GAP` and `MARGIN`, whose uses the screen pull requests have replaced.

**The debt file.** Known violations go in `app/cyber-app/ui-debt.toml`, counted per file and rule.
*   More than listed fails.
*   Fewer than listed also fails, until the entry is lowered. `UI_DEBT_UPDATE=1 cargo test --test ui_rules` lowers entries, and never raises or adds one.
*   The goal is an empty debt file before 1.0 is published.

CONTRIBUTING's "The app's interface" links here and names the test.

### 15. Screen by screen

What changes on each screen besides Home, so each screen's pull request has a definition of done.

*   **The window: a sidebar and a toolbar.** This replaces app-console.md's rail and its section tabs in the top bar.
    *   Today: a 48-point rail with two icons, Search (which ⌘K already opens) and a bell (which only switches Home's tab). Neither is something the window lacks without it. The top bar carries the section tabs, the hooks reading and READ, so the state of the machine sits in a row of pills far from the work.
    *   Then: the macOS split view people know from Finder, Notes and Xcode. A sidebar 232 points wide runs the window's full height, with the traffic lights at its top. ⌃⌘S and a toolbar button hide and show it, as in every Mac app with a sidebar; the app remembers the choice in its preferences domain. Hidden, the toolbar starts after the traffic lights. A window under 900 points wide puts the sidebar away whatever the choice, as Mail and Notes do; the toolbar button shows it again without changing the saved choice. Beside the sidebar, a section under 820 points wide lays Settings out compact: a narrower section list and tighter table columns.
    *   **Search** is a field-shaped button at the sidebar's top, "Search" with ⌘K at its right. It opens the same sheet.
    *   **Sections** are rows with an icon, the name and the shortcut: HOME ⌘1, LOADOUT ⌘3, SETTINGS ⌘,. They are one tab list, moved with ↑ and ↓. Under HOME, NEEDS YOU with its count opens Home on that tab; it is not drawn when nothing needs the person.
    *   **Repositories** is the map as a list: every repository the map draws, busiest first, each row with the coverage of its sessions as a short bar, its name and its session count, and a bad ring when a session missed its memory. Pressing a row opens Home with that block selected, its leader line and its panel; the selected block's row carries the selection bar. Hovering a row lights its block. Folders outside any repository are one line at the end, "N sessions in other folders". With no repository the section keeps its title and says "Repositories appear as your agents work in them".
    *   **The status** is the sidebar's foot: the nightly run (next or last, from the status rules), the hooks reading (pressing it opens Home on HOOKS) and the time of the last read with READ AGAIN (⌘R). They leave the top bar.
    *   **The toolbar** over the section holds the sidebar button, the section's name as its heading, and on Home the next step's Primary.
*   **Search.***   **Search.**
    *   Today: a bordered field in a bracketed card; session results that repeat one title ("Claude Code, 10 Dec" three times); snippets of raw transcript with literal `\n` escapes and no marked match; "Nothing found"; a search error in red text.
    *   Then: the field is the sheet's header, hung from the top.
    *   **A session row** is titled by its repository (the stored scope's name, shortened as on the map) and its first prompt, from `Index::openings(1, 80)`. With no stored scope, the agent and the day stand in for the repository.
    *   **A snippet** is cleaned to one line: escaped `\n` and real line breaks become spaces, runs of spaces collapse, code fences and Markdown marks go, and it is cut to about 120 characters around the match. The match is marked by weight and ink, not colour: `ROW` in the text colour, inside `BODY` muted.
    *   **More results** are a Quiet "N MORE".
    *   **No results** is a `NoResults` block: "No match for these words", and the sentence "Try fewer words, or one word you remember from the rule, note or session." It has no action; there is no wider search to offer.
    *   **A failure** is `SearchFailed`, an `Error(Section)` in the results' place.
*   **Loadout.**
    *   Today: a first-use page with preview chips that look real. A chip has a size cap (the bytes a session can take), and its row carries up to two contradicting dots. Saving opens a sheet with a raw unified diff, although the save can be undone. A save over the cap, which can't be undone, uses the same sheet and the same Primary. The undo sheet's diff marks the restored text as added.
    *   Then: with chips off, first use is a `FirstUse` block, "Make your first chip", with TURN ON CHIPS, which opens the person sheet and then calls `chips::turn_on`. With chips on and none made, the block's action is NEW CHIP. Each chip has at most one mark, by the state rules:

        | Chip state | Mark | Words |
        |---|---|---|
        | Ready | None | Its heading |
        | A default somewhere | None | "Default for acme/api" |
        | Over the cap | bad ring | "Over the 9,000-byte cap; sessions get none of it" |
        | Unreadable or a bad name | bad ring | The reason, as `cyber chip list` words it |
    *   Every disabled button's tooltip says why in one sentence: SAVE CHIP "Nothing changed", UNDO SAVE "No save to undo", or "Edited since the last save; undo would lose that edit". A save takes the person sheet, restyled: the diff marks added and removed lines, from the old text to the new, and CANCEL replaces NOT NOW. A save over the cap can't be undone, so its confirm is Destructive and the sheet says so in its sentence, not in muted small print. After a save, the toast offers UNDO, which opens the undo's sheet.
*   **Settings.** Every pane is built from `SettingsRow` groups.
    *   **General:** appearance (System, Light, Dark) is stored in the app's preferences domain through `NSUserDefaults` (`prefs.rs`, with `objc2-foundation`, already in the lock file) and applied at once. Open at login is a switch over `SMAppService.mainApp` register and unregister (`login.rs`, with the `objc2-service-management` crate, a new dependency from the same `objc2` project), whose state is read from the service, not stored. Run Welcome again stays a 1.x item and is removed.
    *   **Agents:** one table of agents, with the columns Agent, Profiles, Hook and Last session. A mark only on an agent whose hook is missing or failing.
    *   **Learning:** the model command is a text field in a `SettingsRow`, written through `settings::plan` and `apply` on Return or when the field loses focus; a refused value is a field error. AUTO-KEEP is hidden until automatic keeping ships.
    *   **Schedule:** the nightly run's time becomes a time field (HH:MM, 24-hour). A write sets `dream_at` through `settings::plan` and `apply`, and then the runner runs `cyber schedule install`, so the job moves. A value that isn't a time is a field error: "Use a 24-hour time, like 02:00." If the reinstall fails, the row says the time is saved but the job still runs at the old time, with TRY AGAIN.
    *   **Advanced:** a two-column grid of values, with RUN CHECKS.
    *   **Instincts:** today one pane holds six things over about three screens. It becomes three groups: instructions every session gets (a table with the columns File, Agent and Size, each row opening its file), chips (each row opening the Loadout), and skills (filtered, grouped by agent). A skill switch keeps the person sheet, restyled: "Turn off design for Claude Code", one sentence, the settings file behind DETAILS, and TURN OFF and CANCEL. The knob moves after TURN OFF.
    *   **Memory sources:** hidden until Memory is built.

## Work that already exists

Three branches were written on 10 December, before this design. None is merged; each is absorbed and then closed.
*   **`app/actions`** (the runner, a doctor parser, the Checks, Rules waiting and Output sheets): PR 3 takes the runner for the nightly run and Terminal; the parser is dropped for `doctor::run_for`; PR 4 rebuilds the Checks and Rules waiting sheets; the Output sheet is dropped, since a run's report says what happened.
*   **`app/review-fixes`** (map zoom, the coverage numeral, the rail, Memory hidden, `Modal`'s header and top anchoring, the search header, the scrim): PR 3 takes the frame and modal parts, PR 4 the map's, PR 5 search's.
*   **`app/settings-pages`** (creating the chips folder, the base-instructions table, the Advanced grid, the skills filter): PR 6 and PR 7. Its folder creation called `std::fs::create_dir_all` from the app, which `app/clippy.toml` forbids; it is replaced by `chips::turn_on` behind the person sheet.

## Risks and Mitigations

| Risk | Mitigation |
|---|---|
| Home is the largest piece | It gates nothing else: PRs 5 to 7 don't depend on it, and its panel is small now that rule counts and lines between places wait for data ([The map](#13-the-map-triage-by-place)) |
| Engine functions the app calls start programs of their own: `git` (shared rules, and doctor's git and security checks), `launchctl` and `plutil` (doctor's schedule checks), `claude --version` and the login shell (the skill switch) | Each is named here and in desktop.md. None takes input from the app beyond fixed arguments. The app's own code starts processes only through the runner |
| `osascript` asks the person to let Cyber control Terminal | Asked once, by macOS, on the person's press. If refused, the step shows the command with COPY |
| Few rules land on a place today | The map's 1.0 job is misses and what was learned there; rules are triaged in NEEDS YOU, where every rule is |
| A child process from a GUI app | The runner never uses `PATH`, runs only on a person's press, and runs only `dream` and `schedule install` (and opens Terminal for `init`). Only the end of its standard error is kept, shown behind DETAILS, never executed |
| An undo or a config write lands after the CLI changed the same value | Undo checks the item is as the action left it and refuses with a sentence. Config writes compare the file's bytes before applying |
| The text check flags a false positive, or the debt file churns | Debt is per file and rule, lowered only by `UI_DEBT_UPDATE=1`, so a false positive is visible in review. A rule that keeps misfiring is narrowed in this document first |
| The rebuild is large: over 160 spacing literals and seven pull requests | One screen per pull request, each green on its own. The release waits for an empty debt file |
| The 40% previews in empty states fail contrast | They are pictures, hidden from accessibility. The headline and sentence carry the meaning at full contrast |

**Limits.** The map is drawn for up to about 40 repositories in 14 days. Past that, blocks shrink to the zoom's floor.

## Alternatives Considered

Each entry ends with one verdict: **Rejected**, **Partly taken** or **Taken**.

### Patch each screen as it is reported

*   **Pros:** each fix is small and answers the screenshot in front of us.
*   **Cons:** nothing stops the next screen from breaking the same rule. This is how the 54 problems in the audit arose: each screen followed its own section of two documents.
*   **Rejected:** the problems come from missing rules, so the fix is the rules and a check.

### Take rune_kit's stock look

*   **Pros:** consistent for free, and maintained upstream.
*   **Cons:** it loses the uppercase mono labels, square shapes and colour-only-as-a-mark that make the app recognisable, and rounds every control. Non-Goals keeps that look.
*   **Rejected:** the problem is execution, not style.

### The map as a graph of sessions, rules and notes (option B, whole)

*   **Pros:** it shows how sessions, rules and notes connect.
*   **Cons:** it needs a new layout engine and a new view model, and with few rules it reads as decoration again.
*   **Rejected for 1.0:** with today's data few rules name a place, so it would read as decoration. LEARNED HERE in the panel keeps its idea; lines between places are a Future Improvement.

### Drop the map from Home (option C)

*   **Pros:** the least work; nothing on Home would be decoration.
*   **Cons:** Home loses the one view that answers "where": which repositories miss memory and where rules come from. A list can say it, but the panel needs a place to hang from.
*   **Rejected:** the map is the only view that groups misses and learned rules by repository, and the repository panel hangs from it.

### Round the controls to match the window

*   **Pros:** continuous corners on controls would match the window's.
*   **Cons:** it changes the look Non-Goals keeps, and the clash wasn't the controls' corners. It was brackets drawn inside the window's rounded corners.
*   **Rejected:** removing the brackets from window-flush chrome fixes the clash and keeps the look.

### Let the app parse the model's error messages

*   **Pros:** no engine change; the app ships alone.
*   **Cons:** `cyber doctor` and the app would word the same failure differently, and two parsers would drift as the model's messages change. The engine already parses usage-limit messages (`usage.rs`).
*   **Rejected:** one function in the engine, called by both.

### A global undo stack with ⌘Z

*   **Pros:** one key undoes the last thing, as in a document editor.
*   **Cons:** the engine's undos are per item and one level deep (`chips::undo`, `skills::undo`), a rule's undo is two calls, and desktop.md chose per-item undo with no ⌘Z for items. A stack would promise more levels than the engine keeps.
*   **Rejected:** per-item undo, offered by the toast and kept by the item.

### Run the checks as a child process and parse doctor's table

*   **Pros:** the app shows exactly what the terminal shows, and a hung check can't stall the app's process.
*   **Cons:** a parser of text that changes with every new check, and a second failure path when the binary is missing or old.
*   **Rejected:** `doctor::run_for` in the app's process, off the UI thread, returns typed rows.

### One click with UNDO for chip saves, skill switches and default chips

*   **Pros:** one less step. The audit flags confirming a reversible change, and macOS convention prefers undo to a confirmation ([CONTRIBUTING.md](../../CONTRIBUTING.md#the-apps-interface)).
*   **Cons:** these writes change what every later session gets, and the CLI asks before each. One click would make the app the easier path past the person check that desktop.md and chips.md set, and desktop.md already rejected it ("Save a chip in one click").
*   **Rejected:** the person sheet stays; this document only makes it read well.

### Only a text check, or only a clippy plugin

*   **Pros:** a text check is one test file; a clippy plugin understands structure.
*   **Cons:** a text check alone misses a colour passed through a variable, spacing built by arithmetic, and labels built at run time. A clippy plugin is a second toolchain to maintain.
*   **Taken:** types where a type can make the wrong code impossible (state colour, the primary slot, brackets), plus a text check and a scene walk for the rest. The debt file follows an existing pattern: a list of known violations that may only shrink.

## Non-Functional Requirements

*   **Accessibility.**
    *   The contrast thresholds in app-console.md stay, and the token test keeps checking them.
    *   Every icon-only control has an accessible name.
    *   Every toast is announced.
    *   Reduce Motion turns the spinner and the toasts into cross-fades.
*   **Performance.**
    *   The per-repository join runs in the data read, off the UI thread.
*   **Safety.**
    *   Every write and run is person-gated (`Person`).
    *   Scenes and tests never run a command or write.
    *   The read-only guard (`tests/read_only.rs`) names each new path: turning chips on, the lesson writes, the preferences, the login item, and the runner.

## Future Improvements

*   A Settings window, and a menu bar listing every command (HIG).
*   Memory, built to this system.
*   Typed progress for the nightly run (desktop.md's progress bar), from `cyber dream --json` events.
*   **Setting a repository's default chip from the app**, from the panel's DEFAULT CHIP row and by dragging a chip onto a block, behind the person sheet. It first needs a `repo:<remote>` scope in `chip_defaults`, so one entry covers every checkout, including worktrees made later. That is a chips.md change, and moves the item from desktop.md's 1.x list.
*   **Rule counts on the plates, and lines between places that share a rule,** once most waiting rules carry sessions with stored places. A one-off backfill of places for sessions read before places were stored would bring it forward.
*   **A lock for the nightly run,** so the app and the scheduled job never run it twice at once.
*   **Automatic keeping in the app,** with its person sheet, when desktop.md's 1.x work ships it.
*   A one-off run booked for when a usage limit resets.
*   **Detecting a `cyber` binary older than the app,** from `cyber --version` through the runner, as a Health warning with GET UPDATE ↗.

## Detailed Implementation Plan

Seven pull requests, merged in order. PRs 4, 5 and 6 can be built side by side once PR 3 merges, but merge in order, each rebased on the last, so `ui-debt.toml` only ever goes down. PR 7 merges last, because it uses PR 4's Checks sheet and makes the state tokens private. Each PR passes the checks in [Verification Plan](#verification-plan) and renders its screens in both themes, at 1100×720 and at the minimum window size, 880×600 (`app/scripts/render.sh` passes `--size 880x600`). Each heading gives the PR's branch name in brackets. Paths are from the repository's root.

### PR 1: This document (`docs/app-system`)

*   `docs/designs/app-system.md` (Create): this document.
*   `docs/designs/app-console.md` (Modify): a note at the top saying that app-system.md amends its "The look" and "Components" and the map, as listed in [What changes and what stays](#what-changes-and-what-stays).
*   `docs/designs/desktop.md` (Modify): a note at the top of each section that [What changes and what stays](#what-changes-and-what-stays) lists, pointing here.
*   `docs/designs/README.md` (Modify): list the new doc.
*   `CONTRIBUTING.md` (Modify): "The app's interface" links to app-system.md and names `app/cyber-app/tests/ui_rules.rs`.

### PR 2: The engine changes the app needs (`core/repository-kind`)

*   `crates/cyber-core/src/coverage.rs`, `crates/cyber-core/src/coverage/report.rs` (Modify): `RepositoryRate` gains `repository: bool`, set by `repository_of`. It is true for scopes of kind `repository-remote` or `repository-path`, and false for `folder` or no scope.
*   `crates/cyber-core/src/coverage/tests.rs` (Modify): every scope kind.
*   `crates/cyber-core/src/dream/report.rs` (Modify): `classify(error, at, offset) -> Failure { kind, resets_at }`, over the usage-limit parsing `usage.rs` already has, tested on made-up messages in each shape it parses, with and without a reset time, and with a weekly date.
*   `crates/cyber-core/src/doctor.rs` (Modify):
    *   the `last report` check words a usage limit through `classify`, as a warning that names the reset;
    *   its lateness rule becomes the public `lateness(last_success, now, scheduled) -> Lateness`, unchanged in behaviour, with `UNSCHEDULED_HOURS` (36) public beside `LATE_HOURS` and `FAILED_HOURS`;
    *   `run_for(cfg, ws, cyber: &Path)`: `run` with the `cyber` binary given, for a caller whose own executable is not `cyber`. `run` calls it with `current_exe()`.
*   `crates/cyber-core/src/lessons.rs`, `crates/cyber-core/src/lessons/tests.rs` (Modify): `restore(cfg, id, now)` puts a rule back to waiting: one that was dismissed, or one whose keep was undone with `lessons::undo`.
*   `crates/cyber/src/cmd/lessons.rs` (Modify): `cyber lessons restore <id>`, so the app's write has a CLI caller (desktop.md's rule).
*   `crates/cyber-core/src/chips.rs`, `crates/cyber-core/src/accept.rs` (Modify): `chips::turn_on(home, &PersonConfirmed)` creates `$CYBER_HOME/chips/` (mode 0700) and nothing else; a new `Action::ChipsOn` binds the proof. It refuses when the folder exists, and a test shows a write still never creates it.
*   `crates/cyber/src/cmd/chip.rs` (Modify): `cyber chip on`, for the person at a terminal: it refuses an agent's marker, says what turning chips on does, asks `[y/N]`, and only after the `y` builds the proof.
*   `crates/cyber-core/src/settings.rs` (Modify): `apply` refuses when the file changed since it was planned, and writes nothing.
*   `docs/designs/coverage.md`, `docs/site/src/commands.md`, `docs/site/src/troubleshooting.md` (Modify): the `repository` key, `lessons restore`, `chip on`, and doctor's usage-limit warning.
*   `app/cyber-app/src/data.rs`, `app/cyber-app/tests/home.rs` (Modify): the new field in their samples.

### PR 3: The parts (`app/ui-system`)

*   `app/cyber-app/src/tokens.rs` (Modify): the space scale, the row heights and the control heights. `GAP`, `MARGIN` and the public state tokens stay until PR 7.
*   `app/cyber-app/src/ui/mod.rs` (Modify): the type table in [Type](#2-type): `ROW`, `FIELD` and `STAT` added, the sans `LABEL` retired, the new modules.
*   `app/cyber-app/src/ui/button.rs` (Create): the tiers, with `Tier::Primary` private to `ui`; `screen_primary`; the sizes; running; disabled with a reason; `icon_button`; and `switch`, which shows running until its write lands or fails.
*   `app/cyber-app/src/ui/state.rs` (Create): `Loadable`, `EmptyKind`, `Preview`, `block` (whose root is always keyed `state/`), `notice` (hairlines above and below, no fill), `view`, `dot` and `ring`.
*   `app/cyber-app/src/ui/error.rs` (Create): `AppError`, the codes in [The error system](#7-the-error-system) with their exact actions, `present(codes, now, next_run)`, and DETAILS. A test per code, and per CUJ 1 sentence.
*   `app/cyber-app/src/ui/toast.rs` (Create): the look over `ToastStack`, `Undo::Sheet`, and a cross-fade under Reduce Motion.
*   `app/cyber-app/src/ui/rows.rs` (Create): `SettingsRow`, `group`, `TableRow` and path truncation. `bytes_text` moves here from `settings.rs`, with one decimal below 10 of a unit.
*   `app/cyber-app/src/ui/icons.rs` (Create): the nine icons. The glyphs move here from `console.rs`.
*   `app/cyber-app/src/ui/console.rs` (Modify):
    *   `button`, `button_enabled` and `button_out` wrap `ui::button` until the screens move, and lose `primary: bool`;
    *   `rail_button` uses `icon_button`;
    *   the spinner cross-fades under Reduce Motion;
    *   `Bracket::Inside` is removed;
    *   `Modal` gains `header`, `at_top`, `without_body`, one `primary` slot that Return presses, and `person_only(cancel, confirm, tier)`, whose confirm never takes Return and sits apart on the left when Destructive.
*   `app/cyber-app/src/shell.rs` (Modify): no chrome brackets; the READ time; the tabs anchored to the window's centre; no Read again on the rail; Memory's tab hidden; `Reading::dot` through `ui::state::dot`.
*   `app/cyber-app/src/run.rs` (Create): the runner, for `dream`, `schedule install` and Terminal only. It keeps the exit code and the last 4 KB of standard error.
*   `app/clippy.toml` (Modify): `std::process::Command::new` banned outside `run.rs`.
*   `app/cyber-app/src/lib.rs` (Modify): `State.data` becomes `Loadable<HomeData>`; the runner's state and a read again when a run ends; the toasts; ⌘R; ⌘1, ⌘3 and ⌘4, with ⌘2 kept for Memory; the `loading` scene renamed `home-loading`; and a `parts` scene showing every part in every state.
*   `app/cyber-app/src/data.rs` (Modify): `HomeData`'s parts become `Result<T, AppError>`; "Cyber hit a problem" goes; `EngineTooOld` becomes `AppTooOld`.
*   `app/cyber-app/src/parts.rs` (Create): the `parts` scene's content.
*   `app/cyber-app/tests/ui_rules.rs` (Create), `app/cyber-app/ui-debt.toml` (Create): the check as [The check](#14-the-check) has it, the text rules and the scene walk, and the first run's debt.
*   `app/cyber-app/tests/console_parts.rs`, `app/cyber-app/tests/read_only.rs` (Modify): the 78% scrim, each part's tests, and the runner named as the one spawning path.
*   `app/cyber-app/src/loadout_sheet.rs`, `app/cyber-app/src/loadout_edit.rs`, `app/cyber-app/src/skill_edit.rs` (Modify): their toasts move onto the new queue, with UNDO as `Undo::Sheet`; the save and undo sheets move onto `Modal::person_only`. No other change.
*   `app/cyber-app/src/settings.rs` (Modify): re-exports `bytes_text` from `ui::rows` until PR 7.

### PR 4: Home (`app/home-system`)

*   `app/cyber-app/src/data.rs` (Modify):
    *   real repositories only, named by `repository_label`, with each one's folder and profile from its newest stored scope;
    *   the join through `Index::scopes()`: misses with their reason words, rules waiting and kept by session, notes, and the default chip through `chips::default_for`;
    *   the checks through `doctor::run_for`, in the process, off the UI thread;
    *   every code in [The error system](#7-the-error-system) collected for `present`, including `NightlyMissed` and `CoverageUnreadable`.
*   `app/cyber-app/src/home.rs` (Modify):
    *   the status card on the error system;
    *   the repository panel (NEEDS YOU HERE, LEARNED HERE, DEFAULT CHIP);
    *   the need cards with their real verbs;
    *   the key line;
    *   plates placed clear of the floating panels, and the hover line;
    *   one empty state.
*   `app/cyber-app/src/ui/map.rs` (Modify): linear heights against the busiest repository; `Block.label` from the new name; no streets; ⌘ with scroll to zoom.
*   `app/cyber-app/src/actions.rs` (Create): the Checks sheet over `doctor::run_for`'s rows, and rule rows (in the panel and the Rules waiting sheet) with per-item UNDO, built from PR 3's components.
*   `app/cyber-app/src/lib.rs` (Modify): the `home-empty` and `home-error` scenes, and a scene for each Health code.
*   `app/cyber-app/tests/read_only.rs` (Modify): the lesson writes named.
*   `app/cyber-app/tests/home.rs` (Modify): the join by session, the names, the reason table, the status mapping and its precedence, the half-landed KEEP undo, the panel's rows, and the read-only default chip.

### PR 5: Search (`app/search-system`)

*   `app/cyber-app/src/sheet.rs` (Modify): the field as the card's header; session rows titled by repository and first prompt; cleaned snippets with the match marked; "N MORE" as Quiet buttons; the `NoResults` and `SearchFailed` states.
*   `app/cyber-app/src/search.rs` (Modify): `Loadable<Results>`, row titles from `Index::openings`, and snippet cleaning.
*   `app/cyber-app/src/lib.rs` (Modify): the `search-loading`, `search-empty` and `search-error` scenes.
*   `app/cyber-app/tests/search.rs` (Modify): titles with and without a stored scope, snippet cleaning on escaped and real line breaks, code fences and long text, and the marked match.

### PR 6: Loadout (`app/loadout-system`)

*   `app/cyber-app/src/loadout.rs`, `app/cyber-app/src/loadout_view.rs`, `app/cyber-app/src/loadout_sheet.rs`, `app/cyber-app/src/loadout_edit.rs` (Modify):
    *   the first-use states, TURN ON CHIPS through the person sheet and `chips::turn_on`, and NEW CHIP;
    *   one mark per chip, by the table in [Screen by screen](#15-screen-by-screen), with the letter-in-a-square token;
    *   the over-cap save's confirm is Destructive;
    *   diffs mark added and removed lines, from the old text to the new;
    *   every disabled button's tooltip says, in one sentence, why.
*   `app/cyber-app/src/ui/chip_mark.rs` (Delete), `app/cyber-app/src/ui/mod.rs` (Modify).
*   `app/cyber-app/src/lib.rs` (Modify): the `loadout-loading`, `loadout-empty` and `loadout-error` scenes, with chips off and on.
*   `app/cyber-app/tests/loadout.rs` (Modify): only the confirm handlers build `PersonConfirmed`; turning chips on writes only the folder; the over-cap confirm is Destructive.
*   `app/cyber-app/tests/read_only.rs` (Modify): turning chips on named.

### PR 7: Settings (`app/settings-system`)

*   `app/cyber-app/src/settings_view.rs`, `app/cyber-app/src/instincts_view.rs`, `app/cyber-app/src/skill_edit.rs`, `app/cyber-app/src/settings.rs` (Modify): every pane on `SettingsRow` groups, as [Screen by screen](#15-screen-by-screen) has them.
    *   **General:** appearance and Open at login as real controls.
    *   **Agents:** the table, with a mark only on an agent whose hook is missing or failing.
    *   **Learning:** the model command field; AUTO-KEEP hidden.
    *   **Schedule:** the time field, then `schedule install` through the runner.
    *   **Advanced:** the grid, with RUN CHECKS opening PR 4's Checks sheet.
    *   **Instincts:** three groups, off the chip mark.
    *   **Skill switches:** the person sheet, restyled; the knob moves after the confirm.
    *   **Memory sources:** hidden.
*   `app/cyber-app/src/prefs.rs` (Create): appearance in the app's preferences domain through `NSUserDefaults`.
*   `app/cyber-app/src/login.rs` (Create): Open at login through `SMAppService.mainApp`.
*   `app/cyber-app/Cargo.toml`, `app/Cargo.lock`, `app/deny.toml` if needed (Modify): `objc2-foundation` as a direct dependency and the new `objc2-service-management`.
*   `app/clippy.toml` (Modify): its note names `prefs.rs` as writing through `NSUserDefaults`, not a file.
*   `app/cyber-app/src/tokens.rs`, `app/cyber-app/src/ui/mod.rs` (Modify): the state tokens private to `ui`; `GAP` and `MARGIN` retired.
*   `app/cyber-app/src/lib.rs` (Modify): the `settings-loading`, `settings-empty` and `settings-error` scenes.
*   `app/cyber-app/tests/settings.rs`, `app/cyber-app/tests/instincts.rs`, `app/cyber-app/tests/read_only.rs` (Modify): the time field's validation and its reinstall, the model field, the appearance and login rows, and the preferences and login item named in the read-only guard.
*   `app/cyber-app/ui-debt.toml` (Modify): empty.

### Then: the release

1.0 waits for PRs 1 to 7 and an empty `ui-debt.toml`. A v1.0.0 tag and a draft release exist; the release is not published, and no binary from it has been distributed. The tag moves to the last merge, and the draft release is rebuilt and left for the founder to publish.

### Verification Plan

*   **Each PR:** run `cargo fmt --all --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked` and `cargo deny check` in `app/`. For PR 2, also run the workspace's checks at the root.
*   **Renders.** Every scene in both themes and at both sizes (`app/scripts/render.sh`), looked at by the author and then checked by a fresh-context reviewer against this document's rules.
*   **The check** runs in CI as part of `cargo test`, and the debt can only go down.
*   **Flagged screens.** The founder reopens, in a release build, each screen in [Where each high finding is fixed](#the-problem), pressing each action.
