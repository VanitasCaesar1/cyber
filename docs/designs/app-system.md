# Cyber.app's interface system

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft, revised on 2026-12-11 to match the code the app ships; waiting for the founder
*   **Date:** 2026-12-10
*   **Revised:** 2026-12-11. The first draft was a plan. This revision describes the code that ships. The founder changed the app's look on 11 December 2026, so [app-console.md](app-console.md) owns the look (type, shape, corners, buttons' drawing, icons, chips) and this document owns the system: colour roles, space, the states, the errors, toasts, undo, the runner, the check, the map's triage and the screens' jobs.
*   **Amended 2026-12-12** by the founder, who could not make the interface bigger: [Interface size](#16-interface-size) adds ⌘+, ⌘− and ⌘0, and moves the map's zoom off them ([Focus and keys](#11-focus-and-keys)).
*   **Written against:** `558ee092` (main, 10 December 2026). Revised against the code at the top of the app pull requests in [Detailed Implementation Plan](#detailed-implementation-plan).
*   **Amends:** [app-console.md](app-console.md)'s "Components" and the map, [desktop.md](desktop.md) in the sections [What changes and what stays](#what-changes-and-what-stays) lists, [chips.md](chips.md) (one new command, `cyber chip on`), and [CONTRIBUTING.md](../../CONTRIBUTING.md)'s "The app's interface". [What changes and what stays](#what-changes-and-what-stays) lists every change.

--------------------------------------------------------------------------------

## Overview

Cyber.app has a defined look, which [app-console.md](app-console.md#the-look) owns: sentence-case type, rounded corners, colour only on state. What it lacked was one set of rules that every screen follows. Each screen was built against its own section of desktop.md and app-console.md, so the audit found screens that differ on how a button, a row, an empty space or an error looks and behaves.

This document writes those rules once:
1.  [colour roles](#1-colour-roles);
2.  [type](#2-type), which points to app-console.md, and a [spacing scale](#3-space);
3.  [shape](#4-shape-and-corners), which points to app-console.md;
4.  [the button hierarchy](#5-buttons-and-controls);
5.  [the states a view can be in](#6-states);
6.  [the error system](#7-the-error-system);
7.  [toasts](#8-toasts);
8.  [rows and tables](#9-rows-and-tables);
9.  [icons](#10-icons);
10. [focus and keys](#11-focus-and-keys);
11. [copy](#12-copy).

It names the few components that implement the rules. It adds a test that fails when a screen breaks a rule a machine can check, with a list of known violations that may only shrink. Every screen is rebuilt against it, in a stack of pull requests ([Detailed Implementation Plan](#detailed-implementation-plan)).

### Terms

Cyber is a command-line engine (`cyber`, built on the `cyber-core` library) that gives coding agents a memory. Cyber.app is its macOS window. The terms this document uses:

*   **Session:** one run of a coding agent (Claude Code, Codex and others) in a folder. An agent's **hook** tells Cyber when a session starts, and hands it what Cyber has learned.
*   **Got its memory / a miss:** a session that received Cyber's context through the hook, or one that should have and didn't. **Coverage** is the share that got it.
*   **Scope:** where a session ran. Cyber resolves it from the disk when it reads the session: `repository-remote` (a git repository with a remote), `repository-path` (a git repository without one) or `folder` (no repository). The index keeps it with the session's folder (`root`) as the **stored scope**; sessions read before scopes were stored have none.
*   **The nightly run** (`cyber dream`): reads the day's sessions with the model command the person set, and proposes **rules**. A rule **waits** until the person keeps it (it is written into a **note**, a Markdown file) or dismisses it. The code calls rules "lessons"; they are the same thing. A rule's **evidence** names the sessions it came from.
*   **Chip:** a named block of instructions that a new session can start with. The **Loadout** is the screen where chips are made. A **default chip** is the one a folder's new sessions get, from the `chip_defaults` config ([chips.md](chips.md)).
*   **Skill:** an agent's own skill file. **Instincts** is the Settings pane that lists what every session gets: instructions, chips and skills.
*   **The home:** Cyber's data folder (`$CYBER_HOME`), holding the config, the index and the notes. A home with no config reads as a new one, and the app shows first use.
*   **The index:** the home's database of sessions and notes. Search reads it, and it holds where each session ran (its stored scope).
*   **Profile:** one configuration folder of an agent, such as one Claude Code profile. An agent can have several, so "4 agents" can sit beside "8 profiles".
*   **The checks:** `cyber doctor`'s list of health checks. The app runs them in its process, and "Check hooks" runs the coverage subset.
*   **The coverage panel** (also the coverage field or card): Home's card at the top right, with the share of sessions that got their memory, a bar per day over the last 14 days, and a caption.
*   **The engine:** the `cyber-core` library when the app calls it in its own process; the `cyber` binary when the app runs it as a child process.
*   **The person gate (`Person`):** the app's record, made once at start, of whether a person is at it. It is false when an agent started the app (an agent's marker is in its environment) or when it runs without a window. Every write and every run requires it, so an agent that drives the app can read but never change anything ([desktop.md](desktop.md), "Person-only actions").
*   **The founder:** the project's owner, whose reviews of the app on 10 December 2026 started this design. **The audit:** a review of every screen against published guidelines that day ([The Problem](#the-problem)). **A sheet:** a modal card over the dimmed window (`Modal`).
*   **Rune:** the UI toolkit the app is drawn with. `rune-headless` and `rune_kit` are its parts for toasts, dialogs and rendering without a window.
*   **A scene:** a named state of a screen (`lib.rs`) that the headless renderer draws to an image. A scene reads the home `CYBER_HOME` names; `app/scripts/render.sh` points it at scratch homes or the demo home, never the person's. Tests and reviews use scenes.

### Home today

The map of repositories fills the window's body. Over it float:
*   **the left column** (top left): the **detail card** of the selected repository (the repository panel of [The map](#13-the-map-triage-by-place) replaces it), shown only while a block is selected, over the **status card**, which says whether Cyber is learning and delivering;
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
| 3 | The section tabs move by up to 83 points as the top bar's reading changes | [Screen by screen](#15-screen-by-screen): the sidebar replaces the section tabs |
| 4 | Three agent counts disagree: agents in the top bar, profiles in Settings, agents learning in coverage | [Copy](#12-copy): a count names its unit |
| 11 | A usage limit reads "Cyber hit a problem", with the raw message and doctor as the fix | [The error system](#7-the-error-system), CUJ 1 |
| 12 | Every fix button says COPY COMMAND | [Buttons and controls](#5-buttons-and-controls) |
| 13 | Need cards show only a title, not what or where | [The map](#13-the-map-triage-by-place): Needs you here says what and where, and the need cards carry real verbs |
| 14 | AUTO-KEEP looks like a switch but copies a command | [What changes](#what-changes-and-what-stays): hidden until automatic keeping ships; every switch that stays switches ([Buttons and controls](#5-buttons-and-controls)) |
| 20 | Panels cover the map's plates | [The map](#13-the-map-triage-by-place): plates avoid the panels |
| 30 | Search rows repeat one title, with raw snippets | [Screen by screen](#15-screen-by-screen): Search |
| 34 | A chip's state marks contradict each other | [Colour roles](#1-colour-roles): one mark per item |
| 39 | The chip save sheet: mixed-case title, raw diff, NOT NOW | [Person-only writes](#person-only-writes) |
| 40 | The over-cap save, which can't be undone, looks like any save | [Screen by screen](#15-screen-by-screen): Loadout |
| 44 | The Loadout's preview chips look real | [States](#6-states): previews muted and faded |
| 45 | Settings that can't be changed, or that copy a command | [Screen by screen](#15-screen-by-screen): Settings |
| 49 | One Settings pane holds six things over three screens | [Screen by screen](#15-screen-by-screen): Instincts |
| 53 | The skill switch's sheet: raw keys and paths, the knob moves late | [Person-only writes](#person-only-writes) |
| 54 | Four empty patterns on one pane | [States](#6-states): one `StateBlock` per space |

## Goals

*   **One written system.** Every rule a screen needs is in this document. Where a screen differs, the screen is wrong, or this document changes first.
*   **Components that carry the rules**, so a screen can't break them by accident:
    *   `Button`, in three tiers and a primary flag;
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
    *   the raw detail, behind Details only.
*   **Buttons that act.** A button names its result and does it. Copy is a Quiet action inside Details, for people who want the command. A switch switches.
*   **States everywhere.** Every view that loads has the five states of `Loadable` ([States](#6-states)): loading, ready, empty, failed and stale. Controls have their own running and done states ([Buttons and controls](#5-buttons-and-controls)). Skeletons match the loaded geometry, so nothing moves when data lands.
*   **A check that enforces the machine-checkable rules,** as `cargo test`, with a debt list that only shrinks:
    *   banned copy;
    *   "Copy command" as a label;
    *   state colour on text;
    *   colour literals outside `tokens.rs`, `ui/icons.rs` and `ui/map.rs`;
    *   empty and error scenes that don't draw a `StateBlock`;
    *   spacing number literals written in a call.
*   **The map earns its place.** See [Decisions](#decisions).
*   **Every high finding of the audit fixed,** as traced in [The Problem](#the-problem).
*   **Every screen rebuilt to the system before 1.0 is published:** Home, Search, Loadout, and each Settings pane.

## Non-Goals

*   **A look of its own.** The look is [app-console.md](app-console.md)'s, as the founder revised it on 11 December 2026. This document sets the rules for using it.
*   **Building Memory.** Its tab stays hidden until Memory is built.
*   **A Settings window separate from the main window.** The audit raises it (HIG). It is 1.x work, listed under Future Improvements. The menu bar has shipped ([app-console.md](app-console.md#keys)).
*   **Changing a record format or the security model.** No file on disk changes shape, and desktop.md's person-only actions stand.
*   **New engine features.** The engine changes in scope are the ones the screens need ([the engine pull requests](#the-engine-pull-requests)). On the read side: the coverage report says which rows are git repositories (a new `repository` key in `cyber doctor --coverage --json`, which readers that don't know it ignore); one shared function classifies a nightly-run failure, and doctor words a usage limit as a warning; doctor's lateness rule becomes a public function, unchanged. `doctor::run_for` lets the app run the checks with the `cyber` binary it found. On the write side: `lessons::restore` with `cyber lessons restore`, so a dismissal can be undone (a dismissed rule goes straight back to waiting, without waiting for `REOPEN_AFTER` more sessions); `chips::turn_on` with `cyber chip on`, so the app can turn chips on behind the person sheet; and `settings::apply` refuses a file changed since it was planned.
*   **Setting default chips from the app, and automatic keeping.** desktop.md puts both in 1.x, and this document keeps them there. The panel shows a repository's default chip; changing it stays in the terminal ([Future Improvements](#future-improvements)).

## What changes and what stays

**Stays as app-console.md sets it:** the frame, Home's arrangement and the map's geometry (except where [The map](#13-the-map-triage-by-place) changes them); the colour tokens and their contrast; motion; one-point hairlines; the focus ring; accessible names in sentence case; and "↗" after a button that opens something outside the app. The look itself, as amended on 11 December 2026, is app-console.md's ([Type](app-console.md#type), [Shape](app-console.md#shape), [Components](app-console.md#components)), and this document does not state it again.

**Changes from app-console.md:**
*   `space::GAP` (14) and `MARGIN` are retired for the scale in [Space](#3-space).
*   Memory's tab was hidden until Memory was built; it now shows, between Home and Chips.
*   The window is a sidebar and a toolbar, not a rail and a top bar ([Screen by screen](#15-screen-by-screen)).
*   Toasts move from the bottom right to the bottom centre.
*   The map: real repositories only, linear heights, no streets, and the repository panel ([The map](#13-the-map-triage-by-place)).

**Changes to desktop.md:**
*   **"What 1.0 ships":** the auto-keep switch, which copies a command today, is hidden until automatic keeping ships, as desktop.md's 1.0 table already says.
*   **"States":** search's empty result becomes a `NoResults` block instead of "Nothing found".
*   **"Long jobs" and "What the app reads and writes":** the checks run in the app's process through `doctor::run_for`, not as a child. One runner spawns the engine; in 1.0 that is `cyber dream`, `cyber schedule install` after the nightly run's time changes, and Terminal for `cyber init`. The other long jobs join it when they ship.
*   **"The engine the app uses":** the lookup tries the home's `bin-path` first and `~/.cargo/bin` last, around desktop.md's `~/.local/bin` and Homebrew.
*   **The Loadout's first use:** with chips off, a `FirstUse` block, "Chips are off", with Turn on chips, replaces the faint sockets. Turning chips on is person-only, as chips.md has it, so it takes the person sheet and a new engine function, `chips::turn_on`, with `cyber chip on` as its CLI caller.
*   **The 1.0 timeline:** the tag waits for this document's app pull requests and an empty debt file, rather than desktop.md's two days.
*   **"Person-only actions"** gains turning chips on, which chips.md already leaves to the person. Its sheet gets this document's look ([Person-only writes](#person-only-writes)).
*   **"App preferences":** appearance is stored in the app's macOS preferences domain through `NSUserDefaults`, so no `prefs.rs` file write is needed. Open at login registers the app with `SMAppService`.

## Decisions

The founder answered the open questions on 10 December 2026, asking for the fullest version of each. This document applies the answers as:

*   **The map does triage by place, and shows what Cyber learned in each place.** Three directions were considered: A, the map as the place to act on what needs the person, repository by repository; B, the map as a picture of what Cyber learned and where; C, removing the map for a list. The founder took A, with B's idea brought into the panel's Learned here. A measurement made during the review (in [The map](#13-the-map-triage-by-place)) showed that today's rules rarely name the place they came from, so 1.0 builds the part of A the data supports: real repositories, misses on the map, and a panel per repository. Rule counts on the plates, lines between places, and setting a default chip by dragging wait for the data and the engine change they need ([Future Improvements](#future-improvements)).
*   **The look.** On 10 December the founder kept square controls and uppercase Geist Mono labels. On 11 December he reversed both, because the labels and corner brackets read as generated rather than designed: sentence-case Geist on one scale, continuous corners, filled Mac buttons. [app-console.md](app-console.md) records that look, and this document does not state it.

## Critical User Journeys (CUJs)

### CUJ 1: The nightly run hit a usage limit

*   **Given:** the nightly run is scheduled for 02:00. Last night's run stopped at Claude's 5-hour usage limit, which reset at 05:00.
*   **When:** the person opens the app at 09:00.
*   **Then:**
    *   The status card's dot is warn, not bad: nothing is broken, and the next run recovers without the person.
    *   It reads "Last night's run stopped at Claude's usage limit". The next line reads "The limit has reset. Cyber runs it again at 02:00 tonight."
    *   The card has one action, Run now. It stays enabled. A dead button is never shown.
    *   Had the person opened the app before 05:00, the line would read "The limit resets at 05:00. Cyber runs it again at 02:00 tonight.", and Run now's tooltip would say a run before 05:00 may stop the same way. If the next scheduled run falls before the reset, the line says so: "Tonight's 02:00 run may stop the same way."
    *   Details shows the model's own message.
    *   Show checks stays a quiet action, for the full list.

### CUJ 2: A repository misses its memory

*   **Given:** two of the last 14 days' sessions in `acme/api` started without their memory, because the hook failed.
*   **When:** the person looks at Home.
*   **Then:**
    *   The `acme/api` block has a bad ring; the coverage field's caption keys it ("Missed their memory", shown only when a day has a miss).
    *   The person selects the block, and the panel's Needs you here lists the two sessions: when each ran, the agent, and the reason in plain words ("The hook timed out"), with Check hooks.
    *   Below them are the rules waiting whose evidence names a session here, each with Keep and Dismiss. Keep and Dismiss act at once, and each toast offers Undo.
    *   Learned here lists the rules kept from this repository's sessions, each with the note it went into.
    *   Default chip shows the chip new sessions here start with, or "None".

### CUJ 3: Rules wait

*   **Given:** 79 rules are waiting.
*   **When:** the person opens Needs you in the tab strip.
*   **Then:**
    *   The need card reads "79 rules wait for you" with Review rules, which opens the Rules waiting sheet on the newest one.
    *   The sheet shows one rule at a time, as a card. The header holds the title and Done. The card has the rule's heading and its whole text, where it came from (a repository, or "from Claude Code's memory"), when it was drafted, why it waited and the note it would go into.
    *   The footer's leading edge says where the person is ("2 of 79") with previous and next. Its trailing edge holds Dismiss, a ✕ in the bad tone, and beside it Keep, the sheet's one Primary, which Return presses.
    *   Keep of a rule that goes into a note says so in the toast ("Added to your Auth note"), with Undo, which takes it out of the note and puts it back to waiting.
    *   Dismiss does not ask first; its toast's Undo puts the rule back.
    *   After either, the card leaves and the next one comes in. Undo brings the rule back as the current card.
    *   When none is left, the sheet says "You're all caught up" with Done.

### CUJ 4: The first open

*   **Given:** a new home with no sessions.
*   **When:** the app opens.
*   **Then:**
    *   Home shows one empty state on the map: a muted preview of three blocks, the headline "Your repositories appear here", the sentence "Each block is a repository your agents work in.", and one action, which is the next step (for example Set up hooks).
    *   The zoom buttons and the coverage panel are hidden. The tab strip keeps its frame, with its own empty lines.
    *   There is no second headline.
    *   When the home has sessions but all of them ran outside git repositories, the block says "Sessions ran outside repositories" (`NotHereYet`), with how many, in place of "Your repositories appear here".

### CUJ 5: A Settings change

*   **Given:** General's "Open at login" is off.
*   **When:** the person presses the switch.
*   **Then:**
    *   The knob moves at once, and the switch shows running until the login item is registered.
    *   If it fails, the knob goes back and the row says, in one sentence, why, with Try again.
    *   No command is copied, and no sheet opens.

### CUJ 6: A skill switch

*   **Given:** Claude Code's `design` skill is on.
*   **When:** the person presses its switch in Instincts.
*   **Then:**
    *   A skill's switch is person-only, so the person sheet opens: "Turn off design for Claude Code" (the skill keeps its own case), one sentence ("New Claude Code sessions won't load it."), the settings file behind Details, and Cancel and Turn off. Return presses Cancel.
    *   The knob stays on until Turn off is pressed, then moves.
    *   The toast offers Undo, which opens the undo's own sheet.

## Technical Plan (Architecture)

The rules below are the system. Each names the component that applies it. A screen draws only with these components and the tokens.

### 1. Colour roles

The tokens in `tokens.rs` stay as app-console.md set them. This adds what each colour may be used for:

| Role | Tokens | Where it may appear | Where it may not |
|---|---|---|---|
| Ground and surfaces | canvas, frame, well, raised | Backgrounds, by depth: canvas < frame < raised; well is inset | None |
| Ink | text, muted, faint | Text: text for content, muted for secondary lines, faint for hints and timestamps beside muted text | Faint as the only difference between two items |
| The person and the primary | bright, bright ink | The primary button, the person's marks (kept-rule nodes, the selected block's outline, the leader line), hero numerals | Decoration |
| State | ok, warn, bad | One dot, ring or shaped status icon per item, beside or around the thing it is about; a default chip's lit LED ([app-console.md](app-console.md#colour)) | Text, fills, edges of controls, healthy rows |
| Neutral state | faint dot | Off, unknown or not measured | None |

The state rules:
*   **State is shown by exception.** A healthy row has no dot. A list where everything is fine shows no marks, and the section's title may say "All 8 installed".
*   **One mark per item.** When two states apply, the worse one shows, and the words name both.
*   **Never colour alone.** The words beside a mark name the state.
*   **The meanings:**
    *   **ok:** confirmed working, shown only where its absence would be news, such as the sidebar's hooks reading, and a default chip's LED.
    *   **warn:** needs attention soon, but nothing is lost: over a budget, a run deferred, a check that warns.
    *   **bad:** something is lost or broken now: a missed session, a failed write, a chip that delivers to nobody.
*   **Validation** leads with a warn status icon, and its words stay in the text colour. A valid value shows nothing at all.

### 2. Type

The type scale is [app-console.md's](app-console.md#type): sentence-case Geist on one scale, with Geist Mono only for what is literally typed (paths, commands, ids, raw detail). Screens take their styles from `ui::ty` and no other. What this document adds:

*   Every number that changes in place uses tabular digits.
*   Names from the person's files keep their case everywhere.
*   A state block's headline is `ITEM` (20, 600) in the full size and `TITLE` (13, 500) in the compact size ([States](#6-states)).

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
*   The check fails on a number literal written in a spacing call, such as `.gap(8.0)`. It does not see a named constant, so a few off-scale steps live in `tokens::space` (`TIGHT` 2, `SNUG` 6, `COZY` 10) and some files keep their own (`CARD_GAP`, `ROW_H`). The exceptions are `tokens.rs` and the drawings in `ui/map.rs` and `ui/coverage.rs`, which keep their own geometry.

### 4. Shape and corners

[app-console.md's Shape](app-console.md#shape) owns this: continuous corners, 6 points on controls and 10 on panels, cards, sheets, toasts and boxes; no brackets; a floating piece is a panel with a shadow; the scrim is the canvas at 60%. The rules this document adds:

*   **A shadow goes only under a floating card or a sheet.** Inline panels, the status and coverage cards, the tab strip and boxes have hairlines or a fill only.
*   **One floating thing at a time marks the person's focus.** On Home, while a block is selected, the repository panel opens under the status card and the leader line points to it. With no block selected, the left column shows the status card alone.

### 5. Buttons and controls

`ui::button::Button::new(t, key, label, Tier)` (the tokens, the element's stable key for tests and focus, the words and the tier) draws every button. `Tier` has three values: `Secondary`, `Quiet` and `Destructive`. Primary is a flag on the button, not a tier. It is set only through a function private to `ui`, which `ui::button::screen_primary` (a function returning that button) calls for a screen and `Modal::primary` for a sheet. The `scene-primary` rule of [The check](#14-the-check) is what stops a second one. How a button is drawn is [app-console.md's](app-console.md#components). The tiers:

| Tier | Look | Rule |
|---|---|---|
| Primary (the flag) | Bright fill, bright ink | At most one per view (the screen, or a sheet while it is open). It is the Return default in a sheet, except the person sheet, which has none. |
| `Secondary` | A filled Mac button | Other actions in a card or sheet (Keep, in the panel's rows), and a person sheet's Cancel |
| `Quiet` | No frame; muted words, underlined with a raised fill on hover | Row actions, Copy, Details, Cancel in a row, "N more" links |
| `Destructive` | Drawn like Secondary, with no mark | An action that can't be undone. It is never Primary, and it always confirms once in place |

One exception, at the maintainer's request: a waiting rule's Dismiss is a ✕ icon in the bad tone (`ui::button::Dismiss`), with a tinted fill on hover and a deeper one pressed. It is not a `Destructive` button and it does not confirm, because Undo in the toast puts the rule back. It stands just before Keep wherever the two appear: in the Rules waiting sheet's footer, in each rule row in the repository panel and on the Keep step's card, so the two choices about one rule sit together. Its tooltip is "Dismiss", with its key (⌫) in the sheet.

The rules for every tier:
*   **The label** is a verb and an object, at most three words, in sentence case: Run checks, Turn on chips, Keep, Write rule. "Copy command", "OK", "Yes" and "Not now" are banned. A shortcut goes in the tooltip, never the label.
*   **The states:**
    *   **hover:** `bright_hover` on Primary, `button_hover` on Secondary and Destructive, `raised` on Quiet;
    *   **press:** `press_fill`, the step past hover (a step lighter in the dark theme);
    *   **disabled:** faint words on a half-strength fill, no hover, and a tooltip that says why;
    *   **running:** the label is replaced by "Running" and rune-kit's `Loader`, and the button is disabled;
    *   **done:** the label returns. The result shows where the action said it would.
*   **Sizes:** regular, and compact (inside rows).
*   **Placement.** In a sheet's footer, Cancel sits before the confirm, and the confirm sits on the trailing edge, including when it can't be undone. In a card's action line, the Primary sits rightmost, then Secondary, then Quiet. In a row, actions sit in the trailing column. A waiting rule's Dismiss is the exception to both: it leads, and Keep trails.
*   **Icon buttons** (`ui::button::icon_button`) stand alone only where the meaning is known: the sidebar toggle, the toolbar's search when the sidebar is hidden, the map's zoom, and a copy button. Each has a tooltip with its name and key, and an accessible name.
*   **A switch changes the setting at once,** unless the change is person-only.
    *   The knob moves on press.
    *   The write runs off the UI thread.
    *   On failure the knob goes back and the row shows one sentence, with Try again.
    *   The only sheet a switch opens is the person sheet, for a change that is person-only. The knob stays where it was until the person confirms.
*   **Every action does the thing on the person's press,** behind the person gate ([Terms](#terms)):
    *   **Short writes run in the app's process,** through the cyber-core functions the CLI calls. That is desktop.md's rule, and it is unchanged: `chips::write`, `chips::undo`, `skills::set` and `skills::undo`, `lessons::keep_rule`, `lessons::dismiss`, `lessons::undo` and `lessons::restore`, `hooks::install_file` (Set up hooks: it calls it for each agent's settings file, after `hooks::status_all`, where desktop.md's table has `hooks::install`), and config writes through `settings::plan` and `settings::apply`. Each config write plans from the file's bytes, and applying refuses when the file changed since, so a CLI write in between is never lost. A refused write shows its error sentence, and the app does not plan again by itself.
    *   **The checks run in the app's process too,** off the UI thread: `doctor::run_for(cfg, ws, cyber)` returns typed rows, so nothing parses doctor's text. It is `doctor::run` with the `cyber` binary the runner found passed in, because in the app's process the current executable is the app, and the scheduled job's binary check would otherwise report a false mismatch.
    *   **The nightly run is a child process** of the `cyber` binary, through one runner. The runner finds `cyber` from the home's `bin-path`, then `~/.local/bin`, then Homebrew's `bin`, then `~/.cargo/bin`, never from `PATH`. The nightly run holds no lock of its own today, so the app refuses only a second start of its own run ("Already running"); a scheduled run starting at the same moment is not detected, and a lock for the nightly run is a Future Improvement. It is never killed for time. Quitting the app leaves it running, and the app reads its report when it next opens.
    *   **The schedule** is reinstalled by the runner after a write to the nightly run's time lands: `cyber schedule install`, with fixed arguments, so the launchd job moves with the setting.
    *   **A command that needs a terminal** (`cyber init`) is opened in Terminal by the runner, through `osascript`. macOS asks the person once to let Cyber control Terminal. On success a toast says "Opened cyber init in Terminal". If they refuse, a failure toast (`CommandFailed`, "That didn't finish") has no retry button, and its Details hold `osascript`'s error. The person presses the step again.
    *   **What a run leaves:** the runner keeps a run's exit code and the last 4 KB of its standard error, which become the failure's Details. Standard output is discarded. The runner writes standard error to a temporary file in the system's temp folder (`cyber-app-<pid>-<args>.stderr`), the one file the app writes outside the home, which `app/clippy.toml` allows by an attribute. When a run ends, the app reads the home again, so the status card speaks from the run's report, not from the process.
    *   **The runner is the app's only place that starts a process.** `app/clippy.toml` bans `std::process::Command::new` everywhere else in the app, as it already bans file writes, and `tests/read_only.rs` (`only_the_runner_spawns_a_process`) checks it. The engine functions the app calls start their own few programs (`git`, `launchctl`, `plutil`, `claude --version` and the login shell), as listed in [Risks and Mitigations](#risks-and-mitigations).
    *   **Copy is a Quiet action inside Details,** never the only action. The exception is a search row, where Copy is the only action today.
#### Person-only writes

desktop.md's "Person-only actions" stands as written. This document changes only how its sheet looks.
*   **Which writes, in 1.0:** turning chips on; saving a chip and undoing a save; a skill's switch and its undo. Turning automatic keeping on and setting a default chip are person-only too, and take this sheet when they reach the app.
*   **What they take:** the person sheet. Its confirm button names the action (Turn on chips, Save chip, Undo save, Delete chip, Turn off or Turn on for a skill, Put back skill) and is not the Return default. Only its handler builds `PersonConfirmed::sheet(action, agent, headless)`, after the click, bound to what the sheet showed. `Modal::person_only(cancel, confirm)` puts Cancel, then the confirm, on the trailing edge. Cancel is Secondary and takes Return and Esc, and a person sheet has no Primary. A confirm that can't be undone (a save over the cap, and Delete chip, which undoes a save that created the chip) is Destructive, and the sentence says so.
*   **What the sheet shows:** a title naming the action and its target, one sentence on what changes, the change itself where there is one (a chip's diff with added and removed lines marked, from the old text to the new), and Cancel. Paths, setting keys and commands are behind Details.
*   **After it:** a toast says what changed, with Undo when an undo exists. Undo opens the undo's own person sheet, because an undo is a write too; the toast that says it was undone comes only after that sheet's confirm lands.
*   **Turning chips on** (`chips::turn_on`) creates `$CYBER_HOME/chips/`. Its sheet reads "Turn on chips" and "New sessions can start with a chip you make here, and agents can ask for one by name." It has no undo in the app; turning chips off is removing or renaming the folder, as chips.md's rollback says.
*   **Everything else** is one press: a rule's keep, dismiss and undo, the schedule, appearance and launch at login.


### 6. States

Every view that loads is a `Loadable<T>`:

```text
Loadable<T> = Loading { since } | Ready(T) | Empty(EmptyKind) | Failed(AppError) | Stale(T, AppError)
```

One generic `ui::state::view` decides which state shows for every screen. A screen supplies its skeleton, its empty block and its ready view, and never decides which of them to draw.

**Where the states live.** `State.data` (`lib.rs`) is a `Loadable<HomeData>`, and one read fills every screen. `HomeData` holds three parts, each a `Result<T, AppError>`: `overview` (the coverage and the lessons), `settings` and `loadout`. A part could fail on its own as `Error(Section)`, but the read builds all three `Ok`, so no panel fails alone today. A read that can't start fails the whole `Loadable` as `Blocking`: a home written by a newer Cyber, an unreadable config or an unreadable index. A home with no config or no index is not an error; the app reads it as a new home. A read again while data is shown makes it `Stale` until the read lands. Search keeps its own `Loadable<Results>`, since it reads per query.

*   **Loading.** Show a skeleton with the loaded view's geometry: the same frames, and no movement when the data lands. `Loadable::skeleton_at` waits 200 ms before it shows one, so a fast read shows nothing new; `view` and search use it. The sidebar, the Loadout and Settings read a flag that the first tick sets while Home loads, and show theirs at once.
*   **Ready.** The view.
*   **Empty.** One `StateBlock`.
*   **Failed.** One `StateBlock` of the error kind.
*   **Stale.** The last good data, with a `Notice` at the top of the view, of the error's level.
*   **`Notice`** (`ui::state::notice(t, key, tone, sentence, action)`) is one line across the top of the view it is about, under its title: a status icon of the tone, one sentence, and at most one Quiet action (Try again, Details). It has hairlines above and below and no fill. It stays until its cause clears, and it can't be dismissed, because the view is still not current.
*   **Running** is a property of a control, not of a view.
*   **Freshness.**
    *   The third row of the sidebar's foot shows when the data was last read: a refresh icon, the time and "Read again". The whole row is the button.
    *   Pressing it reads again. That is the ⌘R affordance.
    *   While a read runs the row says so. The app also reads again every 20 seconds (`RELOAD_SECS`), unless paused.

`ui::state::block(t, key, kind, picture, headline, sentence, action, size)` is the one component for empty, error and not-allowed states. This document calls it `StateBlock`. `error_block` builds the error kinds on it, and `part` and `stage` pick which state a `Loadable` shows.

*   **Kinds**, after the founder's empty-states standard (a written rule shared across the founder's apps, not in this repository):
    *   `FirstUse`: nothing has happened yet ("Your repositories appear here");
    *   `Cleared`: the person has dealt with everything ("No rules wait here");
    *   `NoResults`: a search or filter matched nothing;
    *   `Waiting`: something is on its way from someone else, such as the first nightly run;
    *   `NotAllowed`: the person gate refuses the action, as in an agent-started app. Only the `parts` scene draws it. Refusals on a screen are a disabled button's reason or a toast;
    *   `NotHereYet`: the feature is not built, such as Memory, or the thing is not here yet, as for Home's "Sessions ran outside repositories";
    *   `Error(Level)`: the error system's states.
*   **Pictures** (`Preview`) are muted previews built from the app's own pieces, level, at 45% ink, behind a fade, so they can't be mistaken for real content:
    *   `Blocks`: three map blocks;
    *   `Cards`: the tab strip's cards;
    *   `Chips`: three chip sockets;
    *   `Rows(n)`: settings or table rows;
    *   `Results`: search rows;
    *   `Sheet`;
    *   `Notes`.
*   **Copy:**
    *   The headline has 2 to 5 words and invites or states a plain fact. "Nothing yet", "No data", "No results found", "Oops" and "Looks like" are banned.
    *   At most one sentence follows.
    *   There is at most one action, and it does the job right there.
*   **Sizes:**
    *   `Full`: centred in the space it owns;
    *   `Compact`: centred, a 14-point headline with an optional sentence and action, or a picture beside the words, for a section inside a page. A compact error block leads with its status icon; the others have no icon.
*   **One empty state per space.** When a whole screen is empty, its panels show their frames and a compact line, and only the main space shows a full block.

### 7. The error system

Every error the app shows is an `AppError`: a code and the raw detail, shown only behind Details. One presentation table maps each code to its level, tone, headline, sentence and action, and is tested case by case.

**Classified once, in the engine.** A nightly-run failure is classified by a cyber-core function beside the dream report, `dream::report::classify(error, at, offset)` (the message, when the run happened, and the machine's zone at that time): a usage limit (with its reset time when the message gives one) or another failure. `cyber doctor` and the app (through `ui::error::classify_dream`) both call it, so they say the same thing. Lateness is a different question, answered from the time of the last run and whether a schedule is installed, not from an error. It stays doctor's existing rule (`LATE_HOURS` 26, `FAILED_HOURS` 50), made public as `doctor::lateness(last_success, now, scheduled)`, which answers on time, late (a night missed by a little, warn), missed (a whole night missed, bad) or overdue (no schedule and over 36 hours, warn), and the app calls that, not a new threshold.

**When several apply.** The read collects every code that holds, and the presentation takes the list in this order:
1.  **Blocking,** which replaces the body: `AppTooOld`, then `ConfigUnreadable`, then `IndexUnreadable`.
2.  **Health,** on the status card: `HooksMissing`, `NightlyMissed`, `NightlyFailed`, `NightlyUsageLimit`, `HookFailing`, then `NightlyLate`.

The status card shows the first Health code, and its sentence names the second when there is one ("The hook also failed 3 times today."). The presentation is `ui::error::present(codes, now, next_run)`: `now` decides whether a reset has passed, and `next_run` (the schedule's next time, or none) whether tonight's run comes before the reset.

**When it was classified.** A nightly failure is classified at the report file's modified time, as `doctor`'s `last report` check does, so a reset time without a date is anchored to the night of the run.

**A reset time** comes from the model's message, anchored to when the report was written, in the machine's zone. It is kept as a full time (`resets: Option<OffsetDateTime>`), so a weekly limit names its date, and the sentence says it ("The limit resets on Friday at 09:00."). With no time in the message, the sentence says the limit resets later and Run now's tooltip says a run may stop the same way. The app maps; it never parses a model's message itself.

**Levels:**

| Level | When | Where | Component |
|---|---|---|---|
| Field | A value the person typed is refused | Under the field | `ui::error::field_error`: one sentence in the text colour, led by a warn status icon |
| Action | The person's own press failed | Where the press was: the control goes back to its state before the press, and one sentence with Try again sits beside it. A toast only when that place is gone, such as a closed sheet or a background run | The control's `ui::error::field_error` line, or `Toast::failure`: sentence, Try again, Details |
| Section | A panel or screen can't read its data. Search raises it; Home's panels don't today | In that panel's place | `StateBlock` of `Error(Section)`; with data still on screen, `Stale` and a `Notice` |
| Health | Cyber itself is not learning or not delivering | Home's status card; the sidebar's foot for hooks | The status card: dot, headline, sentence, one action, Details, Show checks |
| Blocking | The app can't work at all: the home is from a newer Cyber, or the config or the index is unreadable | The whole body | `StateBlock` of `Error(Blocking)`, Full |

**Anatomy:**
*   **The headline** says what happened, in the person's terms: "Last night's run stopped at Claude's usage limit", not "dream failed: error: usage limit".
*   **The sentence** says what it means and what happens next: "The limit has reset. Cyber runs it again at 02:00 tonight."
*   **The action** fixes it, retries it, or runs the next step. Show checks and Details are Quiet.
*   **One Primary on Home.** The status card's Health action owns it when there is one, then the toolbar's next step. A Blocking error's action is Secondary (`failure_action`). No other action on the screen is Primary. In CUJ 4 the empty state's action is the next step, so the toolbar hides its own next-step button while the empty state shows.
*   **Details** opens the raw `detail` in `MONO`, with a Quiet Copy.
*   **The tone:** bad when something is lost or broken; warn when it is deferred or recoverable without the person.

**Codes.** The first set covers every error the app shows today (the audit's list):

| Code | Classified from | Level | Tone | Action |
|---|---|---|---|---|
| `NightlyUsageLimit { resets }` | The engine's classification: a usage limit, with the reset time when the message gives one | Health | warn | Run now, always enabled; the tooltip gives the reset time |
| `NightlyFailed` | Any other dream error | Health | bad | Run again |
| `NightlyLate { overdue }` | `doctor::lateness`: late (over `LATE_HOURS`, 26) or overdue (no schedule and over `UNSCHEDULED_HOURS`, 36). The sentence names which | Health | warn | Run now |
| `NightlyMissed` | `doctor::lateness`: missed | Health | bad | Run now |
| `ConfigUnreadable` | `config.toml` doesn't parse | Blocking | bad | Open config (in the editor) |
| `IndexUnreadable` | The index can't be opened | Blocking | bad | Show checks (the checks say which file and why) |
| `AppTooOld { by }` | The home's `format.json` was written by a newer Cyber than the engine inside the app (today's check in `data.rs`). Nothing is read, so nothing is shown wrong | Blocking | bad | Update the app ↗ (opens the install page) |
| `CoverageUnreadable` | The coverage report can't be built. Declared and presented, but no read raises it today | Section | bad | Try again, in the map's place |
| `HooksMissing { agents }` | No agent has the hook | Health | bad | Set up hooks |
| `HookFailing { count, hook }` | At least one `Error` outcome in the hook log's last 24 hours, counted per hook event (today's rule in `data.rs`) | Health | warn | Check hooks (runs the coverage checks and shows which hook fails and why) |
| `CliNotFound` | The runner can't find `cyber` | Action | bad | Install Cyber (opens the install page) |
| `CommandFailed { args, code }` | A run exits non-zero; Details holds the exit code and the end of its standard error | Action | bad | Try again |
| `WriteFailed` | A chip, config or setting write fails | Action | bad | Try again |
| `SearchFailed` | Search can't read the index | Section | bad | Try again |

A `cyber` binary older than the app is not detected in 1.0: the app runs its own engine in its process, and an old binary shows up as a failed nightly run whose Details say why. Checking the binary's version is a Future Improvement.

Red text goes away. Every place that colours text bad today (the audit found six, among them the chip-name check, the Loadout's save error and the search error) becomes a field error, a toast or a `Notice`.

### 8. Toasts

`ui::toast` is the look only. The queue is `ToastStack`, from Rune's headless parts, which already shows at most three, keeps failures until dismissed (`ToastTimer::Forever`), pauses on hover and announces through a live region. The Loadout's toasts use it.

*   **What earns a toast:**
    *   a background action finishing;
    *   a reversible action (with Undo for 8 seconds; otherwise 4);
    *   an action's failure whose place is gone, such as a closed sheet or a background run (it stays until dismissed).
*   **What never does:** validation, and errors for a section, which stay in place.
*   **Shape.** A headline on one line, then at most one sentence in body type, then a footer row with the actions (Undo, Try again, Close), right-aligned. A whole sentence never goes in the headline. The button that hides a toast says Close, never Dismiss, so it is not read as dismissing a rule a second time.
*   **Icon.** The success check is for an action that completed (`Toast::done`, and Undo toasts). A neutral info mark is for a plain fact (`Toast::info`). A warning is for a refusal (`Toast::refused`, 8 seconds). The failure mark is for an error and stays until dismissed.
*   **Refusals.** An app that an agent started (`Person` holds an agent marker) shows one notice under the top bar, "Opened by Claude Code, so changes are off. Quit Cyber and open it from the Dock or Finder.", and every write control is disabled with that sentence as its tooltip. A write that is still refused shows a warning toast: "Changes are off" and the fix.
*   **With a sheet open,** toasts sit at the top of the body instead of the bottom, so they never cover the sheet's footer actions. An open sheet is modal, so a toast outside it can't be pressed: the Rules waiting sheet, whose toasts carry Undo, holds its toasts inside its own card, above it, and the sheet's Return default (`default_button`) is pressed from anywhere in it.
*   **Placement.** Bottom centre of the body. On Home it sits 66 points up (the page margin, the strip's 30-point `HOME_STRIP` and 16), and elsewhere 20. The strip is 168 points tall, so a toast on Home covers its top.
*   **Undo is per item,** as desktop.md has it. The toast offers the newest. Once the toast goes, only the Loadout's Undo save stays; a kept rule's row in Learned here has none. There is no ⌘Z for items: ⌘Z goes to a focused text field only, and items undo through the toast.
*   **Undo applies only if the item is still as the action left it.** A `Revert` holds the value before and after, and applies only while the item still reads as after. Otherwise it refuses, with one sentence: "Changed since; nothing undone".
*   **What each undo calls:**

    | Action | Undo calls | The item ends |
    |---|---|---|
    | Keep a rule | `lessons::undo`, then `lessons::restore` | Out of its note, waiting again |
    | Dismiss a rule | `lessons::restore` (new, with `cyber lessons restore <id>`) | Waiting again |
    | Turn on chips | None in the app | Chips on |
    | Save a chip | `chips::undo` (one level, person sheet) | The text before the save |
    | A skill's switch | `skills::undo` (one level, person sheet) | The value before |
*   **When half an undo lands.** Keep's undo is two writes. If `lessons::undo` lands and `lessons::restore` fails, the rule is out of its note but dismissed. The failure toast says so ("Taken out of the Auth note, but still dismissed") with Try again, which calls `lessons::restore` alone.
*   **`Undo` has three forms** in `ui::toast`. `Revert` undoes a value changed in place. `Sheet` undoes a person-only write: pressing it opens the undo's person sheet, and the toast that says it was undone comes from that sheet's confirm. `Now` acts at once, as Keep and Dismiss do.
*   **Shape.** A floating card: a hairline, a shadow and 10-point corners.

### 9. Rows and tables

*   **`SettingsRow { key, label, secondary, one_line, tip, below, trailing }`**, in `ui::rows`, with `group` for the box.
    *   The label is `BODY` in the text colour, the secondary line is `BODY` muted, and the control sits in the trailing column.
    *   Rows sit in a group: a filled box with a hairline border, 10-point corners and hairline separators between rows, under a title. A group's footer sentence is optional.
    *   A row that only shows a value puts it in the trailing column in `BODY` muted.
*   **`TableRow { key, cells, on_press, actions, trailing, external, selected }`**, drawn by `rows::table`.
    *   Columns have headers when there are three or more.
    *   Numbers and sizes are right-aligned, tabular and human: "23 KB", "1.4 MB", from `ui::rows::bytes_text`, which gives one decimal below 10 of a unit.
    *   A row that opens something is pressable as a whole, with a chevron. Its row actions are Quiet and show on hover and focus.
    *   Selection is the leading bar.
*   **Paths** are `MONO` muted, truncated in the middle (`middle_truncate`), with the whole path in the tooltip.
*   **Lists longer than 20 rows** (`FILTER_AFTER`) get a filter field above them.

### 10. Icons

`ui::icons` holds one set: Hugeicons' stroke-rounded drawings, vendored in `app/cyber-app/icons/` (26 today), at app-console.md's 1.2-point stroke and in the ink of the control they sit in ([Components](app-console.md#components)).

*   **Status icons** (done, warning, failed) carry state in toasts, notices, field errors and meters, beside the dot, the ring and the default chip's LED ([Colour roles](#1-colour-roles)).
*   **An icon stands alone** only where its meaning is known: the sidebar's toggle, search, the map's zoom, refresh and copy. Everywhere else, an icon sits beside a word.
*   **A chip is drawn as a chip**, an IC package with its letter, and from 40 points up its glyph (`ui/glyph.rs`, eight shapes chosen from a hash of the name) is etched under the letter (`ui/chip.rs`). A table row shows the glyph after the name (`rows::chip_token`). desktop.md's "Telling chips apart" stands, and app-console.md's Loadout paragraph has the drawing.

### 11. Focus and keys

These keys add to app-console.md's, which stay: the arrow keys on the map and the arrows in the tabs. Its ⌘+, ⌘− and ⌘0 row is replaced from 2026-12-12 by the one below: they size the interface, not the map.

| Key | Does |
|---|---|
| ⌘K | Search |
| ⌘1 to ⌘4 | Home, Memory, Chips, Settings. ⌘2 was kept for Memory while its tab was hidden, so no key moved when it shipped |
| ⌘R | Read again |
| ⌘, | Settings (⌘4 does the same) |
| Esc | Close the open sheet, popover or search; focus returns to what opened it |
| Return | The Primary button in an open sheet, except the person sheet's confirm |
| ← →, ⌫ | In the Rules waiting sheet: the previous and next rule, and Dismiss |
| ⌘+ (or ⌘=), ⌘−, ⌘0 | Make the interface larger or smaller, or return to 100% ([Interface size](#16-interface-size)) |
| ⌘ with scroll, or pinch, and the map's own buttons | Zoom the map, about the pointer for scroll and pinch |

While a sheet is open, the window's shortcuts and the menu bar's items (⌘1, ⌘3, ⌘4, ⌘,, ⌘K, ⌃⌘S, ⌘N and ⌘S) wait until it closes; only the sheet's own keys act. The interface size keys do not wait: they work over a sheet and over Search. ⌘N with chips off opens the Turn on chips sheet instead of a name field. ⌘S when Save is off shows a warning toast with the same reason as the button's tooltip, and does nothing when nothing changed.

The focus ring stays as app-console.md defines it. A sheet has at most one Primary, which Return presses. A person sheet has none: its Cancel, a Secondary, takes Return, and Esc closes the sheet. ⌘Z goes to a focused text field only.

### 12. Copy

*   **Plain words over Cyber's terms.**
    *   "Chips" and "Loadout" stay, since they are the product's names ([Terms](#terms)).
    *   "Base" becomes "Instructions every session gets".
    *   "Holdout" becomes "Compare with and without chips".
    *   "Dream" becomes "the nightly run".
    *   "Repository" means a git repository only.
*   **Outcomes, not commands.** A sentence says what was done, as in the toast "Opened cyber init in Terminal". A command's output and an error's raw text sit behind Details.
*   **A count names its unit.** "4 agents", "8 profiles", "1 agent learning", never a bare number beside a label that could mean either. Where two counts of different units sit near each other, the screen says how they relate ("4 agents in 8 profiles").
*   **No `·` chains of more than two facts.** No backticks, no JSON keys, no raw paths in sentences.
*   **Sentence case, no em dashes, no exclamation marks,** as before.

### 13. The map: triage by place

**What a block is.** A block is a git repository your agents worked in during the last 14 days.
*   **Real repositories only.** Coverage scopes of kind `repository-remote` or `repository-path`; a `folder` scope is not drawn. These kinds exist today: Cyber decides them when it reads a session, by walking up from its folder for a `.git` entry (a folder or, in a worktree, a file), with no `git` call. A worktree resolves to its main repository. The coverage report's `by_repository` rows carry a `repository` field ([the engine pull requests](#the-engine-pull-requests)).
*   **The name.** The coverage report names a remote by its full URL. The app shortens it (`repository_label` in `data.rs`): it drops the scheme, the host and a trailing `.git`, and keeps the last two path segments (`acme/api`); the full remote is in the tooltip. For a path, the name is the folder's name, with the parent folder added when two repositories share a name. This replaces `Block.label`'s rule today (the name, plus its key on a clash).
*   **Its folder.** A repository's folder is the `root` of the stored scope of its most recent session (by when its scope was resolved, then by session). A remote with several checkouts or worktrees uses that newest one. With no stored scope, Open in Finder is not shown.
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

So in 1.0 the map is for misses and for what was learned in a place, and rules are triaged in the tab strip's Needs you, where every rule is. New rules from the nightly run carry sessions whose places are stored, so the panel's rule lists fill from here.

**How a block is drawn.**
*   Height stays sessions, now linear against the busiest repository, so differences read.
*   The marker is drawn in bright (the text colour at full strength), against the muted blocks, so blocks are found by their tops.
*   A bad ring means at least one miss.
*   **The plate** reads the name.
*   **Plates avoid the floating panels.** Label placement treats the left column, the coverage panel, the zoom buttons and the tab strip as taken, as it treats other markers today. A plate with no free place shows only on hover and in the list box.
*   Hovering shows one line: "23 sessions · 22 got their memory".
*   The coverage field's caption reads "Last 14 days" at its left and "Today" at its right. When a day has a miss, it also keys the ring: "Missed their memory".
*   The decorative streets are removed. The ground keeps its grid.

**The repository panel.** The status card stays first in the left column. Selecting a block opens this panel under it, and the leader line points to it. With no block selected, the left column shows the status card alone:
1.  **The header:** the name, the full remote or path (`MONO` muted), and Open in Finder (Quiet).
2.  **Numbers:** sessions, got their memory, rules kept, as `STAT` with `CAPTION` units.
3.  **Needs you here.**
    *   Each missed session as a row: when it ran (`Miss.started`), the agent, the reason in plain words, and the action its reason has. The reason's words come from `Miss.reason`, with `Miss.why` as the row's tooltip:

        | `Reason` | Words | Action |
        |---|---|---|
        | `HooksOff` | You turned hooks off for this agent | None; the reason is the answer |
        | `NoHookInstalled` | No hook was installed when it started | Set up hooks |
        | `PluginNotUpdated` | The agent's plugin doesn't call the hook yet | Check hooks |
        | `HookError` | The hook failed | Check hooks |
        | `EngineTooOld` | The hook's Cyber was too old | Check hooks |
        | `NotConfigured` | Cyber had no config yet | Set up Cyber (opens `cyber init` in Terminal) |
        | `RulesOnly` | Only rules arrived, without the workspace's memory | Set up hooks |
        | `ClaimedNotDelivered` | The hook started but delivered nothing | Check hooks |
        | `NoHookRun` | The hook was installed but never ran | Check hooks |

        The words live in the app (`data.rs`), with a test that every `Reason` has a row, so a new reason fails the test.
    *   Each rule waiting from here as a row: the title, the rule, Keep and Dismiss, as in [CUJ 2](#cuj-2-a-repository-misses-its-memory). Keep calls `lessons::keep_rule` with `into_note: false`, as `cyber lessons keep` does without its flag: a rule with a target note goes into that note, and a machine-wide rule is kept without one. Undoing a keep (`lessons::undo`) takes the line out of the note and leaves the rule dismissed, which is why the undo also calls `lessons::restore`.
    *   Empty: a compact `Cleared` line, "No rules wait here".
4.  **Learned here.** Each list shows three rows, then "and N more missed", "waiting" or "kept". The rules kept from this repository's sessions, newest first, each with the note it went into. Pressing a row opens the note. Empty: a compact `Waiting` line, "No rules learned here yet".
5.  **Default chip.** The chip new sessions here start with, or "None". It is read-only in 1.0; its tooltip says it is set with `cyber config add chip_defaults`.

**Keyboard and screen readers.**
*   The map stays a list box.
*   An option's name gives its sessions and how many got their memory.
*   With a block selected, Return moves focus into its panel.

**Empty and errors.**
*   No repositories: `StateBlock(FirstUse, Preview::Blocks)`, as in CUJ 4.
*   Coverage unreadable: `CoverageUnreadable`, an `Error(Section)` in the map's place, with the status card speaking.
*   Sessions only outside git repositories: `NotHereYet`, "Sessions ran outside repositories", as in CUJ 4.

### 14. The check

Two layers. The types make the wrong code hard to write, and a test catches what the types can't.

**In the types.**
*   **State colour.** Screens don't use `ok`, `warn` and `bad` as colours. They pass a `Tone` (`crate::data::Tone`) to `ui::state` (`dot`, `ring`, the status icons `mark`, `mark_sized` and `mark_on_line`). The toast's icon and `tokens::led` draw it too. All of them go through `tone_color`, which any module in the crate can reach (`settings_view.rs`, `ui/chip.rs`, `ui/coverage.rs` and `ui/map.rs` do). The three colours are private fields of `ui::state::Marks`, so only `tone_color` reads them, and the `state-token` rule below keeps screens from reading `t.ok`. Text has no `Tone` parameter.
*   **The primary action.** A sheet takes one `primary` action (`Modal::primary`), not a footer of buttons with a flag, and Return presses it. The flag that makes a button primary is set by a function private to `ui`. A screen sets its primary through one `ui::button::screen_primary` slot. `Modal::footer` holds what sits beside it: a Close button on the Checks sheet, a Return hint on search.

**In a test.** `app/cyber-app/tests/ui_rules.rs` has eight rules, in two parts.

It reads `src/**/*.rs` as text and fails on:

| Rule | Detects |
|---|---|
| `banned-copy` | String literals that, ignoring case, are "Nothing yet", "Nothing here", "Nothing found", "No data", "No results found", "Empty" or "Cyber hit a problem", or start "Copy command", "Oops" or "Looks like" ("Nothing waits here" is allowed) |
| `colour-literal` | `hex(`, `Color::`, or any `.alpha(`, outside `tokens.rs`, `ui/icons.rs` and `ui/map.rs` |
| `spacing-literal` | `.gap(`, `.padding(`, `.px(`, `.py(`, `.h(`, `.w(`, `.height(` or `.width(` with a number literal written in the call (`0.0` passes), outside `tokens.rs`, `ui/map.rs` and `ui/coverage.rs`. A named constant passes |
| `state-token` | Any `<word>.ok`, `.warn` or `.bad` outside `ui/state.rs` |
| `scene-coverage` | A screen with no `<screen>-loading`, `-empty` or `-error` scene, counted per screen (read from the scene list in `lib.rs`) |

The text rules skip `//` lines and everything from `#[cfg(test)]` on. The second part renders every scene headless, in the dark theme, and walks each element tree. `scene-copy` fails on a banned string in any text or accessible name, which catches labels built at run time; `scene-primary` on more than one Primary in one scene (with a sheet open, only the sheet's are counted); and `scene-state-key` on a scene whose name says empty or error (`home-empty`, `search-error`) with no element keyed `state/`, which is the key `StateBlock` always gives its root. The `parts` scene, which shows every part in every state, is exempt from the one-Primary rule by name. It draws each scene at 1100×720, and the `parts` scene at 1440×1000. The screens are `home`, `search`, `loadout` and `settings`; their missing scenes started as `scene-coverage` debt, and each screen's pull request added its own.

The first run's counts went into `ui-debt.toml` as the starting debt, and the screen pull requests lowered it. The file is empty from the Settings pull request on.

**The debt file.** Known violations go in `app/cyber-app/ui-debt.toml`, counted per file and rule.
*   More than listed fails.
*   Fewer than listed also fails, until the entry is lowered. `UI_DEBT_UPDATE=1 cargo test --test ui_rules` lowers entries, and never raises or adds one. `UI_DEBT_RESET=1` rewrites the file from what the run found; it is for a change to the rule set only, and a reviewer reads its diff.
*   The goal is an empty debt file before 1.0 is published.

CONTRIBUTING's "The app's interface" links here and names the test.

### 15. Screen by screen

What changes on each screen besides Home, so each screen's pull request has a definition of done.

*   **The window: a sidebar and a toolbar.** This replaces app-console.md's rail and its section tabs in the top bar.
    *   Today: a 48-point rail with two icons, Search (which ⌘K already opens) and a bell (which only switches Home's tab). Neither is something the window lacks without it. The top bar carries the section tabs, the hooks reading and the read time, so the state of the machine sits in a row of pills far from the work.
    *   Then: the macOS split view people know from Finder, Notes and Xcode. A sidebar, 248 points wide by default and resizable by dragging its edge from 200 to 400 (see [app-console.md](app-console.md)), runs the window's full height, with the traffic lights at its top. ⌃⌘S and a toolbar button hide and show it, as in every Mac app with a sidebar; the app remembers the choice in its preferences domain. Hidden, the toolbar starts after the traffic lights. A window under 900 points wide puts the sidebar away whatever the choice, as Mail and Notes do; the toolbar button shows it again without changing the saved choice. When the window, less the sidebar, is under 900 points wide, Settings lays out compact: a narrower section list and tighter table columns.
    *   **Search** is a field-shaped button at the sidebar's top, "Search" with ⌘K at its right. It opens the same sheet.
    *   **Sections** are rows with an icon, the name and the shortcut: Home ⌘1, Loadout ⌘3, Settings ⌘,. They are one tab list, moved with ↑ and ↓. The Home row carries a count of what needs the person, a capsule in place of its shortcut. It is not drawn when nothing needs the person.
    *   **Repositories** is the map as a list: every repository the map draws, busiest first. Each row leads with a small block whose height follows its share of the busiest repository's sessions, then its name and its session count. A miss shows "N missed" in words beside a bad ring. Pressing a row opens Home with that block selected, its leader line and its panel; the selected block's row is a fill. Hovering a row lights its block. Folders outside any repository are one line at the end, "N sessions in other folders". With no repository the section keeps its title and says "Repositories appear as your agents work in them".
    *   **The status** is the sidebar's foot: the nightly run (always the configured time, "Next nightly run at 02:00"), the hooks reading (pressing it opens Home on Hooks) and the time of the last read with "Read again" (⌘R), the whole row being the button. They leave the top bar.
    *   **The toolbar** over the section holds the sidebar button, the section's name as its heading, and on Home the next step's Primary.
*   **Search.**
    *   Today: a bordered field in a bracketed card; session results that repeat one title ("Claude Code, 10 Dec" three times); snippets of raw transcript with literal `\n` escapes and no marked match; "Nothing found"; a search error in red text.
    *   Then: the field is the sheet's header, hung from the top.
    *   **A session row** is titled by its repository (the stored scope's name, shortened as on the map) and its first prompt, from `Index::openings(1, 80)`. With no stored scope, the agent and the day stand in for the repository.
    *   **A snippet** is cleaned to one line: escaped `\n` and real line breaks become spaces, runs of spaces collapse, code fences and Markdown marks go, and it is cut to about 120 characters around the match. The match is marked by weight and ink, not colour: `ROW` in the text colour, inside `BODY` muted.
    *   **More results** are a Quiet "N more".
    *   **No results** is a `NoResults` block: "No match for “query”" with the query shown (shortened when long), or "No match for these words" when the query is empty, and the sentence "Try fewer words, or one word you remember from the rule, note or session." It has no action; there is no wider search to offer.
    *   A result's row has Copy as its only action today; opening what it found is not built.
    *   Search also finds the app's places and commands, under Go to ([desktop.md](desktop.md#search)).
    *   **A failure** is `SearchFailed`, an `Error(Section)` in the results' place.
*   **Loadout.**
    *   Today: a first-use page with preview chips that look real. A chip has a size cap (the bytes a session can take), and its row carries up to two contradicting dots. Saving opens a sheet with a raw unified diff, although the save can be undone. A save over the cap, which can't be undone, uses the same sheet and the same Primary. The undo sheet's diff marks the restored text as added.
    *   Then: with chips off, first use is a `FirstUse` block, "Chips are off", with Turn on chips, which opens the person sheet and then calls `chips::turn_on`. With chips on and none made, the block says "Make your first chip", and its action is New chip. Each chip has at most one mark, by the state rules:

        | Chip state | Mark | Words |
        |---|---|---|
        | Ready | None | Its heading |
        | A default somewhere | A lit LED in the ok colour | "Default for acme/api" |
        | Over the cap | bad ring | "Over the 9,000-byte cap; sessions get none of it" |
        | Unreadable or a bad name | bad ring | The reason, as `cyber chip list` words it |
    *   Every disabled button's tooltip says why in one sentence: Save chip "Nothing changed", Undo save "Edited since the last save; undo would lose that edit". Undo save shows only while a save can be undone. A save takes the person sheet, restyled: the diff marks added and removed lines, from the old text to the new, and Cancel replaces Not now. A save over the cap can't be undone, so its confirm is Destructive and the sheet says so in its sentence, not in muted small print. After a save, the toast offers Undo, which opens the undo's sheet.
*   **Settings.** Every pane is built from `SettingsRow` groups.
    *   **General:** appearance (System, Light, Dark) is stored in the app's preferences domain through `NSUserDefaults` (`prefs.rs`, with `objc2-foundation`, already in the lock file) and applied at once. Open at login is a switch over `SMAppService.mainApp` register and unregister (`login.rs`, with the `objc2-service-management` crate, a new dependency from the same `objc2` project), whose state is read from the service, not stored. A login item that needs approval counts as on, and its row says to approve it in System Settings, under Login Items. Run Welcome again stays a 1.x item and is removed.
    *   **Agents:** one table of agents, with the columns Agent, Profiles, Hook and Last session. A mark only on an agent whose hook is missing or failing.
    *   **Learning:** the model command is a text field in a `SettingsRow`, written through `settings::plan` and `apply` on Return or when the field loses focus; a refused value is a field error. Auto-keep is hidden until automatic keeping ships.
    *   **Schedule:** the nightly run's time is a time field (HH:MM, 24-hour). A write sets `dream_at` through `settings::plan` and `apply`, and then the runner runs `cyber schedule install`, so the job moves. A value that isn't a time is a field error: "Use a 24-hour time, like 02:00." If the reinstall fails, the row says the time is saved but the job still runs at the old time, with Try again.
    *   **Advanced:** two boxed groups of `SettingsRow`s, "Cyber's home" and "Troubleshooting", with Run checks.
    *   **Instincts:** one pane held six things over about three screens. It has five groups: "Instructions every session gets" (a table with the columns File, Agent and Size, each row opening its file), "Chips" (each row opening the Loadout), "Defaults to fix" (drawn only when a default chip is broken), "Scorecard" (the holdout row) and "Skills" (filtered, grouped by agent). A skill switch keeps the person sheet, restyled: "Turn off design for Claude Code", one sentence, the settings file behind Details, and Cancel and Turn off. The knob moves after Turn off.
    *   **Memory sources:** hidden until Memory is built.

### 16. Interface size

*Added 2026-12-12.* The founder could not make the interface bigger. ⌘+ and ⌘− only zoomed the map on Home, and nothing scaled the type, the spacing, the sidebar or the cards.

*   **The steps** are Safari's: 75, 85, 100, 115, 125, 150, 175 and 200 %, clamped at both ends. 100 % is today's size, exactly.
*   **The keys.** ⌘+ (also ⌘= without Shift) is larger, ⌘− is smaller and ⌘0 is Actual Size. The View menu holds Actual Size, Zoom In and Zoom Out with those keys. Actual Size is disabled at 100 %, Zoom In at 200 % and Zoom Out at 75 %. They work on every screen, over a sheet and over Search, and nothing animates: the change is instant, the selection and scroll positions stay, and no Reduce Motion rule is needed.
*   **Everything scales together:** type, spacing, radii, icons, the sidebar's width, cards, buttons, sheets and the map's labels. It is the window's zoom (Rune's `Cx::zoom`, as a browser's page zoom), so the layout is laid out again at the new size and drawn sharp on the device's pixels; no screen and no token carries a factor. A one-point hairline stays one device pixel.
*   **The least layout holds.** The window is laid out in at least 880 × 600 points, the least size at 100 %. At a level that would leave less (200 % in a window under 1760 × 1200), the window grows to the size the level needs, as far as its screen allows, and a window that cannot grow shows the largest level that fits: the interface never clips or overlaps at a size it does not support. A window narrower than 900 points of interface puts its sidebar away, as at 100 % ([Screen by screen](#15-screen-by-screen)), so a larger size may do the same.
*   **It is remembered.** The level is a whole percent in the app's preferences domain through `NSUserDefaults`, beside the appearance and the sidebar's choice, and read at launch. A missing value, or one that is not a step, means 100 %.
*   **The map's zoom is separate.** Pinch, ⌘ with scroll and the map's own zoom in, zoom out and fit buttons keep zooming the map, within its own limits; none of them has a key. The map's buttons are named "Zoom map in", "Zoom map out" and "Fit the map" so nothing in the window shares a name with the interface's.

## Work that already exists

Three branches were written on 10 December, before this design. None is merged; each is absorbed into the app pull requests below, then closed.
*   **`app/actions`** (the runner, a doctor parser, the Checks, Rules waiting and Output sheets): the runner goes into the states-and-runner pull request for the nightly run and Terminal; the parser is dropped for `doctor::run_for`; the Checks and Rules waiting sheets are rebuilt in the Home pull request; the Output sheet is dropped, since a run's report says what happened.
*   **`app/review-fixes`** (map zoom, the coverage numeral, the rail, Memory hidden, `Modal`'s header and top anchoring, the search header, the scrim): its parts go to the parts, Home and search pull requests.
*   **`app/settings-pages`** (creating the chips folder, the base-instructions table, the Advanced grid, the skills filter): the Loadout and Settings pull requests. Its folder creation called `std::fs::create_dir_all` from the app, which `app/clippy.toml` forbids; it is replaced by `chips::turn_on` behind the person sheet.

## Risks and Mitigations

| Risk | Mitigation |
|---|---|
| Home is the largest piece | Its panel is small now that rule counts and lines between places wait for data ([The map](#13-the-map-triage-by-place)) |
| Engine functions the app calls start programs of their own: `git` (shared rules, and doctor's git and security checks), `launchctl` and `plutil` (doctor's schedule checks), `claude --version` and the login shell (the skill switch) | Each is named here and in desktop.md. None takes input from the app beyond fixed arguments. The app's own code starts processes only through the runner |
| `osascript` asks the person to let Cyber control Terminal | Asked once, by macOS, on the person's press. If refused, a failure toast says it didn't finish, with `osascript`'s error behind Details, and the person presses the step again |
| Few rules land on a place today | The map's 1.0 job is misses and what was learned there; rules are triaged in Needs you, where every rule is |
| A child process from a GUI app | The runner never uses `PATH`, runs only on a person's press, and runs only `dream` and `schedule install` (and opens Terminal for `init`); [Welcome, rebuilt](welcome-rebuild.md#the-app) adds `onboard`'s subcommands, `config add exclude_roots`, `lessons undo`, `lessons restore`, `hooks uninstall --agent` and `schedule uninstall`, each on a press. Only the end of its standard error is kept, shown behind Details, never executed |
| An undo or a config write lands after the CLI changed the same value | Undo checks the item is as the action left it and refuses with a sentence. Config writes compare the file's bytes before applying |
| The text check flags a false positive, or the debt file churns | Debt is per file and rule, lowered only by `UI_DEBT_UPDATE=1`, so a false positive is visible in review. A rule that keeps misfiring is narrowed in this document first |
| The rebuild is large: over 160 spacing literals and fourteen app pull requests | A stack in order, each green at its tip. The release waits for an empty debt file |
| The 45% previews in empty states fail contrast | They are pictures, hidden from accessibility. The headline and sentence carry the meaning at full contrast |

**Limits.** The map is drawn for up to about 40 repositories in 14 days. Past that, blocks shrink to the zoom's floor.

## Alternatives Considered

Each entry ends with one verdict: **Rejected**, **Partly taken** or **Taken**.

### Patch each screen as it is reported

*   **Pros:** each fix is small and answers the screenshot in front of us.
*   **Cons:** nothing stops the next screen from breaking the same rule. This is how the 54 problems in the audit arose: each screen followed its own section of two documents.
*   **Rejected:** the problems come from missing rules, so the fix is the rules and a check.

### Take rune_kit's stock look

*   **Pros:** consistent for free, and maintained upstream.
*   **Cons:** it loses the uppercase mono labels, square shapes and colour-only-as-a-mark that made the app recognisable, and rounds every control.
*   **Partly taken:** this was rejected on 10 December, when the problem looked like execution, not style. On 11 December the founder reversed the look ([app-console.md](app-console.md#the-look)): the uppercase labels and corner brackets read as generated rather than designed, and a Mac draws its controls in a way people already know. The app now uses rune-kit's controls, its loader and its copy button, over the app's own tokens. It keeps its own colour roles and its map.

### The map as a graph of sessions, rules and notes (option B, whole)

*   **Pros:** it shows how sessions, rules and notes connect.
*   **Cons:** it needs a new layout engine and a new view model, and with few rules it reads as decoration again.
*   **Rejected for 1.0:** with today's data few rules name a place, so it would read as decoration. Learned here in the panel keeps its idea; lines between places are a Future Improvement.

### Drop the map from Home (option C)

*   **Pros:** the least work; nothing on Home would be decoration.
*   **Cons:** Home loses the one view that answers "where": which repositories miss memory and where rules come from. A list can say it, but the panel needs a place to hang from.
*   **Rejected:** the map is the only view that groups misses and learned rules by repository, and the repository panel hangs from it.

### Round the controls to match the window

*   **Pros:** continuous corners on controls match the window's, and they are how a Mac draws a control.
*   **Cons:** it changes the look this document's first draft kept, and the clash it was meant to fix wasn't the controls' corners. It was brackets drawn inside the window's rounded corners.
*   **Taken:** rejected on 10 December, in favour of removing the brackets from window-flush chrome. On 11 December the founder chose it anyway, with the brackets gone too, for app-console.md's reasons: square corners and brackets read as generated rather than designed, and a Mac draws controls with Apple's continuous curve. Controls take 6 points and panels 10.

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

### One click with Undo for chip saves, skill switches and default chips

*   **Pros:** one less step. The audit flags confirming a reversible change, and macOS convention prefers undo to a confirmation ([CONTRIBUTING.md](../../CONTRIBUTING.md#the-apps-interface)).
*   **Cons:** these writes change what every later session gets, and the CLI asks before each. One click would make the app the easier path past the person check that desktop.md and chips.md set, and desktop.md already rejected it ("Save a chip in one click").
*   **Rejected:** the person sheet stays; this document only makes it read well.

### Only a text check, or only a clippy plugin

*   **Pros:** a text check is one test file; a clippy plugin understands structure.
*   **Cons:** a text check alone misses a colour passed through a variable, spacing held in a named constant, and labels built at run time. A clippy plugin is a second toolchain to maintain.
*   **Taken:** types where a type can make the wrong code hard to write (the primary slot, state colour through `Tone`), plus a text check and a scene walk for the rest. The debt file follows an existing pattern: a list of known violations that may only shrink.

## Non-Functional Requirements

*   **Accessibility.**
    *   The contrast thresholds in app-console.md stay, and the token test keeps checking them.
    *   Every icon-only control has an accessible name.
    *   Every toast is announced.
    *   Under Reduce Motion the toasts cross-fade, and the spinner is held still.
*   **Performance.**
    *   The per-repository join runs in the data read, off the UI thread.
*   **Safety.**
    *   Every write and run is person-gated (`Person`).
    *   Scenes and tests never run a command or write.
    *   The read-only guard (`tests/read_only.rs`) has a test for each new path: `only_the_runner_spawns_a_process`, `only_actions_writes_a_rule_or_installs_a_hook`, `only_prefs_rs_writes_the_preferences` and `only_login_rs_registers_the_login_item`.

## Future Improvements

*   A Settings window (HIG).
*   Memory, built to this system.
*   Typed progress for the nightly run (desktop.md's progress bar), from `cyber dream --json` events.
*   **Setting a repository's default chip from the app**, from the panel's Default chip row and by dragging a chip onto a block, behind the person sheet. It first needs a `repo:<remote>` scope in `chip_defaults`, so one entry covers every checkout, including worktrees made later. That is a chips.md change, and moves the item from desktop.md's 1.x list.
*   **Rule counts on the plates, and lines between places that share a rule,** once most waiting rules carry sessions with stored places. A one-off backfill of places for sessions read before places were stored would bring it forward.
*   **A lock for the nightly run,** so the app and the scheduled job never run it twice at once.
*   **Automatic keeping in the app,** with its person sheet, when desktop.md's 1.x work ships it.
*   A one-off run booked for when a usage limit resets.
*   **Detecting a `cyber` binary older than the app,** from `cyber --version` through the runner, as a Health warning with Get update ↗.

## Detailed Implementation Plan

Twenty-one pull requests open: six engine pull requests, this design, and fourteen app pull requests. The engine pull requests come from `main` and are independent of each other. The app pull requests are stacked, each on the last, in the order below. Each app pull request's tests pass at its tip, and each renders its screens in both themes at the window's default size and at its least size, 880×600 (`app/scripts/render.sh`). `ui-debt.toml` is empty from the Settings pull request on. Paths are from the repository's root.

### The engine pull requests

*   **`coverage: by_repository says which rows are git repositories`.** The coverage report's `by_repository` rows (`RepositoryRate`, in `crates/cyber-core/src/coverage.rs` and `coverage/report.rs`) gain `repository: bool`, set by `repository_of`. It is true for scopes of kind `repository-remote` or `repository-path`, and false for `folder` or no scope. Tests in `coverage/tests.rs` cover every scope kind. `docs/designs/coverage.md` documents the key.
*   **`doctor: a nightly run stopped at a usage limit is a warning`.**
    *   `dream/report.rs`: `classify(error, at, offset) -> Failure { kind, resets_at }`, over the usage-limit parsing `usage.rs` already has, tested on made-up messages in each shape it parses, with and without a reset time, and with a weekly date.
    *   `doctor.rs`: the `last report` check words a usage limit through `classify`, as a warning that names the reset; and the lateness rule becomes the public `lateness(last_success, now, scheduled) -> Lateness`, unchanged in behaviour, with `UNSCHEDULED_HOURS` (36) public beside `LATE_HOURS` and `FAILED_HOURS`.
    *   `docs/site/src/troubleshooting.md` documents the warning.
*   **`doctor: run the checks for a given cyber binary`.** `doctor::run_for(cfg, ws, cyber: &Path)` is `doctor::run` with the `cyber` binary given, for a caller whose own executable is not `cyber`. `run` calls it with `current_exe()`.
*   **`lessons: restore a dismissed lesson to waiting`.** `lessons::restore(cfg, id, now)` puts a rule back to waiting: one that was dismissed, or one whose keep was undone with `lessons::undo`. `cyber lessons restore <id>` (`crates/cyber/src/cmd/lessons.rs`) is its CLI caller, as desktop.md's rule needs. `docs/site/src/commands.md` documents it.
*   **`settings: refuse a write when the file changed after it was planned`.** `settings::apply` refuses when the file changed since it was planned, and writes nothing.
*   **`chips: cyber chip on creates the chips folder after the person's yes`.** `chips::turn_on(home, PersonConfirmed)` creates `$CYBER_HOME/chips/` (mode 0700) and nothing else; a new `Action::ChipsOn` binds the proof. It refuses when the folder exists, and a test shows a write still never creates it. `cyber chip on` (`crates/cyber/src/cmd/chip.rs`) refuses an agent's marker, says what turning chips on does, asks `[y/N]`, and only after the `y` builds the proof. `docs/site/src/commands.md` documents it.

### This design (`docs/app-system`)

*   `docs/designs/app-system.md`: this document.
*   `docs/designs/app-console.md`, `docs/designs/desktop.md`, `docs/designs/README.md` and `CONTRIBUTING.md`: the look decisions of 11 December 2026, and notes pointing here.

### The app pull requests

Stacked in this order:
1.  **The parts and the check.** The space scale, `ui::button`, `ui::state`, `ui::error`, `ui::toast`, `ui::rows` and `ui::icons`; `Modal`'s one `primary` slot and `person_only`; the `parts` scene; `tests/ui_rules.rs` and `ui-debt.toml` with the first run's debt.
2.  **States, errors, undo sheets and the runner.** `State.data` as `Loadable<HomeData>`, and `HomeData`'s parts as `Result<T, AppError>`; the toasts on `ToastStack`; undo as `Undo::Sheet`; the save and undo sheets on `Modal::person_only`; `run.rs`, the only place that starts a process, with `app/clippy.toml` banning `std::process::Command::new` elsewhere.
3.  **Home.** The join by session through `Index::scopes()`; real repositories only; the status card on the error system; the repository panel; the need cards; the Checks and Rules waiting sheets; the map's linear heights and no streets; the `home-*` scenes.
4.  **Search.** The field as the sheet's header; rows titled by repository and first prompt; cleaned snippets; `NoResults` and `SearchFailed`; the `search-*` scenes.
5.  **The Loadout and Turn on chips.** The first-use states and Turn on chips through the person sheet and `chips::turn_on`; one mark per chip; the over-cap confirm as Destructive; diffs that mark added and removed lines; a reason on every disabled button; the `loadout-*` scenes.
6.  **Settings and the login item off the main thread.** Every pane on `SettingsRow` groups; `prefs.rs` (appearance through `NSUserDefaults`) and `login.rs` (Open at login through `SMAppService.mainApp`, off the main thread); the time field and `schedule install` through the runner; the state tokens private to `ui`; `space::GAP` and `MARGIN` retired; `ui-debt.toml` empty; the `settings-*` scenes.
7.  **Readings and copy that say what is true.** A copy pass over every screen; the coverage card as one sentence over a bar per day that opens the day field; the hooks count names the profiles still missing a hook; a home whose sessions all ran outside git says so; search's no-match words name rules, notes and sessions.
8.  **Rune's frame model.** Rune is the toolkit that draws the app. The app's periodic update (`poll`) asks for one wake per timer, keyed so a repeat replaces it, and commits (redraws) only when the screen changed, so an idle app does no drawing work. The map draws from a live camera, the zoom and pan it shows while moving, and commits once when it comes to rest. The GPU is prewarmed at launch.
9.  **The sidebar.** The sidebar in [Screen by screen](#15-screen-by-screen), in place of the rail and the top bar's tabs. Before it, the hooks reading and the read time sit in the top bar; from here they are the sidebar's foot. ⌃⌘S hides it, remembered in `NSUserDefaults`; the default window grows to 1280 × 760.
10. **A finish pass.** The map's blocks built once per home and shared; one hover, press and focus recipe on every pressable thing; compact Settings beside the sidebar; chip files read off the main thread; a change the app makes always lets the next read land, so the screen shows the change.
11. **The Mac look.** Sentence-case Geist on one scale, continuous corners, filled Mac buttons, the sliding segmented control and the springing switch, as [app-console.md](app-console.md#the-look) records them.
12. **Search goes to pages and commands.** Search also finds the app's places and commands under Go to ([desktop.md](desktop.md#search)).
13. **Icons, status marks, tooltips and empty-state pictures.** Hugeicons, shaped status icons, tooltips with keycaps, and pictures in the empty states ([app-console.md](app-console.md#components)).
14. **Chips drawn as chips.** Chips drawn as IC packages that keep their glyph (the Loadout paragraph of [app-console.md](app-console.md#the-look)).

Each app pull request is done when its screens match the sections it cites and its tests pass at its tip.

### Then: the release

1.0 waits for the app pull requests and an empty `ui-debt.toml`. A v1.0.0 tag and a draft release exist; the release is not published, and no binary from it has been distributed. The tag moves to the last merge, and the draft release is rebuilt and left for the founder to publish.

### Verification Plan

*   **Each app pull request:** run `cargo fmt --all --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked` and `cargo deny check` in `app/`. **Each engine pull request:** run the workspace's checks at the root.
*   **Renders.** Every scene in both themes, at the window's default size and at its least size, 880×600 (`app/scripts/render.sh`; the `ui_rules` walk draws at 1100×720, and the `parts` scene at 1440×1000), looked at by the author and then checked by a fresh-context reviewer against this document's rules.
*   **The check** runs in CI as part of `cargo test`, and the debt can only go down.
*   **Flagged screens.** The founder reopens, in a release build, each screen in [Where each high finding is fixed](#the-problem), pressing each action.
