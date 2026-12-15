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
*   **Amended by:** [app-system.md](app-system.md), which owns the system (colour roles, space, states, errors, toasts, undo, the check and the map's triage) and changes this document's components and the map, as its [What changes and what stays](app-system.md#what-changes-and-what-stays) lists. This document owns the look: type, shape, corners, buttons, icons and chips.

    It also amends [CONTRIBUTING.md](../../CONTRIBUTING.md), "The app's interface": the uppercase exception widens to the labels named under [Type](#type), and the same pull request lists them there.
*   **Amended 2026-12-14** by the founder, who found Welcome's Read, Draft, Keep and Hooks too far from the approved prototype. One type size is added: `ty::TILE`, 40 points semibold with tabular digits, for the three tile numbers on Read; nothing else uses it. Those four screens now follow the prototype's arrangement (tiles and a table on Read, a compact "What's sent" panel and log on Draft, the start block in a panel and one draft card on Keep, a table of agent, file and state on Hooks) inside the rules above: sentence-case Geist labels, Geist Mono only for what is literally typed, 10-point panels with no box inside a box, and smooth round-ended meters.
*   **Amended 2026-12-14 by the founder:** Welcome follows the approved v3 prototype's console look (uppercase mono labels, square hairline panels, bracket corners on the focused button, tick meters, green done steps, and the prototype's background grid); the rest of the app keeps the 2026-12-11 look. The grid is 48-point cells drawn in the edge colour, at half strength on Hello and 16 percent on every later step, faded by a radial mask centred in the upper right. It sits behind every Welcome step, is decoration only (not hit-testable, hidden from accessibility), and does not move, so Reduce Motion does not touch it. Welcome's styling lives in `welcome_look.rs` and the Welcome variant of the console button, so no other screen changes. Agents are shown by their own marks, from LobeHub Icons (MIT), vendored with their licence.
*   **Amended 2026-12-12** by the founder, who found the 13-point scale too small in use. The whole scale rises one step, in `ui::ty` and `tokens.rs` and nowhere else: body, labels and headings 13 to 14; small text (the section header, pills, table headers, captions, readings) 11 to 12; a pane's title 20 to 22; Geist Mono 12 to 13. The numbers on cards (22) and the hero number (28) stay. What sits beside text grows with it: the sidebar is 248 points wide by default (232 before) with 32-point section rows, 30-point repository, search and foot rows and 18-point icons; list icons are 18; a pill is 22 points tall and its count 18; a Settings table's text columns and the detail card's label column are a step wider. Controls stay 32 and 24 tall and the top bar 48.
*   **Amended 2026-12-12** by the founder, who found the fixed sidebar too narrow for long repository names and too wide beside a small window. The sidebar's trailing edge is a handle: a 6-point strip centred on the divider, with the left-right resize cursor, that changes the width as the pointer moves. The width stays from 200 to 400 points and the default is 248. Dragging well below the least (under 150 points) hides the sidebar as the toolbar button does, and the toolbar button brings it back at the width it had; a drag that ends between 150 and 200 stops at 200. A double-click on the edge returns to 248. The app remembers the width in its preferences domain, a stored value outside 200 to 400 means 248, and everything that depends on the sidebar's width (the toolbar's start, the toasts' clear edge, and the 900-point test that makes Settings compact) uses the live width. A line that does not fit ends in an ellipsis rather than wrapping or pushing a count out.
*   **Amended 2026-12-11** by the founder, who found the uppercase mono labels and the corner brackets read as generated rather than designed. Three rules change, and the sections below say the new ones:
    *   [Type](#type): labels are sentence-case Geist on a type scale, and Geist Mono is kept for what is literally typed (paths, commands, ids, a chip's text). CONTRIBUTING's uppercase exception is withdrawn.
    *   [Shape](#shape): corner brackets are removed. A separate piece is a panel with a shadow.
    *   Selection in a list is a fill. The leading bar stays on Loadout's sockets and table rows.
    *   Pages switch at once, with no fade, and Home's tab strip is a floating panel headed by a segmented control instead of cut-corner tabs. The control spans the panel's width as its header, 32 points tall and 4 points in from its edge, so its corners nest inside the panel's and the tabs read as part of the card rather than a small control floating above it.

    *   **Keys, 2026-12-12:** `⌘+`, `⌘−` and `⌘0` make the whole interface larger or smaller ([app-system.md](app-system.md#16-interface-size)); the map keeps its buttons, pinch and `⌘`-scroll.

    Settings also drops its two boxed panels: a plain section list beside a pane with a title and its rows grouped in boxes, as macOS's own settings are.

    A structure pass the same day, run with the unslop-ui, native-feel, empty-states and feel standards over every screen, settled these as well:
    *   No box inside a box. Cards on Home's tab strip and Loadout's sockets are a fill, with no border. A pill is a state dot and its words, with no frame. A sheet has no rules between its title, body and buttons, except above the buttons when the body scrolls.
    *   One empty-state component in two sizes. The small one is centred in the space it owns: a 14-point headline and, optionally, a sentence and an action, with no icon. The large one adds a picture of what will fill the space and a 20-point headline that wraps, centred, rather than running past its box. The picture sits level, at 45% ink, fading toward its foot; it is never tilted. An error in the large size puts its status icon, 24 points, above the headline instead of a picture. Inside Settings, an empty group keeps its box.
    *   One segmented control, used by Home's tabs and Settings' Appearance: a single outlined piece with hairline dividers, the chosen part filled.
    *   Tables in Settings sit in the same box as grouped rows, and a row that opens something outside the app ends in "↗", not "›". The pane is at most 640 points wide, so a label stays near its control.
    *   A sheet always puts Cancel before its confirm button, with the confirm on the trailing edge, including when the confirm can't be undone; the sentence says so, and no red dot marks the button. Sheets open from the top at 0.96 scale with a fade over 220 ms and leave over 150 ms, accelerating. Exits accelerate everywhere.
    *   Home's status card stays first in the left column, and a selected repository's card opens under it. A repository's name is drawn only where its marker can be seen. When the map is empty, the zoom buttons and the coverage panel are hidden.
    *   The sidebar keeps one inset (16 points) for its text and a count of what needs the person on the Home row, in place of a separate row. The count is a quiet capsule, as a Mac sidebar draws one: the edge fill with text-colour tabular digits, and the button fill when its row is chosen. The sidebar's title is the app icon's small drawing (the flat mark on its graphite tile with the green die, `brand/icons/app-icon-32.svg`) at 22 points beside the word Cyber; it is a picture of the app, so its green is not an interface colour. Each repository row leads with a small block, drawn as the map draws one, whose height follows the repository's share of the busiest one's sessions. A repository with misses says so in words before its session count, "2 missed" in the text colour beside a bad ring, never a ring alone. Its hooks reading is a sentence, such as "1 agent needs its hook". The sidebar's foot is three rows on one grid, each with an 18-point lead and 14-point words: a calendar clock, "Nightly run" and its time; the hooks reading's dot and sentence; and a refresh icon with when the home was last read and "Read again", the whole row being the button (⌘R).
    *   Loadout shows Undo save only while a save can be undone, keeps Save chip on the trailing edge, puts Open in editor and Show in Finder under the chip's name, and gives the size reading a dot and words ("Near the cap", "Over the cap"). A socket's second line is never its own name again, nor a heading that only spells it ("On call" under on-call). Sockets are at least 228 points wide and stretch so each row fills the board. A chip that is a default somewhere carries a small lit LED in the ok colour beside its name, with a tight glow; no other socket has one, since a problem already rings its chip and says so in words. The board's title row counts the defaults beside an LED ("2 default") and the chips no agent can be given beside a bad dot ("1 not delivered"), each only when there are any. Hovering a socket lifts its chip out of the footprint (scale 1.06 over the press time, 80 ms, easing out), and pressing it sinks the socket by a point; Reduce Motion keeps both at rest. A chip is drawn as a chip: a small integrated circuit in dark epoxy in both appearances, with a soft top-to-bottom gradient and a contact shadow, three two-tone silver pins a side tucked under its body, a soft top-lit sheen, a pin-1 dot, and the chip's letter in light Geist Mono. From 40 points up its glyph (desktop.md, "Telling chips apart") is etched under the letter in the same ink; a table row shows the glyph after the name. A chip is the largest thing in its socket (64 points, the name and words beside it, the size meter along the foot; 56 beside the open chip's name, 88 in the New chip form, 28 in a table) and sits seated in a footprint, a hairline pad outline 3 points wider than the package with a pad under each pin's outer end. A problem rings its body in the state's colour. Inspired by the cyberware inventory in Cyberpunk 2077 by CD PROJEKT RED. What we took: the object as the largest thing in its slot, slots recessed below their board, and state kept to the object's edge. The chip editor wraps a line too long for its box, inside a word when it has to. The New chip socket is laid out like a filled one: an empty footprint (pads and a silkscreen outline with its pin-1 dot) where the chip would sit, a plus in it that brightens and grows on hover, "New chip" and one line ("Instructions for one kind of work") where the name and words go, and ⌘N at its foot, inside a dashed border; and the New chip form shows the chip it will make, with the typed name's letter and its file name, above the field.
    *   Light appearance: the canvas is `#EBEBEB` and panels `#FAFAFA`, so a panel sits above the window as it does in macOS, with inputs still white.

    The founder then took the last three console pieces out, in favour of how a Mac draws them:
    *   [Shape](#shape): corners are rounded with Apple's continuous curve: 6 points on controls, 10 on panels, cards and sheets.
    *   The tick meter becomes a [meter](#the-meter): a thin rounded bar with its number beside it. Hero numbers are Geist with tabular digits, not dot-matrix numerals.
    *   A switch is a rounded track and a round knob, with no "On" or "Off" beside it. Its accessible state still says on or off.

    A refinement pass that studied Rune's kit and the OpenCode desktop client added what a Mac app is expected to have:
    *   The menu bar lists every shortcut the window answers: Settings… (⌘,) in the app menu; Home (⌘1), Loadout (⌘3), Search (⌘K), Read again (⌘R) and Toggle Sidebar (⌃⌘S) in View; New Chip (⌘N) and Save Chip… (⌘S) in a Chip menu.
    *   A right-click on a repository in the sidebar offers Show on Home and Open in Finder, and on a chip Open in Editor, Show in Finder and New Chip. They are native menus with SF Symbols.
    *   A tooltip for a control with a shortcut shows the keys as keycaps after its words, with ⌘, ⇧, ⌥ and ⌃ drawn as Rune's vector glyphs. Tooltips are the app's own card, not AppKit's: the button fill with its half-point ring, 6-point corners, a 12-point caption and a soft two-layer drop. One shows after 0.6 seconds, and the next one within 0.3 seconds shows at once; keyboard focus shows it too. It fades in over 0.12 seconds from 96% scale and out over 0.08; with reduced motion it appears and goes at once. A repository row in the sidebar adds a second line to its tooltip: its sessions and how many got their memory, the same figures the map's plate shows on hover.
    *   A segmented control is a recessed track whose chosen option is a raised pill that slides to the next pick. A switch's knob springs across its track, its leading edge first, and casts a small shadow.
    *   Home's hero percentage and a repository's numbers roll digit by digit when they change, and hold still with Reduce Motion.
    *   A scrolling area fades its content over 24 points at an edge with more beyond it, in place of a hard cut: Home's repository card, Loadout's board, the sidebar's repositories, a settings pane and a sheet's body.
    *   Changing the appearance in Settings crossfades the colours, instantly with Reduce Motion.
    *   Search also finds the app's places and commands, under Go to ([desktop.md, Search](desktop.md#search)). The arrow keys keep the chosen row in view, in search and on Loadout's board.
    *   Loadout's chosen chip is a raised card, in the button fill with a hairline ring and a contact shadow, that slides to the next chip as the choice moves. It replaces the bar on the chip's leading edge.
    *   An empty tab of Home's strip shows a faint picture of the strip's own cards beside its words, as the other empty states show a picture of what will fill them.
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
*   Colour appears only on state, and only as a mark (a dot or a ring), never as a fill or on text. A state word ("MISSED 1") is in the text colour beside its coloured dot. A live reading (the status line, the hooks pill) keeps its dot. A message (a check's result, a notice above a list, a field's warning, a meter past the whole, a table cell's state) leads with a status icon instead, whose shape says the tone without its colour: a circled check for ok, a triangle for warn, a circled exclamation mark for bad. A failed toast uses the same circled exclamation mark.
*   Panels are set off from the canvas by value and a hairline.
*   A well, an inset area, is darker than its panel in dark and lighter in light.

| Token | Dark | Light | Used for |
|---|---|---|---|
| canvas | `#080808` | `#EBEBEB` | The window behind panels; the map's ground |
| frame | `#111111` | `#FAFAFA` | The top bar, the rail, panels, cards, label plates |
| well | `#030303` | `#FFFFFF` | Inset areas: the card's drawing, inputs, the tab strip's cards |
| raised | `#1A1A1A` | `#D8D8D8` | A hovered or pressed control's fill |
| skeleton | `#383838` | `#BEBEBE` | Loading bars, at least 1.3:1 against frame, well and canvas (raised is too close to the frame) |
| edge | `#2F2F2F` | `#CFCFCF` | Hairlines, dividers and the map's grid (decoration) |
| edge strong | `#6A6A6A` | `#757575` | The edge of a control; a block's outline; a street |
| text / muted / faint | `#F4F4F4` / `#A0A0A0` / `#8A8A8A` | `#0B0B0B` / `#4A4A4A` / `#5A5A5A` | Text levels |
| meter fill / meter track | `#CFCFCF` / `#333333` | `#2A2A2A` / `#C9C9C9` | Meters |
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
*   **Selection.** A chosen item in a list (the sidebar's sections and repositories, the Settings section list, search results) is filled with the edge colour, a step above the raised fill hover uses. In the sidebar and the Settings section list that fill slides from the old item to the new one on a 0.28-second spring, so the eye follows the choice; with reduced motion it moves at once. Each Settings pane has an icon before its name (a gear for General, a bot for Agents, a mortarboard for Learning, a calendar clock for Schedule, a chip for Instincts, chips and skills, a wrench for Advanced), muted until chosen. Search results lead with an icon too: a place shows its own (a pane's icon, a plus for New chip), Memory a brain, Notes a note and Sessions a chat bubble. The search highlight slides the same way on a quicker 0.12-second spring, so it keeps up with the arrow keys. A chosen Loadout socket or table row also gets a 1.5-point bar on its leading edge, and the chosen bottom tab is the filled segment of its control. A selected block gets a 1.5-point outline in bright.
*   **The focus ring** is 1.5 points in the text colour, 2 points outside the control. It is drawn on kit controls, rail buttons, section tabs, bottom tabs and card buttons. The map draws its focus as a ring around the selected block's marker and label plate, because a ring outside the map would fall under the panels.
*   **A meter never carries a value alone.** Its number is always in text beside it, so the bar is decoration.
*   The values live in the app's `tokens.rs`, as today. `brand/tokens.json` holds the website's colours, and the website keeps them. desktop.md's plan to write the app's values into it is dropped. The token test computes every pair above against its threshold.

### Type

*   **Geist, sentence case, on one scale:**
    *   22 semibold: a pane's title (Settings' "Schedule") and the empty state's headline.
    *   14 semibold: headings (a Settings group, a panel's title, a search group, a sheet's title, the toolbar's section name, a card's or row's title).
    *   14 medium: labels (list items, tabs, buttons, switches).
    *   14 regular: body and a settings row's label; its second line is muted.
    *   12 semibold, muted: the sidebar's section header ("Repositories").
    *   12 medium: pills, table headers, the detail card's row labels, the unit after a number and a meter's reading (with tabular digits).
    *   22 semibold with tabular digits: the numbers on This week's cards.
    *   28 semibold with tabular digits: at most two hero numbers per screen. On Home it is the coverage percentage.
*   **Geist Mono** (13) only for what is literally typed: paths, commands, session ids and a chip's text.
*   **Anything taken from the person's files or names keeps its case**: repositories, profiles, agents' folders, chips, skills, file names, commands, paths, session ids and rule ids.
*   Numbers that change in place or sit in a column use tabular digits.
*   An accessible name is the words as shown.

### Shape

*   **Rounded corners, on Apple's continuous curve:** 6 points on buttons, fields, the segmented control, list rows and skeleton bars; 10 points on panels, cards, grouped boxes, sheets, toasts and the search dialog. A switch's track and knob are fully round. A meter's ends are round. The window's own corners are macOS's. Kit controls take the same two radii.
*   **One-point hairlines** for edges and dividers.
*   **Icons are Hugeicons' stroke-rounded set** (MIT, vendored as SVG in `app/cyber-app/icons/` with its licence), drawn by Rune's icon renderer in the ink colour. Their soft corners follow the app's continuous curve. Every icon's stroke lands at 1.2 points on screen whatever its size, about the weight of SF Symbols Regular beside Geist. SF Symbols appear only in the system's own context menus, which draw them. The map's zoom buttons are icons (plus, minus, and four corners for fit).
*   **A toast leads with its state as an icon,** the one place an icon carries a state colour, as a mark beside the words: a check in ok for a change made (with or without Undo), and a warning triangle in bad for a failure. The icon has its own column; the title, sentence and Details share the column beside it, and Undo and Dismiss line up with the title's first line.
*   **A running action shows rune-kit's loader** beside its words: a faint ring with a round-capped third turning once every 0.9 seconds, 14 points in a regular button and 12 in a compact one, held still under reduced motion. It replaces the three blinking ticks.
*   **A path a person may paste elsewhere has rune-kit's copy button** beside it (Cyber's home in Settings › Advanced): a quiet icon button that copies the path, turns into a check in ok for two seconds and says "Copied" to VoiceOver.
*   **A separate piece** (Home's floating cards, sheets and the search dialog) is a panel with a shadow. Inline panels have hairlines only.
*   **A page or Settings pane switches at once.** Nothing inside a page fades in; a layout change inside it still eases. Sheets, the search dialog, toasts and the sidebar keep their motion.
*   **Elevation**, lit from above: a floating card or toast has two drops (8 points down with a 16-point blur, and 4 down with 8), a sheet the same at 16, and in dark a half-point light edge along its top. A button sits on a half-point contact shadow. Nothing else casts a shadow. Sheets' scrim is the canvas at 60%, with no blur; this replaces desktop.md's blurred scrim. No glass, no gradient fills. The map's vignette is the one gradient.
*   **Buttons:**
    *   **Plain:** a filled button as on a Mac: 6-point corners, the button fill with a half-point ring and its contact shadow, and a 14-point medium label in sentence case. The primary button is filled bright.
    *   **Hover:** a step lighter, at once; it fades back over 80 ms.
    *   **Press:** a step darker, at once.
    *   **Disabled:** faint words on a half-strength fill, with no hover.
    *   **Quiet:** words only; hover fills it.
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
| `⌘+` (and `⌘=`), `⌘−`, `⌘0` | Make the interface larger, smaller, or 100% again, on every screen ([app-system.md](app-system.md#16-interface-size), 2026-12-12). They no longer zoom the map |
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
    *   the tab strip is 168 tall: the 32-point segmented control 4 points in from the panel's top and sides, 12 below it, then the cards, 104 tall, inset 12 from the panel's sides and foot.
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
    *   **Placement:** the other cells are ordered by ring (the larger of |x| and |y|), then with the ring's back cells (x and y both below zero) last, then by |x| + |y|, then by y, then by x. The nth repository in placement order takes the nth cell. A back cell stands straight behind a cell of an earlier ring, whose block is busier and so taller and would hide it; putting the back cells last means none of the first eight blocks stands behind an earlier one.
*   **Height.** Height in points at 1× is `12 + 84 × √(sessions ÷ busiest)`, where busiest is the largest session count on the map. It scales with zoom. The faces have no floor lines; the exact count is in the accessible name and the detail card.
*   **Drawing.**
    *   A block is three faces in the block tokens, outlined in edge strong.
    *   On top sits a 6-point round marker in bright, a pin rather than a target square.
    *   A block with a miss has a round 1.5-point ring in bad around its marker, 3 points out. A fully covered block has none.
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
*   **Labels.** Each label sits on a plate beside the marker, drawn like a button: the button fill, a half-point ring, 6-point continuous corners and its contact shadow, so it reads as a callout lifted off the map rather than a boxed HUD tag. Label text is the text colour on the plate, never on a face or the vignette. A plate goes to the first free place of right, left, above, below, then the four corners between them; a plate that would cover a card, another plate or another marker tries the next. The first 12 repositories in placement order are labelled. The rest show their label on hover and when selected.
*   **Selection.**
    *   Pressing a block, its marker or its label selects that repository.
    *   When Home first opens, the first in placement order, the busiest, is selected.
    *   A reload keeps the selection by name and key. If the selected repository leaves, the first in placement order is selected.
    *   A leader line joins the selected marker to the detail card.
*   **Zoom and pan:** the **+** and **−** buttons (0.6× to 2×) and **FIT**, which have no keys since 2026-12-12 (`⌘+`, `⌘−` and `⌘0` size the interface), dragging the ground, two-finger scroll to pan, and pinch to zoom. The map's state is not saved. If the first pull request finds that scroll or pinch events don't reach a canvas, the map ships without them.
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
        *   **SESSIONS** in 14 days, as a number and a meter of the covered share;
        *   **GOT THEIR MEMORY**;
        *   **MISSED**, with its ring when above zero.
*   **The status card** (under the detail card, floating, bracketed): desktop.md's status sentence, as today.
    *   The first line is a heading, with a dot in its state's tone: Working is ok; Empty ("Nothing learned yet") is muted; Not working, Error and Engine too old are bad.
    *   The second line is a Geist sentence.
    *   The fix, when there is one, is the card's button.
    *   Indexing has no data in 1.0 (no ingest lock is recorded) and is not shown.
*   **The coverage panel** (top right, floating, bracketed):
    *   It opens with desktop.md's lead line: the percentage as a hero number in bright, then "OF SESSIONS GOT THEIR MEMORY", or today's words when nothing is measured yet.
    *   Then the coverage field, drawn as plain bars rather than dots: one rounded bar per day, as tall as that day's sessions against the busiest of the 14, in meter fill and today's in bright. A day's misses sit on top of its bar as a bad ring, so the colour stays a mark, never a fill. A day with no sessions is a short stub on a hairline floor, and a day that kept a rule has a small bright node above its bar. No count is printed over a column, since a bar never runs out of room. A caption under the floor reads "Last 14 days" at the start and "Today" at the end, and when any day has a miss it keys the ring as "Missed their memory".
    *   Under the field, "Not measured: …" when any agent is unmeasured.
    *   Last, **LEARNING FROM** with the agent and repository counts, in today's words.
*   **The zoom buttons** sit in the right gutter.
*   **The tab strip** is a floating panel along the bottom: a segmented control as its full-width header (a tab list of equal segments, the chosen one filled), then a row of well cards that scrolls sideways.
    *   Cards aren't focus stops; their buttons are. A focused button scrolls its card into view.
    *   Each time Home is opened from another section, NEEDS YOU is chosen if anything needs the person, and THIS WEEK otherwise. Only the chosen tab's cards are in the element tree.
    *   **NEEDS YOU · N:** one card per item, in desktop.md's order, each with its button. "Nothing needs you" when empty.
    *   **THIS WEEK:**
        *   one card per count as Home shows them today: Kept by Cyber, Kept by you, Dismissed and Waiting. They open nothing until Memory is built, as today.
        *   **REPEATS AVOIDED**, reading "Not measured yet" with an empty meter, as the gauge does today.
        *   **AUTO-KEEP**, with today's switch (which copies its command), drawn as the app's switch. It is in today's code ahead of desktop.md's 1.x row, and this doc doesn't change that.
    *   **START BLOCK:** today's content: the largest start block in the 14 days and its size, with a meter of the size against the budget in place of today's drawing. It reads "No start block in 14 days" when there is none.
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
*   **The coverage field** is bars, not desktop.md's dot grid: one rounded bar per day, misses as a ring on top, with no per-column count. It keeps every meaning the dots carried (sessions, misses, kept rules, today) without the dot-matrix look.

## The other screens

Loadout, Settings, the search dialog and every sheet keep their content and layouts, and take the new components:

*   panels for tiles;
*   rounded buttons, and pills as a dot and its words;
*   the selection bar on chosen rows;
*   a meter for each chip's size against the cap.

The socket board's empty socket keeps its dashed edge. The start-block mark stays in the Loadout.

## Components

These rows replace desktop.md's rows of the same name, or are new. Every custom component has a plain fallback, as desktop.md requires, and the first pull request checks each against Rune before the screens use it.

| Component | Built from | Used in | Fallback |
|---|---|---|---|
| **Top bar** | Custom row: traffic-light inset, mark, name, section tabs, the hooks reading | Every screen | A plain row with the same parts |
| **Section tabs** | Custom tab list of text buttons, the current one underlined; replaces the section capsule | Top bar | Plain text buttons with the underline |
| **Rail** | Custom column of square icon buttons with tooltips | Every screen | The same three buttons at the top bar's right end |
| **Panel** | Frame fill, hairline edge, a title row over a hairline; replaces the bento tile and the glass sub-card | Every screen | — (plain boxes) |
| **Floating card** | A panel with a shadow | Home, sheets, search | A panel without the shadow |
| **Pill** | A 12-point label after an optional state dot, with no frame; replaces the badge | Everywhere | — |
| **Button** | See [Shape](#shape) | Everywhere | — |
| **Meter** | Custom. See below | Home, Loadout, the editor | — (it is the plain bar) |
| **Tab strip** | A floating panel: a segmented control over a sideways row of cards | Home | Plain tabs |
| **Repository map** | Custom: the ground, blocks, markers, label plates, the leader line | Home | **The repository list**, below |
| **Wireframe block** | Custom: one block drawn as lines in the well | Home's detail card | Omitted; the card starts with its pill |

#### The meter

**The meter** is a bar 110 points long and 4 tall with round ends: a track, a fill from the leading end, and its number always beside it.

*   **Up to the whole** (its budget, cap or total), the fill is value ÷ whole of the track, but at least as long as the bar is tall for any value above zero, and short of the end for any value below the whole.
*   **Past the whole**, the scale becomes the value. The fill runs the whole track, a mark a little taller than the bar sits at whole ÷ value along it, and a warn triangle follows the number.

So a socket at 12 000 of 9 000 bytes is full, with the mark three quarters along.

**The repository list** is the map's fallback. It is a panel in the map's place listing one row per repository in placement order: the name, the sessions with a meter, and the bad ring when it has a miss. Selecting a row drives the detail card. Everything else on Home stays as specified.

**The first pull request proves the map's needs before Home is built on it:**

| Need | If it fails |
|---|---|
| Filled polygons on a canvas | The repository list |
| Pointer input on a canvas: press, drag, hover | The repository list |
| Text placed over the canvas that follows zoom and pan | The repository list |
| A canvas exposing list-box options to the accessibility tree | The repository list |
| Two-finger scroll and pinch on a canvas | The map ships without them |
| Animating a canvas frame by frame | Motion is instant |
| Each kit control in use (segmented control, dialog, toast, combobox, skeleton, switch) rendered in both appearances with the new accent and the two radii | The accent is seeded separately; a control that can't take them keeps its own |

The coverage field and the chip mark stay, in the new colours.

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
*   **The meter's arithmetic:** the shortest fill above zero, a fill short of the end below the whole, and the mark past it.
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
