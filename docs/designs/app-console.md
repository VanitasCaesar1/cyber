# The app's console look

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft
*   **Date:** 2026-12-10
*   **Written against:** `main` at `9a496289` (1.0.0). This amendment merges into desktop.md together with its code, in whichever release that code ships.
*   **Amends:** [desktop.md](desktop.md), as follows.
    *   "Look and feel": its Colour and Type subsections are replaced, and so are the corner, glass and shadow rules in "Space and shape". Kept: its spacing, the window's sizes and breakpoints, Words, and Accessibility and keys, plus the new keys listed under [Keys](#keys).
    *   "Components": the rows named below.
    *   "Information architecture": the top bar, and a new rail.
    *   "Home": its arrangement, and the changes listed under [What it amends on Home](#what-it-amends-on-home).
*   **Amended by:** [app-system.md](app-system.md), which changes this document's look, its components and the map, as its [What changes and what stays](app-system.md#what-changes-and-what-stays) lists.

    It also amends [CONTRIBUTING.md](../../CONTRIBUTING.md), "The app's interface": the uppercase exception widens to the labels named under [Type](#type), and the same pull request lists them there.
*   **Credit:** The arrangement follows a surveillance-dashboard concept shot the founder shared on 10 December 2026 and asked to have studied closely. It takes:
    *   a top bar and a rail framed by corner brackets;
    *   a spatial view filling the window;
    *   a floating detail card tied to a marker by a leader line;
    *   tick meters and uppercase mono labels;
    *   greys, with colour only on state.

    Its subject, data, words, drawings and marks are not used, and none of its code or media is in this repository. Its author is not known. The founder keeps the source link, and if the author is identified they are credited here.

## Background

desktop.md's second job for the app is "see that it works": a glance should say whether every session got its memory, and where it didn't. Today Home answers that with a bento grid of graphite tiles. Repositories appear as small cards, and the 14 days of coverage sit in one field. The founder found the look generic, and it gives the repositories, the thing a person actually works in, no place of their own.

This design keeps Home's content and changes how it is drawn:

*   a console frame;
*   greys with colour only on state;
*   the repositories as a map, where each block's size is its sessions and a red ring marks a miss.

On 10 December 2026, after reviewing drawn mockups, the founder asked for it to be built.

## What changes and what doesn't

**Changes:** the colours, type, shapes and components ([The look](#the-look)), the window's frame ([The frame](#the-frame)), Home's arrangement ([Home](#home)), and the keys added under [Keys](#keys).

**Doesn't change:** the data each screen reads, the flows, the person-only rules, the states, and what is in 1.0 ([desktop.md](desktop.md#what-10-ships)). The other screens keep their content. Home keeps its content except for the changes listed under [What it amends on Home](#what-it-amends-on-home). Memory's scope is not changed here: its screen is built in its own pull request and takes these components.

## The look

### Colour

*   Every neutral is a grey with no tint.
*   Colour appears only on state, and only as a mark (a dot or a ring), never as a fill or on text. A state word ("MISSED 1") is in the text colour beside its coloured dot.
*   Panels are set off from the canvas by value and a hairline.
*   A well, an inset area, is darker than its panel in dark and lighter in light.

| Token | Dark | Light | Used for |
|---|---|---|---|
| canvas | `#080808` | `#F4F4F4` | The window behind panels; the map's ground |
| frame | `#111111` | `#E4E4E4` | The top bar, the rail, panels, cards, label plates |
| well | `#030303` | `#FFFFFF` | Inset areas: the card's drawing, inputs, the tab strip's cards |
| raised | `#1A1A1A` | `#D8D8D8` | A hovered or pressed control's fill |
| skeleton | `#383838` | `#BEBEBE` | Loading bars, at least 1.3:1 against frame, well and canvas (raised is too close to the frame) |
| edge | `#2F2F2F` | `#CFCFCF` | Hairlines, dividers and the map's grid (decoration) |
| edge strong | `#6A6A6A` | `#757575` | The edge of a control; a block's outline; a street |
| text / muted / faint | `#F4F4F4` / `#A0A0A0` / `#8A8A8A` | `#0B0B0B` / `#4A4A4A` / `#5A5A5A` | Text levels |
| tick lit / tick unlit | `#CFCFCF` / `#333333` | `#2A2A2A` / `#C9C9C9` | Tick meters |
| block top / left / right | `#333333` / `#222222` / `#151515` | `#FFFFFF` / `#D4D4D4` / `#C4C4C4` | A block's three visible faces |
| bright | `#F4F4F4` | `#0B0B0B` | The person's marks, kept-rule nodes, the bell's count, the primary button's fill, hero numerals, markers, the leader line |
| bright ink | `#080808` | `#F4F4F4` | Text on a bright fill |
| ok / warn / bad | `#5FB346` / `#D9A845` / `#E0524F` | `#2E7D1F` / `#8A6100` / `#C42B2A` | State dots and rings only |

*   **Lime is retired.** desktop.md mentions lime in five places. Each becomes:
    *   **The person's marks and kept-rule nodes:** bright.
    *   **The primary button:** bright, with bright ink.
    *   **The lead tile's first line:** the coverage panel's lead line, in the text colour, with its hero numeral in bright.
    *   **The status first line ("lime, or muted when not working"):** the text colour with a dot in its tone.
    *   **The style check "no lime text on a light background":** becomes "no state colour on text".
*   **The kit.** `tokens.rs::kit()` seeds `rune_kit`'s accent with bright. If a colour the kit derives from it collides (text on an accent fill, a toggle's knob on its track), the accent is seeded separately and the doc is updated. The first pull request renders each kit control to check this.
*   **Contrast thresholds:**
    *   text at least 4.5:1 against every surface it sits on (canvas, frame, well, raised);
    *   control edges, block outlines, state dots and rings at least 3:1 against what is beside them;
    *   the selection underline at least 13:1.
*   **Contrast figures:**
    *   The lowest text pairs are muted on raised (dark 6.7, light 6.2) and faint on raised (dark 5.0, light 4.8).
    *   Edge strong is at least 3.2:1 against every surface.
    *   State rings are at least 3.2:1 against every block face. The lowest is light bad on the right face.
    *   Faces themselves are close to the canvas, so a block is drawn with an edge-strong outline (3.7:1 dark, 3.9:1 light against the canvas).
    *   Faint is used only for hints and timestamps beside muted text, never as the only difference between two items.
*   **Selection is never a fill alone.** A chosen item in a row (section tabs, bottom tabs) gets a 1.5-point underline in the text colour. A chosen item in a column (the Settings section list, search results, Memory rows, Loadout sockets) gets a 1.5-point bar on its leading edge. A selected block gets a 1.5-point outline in bright. Fallback components keep these marks.
*   **The focus ring** is 1.5 points in the text colour, 2 points outside the control. It is drawn on kit controls, rail buttons, section tabs, bottom tabs and card buttons. The map draws its focus as a ring around the selected block's marker and label plate, because a ring outside the map would fall under the panels.
*   **A tick meter never carries a value alone.** Its number is always in text beside it, so unlit ticks are decoration.
*   The values live in the app's `tokens.rs`, as today. `brand/tokens.json` holds the website's colours, and the website keeps them. desktop.md's plan to write the app's values into it is dropped. The token test computes every pair above against its threshold.

### Type

*   **Geist Mono, uppercase, tracked 6%,** for labels, which here means:
    *   the top bar's name and hooks reading;
    *   section tabs, bottom tabs, panel titles and pills;
    *   the words on buttons;
    *   the status card's first line and the coverage panel's lead line;
    *   the detail card's row labels and THIS WEEK's words;
    *   table headers, and the unit after a number.

    **Geist** for sentences: the status card's second line, descriptions, a need's title, sheet bodies, empty-state sentences.
*   **Anything taken from the person's files or names keeps its case**, wherever it appears, including inside an uppercase label or button. That covers repositories, profiles, agents' folders, chips, skills, file names, commands, paths, session ids and rule ids. So: "INSTALL HOOK IN work2", "● MISSED 1 · acme/web". Fix commands stay in Geist Mono in their own case, as today.
*   **Sizes:**
    *   10: pills.
    *   11: labels, tabs and buttons.
    *   12 to 13: body.
    *   15: lead lines and the empty state's headline.
    *   22: the numbers on THIS WEEK's cards, in Geist Mono.
    *   Dot-matrix numerals: at most two hero numbers per screen. On Home they are the coverage percentage, at the head of the coverage panel, and the detail card's session count.

    Numbers use tabular digits.
*   Accessible names stay in sentence case, as desktop.md already requires for uppercase titles.

### Shape

*   **Square corners** for panels, the rail, the top bar, buttons, pills and fields. The window's own corners are macOS's. Kit controls take a zero corner radius where the Kit allows it. A kit control that can't keeps its radius and is named in the pull request.
*   **One-point hairlines** for edges and dividers.
*   **Corner brackets** mark what is a separate piece: the top bar, the rail, Home's floating cards, sheets and the search dialog.
    *   A bracket is two strokes, 10 points long and 1.5 points thick, in the text colour.
    *   On floating cards, sheets and the dialog they sit 4 points outside the box; panels keep at least 8 points from the rail and the top bar so brackets don't clip.
    *   On the top bar and rail, which sit flush with the window's edge, they sit 4 points inside.
    *   Inline panels have hairlines only.
*   **The cut corner:** the bottom tabs have their top-right corner cut at 45° by 10 points. It is the same cut as on the mark ([cyber-mark.md](cyber-mark.md)).
*   **Shadow** only under floating cards and sheets: 0, 18, 40, black at 70% in dark; 0, 12, 28, black at 12% in light. Sheets' scrim is the canvas at 60%, with no blur; this replaces desktop.md's blurred scrim. No glass, no gradient fills. The map's vignette is the one gradient.
*   **Buttons:**
    *   **Plain:** square, with an edge-strong edge and uppercase mono.
    *   **Hover:** the raised fill. On the primary button, the fill turns muted.
    *   **Press:** the edge turns the text colour.
    *   **Disabled:** faint words and an edge-coloured edge, with no hover.
    *   "↗" follows a button's words when it opens something else.

### Motion

Unchanged in tone: crisp.

*   A press changes the fill within 80 ms.
*   A newly selected repository's leader line draws in 120 ms.
*   Zoom, and a pan that brings a block into view, take 180 ms.

With Reduce Motion each is instant. If the first pull request finds the canvas can't animate frame by frame, these become instant for everyone.

### Keys

desktop.md's key map stays. These are added:

| Key | Does |
|---|---|
| `⌘R` | Read the home again now |
| `⌘+` (and `⌘=`), `⌘−`, `⌘0` | Zoom the map in, out, and fit. Home only |
| Left / Up, Right / Down, Home / End | Inside the map: the previous, next, first and last block in placement order (not screen direction) |
| Left / Right | Inside the section tabs or the bottom tabs: the previous or next tab |

## The frame

```text
┌ top bar ───────────────────────────────────────────────────────────────────────┐
│ ● ● ●  [mark] CYBER      HOME  MEMORY  LOADOUT  SETTINGS        ● HOOKS 4 AGENTS │
└────────────────────────────────────────────────────────────────────────────────┘
┌ rail ┐
│ (⌕)  │  the section, on the canvas
│ (🔔) │
│      │
│ (↻)  │
└──────┘
```

*   **The top bar** spans the window's full width at its top edge. It is 48 points tall, in the frame colour, bracketed, and is the window's drag area. `shell::TOP_BAR` changes from 56 to 48, and the traffic lights stay centred in it.
    *   **Left:** the traffic lights. The mark and "CYBER" follow them at today's offset, 20 points after the larger of the leading inset and 78 points.
    *   **Middle:** the four sections, as uppercase tabs.
    *   **Right:** one reading from real state, the hooks. Its words, tone and dot are Home's hooks chip today:
        *   "HOOKS 4 AGENTS" in ok;
        *   "HOOKS 3 OF 4" in warn or bad;
        *   "HOOKS: NO AGENT FOUND" with a faint dot when `found` is 0.

        When the tone is warn or bad, a word follows the count ("· CHECK" for warn, "· PROBLEM" for bad), so the tone is never colour alone. The tooltip and accessible name give the reason from the coverage row. Pressing the reading opens Home with the HOOKS tab chosen, with focus on its first card's button.
    *   **Before the first read:** the reading's place is empty.
*   **The section tabs** are a tab list. Each is a tab whose selected state is the current section, marked with the underline. Left and Right move between them, and Return or Space opens one, as the section capsule did. `⌘1` to `⌘4` and `⌘,` still switch sections.
*   **The rail** runs down the window's left edge under the top bar, 48 points wide, in the frame colour, bracketed. It holds the window's tools, not the sections:
    *   **Search** (`⌘K`).
    *   **Needs you:** a bell, with its count in a bright pill when anything needs the person (no pill before the first read). Pressing it opens Home with the NEEDS YOU tab chosen and focus on the first card's button, as desktop.md's bell moved focus to Needs you.
    *   **Read again** (`⌘R`), at the rail's foot: it reloads the home now instead of at the next timed reload. While a read runs it shows its pressed state and doesn't start another.

    Each has a tooltip with its name and key, and an accessible name. Appearance stays with the system, as today.
*   **The section** fills the rest, on the canvas, flush against the top bar and the rail. Panels inside it keep desktop.md's 20-point margin and 14-point gaps.

## Home

Home becomes a map of the person's repositories with panels over it.

```text
┌ top bar ───────────────────────────────────────────────────────────────────────────┐
└────────────────────────────────────────────────────────────────────────────────────┘
┌ rail ┐ ┌ acme/web ─────────┐                          ┌ 99% ───────────────────────────┐
│      │ │ [wireframe block] │      the repository map  │ OF SESSIONS GOT THEIR MEMORY   │
│      │ │ ● COVERED         │  ■ acme/web ──────╮      │ ·· coverage field, 14 days ··  │
│      │ │ SESSIONS 23 ||||··│    ▟▙ ▟▙  ■ infra │      │ LEARNING FROM 4 AGENTS · 9 …   │
│      │ │ GOT THEIR MEMORY 22│ ▟██▙▟▙           │      └────────────────────────────────┘
│      │ └───────────────────┘                   │                                   (+)
│      │ ┌ ● CYBER IS WORKING┐                                                       (−)
│      │ │ its sentence…    │                                                     (FIT)
│      │ └───────────────────┘
│      │ ┌──────────────────────────────────────────────────────────────────────────┐
│      │ │ NEEDS YOU · 2╲ THIS WEEK╲ START BLOCK╲ HOOKS╲                               │
│      │ │ [ card ] [ card ] [ card ] ─────────────────────────────── scrolls sideways │
└──────┘ └──────────────────────────────────────────────────────────────────────────┘
```

### Sizes and the clear area

*   **Full layout** (1 040 points wide and 700 tall, or larger):
    *   the left column (detail card over status card) is 280 points wide;
    *   the coverage panel is 320 wide;
    *   the zoom buttons are 28-point squares in a column along the section's right margin;
    *   the tab strip is 156 tall: 30 for tabs, 112 for cards, 14 between.
*   **Collapsed layout** (smaller):
    *   the left column is one 260-point card, with the status as its top row and the detail below;
    *   the coverage panel collapses to its lead line, 36 tall, with a **SHOW** button that opens the field as a floating card over the map (Escape or the button closes it).
*   **The clear area** is the part of the section the map should keep its selected block in: the section, minus the margin and the left column on the left, the tab strip at the bottom, and a 64-point gutter on the right for the zoom buttons. The coverage panel floats over its top-right corner.
    *   At the default window (1 100 × 720) the clear area is about 668 × 484 points.
    *   At the minimum (880 × 600) it is about 468 × 364.
*   **Fit** fits the whole map into the clear area, within the zoom's limits (0.6× to 2×), and centres it. When the map is larger than the clear area at 0.6×, Fit centres the busiest block and panning reaches the rest.
*   **Keeping the selection in view:** selecting a block whose marker is outside the clear area pans the map until it is inside.

### The repository map

*   **Which repositories.** One block per repository in desktop.md's repository cards' set: a repository with a measured session in the 14 days (`by_repository` with `rate.eligible > 0`, as today). Its sessions are measured sessions.
*   **Identity.** A repository is identified by its folder's name and key (`coverage.rs` keeps two folders of one name apart by key). `Repository` in `data.rs` gains `key`. Where two shown repositories share a name, the label and accessible name add the key.
*   **Nothing else is drawn.** The map shows no filler. The empty state's ghost blocks, below, are the one exception.
*   **The grid.** Cells are integer coordinates (x, y), with the centre at (0, 0). On screen, x runs down-right and y runs down-left. A cell is 56 × 28 points at 1×. A block's footprint is 40 × 20 points, centred in its cell.
    *   **Street:** every cell with y ≡ 2 (mod 4). Streets hold no block and are drawn as an edge-strong line along the row.
    *   **Placement:** the other cells are ordered by ring (the larger of |x| and |y|), then by |x| + |y|, then by y, then by x. The nth repository in placement order takes the nth cell.
*   **Height.** Height in points at 1× is `12 + 84 × √(sessions ÷ busiest)`, where busiest is the largest session count on the map. It scales with zoom. The faces have no floor lines; the exact count is in the accessible name and the detail card.
*   **Drawing.**
    *   A block is three faces in the block tokens, outlined in edge strong.
    *   On top sits a 6-point square marker in bright.
    *   A block with a miss has a 1.5-point ring in bad around its marker, 3 points out. A fully covered block has none.
    *   The selected block has a 1.5-point outline in bright.
    *   The leader line is 1 point in bright.
    *   The ground is the canvas with the grid in edge.
    *   The vignette darkens the canvas toward the window's edges to black at 40% in dark, and to the frame colour in light.
*   **Hit-testing.** Overlapping blocks resolve to the one drawn last, the frontmost.
*   **Placement order** is the repositories sorted by sessions, most first, then by name, then by key.
    *   It is computed when the window first loads Home and kept for the window's life.
    *   A reload updates heights and rings in place.
    *   A repository new to the 14 days takes the next free cell.
    *   A repository that leaves the 14 days leaves its cell empty until the next window.
    *   The same data in a new window always gives the same map.
*   **Labels.** Each label sits on a plate in the frame colour, with a hairline edge, beside the marker. Label text is the text colour on the frame, never on a face or the vignette. The first 12 repositories in placement order are labelled. The rest show their label on hover and when selected.
*   **Selection.**
    *   Pressing a block, its marker or its label selects that repository.
    *   When Home first opens, the first in placement order, the busiest, is selected.
    *   A reload keeps the selection by name and key. If the selected repository leaves, the first in placement order is selected.
    *   A leader line joins the selected marker to the detail card.
*   **Zoom and pan:** the **+** and **−** buttons and keys (0.6× to 2×), **FIT** and `⌘0`, dragging the ground, two-finger scroll to pan, and pinch to zoom. The map's state is not saved. If the first pull request finds that scroll or pinch events don't reach a canvas, the map ships without them.
*   **The empty state.** Shown when there is no repository and the status headline is Working or Empty (a new home, or nothing measured in 14 days).
    *   It shows the faint grid with three ghost blocks drawn in the edge colour.
    *   The headline is "No repositories yet", followed by one sentence: "Blocks appear here as your agents work in a repository."
    *   It has no action; the fix, if there is one, is the status card's.

    Under any other headline (Error, Engine too old, Not working) the map shows its bare ground with no headline, and the status card speaks.
*   **Loading.** Before the first read, Home shows the bare ground with skeletons shaped like the floating cards, the coverage panel and the tab strip, in place of desktop.md's grid-shaped skeleton.
*   **Keyboard and screen readers.**
    *   The map is one focus stop with the role of a list box. Its options are the blocks, and the selected block is the selected option.
    *   Each option's name is its repository, its sessions in 14 days and how many got their memory, for example "acme/web, 23 sessions in 14 days, 22 got their memory".
    *   The arrow keys and Home and End follow placement order ([Keys](#keys)), which is not always screen direction.

### The panels over the map

*   **The detail card** (top left, floating, bracketed):
    *   A well with the selected block drawn as a wireframe.
    *   A state pill and the repository's name. The pill is "● COVERED" (ok) when every session got its memory, otherwise "● MISSED N" (bad).
    *   Rows:
        *   **SESSIONS** in 14 days, as a dot-matrix number and a tick meter, with covered sessions lit;
        *   **GOT THEIR MEMORY**;
        *   **MISSED**, with its ring when above zero.
*   **The status card** (under the detail card, floating, bracketed): desktop.md's status sentence, as today.
    *   The first line is uppercase, with a dot in its state's tone: Working is ok; Empty ("Nothing learned yet") is muted; Not working, Error and Engine too old are bad.
    *   The second line is a Geist sentence.
    *   The fix, when there is one, is the card's button.
    *   Indexing has no data in 1.0 (no ingest lock is recorded) and is not shown.
*   **The coverage panel** (top right, floating, bracketed):
    *   It opens with desktop.md's lead line: the percentage as a dot-matrix numeral in bright, then "OF SESSIONS GOT THEIR MEMORY", or today's words when nothing is measured yet.
    *   Then the coverage field, which keeps its meaning in the new colours: dots in tick lit and unlit, misses as bad rings, a kept-rule node in bright, and today's cross.
    *   Under the field, "Not measured: …" when any agent is unmeasured.
    *   Last, **LEARNING FROM** with the agent and repository counts, in today's words.
*   **The zoom buttons** sit in the right gutter.
*   **The tab strip** is a frame panel along the bottom: cut-corner tabs as a tab list with the chosen one underlined, then a row of well cards that scrolls sideways.
    *   Cards aren't focus stops; their buttons are. A focused button scrolls its card into view.
    *   Each time Home is opened from another section, NEEDS YOU is chosen if anything needs the person, and THIS WEEK otherwise. Only the chosen tab's cards are in the element tree.
    *   **NEEDS YOU · N:** one card per item, in desktop.md's order, each with its button. "Nothing needs you" when empty.
    *   **THIS WEEK:**
        *   one card per count as Home shows them today: Kept by Cyber, Kept by you, Dismissed and Waiting. They open nothing until Memory is built, as today.
        *   **REPEATS AVOIDED**, reading "Not measured yet" with an empty tick meter, as the gauge does today.
        *   **AUTO-KEEP**, with today's switch (which copies its command), drawn as a square switch. It is in today's code ahead of desktop.md's 1.x row, and this doc doesn't change that.
    *   **START BLOCK:** today's content: the largest start block in the 14 days and its size, with a tick meter of the size against the budget in place of today's drawing. It reads "No start block in 14 days" when there is none.
    *   **SCORECARD:** the tab doesn't appear in 1.0. It arrives with [scorecard.md](scorecard.md)'s Home pull request.
    *   **HOOKS:** one card per row of Settings › Agents. Each card has that row's name, its state words and tone (all eight states, from `settings.rs::agent_row`), its last delivery, and its fix as the card's button when it has one. Home loads these rows the way Settings does. With no agent found, it is one card: "No agent found" and one sentence naming the agents Cyber looks for.

### What it amends on Home

*   **Repository cards** become the map and the detail card. desktop.md's **Open repository** button and "rules in use / sessions today / agents seen" are not built today (`data.rs` has no data for the second group). They stay out, and the detail card has room for them when they come.
*   **Needs you** shows every item as a card in a row that scrolls, instead of three and **All N**.
*   **The tall tile** splits:
    *   Learning from goes to the coverage panel.
    *   Repeats avoided and the auto-keep switch go to THIS WEEK.
    *   The hooks chip goes to the top bar.
*   **The hooks reading** appears on every screen, in the top bar.
*   **Home's reflow below 1 040 wide** is replaced by the collapsed layout.

## The other screens

Loadout, Settings, the search dialog and every sheet keep their content and layouts, and take the new components:

*   panels for tiles;
*   square buttons and pills, with mono labels;
*   the selection bar on chosen rows;
*   a tick meter for each chip's size against the cap;
*   brackets on sheets and the search dialog.

The socket board's empty socket keeps its dashed edge. The start-block mark stays in the Loadout.

## Components

These rows replace desktop.md's rows of the same name, or are new. Every custom component has a plain fallback, as desktop.md requires, and the first pull request checks each against Rune before the screens use it.

| Component | Built from | Used in | Fallback |
|---|---|---|---|
| **Top bar** | Custom row: traffic-light inset, mark, name, section tabs, the hooks reading | Every screen | A plain row with the same parts |
| **Section tabs** | Custom tab list of uppercase text buttons, the current one underlined; replaces the section capsule | Top bar | Plain text buttons with the underline |
| **Rail** | Custom column of square icon buttons with tooltips | Every screen | The same three buttons at the top bar's right end |
| **Panel** | Frame fill, hairline edge, an uppercase title row over a hairline; replaces the bento tile and the glass sub-card | Every screen | — (plain boxes) |
| **Floating card** | A panel with brackets and a shadow | Home, sheets, search | A panel without the shadow |
| **Brackets** | Custom: four corner strokes around a box | Top bar, rail, floating cards, sheets, search | Omitted; the hairline edge remains |
| **Pill** | Edge-strong box, uppercase mono, an optional state dot; replaces the badge | Everywhere | — |
| **Button** | See [Shape](#shape) | Everywhere | — |
| **Tick meter** | Custom. See below | Home, Loadout, the editor | A plain bar of the same length, with its number |
| **Tab strip** | A frame panel: a tab list of cut-corner tabs over a sideways row of cards | Home | Square tabs |
| **Repository map** | Custom: the ground, blocks, markers, label plates, the leader line | Home | **The repository list**, below |
| **Wireframe block** | Custom: one block drawn as lines in the well | Home's detail card | Omitted; the card starts with its pill |

**The tick meter** has 32 ticks, each 2 points wide with 1.5-point gaps, lit and unlit, and its number always beside it.

*   **Up to the whole** (its budget, cap or total), lit = round(32 × value ÷ whole), but at least 1 for any value above zero and at most 31 for any value below the whole.
*   **Past the whole**, the scale becomes the value. All 32 ticks are lit. A cursor tick, a quarter taller, sits at round(32 × whole ÷ value), and a warn dot follows the number.

So a socket at 9 120 of 9 000 bytes lights all 32, with the cursor at tick 32 (31.6, rounded), and one at 12 000 of 9 000 puts the cursor at tick 24.

**The repository list** is the map's fallback. It is a panel in the map's place listing one row per repository in placement order: the name, the sessions with a tick meter, and the bad ring when it has a miss. Selecting a row drives the detail card. Everything else on Home stays as specified.

**The first pull request proves the map's needs before Home is built on it:**

| Need | If it fails |
|---|---|
| Filled polygons on a canvas | The repository list |
| Pointer input on a canvas: press, drag, hover | The repository list |
| Text placed over the canvas that follows zoom and pan | The repository list |
| A canvas exposing list-box options to the accessibility tree | The repository list |
| Two-finger scroll and pinch on a canvas | The map ships without them |
| Animating a canvas frame by frame | Motion is instant |
| Each kit control in use (segmented control, dialog, toast, combobox, skeleton, switch) rendered in both appearances with the new accent and zero radius | The accent is seeded separately; a control that can't be square keeps its radius |

The coverage field, the dot-matrix numeral and the chip mark stay, in the new colours.

## Checks

*   **Tokens:** the token test computes every pair named in [Colour](#colour), in both appearances, and fails below its threshold.
*   **Renders:** `app/scripts/render.sh` renders, in both appearances:
    *   Home once per bottom tab, with new scenes `home-needs`, `home-week`, `home-start` and `home-hooks`;
    *   Home at the minimum window size, with a scene `home-small` that sets the window size;
    *   the Loadout, Settings and search;
    *   from the demo home, a home with one repository and a home with 14 repositories (seeded by `demo-home.sh` with a repository count), and an empty home.

    `check-renders.py` learns the expected size of the small scene and the new render count. The renders are looked at before review.
*   **Layout tests:** Home's tests choose each bottom tab in turn and check that each element listed above is present. They check that the map draws one block per repository and nothing else, apart from the empty state's three ghost blocks. They check that the empty state appears only under Working or Empty.
*   **The map's arithmetic** is tested without drawing:
    *   cell order and streets;
    *   heights;
    *   the kept order across a reload;
    *   identity by name and key;
    *   the clear area at both sizes;
    *   Fit against the zoom limits;
    *   hit-testing of overlapping blocks;
    *   arrow-key order.
*   **The tick meter's arithmetic:** the bounds at 1 and 31, and the cursor past the whole.
*   **The interface rules:** the native-feel, feel, empty-states and unslop-ui checks are run on the changed screens.
*   **The shot:** before review, a fresh-context reviewer compares the built Home with the shared shot, which the founder holds outside the repository. It must find Cyber's subject, data and words throughout, and none of the shot's.

## Alternatives

*   **The console look on desktop.md's existing grid, without the map.** It has the least risk: no new drawing, no pointer input on a canvas, and no new layout rules. But it keeps Home a wall of tiles and gives the repositories no place of their own. It is kept as the fallback (the repository list), so this design costs at most the map's spike if Rune can't draw it.
*   **A flat map:** squares sized by sessions, as a treemap. It needs no filled polygons and has no height distortion. But area is harder to compare than height at a glance, and it gives the miss rings no top to sit on. It is the next step if the isometric map proves too hard but canvases work.
*   **Keep graphite glass and change only the accent.** One token change and no new components. But it doesn't give the repositories a place, and it doesn't answer the complaint, which was about the look, not its colour.
*   **Numbered modules around the dot field, or the start block drawn as a printout.** Each kept the bento grid and added decoration with no new information.
*   **Sections in the rail as icons, views in the top bar.** Four sections read better as words than as icons, and a second row of views would be new navigation the screens don't need.
*   **Filler buildings on the map** for the look of a city. Every block would claim to be a repository, and desktop.md's rule is that nothing is drawn that isn't real.

## Risks

*   **Rune's drawing and input.** Today's canvases draw rectangles, lines, polylines and SVG paths. They take no pointer input and are `role("img")`. The map needs filled polygons, pointer input, text over the canvas, list-box options and frame-by-frame animation. The first pull request proves each, with the outcomes in the table above.
*   **The kit.** Seeding the accent with the text colour may make some kit control unreadable. The first pull request renders each one.
*   **A sparse map.** One or two repositories make a small map. Fit centres it in the clear area, and the ground's grid keeps the space from looking empty.
*   **Being read as a copy.** The arrangement follows the shot by request. Every word, number and drawing is Cyber's. The final check looks for anything of the shot's, and the credit above names the source as far as it is known.
*   **Time.** New work beyond the restyle:
    *   the rail's bell and Read again actions;
    *   the hooks reading and its action;
    *   the HOOKS tab's rows on Home;
    *   `Repository.key`;
    *   the collapsed layout;
    *   the map;
    *   the new render scenes.

    1.0 is tagged by 12 December 2026. If this isn't built and checked by then, 1.0 ships the current look, and this lands, with its amendment to desktop.md, in 1.0.1.
