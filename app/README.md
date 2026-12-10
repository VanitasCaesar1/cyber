# hippo desktop app

The desktop app designed in [`docs/designs/desktop.md`](../docs/designs/desktop.md): a window over hippo's files, built on [Rune](https://github.com/anomalyco/rune), a Rust UI framework (MIT, pre-release).

**Status: a first window, Home, Search, the Loadout and Settings.** The window opens with its top bar and Home, drawn from a hippo home it reads (`$HIPPO_HOME`, else `~/.hippo`), and ⌘K opens a search over rules, notes and sessions. Settings shows hooks, memory sources, learning, the schedule and the home; The Loadout lists the chips folder and opens a chip in the editor, and writes none; Memory and Welcome come after. The app only reads: a button that would change something copies the command that does it.

It is its own Cargo workspace, so the engine's build, lockfile and CI never compile Rune. macOS only in 1.0.

## Build and run

```sh
cd app
cargo run                 # opens the window
cargo test --locked
```

The workspace pins the toolchain Rune pins (`rust-toolchain.toml`, 1.99.1). The first build compiles Rune's dependency tree and takes a few minutes; `target/` stays a few hundred megabytes (`[profile.dev]` keeps line tables only).

## Check a screen without a person

Rune renders the real view, with its renderer and layout, on a virtual clock, with no display:

```sh
cargo build
scripts/render.sh target/debug/hippo-app /tmp/hippo-screens   # PNG + element tree per screen, light and dark
HIPPO_HOME=<a scratch home> target/debug/hippo-app --scene home --theme dark --snap home.png --tree home.json
target/debug/hippo-app --list-scenes
```

`scripts/render.sh <binary> <dir> [scale] [demo dir]` renders every screen in both appearances, over an empty scratch home and, when `scripts/demo-home.sh` made a demo dir, over that too (it never reads the real `~/.hippo` or the real agent folders), and checks them with `scripts/check-renders.py`: the PNG has the window's size and is not blank, the tree has no Rune warnings, and the accessibility tree holds the top bar. CI runs it as the `app-screens` job and keeps the output as an artifact. `tests/` runs the same view in Rune's headless runtime and asserts on its accessibility tree.

## The Rune pin

`app/Cargo.toml` and `hippo-app/Cargo.toml` pin one revision of Rune's `dev` branch (`140be42`), and `Cargo.lock` records it. Cargo does not inherit `[patch.crates-io]` from a dependency, so Rune's nine patch entries are copied into `app/Cargo.toml` at the same revision. The pin is by revision, not vendored in the tree: Rune's repository is about 280 MB, and a pinned revision of an append-only branch rebuilds the same. `cargo vendor` can make an offline copy on a machine that needs one.

To bump it (its own pull request, at most once per minor release, and the headless renders must not change without a reason):

1. Read `git show <rev>:Cargo.toml` in a Rune clone, and change the `rev` in both manifests and every `[patch.crates-io]` line, adding or dropping entries as Rune's list changes.
2. `git -C <rune clone> show <rev>:Cargo.toml > /tmp/rune-Cargo.toml && python3 -I scripts/check_rune_pins.py --rune-manifest /tmp/rune-Cargo.toml` (Rune's own script, MIT; CI runs it as `rune-pin`).
3. `cargo update -p rune`, then `cargo fmt --all --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`, `cargo deny check`, and compare the renders.

Rune's default features include audio and video decoding (MPL-2.0 crates). The app turns them off and keeps the Metal back end, the accessibility tree, PNG, SVG and the headless tooling, so `deny.toml` allows only the licences the root one does.

## What the first window checked against Rune

`desktop.md` asks the first pull request to check each custom component and the status item against Rune's drawing API. Home draws each of them; `docs/designs/desktop.md`'s fallbacks were not needed.

| Component (desktop.md) | Result |
|---|---|
| Bento tile, glass sub-card, round and capsule buttons, chip | Drawn: a gradient fill, a 1-point inset highlight, a border, a drop shadow and Apple's continuous corners (`El::continuous_corners`; shadows keep circular corners). Hover, press and focus come from `hover_fill`, `press_scale` and `focus_ring`. The capsule buttons are plain elements, not the kit's `Button`: its variants have fixed skins, and a fully round uppercase lime capsule is simpler to draw than to override |
| Tile title | Two uppercase lines; the accessible name is the sentence-case words (asserted in `tests/shell.rs`) |
| Coverage field | One canvas of rounded rectangles, rings and lines. It is one `img` in the accessibility tree, so its dots are not individually inspectable; its name carries the report's sentence |
| Dot-matrix numeral | One canvas, 5 × 7 dots a glyph. Digits, `.`, `%`, `K`, `B` so far |
| Gauge | A 220° arc as a polyline with ticks and an end dot |
| Auto-keep switch | A round power button and an On/Off capsule in one element with the `switch` role and a checked state; the whole thing presses (on Home that copies the command that changes the setting) |
| Section capsule | The kit's `SegmentedControl`, with its radio-group semantics |
| Geist and Geist Mono | Ship in the binary through `AppSpec::fonts` (SIL OFL, `hippo-app/fonts/OFL.txt`); tabular figures through the `tnum` feature |
| Status item | Rune has `App::tray` (an `NSStatusItem` on macOS, with a menu or an activate event). It is not used yet; the frosted panel the design draws would be an overlay with a system material, and has not been tried |
| Real background blur | Rune has `El::system_material` (a native visual-effect view on macOS). Not used yet; tiles are drawn glass, as the design says |

The top bar's search and bell buttons are drawn and named but do nothing yet: the bell opens Home's Needs-you tile (next pull request) and search opens ⌘K (the one after).

## Fonts

Geist and Geist Mono © The Geist Project Authors, SIL Open Font License 1.1: `hippo-app/fonts/OFL.txt`.
