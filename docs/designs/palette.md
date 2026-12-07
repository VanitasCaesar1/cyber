# One palette: Hippo

*   **Author:** VanitasCaesar1
*   **Status:** Draft
*   **Date:** 2026-12-07

--------------------------------------------------------------------------------

## Overview

hippo's colours today are graphite and lime: near-black or near-white neutrals, and lime `#C8F031` as the one accent for what comes from the person (their corrections, the rules they keep, the primary button). This design replaces them everywhere at once with **Hippo**, the animal's own colours, taken from a photograph of one: deep hide `#523837`, rose clay `#A0675E`, sand `#F4E6D9`, dusty pink `#B99796` and mauve `#95767E`. The hide gives the neutrals (warm brown-black in dark, sand in light) and the colour of hippo's own work; the dusty pink of its skin is the one accent for the person, with a deep clay red for the person's words on light grounds. The meanings of every colour stay as they are; only the values change.

The founder asked for the change ("we also change the colour palette of hippo"). Three options were built first as complete token sets, rendered on the landing page concept and the live demo replica in both themes, with every text pair checked against its contrast floor (`.egm/site-b2/palettes/`). The founder turned down the leading one, First light, for its orange accent, then a riverbank option for its water framing, then a slate version of Hippo for its blue-grey neutrals (no blue at all), and sent the palette they wanted: five swatches picked from a photograph of a hippo. Hippo's neutrals and accent are built from those five colours; only `ok` and `bad` keep hues of their own, because confirmed and rejected need a green and a red. It is checked the same way.

## The Problem

1.  **Lime says nothing about the product.** hippo is a night pass and a morning decision: it reads the day's sessions while you sleep, and you keep or dismiss what it found. Lime is a brand colour with no link to that story. The Hippo palette carries it without a caption: hippo is its own animal, everything hippo does is drawn in its hide, and what the person keeps is the one pink.
2.  **The app icon already disagrees with the app.** The icon is the hippo mark on ink blue `#1E2A4A`; every screen inside is graphite and lime. Neither is the animal's colour.
3.  **Lime is written into 20 files, and only two are checked.** `brand/tokens.json` is the source for Hippo.app's night map (`app/hippo-app/src/ui/night/kit.rs`) and the live demo (`docs/site/demo/demo.css`), and `docs/site/check-tokens.mjs` fails when those two drift. Every other copy is a literal: `docs/site/landing.css` (15 values), the glass components' source (`islands.tsx`, `main.tsx`, `pond.ts`) and their built `dist/`, the web theme default `--hp-bar-focus` (`crates/hippo-theme/css/base.css`, `dark.css`), the registry site and the `large-type` pack's theme, the app's editor themes (`crates/hippo-core/themes/hippo-dark.json`, `hippo-light.json`), the share card's HTML and its Rust renderer (`crates/hippo/src/card/render.rs`), and two design docs (`desktop.md`'s colour table, `brain-links.md`). Eleven more files name lime in words. A palette change made by hand would leave some of them lime, and nothing would notice.
4.  **The 1.0 design names lime as the accent.** `desktop.md` ("lime as the only accent", its colour table) and `hippo-1.0.md` (Design: "one accent colour, colours that start from `brand/tokens.json`") are the parent's contracts. Changing the palette without them leaves the 1.0 app to be built in the old colours.

## Goals

1.  **One palette everywhere.** After this change, every surface that draws hippo's colours (Hippo.app, the live demo, the landing page and site theme, the glass components, the built-in web themes and packs that copy the default, the editor themes, the share card and its renderer) uses the Hippo palette's values, in both themes. No file outside `.egm/` and `CHANGELOG.md` holds `#C8F031`, `#0F1400` or lime's other values.
2.  **Same meanings.** Each token keeps its role: `you` for the person's marks, `night` for hippo's own work, `ok` and `bad` for confirmed and rejected, the greys for structure. No screen changes layout or wording because of the palette.
3.  **Every copy is checked.** `docs/site/check-tokens.mjs` grows from two files to every file in Goal 1 that holds palette values, and fails CI when any differs from `brand/tokens.json`. A lime literal anywhere fails it.
4.  **Contrast floors hold.** Every text-on-ground pair meets 4.5:1 (3:1 for large text, focus rings and marks) in both themes, measured from the token values; the web theme contract's pairs in `docs/themes.md` meet their floors. The lowest pair is stated in the doc.
5.  **The parent agrees.** `desktop.md`'s colour section and `hippo-1.0.md`'s Design line name the Hippo palette, so the 1.0 app is built in it.

## Non-Goals

*   **No layout, type or motion change.** The landing page redesign (concept B2) is separate work; this design changes colour values only, on today's pages and today's app.
*   **No new tokens and no theme contract change.** The token names and the web theme contract's properties stay as they are; only default values change. Packs and personal CSS that set their own colours keep them.
*   **No per-user accent choice.** One palette ships. A theme pack can still recolour, as today.
*   **Raster images are not regenerated here.** Screenshots of the app in lime (`docs/assets/app-*`, `docs/assets/readme/`), the 1.0 mockups (`docs/assets/app-next-*.webp`, `docs/assets/designs/desktop-*.webp`) and the share card's image (`docs/assets/card-site.png`) are recaptured or redrawn as follow-up work, listed in the plan, not hand-edited.
*   **The app icon is not redrawn here.** Whether its ink-blue ground moves to the hide is an open question; the icon is a raster, recoloured with the other images if at all.
*   **The landing page's fields stay on the landing page.** The story's day (`--day`, deep hide in dark, a paler sand in light) and its kin are page-only fields in the landing page's CSS; they are not app tokens and do not enter `brand/tokens.json`.

## Open Questions

*   **Pink beside red.** A pink count can sit beside a red one on the Morning screen. The photo's pink is dusty and low in chroma, and `bad` is a saturated vermilion (`#E8735E` dark, `#A3321F` light), so they differ in saturation as well as hue. Is that enough for people with red-green colour blindness? The plan checks the Morning screen through a protanopia and deuteranopia simulation before the switch merges; if the two blur, `bad` moves further toward orange-red, not `you`.
*   **A pale primary button on a light page.** The pink fill stands 2.16:1 against the light canvas (lime stands 1.3:1 today), so on light grounds the button is carried by its near-black label (`#22151A`, 6.66:1 on the fill) and its shape, not its edge. Is that enough for the one primary action on a screen, or does the light theme need a 1-point `you-line` ring on filled buttons?
*   **The app icon's ground.** The icon is the mark on ink blue `#1E2A4A`, the last blue in the product. Moving it to deep hide `#523837` would finish the change; it is a raster, so it would be redrawn with the images in PR 6. The founder decides; until then it stays.

## Technical Plan (Architecture)

### The values

The Hippo palette keeps every key of `brand/tokens.json` and changes only values. The full sets are in `.egm/site-b2/palettes/hippo/tokens.json`; the anchors:

| Token | Dark | Light | Meaning (unchanged) |
|---|---|---|---|
| canvas / surface / raised | `#161011` / `#1E1617` / `#261C1D` | `#F4E6D9` / `#FBF5EF` / `#FFFFFF` | grounds |
| text / muted / faint | `#F4E6D9` / `#BFAAA6` / `#9C8783` | `#2A1B1C` / `#5C4647` / `#6B5556` | text levels |
| you / you-ink | `#B99796` / `#22151A` | `#B99796` / `#22151A` | the person's fill and the ink on it |
| you-text / you-bg / you-line | `#E3C6C4` / pink at 16% / at 62% | `#7A3F3A` / `#EDD9D6` / `#8F5F5C` | the person's words and marks |
| night | `#CDB7BD` | `#523837` | hippo's own work, focus rings |
| ok / bad | `#93C4A0` / `#E8735E` | `#2C6E47` / `#A3321F` | confirmed and rejected |

Four of the photo's five colours are values here: sand is the light canvas and the dark text, dusty pink is `you`, deep hide is light `night` and `you-stroke`, and mauve tints the dark map edges (`night-line`, `#C2A6AE` at 55%). Rose clay is not a token; the landing page uses it for its own marks (focus rings, the first window dot).

The lines, dots and `night-bg` move from neutral white or black at low alpha to the palette's own tints (sand `rgba(232,210,204,…)` in dark, hide `rgba(82,56,55,…)` in light), so the greys are warm rather than pure. `you` is the same in both themes, as lime is today. `you-line` is 62% in dark, not lime's 50%, so the rule card's edge clears its 3:1 floor against `surface` (3.37:1).

### Where the values live

Today one file is the source and two copies are checked. After this change the same file is the source and every copy is either checked by name or no longer a copy:

```
                         brand/tokens.json   (the only place a palette value is written by hand)
                                 |
        +------------------------+-------------------------+---------------------------+
        | full copies, checked token by token              | single values, checked     | no copy any more
        |                                                  | against a named token      |
  app/hippo-app/src/ui/night/kit.rs (Nt)        crates/hippo-theme/css/base.css,     docs/site/glass/src/*
  docs/site/demo/demo.css                         dark.css (the web theme defaults)   (reads --you, --you-ink
  docs/site/landing.css (:root blocks)          registry/site/theme.css               from the host page)
  brand/share-card.html (:root)                 packs/large-type/theme.css
                                                crates/hippo-core/themes/hippo-*.json
                                                  (editor: search match, warning)
                                 |
                     docs/site/check-tokens.mjs (CI)
                       1. every copy equals tokens.json
                       2. no lime value anywhere in tracked text files
                          (except CHANGELOG.md and .egm/)
                       3. every contrast pair in the list meets its floor
```

*   **Full copies** carry the token names already (`--you`, `--you-ink`, … in `demo.css`, `landing.css` and the share card; `you`, `you_ink`, … in `Nt`). The check reads each `:root` block (or `Nt::of`'s two blocks, as today) and compares every key it shares with `tokens.json`. `landing.css` has a third block inside `@media (prefers-color-scheme: light)`, checked like `demo.css`'s. Keys a file adds for itself (`landing.css`'s `--n-ground`, `--n-pool`, `--n-lime-pool`) are not tokens; their lime one is renamed `--n-you-pool` and computed from `--you` with `color-mix`, so it can't drift.
*   **Single values** are files that take one or two colours from the palette and set their own for the rest. Each is listed in the check with the token it must equal: the web theme default's `--hp-bar-focus` is `you` (the focus ring on the top bar, held to 3:1 against `--hp-bar-bg`), and the editor theme's `search.match_background` is `you` at 20%. The web theme defaults' other values (`--hp-page-bg`, `--hp-bar-bg`, `--hp-text`, …) move to the Hippo palette's grounds as `.egm/site-b2/palettes/hippo/web-theme.css` gives them, and are checked against the tokens they come from. The editor theme's `warning` takes the 1.0 palette's amber `warn` (`#FBBF24` dark, `#B45309` light): with a pink accent, amber no longer collides with the person's colour.
*   **The glass components stop holding colours.** `islands.tsx` (`LIME`), `main.tsx` (the Draft badge) and `pond.ts` (`let lime`) read `var(--you)` and `var(--you-ink)` from the page that hosts them, through Tailwind's arbitrary values (`bg-[var(--you)]`) and, in the pond's canvas, `getComputedStyle(document.documentElement).getPropertyValue('--you')`. Only the landing page loads the glass components today (`landing.html`), and it defines `--you` and `--you-ink`; a page that loads them later without those tokens gets `currentColor`, never lime. `glass/dist/` is rebuilt from the source in the same change, as the site build already requires.
*   **The ban scan** is what makes Goal 1 checkable: after the switch, `#C8F031`, `#0F1400`, `#D9F77A`, `#3F5A00`, `#EEF9C8`, `#8DB31A` and `rgba(200, 240, 49, …)` in any spelling fail the check outside `CHANGELOG.md` and `.egm/`. Design docs that record lime as history (`desktop.md`'s old table, `brain-links.md`) are edited to the new values, since they describe what is built.
*   **Contrast** of the tokens moves into the check: the app token pairs the palette generator measured, computed with the WCAG formula from `tokens.json`, a colour with alpha laid over its named ground first. The web theme contract's floors are not repeated there: `hippo-theme` already holds the built-in themes to them in its tests (`default_meets_the_contrast_floors`, `dark_meets_the_contrast_floors`), and `hippo-registry build` holds the registry site's theme and every listed pack to them. Of the 166 pairs measured for the Hippo palette across the page, the app tokens and the contract, none is below its floor. Among the app tokens the lowest text pair is `faint` on `raised` (dark) at 4.90:1, and the pair closest to its floor is `night-line` on `canvas` (map edges, light) at 3.29:1 against 3:1. On the landing page the lowest is the header's links on the pink field at 4.64:1.

### What the first pass missed

A sweep of `main` for every spelling of lime (hex, `rgba(200, 240, 49, …)`, `0xC8, 0xF0, 0x31`, and the word) found three more places, now part of the plan:

*   **The 1.0 palette is a second palette.** `desktop.md`'s Colour section is not `brand/tokens.json`: it is a glass palette on a warm graphite ground (`#121211`, lifted to `#1A1A18` in two pools; `#E9E8E4` / `#F2F1EE` in light), with its own `ok`/`warn`/`bad`, and Stage 10 writes it back into `brand/tokens.json` when today's `kit.rs` and `demo.css` are removed. The landing page already draws it (`landing.css`'s `--n-ground`, `--n-pool`, `--n-lime-pool`). This design rewrites that table in the Hippo palette so Stage 10 writes it: the ground is `canvas` lifted to `surface` in the pools (`#161011` / `#1E1617`), and in light a deeper sand `#EDDDCF` lifted to the canvas sand `#F4E6D9`, dark enough for white glass to show, as today's `#E9E8E4` is. On that light ground `faint` stands 5.18:1 (today's stands 4.18:1), and the `ok`, `bad` and `warn` dots 4.62:1, 5.22:1 and 3.79:1 against a 3:1 floor. Glass, edges and highlights stay white and black at the same alphas. `warn` keeps its amber (`#FBBF24` / `#B45309`).
*   **The share card is drawn in Rust too.** `crates/hippo/src/card/render.rs` (the PNG `hippo` writes for a day's card) holds four colours as byte constants: the ground, lime, the muted and the body text. It joins the single values, checked against `canvas`, `you`, `muted` and `text` (dark).
*   **The word "lime" is in code and docs.** About 30 comments in `app/hippo-app/src/ui/` and `crates/hippo-view/src/night/map.rs` (and one test name there), `app/README.md`, and four design docs (`app-night-map.md`, `app-header.md`, `brain-links.md`, `desktop.md`) say "lime" for the `you` colour. They are reworded to name the role (`you`, "the person's colour"), not the new hue, so the next palette change finds nothing to rename. The ban scan also fails on the whole word `lime` outside `CHANGELOG.md` and `.egm/`.

### The order of changes

One change per pull request, each green on its own, and no release shows a mix of palettes:

1.  **This design.**
2.  **The glass reads the host page's tokens.** No colour changes: the landing page still defines `--you` as lime, so the page looks the same. `dist/` rebuilt.
3.  **The check grows.** `check-tokens.mjs` checks every copy in the diagram and the contrast pairs, still against lime; the ban scan lands disabled (it would fail on lime itself) behind a list that PR 4 fills.
4.  **The switch.** `brand/tokens.json` and every copy change together, the ban list is filled with lime's values, `desktop.md` and `hippo-1.0.md` name the Hippo palette, and `CHANGELOG.md` says so. It has to be one pull request, because the check fails on any half-switched state.
5.  **The `large-type` pack**, after the switch: its copied colours move to the Hippo palette, with a new version and a fresh pack review receipt, because the registry pins it to a commit.
6.  **Rasters, after the switch:** the app screenshots recaptured from the demo home in the new palette, the 1.0 mockups redrawn, the share card re-rendered. Until then the site keeps today's images, and their lime is the only lime left; the ban scan doesn't read images.

## Alternatives Considered

### Alternative A: Keep graphite and lime

*   **Description:** Leave the values as they are; fix only the unchecked copies.
*   **Reason for rejection:** The founder asked for a new palette, and the problem it answers (lime says nothing about a night pass and a morning decision, and disagrees with the ink-blue icon) stays. The checking half of this design is worth doing either way, and PRs 2 and 3 can ship even if the switch is stopped.

### Alternative B: Blue pencil (warm carbon and paper, cobalt `#2E57E4`)

*   **Description:** Warm neutrals and an editor's blue for the person's marks; cobalt with white ink fills the Friday field.
*   **Reason for rejection:** It is the most distinctive option in light mode and the least in dark: a blue button on a near-black app is what most developer tools look like, and hippo's app is dark-first. Blue highlighted words also read as links. Cobalt needs white ink, so every place lime carries dark ink today (Keep, counts, the demo button) inverts. Its button stands 3.3:1 against the dark canvas, the weakest of the three.

### Alternative C: Water lily (pond green, lily pink `#F4B4C8`)

*   **Description:** Green-black neutrals for the pond the app already draws, and a pale pink for what the person keeps.
*   **Reason for rejection:** The Hippo palette keeps its idea, one pink for the person, and changes what made it weak. The green-black neutrals matched nothing else hippo draws; the Hippo palette's are the animal's hide. Its raspberry text on a pink wash in light mode read like an error; the Hippo palette's words are a deep clay (`#7A3F3A`). Its pale lily pink on green read as sweet, closer to a consumer brand than a tool; the Hippo palette's pink is dustier and sits on brown. The risk Water lily named, pink beside `bad`, remains, and is the first open question.

### Alternative D: Generate every copy from `brand/tokens.json` at build time

*   **Description:** A generator writes `kit.rs`'s `Nt` values, the `:root` blocks of `demo.css` and `landing.css`, and the theme defaults from the JSON, so no copy is ever written by hand.
*   **Reason for rejection:** Each copy lives in a different build (the GPUI app's Cargo workspace, the site's shell build, the glass components' Vite build, `include_str!` in hippo-core), so a generator has to run before each of them or its output has to be committed anyway, which brings back the check. The check is one existing script in CI that already reads two of the copies; widening it gets the same guarantee with no new build step. If copies multiply after 1.0 (the new app writes its palette back into `tokens.json`, per `desktop.md`), generating is worth revisiting.

### Alternative E: First light (ink blue, marigold `#FFB627`)

*   **Description:** Ink-blue neutrals and a marigold accent with dark ink: cool for the night, warm for the person. It was the leading option of the first three, and a full design was drafted for it.
*   **Reason for rejection:** The founder turned down the orange ("i dont like orange color"). It also had a cost of its own: amber is the usual colour of warnings, so a marigold "4 rules waiting" could read as "4 problems", and the 1.0 palette's amber `warn` and the editor's `warning` would have had to move off amber. The Hippo palette keeps First light's structure (one light accent with dark ink on dark neutrals, a full-bleed accent field) and avoids both.

### Alternative F: Mauve or rose clay as the accent

*   **Description:** The photo's mauve `#95767E` or rose clay `#A0675E` as `you`, with the dusty pink kept for washes.
*   **Reason for rejection:** Both are mid-dark, so dark ink on them is weak (mauve) or they need white ink (clay), and every place lime carries dark ink today (Keep, counts, the demo button, the Friday field) would invert. Both also sit close to the hide's browns in dark mode and stop reading as the one accent. Mauve stays in the map edges; clay stays on the landing page's own marks.

### Alternative G: Slate Hippo (blue-grey neutrals, pink `#DDA0B2`)

*   **Description:** The first version of this design: cool slate and blue-grey neutrals for the night, a brighter dusty pink for the person, mud and sand only on the landing page.
*   **Reason for rejection:** The founder ruled out blue and asked for the photo's colours instead. The hide's browns also join the night and the day into one material, where the slate version needed separate earthy fields to warm it.

### Alternative H: Riverbank (water greens and blues)

*   **Description:** The hippo's river: water greens and blues for the neutrals, mud for the day.
*   **Reason for rejection:** The founder turned down the river framing. The product is the animal, not its habitat.

## Detailed Implementation

Every file the change touches, by pull request. "Values" means the Hippo palette's values as `.egm/site-b2/palettes/hippo/` gives them (`tokens.json`, `web-theme.css`), or as this doc gives them where that folder has none (the 1.0 glass ground, `warn`).

### PR 2: the glass components read the page's tokens

*   **`docs/site/glass/src/islands.tsx` (Modify).** The `LIME` class pair becomes a class that takes the fill and ink from `var(--you)` and `var(--you-ink)`, and the constant is renamed for its role (the primary link). *Why:* the hero's primary glass button is the only place the glass bundle decides a colour; after this it follows the page.
*   **`docs/site/glass/src/main.tsx` (Modify).** The Draft badge and the header comment that names "a lime glass button" use the same tokens and words. *Why:* same reason, and the comment would be wrong after PR 4.
*   **`docs/site/glass/src/pond.ts` (Modify).** The `lime` variable is renamed `you`, and its fallback when the page has no `--you` becomes `currentColor`'s computed value, not a hex. The code already reads `--you` on each theme change; only the fallback and the names move. *Why:* a page without the tokens should look plain, not lime.
*   **`docs/site/glass/dist/glass.js`, `glass.css` (Regenerate).** Rebuilt with the package's own `npm run build`, as `build.sh` expects (`dist/` is committed). *Why:* the site ships `dist/`, not `src/`.

The landing page still defines `--you` as lime, so this PR changes no pixel; its review checks that by comparing screenshots of the landing page before and after in both themes.

### PR 3: the check covers every copy

*   **`docs/site/check-tokens.mjs` (Modify).** It keeps its two checks (`kit.rs`'s `Nt::of`, `demo.css`) and adds:
    *   the full copies: `landing.css`'s three `:root` blocks and `brand/share-card.html`'s, compared key by key with `tokens.json`;
    *   the single values, each listed with the token it must equal: `--hp-bar-focus` and the other contract values in `crates/hippo-theme/css/base.css` and `dark.css`, `registry/site/theme.css`, `packs/large-type/theme.css`, the two editor themes' `search.match_background` and `warning`, and `render.rs`'s four byte constants;
    *   `docs/themes.md`'s default-values table against `base.css` and `dark.css`, so the contract's documentation can't drift from the built-in themes again (today it does: the table still lists the colours from before 0.7.2);
    *   the token contrast pairs, with their floors, read from a list in the same file (the web theme contract's pairs stay in `hippo-theme`, which already checks them);
    *   the ban scan over every tracked text file (`git ls-files`), with an empty ban list. *Why:* each of these has to exist before the switch, so the switch is checked the moment it lands; landing them against lime first shows the check passes on today's tree and fails on a single changed copy.
*   **`.github/workflows/ci.yml` (No change).** It already runs `node docs/site/check-tokens.mjs .`; the growth happens inside the script.
*   **`brand/tokens.json` (Modify, `about` only).** The description names every file the check now reads. *Why:* the source should say where it is copied.

### PR 4: the switch

All in one pull request, because the check fails on any half-switched tree.

*   **`brand/tokens.json` (Modify).** Every value in both themes to the Hippo palette; `about` says "hide and dusty pink, from a photograph of a hippo".
*   **`app/hippo-app/src/ui/night/kit.rs` (Modify).** `Nt::of`'s two blocks to the new values. Its contrast test (your words on `you-bg`, the `you` fill) keeps its floors; only its messages stop saying "lime". *Why:* this is today's app; it is removed in 1.0's Stage 10, which then builds from `tokens.json` and `desktop.md`, both already in the Hippo palette.
*   **`app/hippo-app/src/ui/` comments (`controls.rs`, `fleet.rs`, `inbox.rs`, `incidents_ui.rs`, `kit.rs`, `night/brain.rs`, `replay_ui.rs`) and `crates/hippo-view/src/night/map.rs` (Modify, words only).** "lime" becomes the role (`you`, "the person's colour"); the map's test `under_a_hover_lime_is_never_drawn_beside_grey` is renamed for the role. *Why:* the ban scan's word check, and the next palette change.
*   **`docs/site/demo/demo.css` (Modify).** Both `:root` blocks and the `prefers-color-scheme` block to the new values; its header comment names the colours. *Why:* the live demo is checked against `tokens.json` already.
*   **`docs/site/landing.css` (Modify).** Its `:root` blocks to the new values; the "Graphite glass" block's `--n-ground` and `--n-pool` to the 1.0 ground in this doc's Technical Plan; `--n-lime-pool` renamed `--n-you-pool` and computed from `--you`; `a.go`'s literal replaced by the token; the header comment's palette line rewritten. *Why:* the landing page is the largest uncontrolled copy today.
*   **`brand/share-card.html` (Modify).** Its `:root` block and its comment. *Why:* the HTML card is the source the PNG renderer was drawn from.
*   **`crates/hippo/src/card/render.rs` (Modify).** The ground, accent, muted and body-text constants to the Hippo palette's dark `canvas`, `you`, `muted` and `text`; the accent constant renamed for its role. *Why:* a day's card is a picture people share; it should be in the product's colours. A card a person already made keeps its colours; only new ones change.
*   **`crates/hippo-theme/css/base.css`, `dark.css` (Modify).** Every colour property of the contract to `web-theme.css`'s values. *Why:* the built-in themes are what a person sees in `hippo serve` and the docs without a pack. Their URLs carry the file's hash, so browsers fetch the new file on the next release.
*   **`docs/themes.md` (Modify, values only).** The default-values table to the built-in themes' new values. The properties, their meanings and the contrast pairs are unchanged, so this is not a contract change. *Why:* the table documents the defaults, and PR 3's check now holds it to them.
*   **`registry/site/theme.css` (Modify).** Its values to `web-theme.css`'s, with the page and content grounds kept equal as they are today. *Why:* the registry's pages and the docs share the landing page's look; `hippo-registry build` already enforces the shared theme rules and contrast floors on it.
*   **`crates/hippo-core/themes/hippo-dark.json`, `hippo-light.json` (Modify).** The editor colours that follow the palette (grounds, text, selection) to the Hippo palette; `search.match_background` to `you` at 20% (dark) and 40% (light), as lime's alphas are today; `warning` to the 1.0 palette's amber `warn`. *Why:* the app's editor is part of the app.
*   **`docs/designs/desktop.md` (Modify).** The Colour section's table and its "Lime is the one accent" paragraph to the Hippo palette: the ground and pools from the Technical Plan, `you` fill `#B99796` and mark `#7A3F3A` in light, `ok` and `bad` from `tokens.json`, `warn` unchanged; "Graphite glass" becomes "Hide glass" in the Look and feel heading's line; every other "lime" in the doc becomes the role. *Why:* it is the 1.0 contract Stage 10 builds from. This edit is in a parent design, so it needs the founder's approval, which approving this doc is asked to include.
*   **`docs/designs/hippo-1.0.md` (Modify).** The Design line names the Hippo palette. *Why:* Goal 5.
*   **`docs/designs/app-night-map.md`, `app-header.md`, `brain-links.md` (Modify, words and values).** "graphite and lime" and "lime" become the palette's name and the role; `brain-links.md`'s drop-slot tint gives the token, not a hex. *Why:* they describe what is built.
*   **`app/README.md` (Modify).** The look's description. *Why:* the README stays honest.
*   **`docs/site/check-tokens.mjs` (Modify).** The ban list is filled: lime's six hex values and its `rgba` and byte spellings, and the word `lime`, outside `CHANGELOG.md` and `.egm/`.
*   **`CHANGELOG.md` (Modify).** One entry: the palette, where it shows, and that cards and screenshots made before keep their colours.

### PR 5: the `large-type` pack

*   **`packs/large-type/theme.css` (Modify).** Its colours are a copy of the built-in dark theme's, so they move to `web-theme.css`'s dark values; the pack's version goes to 1.0.1 in `pack.toml`.
*   **`registry/packs/large-type.toml` (Modify).** The pinned `commit` moves to the merged PR 5 commit.
*   **`registry/reviews/<new id>.json` (Add).** A fresh-context pack review of 1.0.1, run by `pack-reviewer` as the registry requires; the 1.0.0 receipt stays. *Why separate:* the registry pins a commit on `main`, so the pack must change in a merged commit first, and a listed pack never changes without its own review receipt. Until this lands, `large-type` users keep graphite and lime, which the check allows because the file is excluded by name until PR 5, with a note in the check saying so.

### PR 6: the images

*   **`docs/assets/app-*.{webp,jpg}`, `docs/assets/readme/app-*.jpg` and the other app captures there (Regenerate).** Recaptured from `app/scripts/demo-home.sh`'s synthetic home in the new palette.
*   **`docs/assets/app-next-*.webp`, `docs/assets/designs/desktop-*.webp` (Regenerate).** The 1.0 mockups, redrawn from `desktop.md`'s new table.
*   **`docs/assets/card-site.png` (Regenerate),** the share card, made with `render.rs` after PR 4.

No image is hand-recoloured. Until this PR, the site's images are the only lime left, which the ban scan, reading text only, allows.

### Verification

*   CI's `check-tokens.mjs` passes after each PR; in PR 3 it also fails on purpose when one copy is changed by hand (shown in the PR description).
*   `cargo test --workspace --locked` (hippo-view's map tests, `hippo-theme`'s contrast tests, the card tests in `crates/hippo/src/card/`) and `cargo test --locked` in `app/` (the night kit's contrast test).
*   The app, run on `demo-home.sh`'s home in both appearances, and the landing page, demo and registry pages screenshotted in both themes with Playwright WebKit, compared against the palette folder's renders.
*   The Morning screen, viewed through protanopia and deuteranopia simulations, tells a pink count from a red one before PR 4 merges (Open Questions).
