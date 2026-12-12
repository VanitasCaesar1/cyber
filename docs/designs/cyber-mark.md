# The Cyber mark and icons

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft, revised after two fresh-context reviews (comprehension; design against the feature-spec standard)
*   **Date:** 2026-12-10
*   **Written against:** `main` at `9a496289` (1.0.0)
*   **Parent:** [rename.md](rename.md), Phase 1: in 1.0, what people read says Cyber. This design gives the name its own mark.
*   **Amends:**
    *   [themes.md](../themes.md), "Every page": the page icon becomes "the page icon (`brand/cyber-icon.svg`: the mark's 16-pixel cut on a graphite square)", where it was "cyber's app icon (… the mark on ink blue)".
    *   [codex-plugin.md](codex-plugin.md), "The layout": the plugin's logo comes from `brand/cyber-app-icon.svg`, and a new flat `composer-icon.png` from `brand/icons/app-icon-32.svg`.
    *   [desktop.md](desktop.md): the Home sketch's "(the cyber mark)" becomes "(the Cyber mark)", and the 1.x menu-bar icon becomes "the mark's 16-pixel cut with a dot", where it was "the cyber mark with a dot".

<p align="center">
  <img src="../../brand/cyber-app-icon.svg" width="160" alt="The app icon: a chip whose body is a C, standing on a graphite tile, its die lit green">
  &nbsp;&nbsp;&nbsp;
  <img src="../../brand/cyber-mark-light.svg" width="96" alt="The mark: a chip seen from above, its body a C">
</p>

## Background

Cyber is a memory for coding agents. It reads the sessions people have with agents such as Claude Code and Codex, learns the rules they correct, checks them, and gives them to every agent they use. Until 1.0 it was called hippo, and its mark was a hippo: a line drawing, 473 × 387, in the file that is now `brand/cyber-mark.svg`. The README, the documentation site, the live demo and the registry's pages (the static site that lists packs and themes, built by `cyber-registry` through `cyber-theme`) all draw it. The page icon, `brand/cyber-icon.svg`, is that drawing on ink blue. Cyber.app ships with no icon at all (`app/scripts/bundle.sh`: "no icon"), so the Dock and Finder show the system's blank one.

## Goals

*   One mark for Cyber, drawn exactly enough that anyone can redraw it.
*   An app icon, so Cyber.app stops showing the system's blank one.
*   The same mark everywhere it appears today, with a check that keeps every copy the same.
*   Images that can be made again from their sources, by a script.

**Non-goals:** the words on the pages (the site still says "cyber" in places; that is the rename's text work), the landing page's cyber film and illustrations, the app's interface (its restyle has its own design), renaming any file that code includes by path (rename.md's Phase 2), and the menu-bar item (1.x).

## The choice

The founder chose a new mark on 10 December 2026, from three directions drawn side by side (a repository block held in corner brackets; a C drawn as a tick meter; a chip whose body is a C), and asked for the third to be drawn again more carefully. This document records the mark as drawn, the icons made from it, and every place that changes.

## The mark

A chip seen from above. Its body is a C, open on the right, and its die (the square of silicon at a chip's centre) sits inside the C. The mark names the product, C for Cyber, and its central idea: a *chip* is a set of instructions an agent loads for one kind of work ([chips.md](chips.md)).

It is drawn on a 64-unit grid. Every coordinate is even, so the mark lands on whole pixels at 32 and 64 pixels. Coordinates run from the top-left corner, x across and y down:

*   **The body** is a C 36 units square, from x 18 to 54 and y 14 to 50, with arms 8 units thick: the top arm (y 14 to 22) and bottom arm (y 42 to 50) run the full width, and the left bar is x 18 to 26. The right side is open between the arms. The two outer corners on the left are cut at 45°, 6 units each way.
*   **The die** is 12 units square, from x 32 to 44 and y 26 to 38. It sits right of the C's inside centre, because the open side makes the C look lighter there. Its top-left corner is cut by 2 units. On a real chip a mark at one corner shows where pin 1 is. Here the cut keeps the die from reading as a plain square. A round dot was tried first and dropped: in the C it read as an eye, and the C as a face.
*   **The pins** stand out from the three closed sides, each 4 units wide and 8 long. Above the top arm they run from y 6 to 14, and below the bottom arm from y 50 to 58, centred at x 28, 36 and 44 (on the arms' width). Left of the bar they run from x 10 to 18, centred at y 24, 32 and 40. The open side has none.

The whole mark spans x 10 to 54 and y 6 to 58, centred in the 64-unit square.

It is made only of filled shapes, in one colour, with no gradient and no strokes. In an SVG it uses `currentColor`. As fixed colours it is `#F4F4F4` for dark backgrounds and `#0B0B0B` for light ones. The mark's files crop their `viewBox` to the square around it (`6 6 52 52`), so it sits flush beside text. A page that sets the mark's height, such as the registry's 18-pixel `--hp-mark-size`, gets the whole drawing at that height.

### The 16-pixel cut

At 16 pixels the 64-unit drawing blurs: a 4-unit pin is one pixel wide and falls between pixels. So the 16-pixel mark is drawn again, pixel by pixel, on a 16 × 16 grid. Each pair below is the first pixel and the pixel after the last, so "x 4 to 14" covers pixels 4 to 13:

*   the body: the top arm x 4 to 14, y 3 to 5; the bottom arm x 4 to 14, y 11 to 13; the left bar x 4 to 6, y 5 to 11. The pixels (4, 3) and (4, 12) are removed for the cut corners;
*   the die: x 8 to 12, y 6 to 10, with no pin-1 cut;
*   two pins on each closed side, one pixel wide and two long: above at columns 6 and 11 (y 1 to 3), below at the same columns (y 13 to 15), and on the left at rows 5 and 10 (x 2 to 4).

It is used wherever the mark is drawn at 20 points or less: the app icon's 16-pixel slot and the menu-bar item when it arrives in 1.x ([desktop.md](desktop.md)). On a high-density screen those are 32 to 40 device pixels, and the cut is shown doubled, without the pins' third pair and the pin-1 corner. That loss is accepted: at that size the cut reads more clearly than the full mark.

## The app icon

The macOS icon is a 1024-pixel master, `brand/cyber-app-icon.svg`:

*   **The shape** follows Apple's macOS icon grid ([Apple's app icon guidelines](https://developer.apple.com/design/human-interface-guidelines/app-icons)): a rounded square 824 pixels across, centred in the 1024 canvas, with a soft shadow beneath it. Its outline is a superellipse with exponent 5, which is close to Apple's continuous corner.
*   **The ground** is graphite, from `#262626` at the top to `#070707` at the bottom, with a faint white sheen from the top edge and a soft green glow behind the chip. It has no grid.
*   **The chip faces the viewer,** drawn on the mark's own grid at 10.4 pixels a unit, so the C is the mark's C, with no tilt. It is a raised plate 2.2 units thick: the front is lit from above (white to `#D2D2D2`), with a thin light rim inside its edges; the plate's lower edge shows below it in grey, and a soft shadow falls beneath. The pins are a darker grey than the body, so the body reads first. Founder, 11 December 2026: the first icon tilted the chip in an oblique projection, which bent the C, cut its corners into wedges and floated the pins, and it read as wonky.
*   **The die is lit green,** `#9AEE80` to `#5FBF48` on its face, with a soft green halo. This is the icon's one colour, and it puts the chip's working part in the foreground. The icon is a picture, not part of the interface, so the green is not one of the interface colours in `brand/tokens.json`.

At the smallest sizes the 3D chip turns to noise, so those slots in the `.icns` hold a flat drawing on the same graphite gradient: the mark in `#F4F4F4` with its die in the same green. A flat drawing fills its whole square, with corners rounded by 3.5/16 of its side, instead of sitting inside Apple's 824-of-1024 tile. Inside the tile the art would fall between pixels, which is the reason the 16-pixel cut exists. So at 16 pixels the cut lands one unit per pixel, and at 32 the 64-unit mark lands two units per pixel. Beside other apps in a list, these two sizes look slightly larger than icons that keep the inset.

| `.icns` slot | Pixels | Drawing |
|---|---|---|
| `icon_16x16` | 16 | flat, the 16-pixel cut (`brand/icons/app-icon-16.svg`) |
| `icon_16x16@2x`, `icon_32x32` | 32 | flat, the 64-unit mark at 2 units a pixel (`brand/icons/app-icon-32.svg`) |
| `icon_32x32@2x` and every larger slot | 64 to 1024 | 3D (`brand/cyber-app-icon.svg`) |

`iconutil` packs the ten slots into `app/cyber-app/assets/Cyber.icns`.

## The page icon

The page icon is the icon browsers show in a tab and in bookmarks, which [themes.md](../themes.md#every-page) requires on every page. It stays at `brand/cyber-icon.svg`, and it is the app icon's flat 32-pixel drawing (`brand/icons/app-icon-32.svg`): the whole 64-unit mark in `#F4F4F4` with its die in the icon's green, on the same graphite gradient, with corners rounded by 3.5/16 of its side. A browser draws a tab icon at 32 device pixels on a high-density screen, where the 64-unit mark lands two units a pixel; on a 16-pixel screen it is scaled down and loses some sharpness at the pins.

Founder, 12 December 2026: the page icon first used the 16-pixel cut, white on flat `#141414`. Beside the app icon it read as an older, different logo (two pins a side, no die), so the site's tab icon now matches the app.

themes.md is a versioned contract between Cyber's web pages and the theme packs people write for them. Its version rises only when a class, a custom property or a page name is removed, renamed or moved. This change touches none of those, only the sentence that describes the icon, so the contract stays version 1.

## Where each file goes

| File | Now | After |
|---|---|---|
| `brand/cyber-mark.svg` | the hippo, 473 × 387, labelled "Hippo" | the mark, 64 × 64, `currentColor`, `role="img" aria-label="Cyber"` |
| `brand/cyber-mark-dark.svg`, `brand/cyber-mark-light.svg` | the cyber, for the README | the mark in `#F4F4F4` (for dark backgrounds) and `#0B0B0B` (for light) |
| `brand/cyber-icon.svg` | the hippo on ink blue `#1E2A4A` | the page icon above |
| `brand/cyber-mark-16.svg` | new | the 16-pixel cut, `currentColor` |
| `brand/cyber-app-icon.svg` | new | the 1024-pixel app icon master |
| `brand/icons/app-icon-16.svg`, `brand/icons/app-icon-32.svg` | new | the flat drawings for the small `.icns` slots |
| `brand/icons/draw.mjs` | new | writes every SVG above from the geometry in this document |
| `brand/icons/render.mjs` | new | renders the PNGs and the `.icns` from the SVGs and the share card |
| `app/cyber-app/assets/Cyber.icns` | new | the app icon. `bundle.sh` copies it to `Contents/Resources/` and names it in `CFBundleIconFile` |
| `plugins/codex/assets/icon.png` | 256 px, from the cyber icon; also the composer icon | 256 px, from the app icon: the plugin's `logo` |
| `plugins/codex/assets/composer-icon.png` | new | 64 px, flat, from `brand/icons/app-icon-32.svg`: the plugin's `composerIcon`, which Codex draws small |
| `plugins/codex/.codex-plugin/plugin.json`, `plugins/codex/skills/cyber/agents/openai.yaml` | brand colour ink blue `#1E2A4A`, the old icon's ground | brand colour `#5FB346`, the app's "live" green, which reads on light and dark |
| `brand/share-card.html`, `docs/assets/card-site.png` | a lime grid of tiles with the cyber | graphite, the mark, "One brain, many agents.", the app icon, and a corner bracket at each corner to frame the card |
| `docs/site/landing.html` | the cyber, inline, four times: the top bar, the seal, the comparison table's head and the footer; share-image descriptions of the old card | the mark, inline, four times, each sized as a square; the share-image descriptions describe the new card |
| `docs/site/landing.css` | widths for the footer, seal and table marks at the cyber's 1.54:1 | widths for a square mark: footer 56 and 64 px, seal 30%, table 24 px |
| `docs/site/theme/index.hbs`, `docs/site/demo/demo.js` | the cyber's path, inline | the mark's path, inline |
| `README.md` | the cyber, 120 px wide | the mark, 96 px square |
| `crates/cyber-theme` | includes the two brand files by path | the same code, with one string and its tests changed (below) |
| `brand/icons/check.mjs` | new | checks that every inlined copy of the mark is the mark, and that the cyber is drawn nowhere |
| `brand/icons/package.json` | new | pins `playwright-core` for `render.mjs` |
| `.github/workflows/ci.yml` | site checks | also runs `draw.mjs` and fails if the committed SVGs differ, then runs `check.mjs` |
| `.github/workflows/release.yml` | checks the app's zip | also checks the zip for the icon |

The registry is the static site that lists packs and themes. `cyber-registry` builds it, drawing the mark through `cyber-theme` (`src/site.rs`) and writing the page icon as `icon.svg` (`src/build.rs`). Its code doesn't change.

`cyber-theme` includes `brand/cyber-mark.svg` as `MARK_SVG` and `brand/cyber-icon.svg` as `ICON_SVG`. The registry's pages draw the mark beside the visible name, where a screen reader should skip it, so `mark_svg` swaps the file's `role="img" aria-label="…"` for a class and `aria-hidden="true"`. It finds that text by exact match, so the string it looks for changes from `aria-label="Cyber"` to `aria-label="Cyber"`, with the file.

## What stays

*   **The file names.** `brand/cyber-*.svg` keep their names. `cyber-theme` includes them by path at compile time, and renaming paths that code depends on is rename.md's Phase 2, in 1.x. New files are named `cyber-*`.
*   **The old drawing.** It stays in git history and is not kept as a separate file.
*   **The agents' logos** in `brand/agents/` don't change.
*   **The words on the pages.** The page titles' ` | cyber` suffix, the landing page's copy and its cyber film are not part of this change.

## How the images are made

`brand/icons/draw.mjs` is the source of the mark. It writes every SVG from the geometry above, with no dependencies, and gives the same output on every run, so CI runs it and fails when a committed SVG differs. An SVG edited by hand would be overwritten, and CI says so.

`brand/icons/render.mjs` opens each SVG in Playwright's WebKit, at the version `brand/icons/package.json` pins, and screenshots it at the sizes needed. It renders the ten `.icns` slots, which it packs with `iconutil` and doesn't keep, and the two plugin icons. It also renders `brand/share-card.html` at 2×. The card is an HTML page because it sets type, and it loads Geist from the site's own copies in `docs/site/fonts/`, not from the network. The script fails if either face doesn't load.

Three outputs are committed: `Cyber.icns` (about 1 MB), the plugin icons and the card. So building the app needs neither Playwright nor a browser. Each time they are rendered again, the repository grows by about 1.7 MB. Nothing in CI checks the PNGs against their sources, because that needs a browser: whoever changes `draw.mjs`'s output or the card runs `render.mjs`, on macOS, where `iconutil` runs.

## Checks

*   `cyber-theme`'s tests check that `MARK_SVG` starts with `<svg`, uses `currentColor` and carries `role="img" aria-label="Cyber"`, that `mark_svg` turns that into a class and `aria-hidden="true"`, and that `ICON_SVG` is the 16 × 16 page icon.
*   `cyber-theme`'s test also checks that neither file still holds the cyber's path or the old ink blue.
*   CI runs `draw.mjs` and fails on any difference in `brand/`, then `check.mjs`. That checks that the four copies in `landing.html` and the copies in `theme/index.hbs`, `demo/demo.js` and `share-card.html` carry the mark's exact path, and that the cyber's path is in none of the brand files or the README.
*   The site's checks (`check-agent-marks.py`, `check-demo-render.mjs`, `check-tokens.mjs`) still pass, and `cyber-registry`'s tests (`tests/registry.rs`) still find the mark inlined in its pages.
*   `release.yml` builds Cyber.app. A tag push runs every job and publishes the release. A run started by hand on a branch (`gh workflow run release.yml --ref <branch>`) runs only the app job and keeps the zip as a run artifact, publishing nothing. Its zip check now also requires `CFBundleIconFile` to be `Cyber`, `Contents/Resources/Cyber.icns` to be an icns, and the icns to hold the 16, 32, 128, 256, 512 and 1024-pixel slots.
*   The icon is looked at, not only tested: at 16, 32, 128 and 512 pixels, on dark and light, and as macOS itself draws an app bundle that names it (`NSWorkspace`'s icon for the bundle), before the pull request asks for review.

## Alternatives

*   **Rendering with resvg or rsvg-convert** instead of a browser. This would be deterministic, and would run in Linux CI, so the PNGs could be checked. Turned down for now: the share card sets type, which these tools render less faithfully, and neither is installed on the machines that make the images today. If the PNGs drift, this is the fix.
*   **SVGs edited by hand** instead of generated. Turned down: the 3D icon is a few hundred polygons computed from the mark, and hand edits to one size would drift from the others. With a generator, a geometry change is one edit.
*   **Generating the images in CI** instead of committing them. Turned down: the `.icns` needs macOS (`iconutil`), and building the app should need neither a browser nor Node.
*   **An Icon Composer icon** (`CFBundleIconName`, compiled into `Assets.car` by Xcode's `actool`) instead of an `.icns`. It would give macOS 26 and later our own dark, tinted and clear versions. Turned down for 1.0: the app is built with Cargo, not Xcode, and `actool` would bring Xcode into the build. Revisit in 1.x, with notarisation.
*   **PNG favicons at several sizes** instead of one SVG page icon. Turned down: [themes.md](../themes.md) already names one SVG, every current browser draws SVG icons, and the 16-pixel cut doubles cleanly at 32.

## Risks

*   **macOS's icon styles.** From macOS 26, a person can choose a dark, tinted or clear icon style, and macOS recolours icons that don't provide their own versions. In the tinted style, which the founder's Mac uses, macOS drew ours in greys, with no green, but in its own shape with no plate around it, so the shape is read as conforming. In the default style it is drawn as made. An Icon Composer icon in 1.x would let us choose the other styles' colours.
*   **The superellipse is not exactly Apple's shape.** At Dock sizes the difference is under a pixel. macOS drew it without a plate (above).
*   **The mark beside the old name.** The landing page still says "cyber" and shows the cyber film, so for a while the chip sits beside the old name there. The site's text is the rename's work, not this design's.
*   **Confusion with the app's own chip drawings.** [desktop.md](desktop.md) gives each chip a glyph and a letter, and draws the start block as a square circuit package. A brand mark that is also a chip could be read as one of them. The app's restyle decides how they differ: the brand mark appears only in the window's title bar, and the start-block drawing changes there if needed.
*   **A dark page icon on a dark tab strip.** The `#141414` square nearly disappears on a dark browser's tab strip, leaving the mark itself, which keeps a contrast of about 17:1 with its square.
