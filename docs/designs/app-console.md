# The app's console look

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft
*   **Date:** 2026-12-10
*   **Written against:** `main` at `9a496289` (1.0.0)
*   **Amends:** [desktop.md](desktop.md): "Look and feel" (replaced), "Components" (the rows named below), "Information architecture" (the top bar and a rail), and "Home" (its arrangement and the changes listed under [What it amends on Home](#what-it-amends-on-home)). [CONTRIBUTING.md](../../CONTRIBUTING.md), "The app's interface": the uppercase exception widens to the labels named under [Type](#type), and the same pull request lists them there.
*   **Credit:** A faithful study, at the founder's request, of a surveillance-dashboard concept shot (author unknown) that the founder shared on 10 December 2026. What it takes is the console's arrangement and craft: a top bar and a rail framed by corner brackets, a spatial view filling the window, a floating detail card tied to a marker by a leader line, tick meters, uppercase mono labels, and greys with colour only on state. Its subject, data, words, drawings and marks are not used. None of its code or media is in this repository.

## Background

The founder found Cyber.app's look ([desktop.md](desktop.md#look-and-feel): graphite glass in a bento grid, lime as the accent) generic, and asked for a look closer to a console. On 10 December 2026, after reviewing drawn mockups, the founder asked for the console look below to be built, with the person's repositories drawn as blocks on a map and the selected one in a floating card.

## What changes and what doesn't

**Changes:** the colours, type, shapes and components ([The look](#the-look)), the window's frame ([The frame](#the-frame)), and Home's arrangement ([Home](#home)).

**Doesn't change:** the data each screen reads, the flows, the keys, the person-only rules, the states, and what is in 1.0 ([desktop.md](desktop.md#what-10-ships)). The other screens keep their content. Home keeps its content except for the changes listed under [What it amends on Home](#what-it-amends-on-home). Memory's scope is not changed here: its screen is built in its own pull request and takes these components.

## The look

### Colour

Every neutral is a grey with no tint. Colour appears only on state, and only as a mark (a dot or a ring), never as a fill or on text: a state word ("MISSED 1") is in the text colour beside its coloured dot. Panels are set off from the canvas by value and a hairline. A well, an inset area, is darker than its panel in dark and lighter in light.

| Token | Dark | Light | Used for |
|---|---|---|---|
| canvas | `#080808` | `#F4F4F4` | The window behind panels; the map's ground |
| frame | `#111111` | `#E4E4E4` | The top bar, the rail, panels and cards |
| well | `#030303` | `#FFFFFF` | Inset areas: the card's drawing, inputs, the tab strip's cards |
| raised | `#1A1A1A` | `#D8D8D8` | A hovered or pressed control's fill |
| edge | `#2F2F2F` | `#CFCFCF` | Hairlines and dividers (decoration) |
| edge strong | `#6A6A6A` | `#757575` | The edge of a control: buttons, fields, pills, the segmented control |
| text / muted / faint | `#F4F4F4` / `#A0A0A0` / `#8A8A8A` | `#0B0B0B` / `#4A4A4A` / `#5E5E5E` | Text levels |
| tick lit / tick unlit | `#CFCFCF` / `#333333` | `#2A2A2A` / `#C9C9C9` | Tick meters |
| bright | `#F4F4F4` | `#0B0B0B` | What lime marked: the person's marks, the kept-rule nodes, the bell's count, the primary button's fill, the kit's accent |
| bright ink | `#080808` | `#F4F4F4` | Text on a bright fill |
| ok / warn / bad | `#5FB346` / `#D9A845` / `#E0524F` | `#2E7D1F` / `#8A6100` / `#C42B2A` | State dots and rings only |

*   **Lime is retired.** Each place desktop.md says "lime" reads as **bright**. The one primary button on a screen is bright with bright ink. `tokens.rs::kit()` seeds `rune_kit`'s accent with bright.
*   **Contrast.** Text is checked on every surface it sits on: canvas, frame, well and raised. The lowest pairs are muted on raised (dark 6.7:1, light 6.2:1) and faint on raised (dark 5.0:1, light 4.6:1). Light muted and faint differ by 1.4:1, and faint is used only for hints and timestamps beside muted text, never as the only difference between two items. A control's edge (edge strong) is at least 3:1 against canvas, frame, well and raised in both appearances. State dots and rings are at least 3:1 against every surface (the lowest, light ok on raised, is 3.6:1). Edge-coloured hairlines are decoration, not boundaries.
*   **Selection is never a fill alone.** The current section tab, the chosen segmented cell and the chosen bottom tab carry a 1.5-point underline in the text colour (at least 13:1). The keyboard focus ring is 1.5 points in the text colour, 2 points outside the control, on every focusable element: kit controls, rail buttons, section tabs, bottom tabs, cards and the map.
*   **A tick meter never carries a value alone.** Its number is always in text beside it, so unlit ticks are decoration.
*   The values live in the app's `tokens.rs`, as today. `brand/tokens.json` holds the website demo's colours and doesn't change here. The token test computes every pair above.

### Type

*   **Geist Mono, uppercase, tracked 6%,** for labels: the top bar's name and readings, section tabs, panel titles, pills, buttons, bottom tabs, table headers and the units after a number. **Geist** for sentences: the status card's second line, descriptions, a need's title, sheet bodies.
*   **Never uppercased:** commands, paths, session ids, rule ids and repository names. Fix commands stay in Geist Mono in their own case, as today. Repository names keep their case on the map, in the detail card and in accessible names (`Acme/Web` and `acme/web` are different repositories).
*   Sizes: 10 for pills, 11 for labels, tabs and buttons, 12 to 13 for body, 15 for lead lines. Dot-matrix numerals for at most two hero numbers per screen. On Home those are the coverage percentage and the detail card's session count. Numbers use tabular digits.
*   Accessible names stay in sentence case, as desktop.md already requires for uppercase titles.

### Shape

*   **Square corners** for panels, the rail, the top bar, buttons, pills and fields. The window's own corners are macOS's. Kit controls take the kit's corner radius set to zero. A kit control that can't, if any, keeps its radius and is named in the pull request.
*   **One-point hairlines** for edges and dividers.
*   **Corner brackets** mark what is a separate piece: the top bar, the rail, Home's floating cards, sheets and the search dialog. A bracket is two strokes, 10 points long and 1.5 points thick, in the text colour. On floating cards, sheets and the dialog they sit 4 points outside the box. On the top bar and rail, which sit flush with the window's edge, they sit 4 points inside. Inline panels have hairlines only.
*   **The cut corner:** the bottom tabs have their top-right corner cut at 45° by 10 points. It is the same cut as on the mark ([cyber-mark.md](cyber-mark.md)).
*   **Shadow** only under floating cards and sheets: 0, 18, 40, black at 70% in dark; 0, 12, 28, black at 12% in light. No glass, no blur, no gradient fills. The map's vignette is the one gradient.

### Motion

Unchanged in tone: crisp. A press changes the fill within 80 ms. A newly selected repository's leader line draws in 120 ms. Zoom and a pan to bring a block into view take 180 ms. With Reduce Motion each is instant.

## The frame

```text
┌ top bar ─────────────────────────────────────────────────────────────────────┐
│ ● ● ●  [mark] CYBER      HOME  MEMORY  LOADOUT  SETTINGS        ● HOOKS 4 AGENTS │
└──────────────────────────────────────────────────────────────────────────────┘
┌ rail ┐
│ (⌕)  │  the section, on the canvas
│ (🔔) │
│      │
│ (↻)  │
└──────┘
```

*   **The top bar** spans the window's full width at its top edge, 48 points tall, in the frame colour, bracketed, and is the window's drag area. The traffic lights sit in its left end. After them, 78 points from the edge, come the mark and "CYBER". The four sections sit in the middle as uppercase tabs. On the right is one reading from real state: the hooks, with the same words, tone and dot as Home's hooks chip today ("HOOKS 4 AGENTS" in ok; "HOOKS 3 OF 4" in warn or bad; "HOOKS: NO AGENT FOUND" with a faint dot when `found` is 0). The reading opens Home with the HOOKS tab chosen.
*   **The section tabs** are a tab list. Each is a tab whose selected state is the current section, marked with the underline. Left and Right move between them and Return or Space opens one, as the section capsule did. `⌘1` to `⌘4` and `⌘,` still switch sections.
*   **The rail** runs down the window's left edge under the top bar, 48 points wide, in the frame colour, bracketed. It holds the window's tools, not the sections:
    *   **Search** (`⌘K`).
    *   **Needs you**: a bell with its count in a bright pill when anything needs the person. Pressing it opens Home with the NEEDS YOU tab chosen.
    *   **Read again** (`⌘R`), at the rail's foot: it reloads the home now instead of at the next timed reload.

    Each has a tooltip with its name and key, and an accessible name. Appearance stays with the system, as today.
*   The section fills the rest, on the canvas, with no outer margin; panels inside it keep desktop.md's spacing.

## Home

Home becomes a map of the person's repositories with panels over it.

```text
┌ top bar ───────────────────────────────────────────────────────────────────────────┐
└────────────────────────────────────────────────────────────────────────────────────┘
┌ rail ┐ ┌ ACME/WEB ─────────┐                          ┌ 99% OF SESSIONS GOT THEIR MEMORY ┐
│      │ │ [wireframe block] │      the repository map  │ ·· coverage field, 14 days ··    │
│      │ │ ● COVERED         │  ■ acme/web ──────╮      │ LEARNING FROM 4 AGENTS · 9 REPOS │
│      │ │ SESSIONS 23 ||||··│    ▟▙ ▟▙  ■ infra │      └──────────────────────────────────┘
│      │ │ GOT MEMORY 22     │  ▟██▙▟▙           │                                   (+)
│      │ └───────────────────┘                   │                                   (−)
│      │ ┌ ● CYBER IS WORKING┐                                                       (FIT)
│      │ │ 99% of sessions…  │
│      │ └───────────────────┘
│      │ ╱NEEDS YOU · 2╲╱THIS WEEK╲╱START BLOCK╲╱HOOKS╲
│      │ [ card ] [ card ] [ card ] ───────────────────────────────── scrolls sideways
└──────┘
```

### The clear area

The panels float over the map. The **clear area** is the rectangle the panels leave uncovered: right of the left column, left of the coverage panel and zoom buttons, above the tab strip. **Fit** fits the map to the clear area. Selecting a block whose marker is under a panel pans the map until the marker is in the clear area.

Below 1 040 points wide or 700 tall, the coverage panel collapses to its lead line, with a **SHOW** button that opens the field over the map as a floating card (Escape or the button closes it). The detail and status cards merge into one card, with the status as its top row. At the window's minimum size (880 × 600) the clear area is then at least 420 × 220 points.

### The repository map

*   **One block per repository** in desktop.md's repository cards' set: a repository with a measured session in the 14 days (`by_repository` with `rate.eligible > 0`, as today). Its sessions are measured sessions. No block is drawn for anything but a repository: the map shows no filler. The empty state's ghost blocks, below, are the one exception.
*   **Height** shows sessions on a square-root scale, between 12 and 96 points, so one busy repository doesn't flatten the rest. The faces have no floor lines. The exact count is in the label's accessible name and in the detail card.
*   **Placement:** repositories sorted by sessions, most first, ties by name, placed outward from the centre on an isometric grid with a street every fourth row. The order is computed when the window first loads Home and then kept for the window's life. A reload updates heights and rings in place, and a repository new to the 14 days takes the next free place at the outer end. A repository that leaves the 14 days leaves its place empty until the next window. The same data in a new window always gives the same map.
*   **A block with a miss** has a ring on its marker in the bad colour. A fully covered block has none.
*   **Markers and labels:** a square marker on top of each block. The first 12 repositories in placement order have their name beside the marker; the rest show it on hover and on keyboard selection.
*   **Selection:** pressing a block or its marker selects that repository. When Home first opens, the first in placement order (the busiest) is selected. A reload keeps the selection by name. If the selected repository leaves, the first in placement order is selected. A leader line joins the selected marker to the detail card.
*   **Zoom and pan:** **+** and **−** buttons and `⌘+` / `⌘−` (0.6× to 2×), **FIT** and `⌘0` (fit to the clear area), dragging the ground, two-finger scroll to pan and pinch to zoom. The map's state is not saved.
*   **Ground:** the canvas colour with a faint isometric grid, a stronger line on each street, and a vignette toward the window's edges.
*   **With no repository** (a new home, or nothing measured in 14 days), the map is an empty state. It shows the faint grid with three ghost blocks drawn in the edge colour, the headline "No repositories yet", and one sentence: "Blocks appear here as your agents work in a repository." It has no action, because the fix, if there is one, is the status card's.
*   **Keyboard and screen readers:** the map is one focus stop with the role of a list. Its items are the blocks, each with an accessible name such as "acme/web, 23 sessions in 14 days, 22 got their memory". Left and Up select the previous block in placement order, Right and Down the next, Home and End the first and last.

### The panels over the map

*   **The detail card** (top left, floating, bracketed):
    *   A well with the selected block drawn as a wireframe.
    *   A state pill and the repository's name. The pill is "● COVERED" (ok) when every session got its memory, otherwise "● MISSED N" (bad).
    *   Rows: **SESSIONS** in 14 days, with its number and a tick meter (covered sessions lit); **GOT THEIR MEMORY**; and **MISSED**, with its ring when above zero.
*   **The status card** (under the detail card, floating, bracketed): desktop.md's status sentence.
    *   The first line is uppercase, with a dot in its state's tone: Working, ok; Empty ("Nothing learned yet"), muted; Not working, Error and Engine too old, bad.
    *   The second line is a Geist sentence.
    *   The fix, when there is one, is the card's button.
    *   Indexing has no data in 1.0 (no ingest lock is recorded) and is not shown.
*   **The coverage panel** (top right, floating, bracketed):
    *   desktop.md's lead line ("99% OF SESSIONS GOT THEIR MEMORY", or today's words when nothing is measured yet) over the coverage field.
    *   The field keeps its meaning in the new colours: dots in tick lit and unlit, misses as bad rings, a kept-rule node in bright, today's cross.
    *   Under the field come "Not measured: …" when any agent is unmeasured, then **LEARNING FROM** with the agent and repository counts (today's tall tile's title).
*   **The zoom buttons** (right edge of the clear area, square, frame colour).
*   **The tab strip** (along the bottom): cut-corner tabs, a tab list with the chosen one underlined, then a row of cards that scrolls sideways. When Home opens, NEEDS YOU is chosen if anything needs the person, and THIS WEEK otherwise. Only the chosen tab's cards are in the element tree.
    *   **NEEDS YOU · N**: one card per item, in desktop.md's order, each with its button. "Nothing needs you" when empty.
    *   **THIS WEEK**: one card per count as Home shows them today (Kept by Cyber, Kept by you, Dismissed, Waiting), each a number in Geist Mono 22 and its word, not dot-matrix. They open nothing until Memory is built, as today. Then two cards from today's tall tile:
        *   **REPEATS AVOIDED**, reading "Not measured yet" with an empty tick meter, as the gauge does today.
        *   **AUTO-KEEP**, with today's switch, which copies its command, as a square switch.
    *   **START BLOCK**: today's content (the largest start block in the 14 days and its size), with a tick meter of the size against the budget in place of today's drawing.
    *   **SCORECARD**: the tab doesn't appear in 1.0. It arrives with [scorecard.md](scorecard.md)'s Home pull request and shows its block as cards.
    *   **HOOKS**: one card per row of Settings › Agents, with that row's name, state words and tone (all eight states, from `settings.rs::agent_row`), its last delivery, and its fix as the card's button when it has one. Home loads these rows the way Settings does.

### What it amends on Home

*   **Repository cards** become the map and the detail card. desktop.md's **Open repository** button and "rules in use / sessions today / agents seen" are not built today (`data.rs` has no data for the second group). They stay out, and the detail card has room for them when they come.
*   **Needs you** shows every item as a card in a row that scrolls, instead of three and **All N**.
*   **The tall tile** splits: Learning from goes to the coverage panel; Repeats avoided and the auto-keep switch go to THIS WEEK; the hooks chip goes to the top bar.
*   **The hooks reading** appears on every screen, in the top bar.

## The other screens

Loadout, Settings, the search dialog and every sheet keep their content and layouts. They take the new components:

*   panels for tiles;
*   square buttons and pills, and mono labels;
*   the segmented control as square cells;
*   a tick meter for each chip's size against the cap;
*   brackets on sheets and the search dialog.

The socket board's empty socket keeps its dashed edge. The start-block mark stays in the Loadout.

## Components

These rows replace desktop.md's rows of the same name, or are new. Every custom component has a plain fallback, as desktop.md requires. The first pull request checks each against Rune before the screens use it.

| Component | Built from | Used in | Fallback |
|---|---|---|---|
| **Top bar** | Custom row: traffic-light inset, mark, name, section tabs, the hooks reading | Every screen | A plain row with the same parts |
| **Section tabs** | Custom tab list of uppercase text buttons, the current one underlined; replaces the section capsule | Top bar | `rune_kit::SegmentedControl` with square cells |
| **Rail** | Custom column of square icon buttons with tooltips | Every screen | The same three buttons in the top bar's right end |
| **Panel** | Frame fill, hairline edge, an uppercase title row over a hairline; replaces the bento tile and the glass sub-card | Every screen | — (plain boxes) |
| **Floating card** | A panel with brackets and a shadow | Home, sheets, search | A panel without the shadow |
| **Brackets** | Custom: four corner strokes around a box | Top bar, rail, floating cards, sheets, search | Omitted; the hairline edge remains |
| **Pill** | Hairline box in edge strong, uppercase mono, an optional state dot; replaces the badge | Everywhere | — |
| **Button** | Square, edge strong, uppercase mono; the primary one bright. Hover: the raised fill. Press: the edge turns text colour. "↗" when it opens something else | Everywhere | — |
| **Tick meter** | Custom: 32 ticks, each 2 points wide with 1.5-point gaps; the lit count is the value's share of the whole, rounded, with at least one lit for any value above zero. A value past its budget lights all 32, puts a cursor tick a quarter taller at the budget, and adds a warn dot. Its number is always beside it. Replaces the gauge and progress bars | Home, Loadout, the editor | A plain bar of the same length |
| **Segmented control** | Square cells; the chosen cell underlined | Settings | `rune_kit::SegmentedControl` as is |
| **Tab strip** | A tab list of cut-corner tabs and a sideways row of cards | Home | Square tabs |
| **Repository map** | Custom: the isometric ground, blocks, markers, labels, the leader line | Home | **The repository list**, below |
| **Wireframe block** | Custom: one block drawn as lines in the well | Home's detail card | Omitted; the card starts with its pill |

**The repository list** is the map's fallback. It is a panel in the map's place listing one row per repository in placement order: the name, the sessions with a tick meter, and the bad ring when it has a miss. Selecting a row drives the detail card. Everything else on Home stays as specified. The first pull request proves the map's needs before Home is built on it:

*   filled polygons on a canvas;
*   pointer input on a canvas (press, drag, hover);
*   text placed over the canvas that follows zoom and pan;
*   a canvas exposing list items to the accessibility tree.

If any of these fails and has no workaround inside Rune's public API, Home ships with the repository list.

The coverage field, the dot-matrix numeral and the chip mark stay, in the new colours.

## Checks

*   **Tokens:** the token test computes every pair named in [Colour](#colour), in both appearances, and fails below the stated ratio.
*   **Renders:** `app/scripts/render.sh` renders, in both appearances:
    *   Home once per bottom tab (new scenes `home-needs`, `home-week`, `home-start`, `home-hooks`);
    *   Home at the minimum window size;
    *   the Loadout, Settings and search;
    *   from the demo home, a home with one repository, a home with 14 repositories, and an empty home.

    `check-renders.py` checks them. The renders are looked at before review.
*   **Layout tests:** Home's tests check that each element listed above is present, choosing each bottom tab in turn. They also check that the map draws one block per repository and nothing else, apart from the empty state's three ghost blocks.
*   **The map's arithmetic** is tested without drawing: placement, the kept order across a reload, heights, the clear area, hit-testing and arrow-key order.
*   **The interface rules:** the native-feel, feel, empty-states and unslop-ui checks are run on the changed screens.
*   **The faithful study:** before review, a fresh-context reviewer compares the built Home with the shared shot. The founder holds the shot outside the repository, and the reviewer is given it locally. The reviewer must find Cyber's subject, data and words throughout, and none of the shot's.

## Alternatives

*   **The console look on desktop.md's existing grid, without the map.** It has the least risk: no new drawing, no pointer input on a canvas, no new layout rules. But it keeps Home a wall of tiles, which was the complaint, and gives the repositories no place of their own. It is kept as the fallback (the repository list), so this doc costs at most the map's spike if Rune can't draw it.
*   **Keep graphite glass and change only the accent.** One token change, no new components. It doesn't answer the complaint, which was about the look, not its colour.
*   **Numbered modules around the dot field, or the start block drawn as a printout.** Each kept the bento grid and added decoration, with no new information. The map gives a new view of data Home already has.
*   **Sections in the rail as icons, views in the top bar.** Four sections read better as words than as icons, and a second row of views would be new navigation the screens don't need.
*   **Filler buildings on the map** for the look of a city. Every block would claim to be a repository, and desktop.md's rule is that nothing is drawn that isn't real.

## Risks

*   **Rune's drawing and input.** Today's canvases draw only rounded rectangles and lines, take no pointer input, and are `role("img")`. The map needs filled polygons, pointer input, text placed over the canvas and accessible items. The first pull request proves each before Home is built. If one fails, Home ships with the repository list.
*   **A sparse map.** One or two repositories make a small map. Fit centres it in the clear area, and the ground's grid keeps the space from looking empty.
*   **Being read as a copy.** The arrangement is the shot's, by request. Every word, number and drawing is Cyber's, and the final check looks for anything of the shot's.
*   **Time.** New work beyond the restyle: the rail's bell and Read again actions, the hooks reading's action, the HOOKS tab's rows on Home, the collapsed layout and the map. 1.0 is tagged by 12 December 2026. If this isn't built and checked by then, 1.0 ships the current look and this lands in 1.0.1.
