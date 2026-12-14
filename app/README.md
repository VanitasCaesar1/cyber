# Cyber desktop app

The desktop app designed in [`docs/designs/desktop.md`](../docs/designs/desktop.md): a window over Cyber's files, built on [Rune](https://github.com/anomalyco/rune), a Rust UI framework (MIT, pre-release).

**Status: a first window, Home, Search, Memory, the Chips section and Settings.** The window opens with its top bar and Home, drawn from a Cyber home it reads (`$CYBER_HOME`, else `~/.cyber`), and ⌘K opens a search over rules, notes and sessions. Settings shows hooks, memory sources, learning, the schedule, the home, and the page "Session start and skills": each agent's base, the holdout, the chips and their defaults, and every installed skill, with a switch on Claude Code's personal ones that goes through the same two functions `cyber skills set` and `cyber skills undo` call, behind the same confirmation sheet and only for a `claude` that says 2.1.129 or later. The Chips section lists the chips folder, edits a chip in its own text field, and saves and undoes it through the same two functions `cyber chip write` and `cyber chip undo` call, behind a confirmation sheet whose confirm button is not the default; New chip starts one, and each chip's mark (one of eight shapes and its letter) comes from its name alone. The Memory section lists your rules in the states In use, Waiting and Retired with the quotes that drafted each one, and keeps, edits and keeps, dismisses and undoes them through the same functions `cyber lessons` calls (an agent session can't press them). Welcome comes after. Everything else only reads: a button that would change something copies the command that does it.

It is its own Cargo workspace, so the engine's build, lockfile and CI never compile Rune. macOS only in 1.0.

## Build and run

```sh
cd app
cargo run                 # opens the window
cargo test --locked
```

The workspace pins the toolchain Rune pins (`rust-toolchain.toml`, 1.99.1). The first build compiles Rune's dependency tree and takes a few minutes; `target/` stays a few hundred megabytes (`[profile.dev]` keeps line tables only).

## The release build

`app/scripts/bundle.sh <version> [target]` builds the app in release mode for `aarch64-apple-darwin` (the default) or `x86_64-apple-darwin` and packs `Cyber.app` (the binary, an `Info.plist`, the icon and the engine, `cyber`, at `Contents/Helpers/cyber`) as `Cyber-<version>-<target>-unsigned.zip` with a `.sha256` beside it, into `$CYBER_DIST_DIR`, else `../cyber-dist/<version>` beside the repository. The bundle's `CFBundleIdentifier` is `dev.cyber.app` and its executable `cyber-app`. Both programs are signed ad hoc, which Apple silicon needs to run them (an Intel build is cross-compiled on an Apple-silicon Mac, and `app/scripts/check-bundle.sh` runs it under Rosetta), and the zip is not notarised, so a copy downloaded in a browser needs System Settings › Privacy & Security › Open Anyway on its first open. Set `CYBER_SIGN_IDENTITY` to a Developer ID Application identity in an unlocked keychain and it signs the engine and then the app with that instead (hardened runtime, secure timestamp) and drops `-unsigned` from the name; nothing in the repository holds a certificate.

On a version tag, `release.yml`'s `app` job runs it once per chip, Apple silicon and Intel, both on an Apple-silicon runner, and attaches each zip and its checksum to the release. The rows run independently: if one fails, the other zip and the command-line tarballs are still attached, and the release notes say which app zip is missing. Each zip's name says which of three cases shipped:

| Repository secrets | Zip | Cask |
| --- | --- | --- |
| No certificate | `Cyber-<version>-<target>-unsigned.zip`, ad hoc | none |
| The certificate: `MACOS_DEVELOPER_ID_P12` (the `.p12`, base64), `MACOS_DEVELOPER_ID_PASSWORD`, `MACOS_DEVELOPER_ID_IDENTITY` (the identity's name) | `…-not-notarised.zip`, signed with the Developer ID | none |
| The certificate, and the three secrets for Apple's notary service: `MACOS_NOTARY_KEY_P8` holds the App Store Connect `AuthKey_….p8` in base64, `MACOS_NOTARY_KEY_ID` its id and `MACOS_NOTARY_ISSUER` the team's issuer id | `Cyber-<version>-<target>.zip`, signed, notarised and stapled | `cyber.cask.rb`, attached to the release when both chips have one |

A missing secret skips its step with a `::notice::`; it never fails the job. After notarising, the job checks the stapled ticket and `spctl` on the zip it will attach. Run the job on any branch without publishing: `gh workflow run release.yml --ref <branch>` (Actions › release › Run workflow); each zip is kept as the run's `dist-app-<target>` artifact. The pull request check (`app.yml`) builds both chips unsigned and needs no secret.

### Notarise on your own Mac

`app/scripts/notarise.sh <zip or Cyber.app> [out-dir]` does the same as the job, for a zip from `bundle.sh` or a downloaded `dist-app-<target>` artifact, once per zip. It signs the engine, then the app, with your Developer ID, submits to Apple with `notarytool --wait`, staples the ticket, checks `stapler validate` and `spctl`, runs `check-bundle.sh` on the notarised zip (the app's `--self-check` and the engine's contract; an Intel zip runs under Rosetta on Apple silicon), and writes `Cyber-<version>-<target>.zip` and its `.sha256` into `out-dir` (default: the input's folder). It refuses to start, naming what is missing, unless all four are set:

```sh
CYBER_SIGN_IDENTITY='Developer ID Application: …'   # in an unlocked keychain
CYBER_NOTARY_KEY=/path/to/AuthKey_….p8              # the App Store Connect API key
CYBER_NOTARY_KEY_ID=…
CYBER_NOTARY_ISSUER=…
```

The input is never changed. Nothing here is saved or logged beyond Apple's own log for a refused submission.

### The Homebrew cask

`scripts/release.sh <version> --no-build` fills `packaging/homebrew/cyber.cask.rb.in` into `cyber.cask.rb`, beside the formula, only when the folder holds both plain-named zips, `Cyber-<version>-aarch64-apple-darwin.zip` and `Cyber-<version>-x86_64-apple-darwin.zip`, each with its `.sha256`; only the notarised flow writes those names. With either missing it says which and writes no cask, so a cask never points at one chip only. The cask picks the zip by the Mac's chip (`arch arm:` and `intel:`) and needs macOS 11 or later, the minimum both of the app's binaries are built for. Copy it to the tap's `Casks/cyber.rb`; the tap and the release are the owner's.

## Check a screen without a person

Rune renders the real view, with its renderer and layout, on a virtual clock, with no display:

```sh
cargo build
scripts/render.sh target/debug/cyber-app /tmp/cyber-screens   # PNG + element tree per screen, light and dark
CYBER_HOME=<a scratch home> target/debug/cyber-app --scene home --theme dark --snap home.png --tree home.json
target/debug/cyber-app --list-scenes
```

`scripts/render.sh <binary> <dir> [scale] [demo dir] [one-repository demo dir] [many-repositories demo dir]` renders every screen in both appearances, Home on each bottom tab and at the window's least size, over an empty scratch home and, when `scripts/demo-home.sh` made a demo dir (`CYBER_DEMO_REPOS=1` and `=14` make the homes with one repository and with 14), over those too (it never reads the real `~/.cyber` or the real agent folders), and checks them with `scripts/check-renders.py`: the PNG has the window's size and is not blank, the tree has no Rune warnings, and the accessibility tree holds the top bar. CI runs it as the `app-screens` job and keeps the output as an artifact. `tests/` runs the same view in Rune's headless runtime and asserts on its accessibility tree.

## Walk Welcome against a real engine

`tests/welcome_e2e.rs` walks Welcome from Hello to Home in the app's own process, with a real built `cyber`: the bundled copy is placed by `onboard install --to`, sessions are read, rules drafted by a stub model and kept or dismissed, Claude Code's hook installed and the nightly job set up through a stand-in `launchctl`. It runs inside a temporary folder (its own `CYBER_HOME`, `HOME`, `CLAUDE_CONFIG_DIR` and `CODEX_HOME`) and checks that every path it uses is under it. It skips, saying so, unless `CYBER_E2E_BIN` names the engine:

```sh
cargo build -p cyber                       # at the repository root
CYBER_E2E_BIN="$PWD/../target/debug/cyber" cargo test --locked --test welcome_e2e
```

CI runs it in the `check` job. `scripts/scratch-run.sh [--fixtures] [<Cyber.app>]` opens an installed app against the same kind of scratch home, so a person can click through Welcome on a signed build without touching their own setup; `--dry-run` only makes the folder and prints it.

## The Rune pin

`app/Cargo.toml` and `cyber-app/Cargo.toml` pin one revision of Rune's `dev` branch (`140be42`), and `Cargo.lock` records it. Cargo does not inherit `[patch.crates-io]` from a dependency, so Rune's nine patch entries are copied into `app/Cargo.toml` at the same revision. The pin is by revision, not vendored in the tree: Rune's repository is about 280 MB, and a pinned revision of an append-only branch rebuilds the same. `cargo vendor` can make an offline copy on a machine that needs one.

To bump it (its own pull request, at most once per minor release, and the headless renders must not change without a reason):

1. Read `git show <rev>:Cargo.toml` in a Rune clone, and change the `rev` in both manifests and every `[patch.crates-io]` line, adding or dropping entries as Rune's list changes.
2. `git -C <rune clone> show <rev>:Cargo.toml > /tmp/rune-Cargo.toml && python3 -I scripts/check_rune_pins.py --rune-manifest /tmp/rune-Cargo.toml` (Rune's own script, MIT; CI runs it as `rune-pin`).
3. `cargo update -p rune`, then `cargo fmt --all --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`, `cargo deny check`, and compare the renders.

Rune's default features include audio and video decoding (MPL-2.0 crates). The app turns them off and keeps the Metal back end, the accessibility tree, PNG, SVG and the headless tooling, so `deny.toml` allows only the licences the root one does.

## What the Chips editor checked against Rune

`desktop.md` asks the check of Rune's text input before the editor is built. The chip editor is `rune::text_input`, and it needed no fallback:

| Needed | Result |
|---|---|
| Many lines | Multi-line by default; `return_inserts_newline(true)` makes Return break a line, so a chip's paragraphs are typed as in any editor |
| The text on each change | The field edits a `TextEdit` the app owns (`on_edit_opt`), so the size against the cap, the Save button and the socket's "Unsaved" are drawn from the text as it is typed. `tests/loadout_edit.rs` types with a paste and reads the size back |
| The system's text undo | `TextEdit` keeps its own history, so ⌘Z inside the field undoes typing; the screen has no ⌘Z for chips (decision 8). A test presses ⌘Z in the field |
| Monospace | `ty::MONO` is Geist Mono, shipped in the binary |

The read-only fallback the design names (the chip's size and state with **Open in editor**, writing nothing) is still the view for a chip the editor can't hold: over 64 KiB (`chips::read_for_edit` refuses it), a link or other file that is not a plain one, and a name no prompt can use. It is also what the Chips section shows while a home is unreadable. `tests/loadout.rs` and `tests/loadout_edit.rs` keep it working.

Saving is the one person-only action the window makes. The confirm button's handler is the only code that calls `PersonConfirmed::sheet` (a test in `cyber-core` lists every caller), the app refuses it when it started with an agent marker (`CLAUDECODE`, Codex's, OpenCode's and the others in `accept.rs`) and in headless mode, and `app/clippy.toml` still bans every `std::fs` write, so the app's writes are `chips::write` and `chips::undo` and nothing else.

## What the first window checked against Rune

`desktop.md` asks the first pull request to check each custom component and the status item against Rune's drawing API. Home draws each of them; `docs/designs/desktop.md`'s fallbacks were not needed.

| Component (desktop.md) | Result |
|---|---|
| Panel, floating card, pill, square button, chip | Console look: the frame fill, a 1-point hairline edge, square corners, corner brackets on a separate piece (`ui/console.rs`). Hover, press and focus come from `hover_fill`, `press_border` and `focus_ring`. The buttons are plain elements, not the kit's `Button` (its variants have fixed skins); the kit's own controls take the console kit (`tokens::Tokens::kit`: bright accent, zero radii), and `examples/map_spike.rs` records what each one does under it |
| Tile title | Two uppercase lines; the accessible name is the sentence-case words (asserted in `tests/shell.rs`) |
| Coverage field | One canvas of rounded rectangles, rings and lines. It is one `img` in the accessibility tree, so its dots are not individually inspectable; its name carries the report's sentence |
| Dot-matrix numeral | One canvas, 5 × 7 dots a glyph. Digits, `.`, `%`, `K`, `B` so far |
| Tick meter | One canvas of 32 ticks, lit and unlit, with a cursor tick past the whole (`console::Ticks::of`); its number is always beside it, so it is out of the accessibility tree. The Chips section's sockets and limit, the Settings chip table and Home's start block use it |
| Switch | The kit's `Switch` is a round pill, so the app draws its own square one (`console::square_switch`): a square track and knob and the word ON or OFF, in one element with the `switch` role and a checked state. A skill's switch and the auto-keep switch (on Home and in Settings) are this; the whole thing presses |
| Section capsule | The kit's `SegmentedControl`, with its radio-group semantics |
| Geist and Geist Mono | Ship in the binary through `AppSpec::fonts` (SIL OFL, `cyber-app/fonts/OFL.txt`); tabular figures through the `tnum` feature |
| Status item | Rune has `App::tray` (an `NSStatusItem` on macOS). The menu-bar item uses it with a native menu on a click, not the design's frosted panel: an overlay anchored under `Tray::rect` would need a separate view, its own dismissal and a real menu bar to check, so the menu carries the same rows as text (see `menubar.rs`) |
| Sheet, search dialog and toast | The kit's `Dialog` can't take brackets or the app's scrim, so `console::Modal` is built on Rune's headless `Dialog`: a floating card over the canvas at 60% with no blur, with the modal focus trap, Escape, a press outside and the focus returning to the control that opened it. The toast is a floating card too |
| Skeleton | The kit's bar is nearly invisible in light, so the kit is seeded with the app's `skeleton` token (at least 1.3:1 on the frame, the well and the canvas) and the screens draw `console::skeleton_bar` |
| Real background blur | Rune has `El::system_material` (a native visual-effect view on macOS). Not used yet; the console look draws no glass |

The top bar's search and bell buttons are drawn and named but do nothing yet: the bell opens Home's Needs-you tile (next pull request) and search opens ⌘K (the one after).

## Fonts

Geist and Geist Mono © The Geist Project Authors, SIL Open Font License 1.1: `cyber-app/fonts/OFL.txt`.
