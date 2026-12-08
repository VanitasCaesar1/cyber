# Removing what nobody uses

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft
*   **Date:** 2026-12-07
*   **Parent:** [hippo 1.0](hippo-1.0.md), child design 5 of 9, Stage 6
*   **Written against:** `main` at 2f75792; every line number in this document is from it

--------------------------------------------------------------------------------

## Overview

hippo 1.0 is about one thing: the memory a person's coding agents start from. The repository also carries parts that serve none of that and that nobody runs. This design removes them, moves the one script other parts depend on, and fixes every document that would still describe a removed part as present.

*   **Removed:** `crates/hippo-feed` and `fixtures/feed/`, a community site that was never deployed (35 161 lines, and 115 packages in `Cargo.lock`); `hippo card`, which draws a PNG of one day's numbers (1 683 lines, a bundled font and 12 packages); the `hippo view` command (521 lines); the site's live demo (`docs/site/demo.html`, `demo-data.sh`, `check-demo-render.mjs` and `docs/site/demo/`, 2 437 lines) and the screenshots of today's app, once the first run's recording replaces them.
*   **Moved:** `app/scripts/demo-home.sh` to `scripts/demo-home.sh`: tests, the first-run check, fixtures, `AGENTS.md` and `CONTRIBUTING.md` use it as the synthetic home, and it is not app code.
*   **Kept as it is:** packs, `hippo add`, `hippo packs`, the registry and its site and reviews (frozen: no new pack features), `crates/hippo-theme`, the web theme contract ([`docs/themes.md`](../themes.md)) and the desktop theme format, `hippo-view`'s view models, and `hippo app install`.

Today's desktop app in `app/` is not removed here. The new app replaces it in place ([desktop.md](desktop.md)), so there is always one app to install.

**Amended 2026-12-08.** The maintainer decided to remove today's app now rather than keep it until the new one ships: 1.0 has no desktop app, and the new one comes with 1.1. Pull request 5 removes `app/`, its CI and release jobs, `hippo app` and `install.sh --app`'s download; the `hippo-view` modules only the app used go in pull request 6. `hippo app install` returns with the new app. This replaces four of pull request 4's instructions above: `cmd/app.rs` is gone, so its line 40 needs no edit; `check-tokens.mjs` has no app to compare once the demo goes, so pull request 4 deletes it with the demo and its step in `build.sh`, and the new app's design writes its own check ([`desktop.md`](desktop.md)); `check-agent-marks.py`'s final message names `brand/` and the landing page, not the app; and `night-report.png`, which this pull request makes the README's hero, stays until the recording replaces it, so pull request 4 deletes it only when it replaces the README's hero image. The paragraphs below keep their words as they were decided.

## The Problem

*   **Code that ships no feature still costs.** `hippo-feed` is 33 558 lines with its own web server, async runtime, TLS stack and rate limiter. It was never deployed, but every `cargo build --workspace`, `cargo clippy`, `cargo test` and `cargo deny check` compiles and audits it, and every dependency it pulls in is one more advisory to track. It is the only user of `tokio`, `axum`, `rustls`, `ring` and 111 other packages.
*   **A second way to read the same data.** `hippo view` prints the app's morning, strip, map, note, guard and counts views in a terminal. Agents don't run it; people read the app, `brief` and `status`. It exists to feed the site's demo and a compat check.
*   **A replica that drifts.** The site's demo is a hand-built web copy of today's app, fed by `hippo view`. Each app change must be mirrored there by hand, and 1.0 replaces that app. Keeping it means showing visitors an app that is going away.
*   **Misleading documents.** The README, the docs site, `ROADMAP.md`, `fixtures/README.md` and the pack READMEs name the feed, `hippo view` and the demo as present. After the removal they must not.
*   **A shared script in the app's folder.** `demo-home.sh` lives under `app/`, but the CLI's tests, the first-run check and the fixtures use it, and it is not app code.

## Goals

1.  **The workspace is smaller and still passes.** After the removal pull requests, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and `cargo test --workspace --locked` pass on Linux and macOS, `cargo deny check` passes on Linux (the only place CI runs it), and `Cargo.lock` no longer holds the 115 packages (and the workspace member's own entry) only `hippo-feed` used. **Measure:** CI green on each pull request, and each pull request states the lines it removes (about 42 000 in total).
2.  **Nothing that is kept loses a test.** `tests/view.rs` is today the only end-to-end test of `hippo brief --json`, `hippo fleet --json` and the models `hippo-view` keeps (morning, strip, map, note, guard) on the synthetic home. Before `view.rs` is deleted, a new macOS `tests/brief.rs` keeps the `brief` and `fleet` assertions unchanged and makes the same assertions about the kept models by calling `hippo_view::night` directly; the empty-workspace case moves to `crates/hippo-view/tests/night.rs`, which runs on Linux too; and `scripts/compat-check.sh` runs `brief --task thumbnail` in place of `view morning`. **Measure:** the moved assertions pass unchanged; the `compat` workflow passes against the 0.8.6 release on the pull request that swaps the command. Only the `counts` assertions go, with the `Counts` badges that only `view counts` read; `rules_waiting` and the guard's `important` are still asserted through Morning and Guard.
3.  **No document describes a removed part as present.** **Measure:** a test (`crates/hippo/tests/docs_current.rs`) fails when a removed part's name (the exact, case-sensitive names per pull request in [The docs check](#technical-plan)) appears in a tracked Markdown or HTML file outside `CHANGELOG.md`, `docs/designs/` and `packs/` (history, decisions and frozen packs keep their words). The check guards only those names and anchors; the per-pull-request edit lists, and a review grep for `card`, `the feed`, `view` and `demo`, are the measure for prose that names a part another way. **Known exception:** the three pack READMEs that say the feed is not deployed (`packs/paper`, `packs/large-type`, `packs/high-contrast`) stay, and the registry's pack pages publish them.
4.  **The site stays whole.** `docs/site/build.sh` passes after the demo goes: no page links `demo.html`, no script allowance is left for a page that no longer exists, and every remaining `docs/assets/` file is used by a page.

## Non-Goals

*   **Removing today's desktop app** (`app/`, its CI workflows and the `hippo-view` modules only it uses): the new app's design replaces them in place.
*   **Editing the pack READMEs** that mention the feed: a pack's hash covers them (see [What stays untouched](#technical-plan)).
*   **Changing the pack format.** The desktop theme format (`theme.json`, `desktop_theme_format`) stays in place, unused; the web theme contract keeps the feed's page classes, since packs are frozen and a later pack-format design can drop them.
*   **New pack or registry features**, or removing either.
*   **Renaming `hippo-view`.** The parent keeps its view models under their current name.
*   **Rewriting history.** `CHANGELOG.md` and existing design docs keep their mentions of removed parts.

## Open Questions

None open. The compat check's replacement for `view morning` is `ok "$bin" "$sc" brief --task thumbnail`: `--task` is required on 0.8.6 as on `main`, `thumbnail` is a word in `fixtures/eval/set.toml` and `notes/Thumbnail pipeline.md`, and pull request 3 proves the command against the 0.8.6 release by running the `compat` workflow.

Decided on 2026-12-08: today's app goes now, in its own pull request, not with the new app (see the amendment in the Overview).

Decided: `hippo card` goes, in its own pull request so it can be reverted alone (the parent's open question, answered by the founder on 2026-12-07). The demo, the app screenshots and `hippo view` go together after Stage 5's recording is on the landing page; the feed, `hippo card`, the script move and the compat swap don't wait.

## Critical User Journeys (CUJs)

### CUJ 1: A contributor builds the workspace

*   **Given**: a fresh clone after pull request 1.
*   **When**: they run `cargo build --workspace` and `cargo test --workspace --locked`.
*   **Then**: neither compiles `tokio`, `axum`, `rustls` or `ring`, and `cargo deny check` audits 115 fewer packages.

### CUJ 2: Someone types a removed command

*   **Given**: hippo 1.0 installed, and a person who remembers `hippo view morning` or `hippo card`.
*   **When**: they run it.
*   **Then**: clap's usual "unrecognized subcommand" error with exit 2, and `hippo --help` lists neither. The morning view's content is in `hippo brief`, `hippo status` and the app; `CHANGELOG.md` says both commands were removed and why.

### CUJ 3: A visitor opens the site after the demo goes

*   **Given**: pull request 4 merged and the site published.
*   **When**: they open the landing page, or an old link to `demo.html`.
*   **Then**: the landing page shows Stage 5's recording where the demo button was; `demo.html` is gone (GitHub Pages answers 404), and nothing on the site links it.

## Technical Plan

Four pull requests, each one complete and green on its own. PR 1 and PR 3 are independent and can merge now. PR 2 is stacked on PR 1: it adds a name to the docs check that PR 1 creates, and its package count assumes PR 1 has merged. PR 4 is stacked on PRs 1 and 3 and waits for Stage 5's recording. Each pull request says at the top of its description what it is stacked on.

```text
PR 1  feed      crates/hippo-feed, fixtures/feed, docs/feed-local.md,     now
                the docs check
PR 2  card      hippo card, its font, tiny-skia and flate2                now, after PR 1
PR 3  move      app/scripts/demo-home.sh -> scripts/; tests/brief.rs      now
                (brief, fleet and the kept night models); compat-check's
                `view morning` -> `brief --task thumbnail`
PR 4  demo      hippo view, the site's demo, the app screenshots          after Stage 5's
                (deletes only)                                            recording ships
```

**Why the order.** `flate2` is also a dependency of `ureq`, which only the feed uses. With PR 1 first, PR 2 drops 12 packages and PR 1 drops 115. With PR 2 first, PR 2 would drop 6 (`tiny-skia`, `tiny-skia-path`, `arrayref`, `arrayvec`, `bytemuck`, `strict-num`) and PR 1 121. The counts in this document are for PR 1 first.

**Why `hippo view` waits for the demo.** `docs/site/demo-data.sh` builds the demo's data with `hippo view` (lines 41–103). Removing the command first would leave a demo whose data can no longer be rebuilt, so the two go in one pull request.

**Why the test move comes first.** `tests/view.rs` holds the only integration checks of `hippo brief --json` (lines 206–214), `hippo fleet --json`'s `recent` (lines 216–217) and, through `hippo view`, of the models `hippo-view` keeps. Pull request 3 gives them a home that does not depend on `hippo view`:

*   **`crates/hippo/tests/brief.rs`** starts with `#![cfg(target_os = "macos")]`, as `crates/hippo/tests/app.rs` does, with a doc comment saying `demo-home.sh` uses BSD `date`. The attribute gates the helpers and imports too, so clippy on Linux sees nothing unused. It holds copies of the helpers `midday_tz` and `hippo` (`tests/view.rs` lines 12–54; `view.rs` keeps its own until pull request 4) and one test that builds the demo home with `scripts/demo-home.sh`, as `view.rs` lines 116–143 do, then:
    1.  runs `brief --task "Run a preview of the album page" --json` and `fleet --json` and asserts what `view.rs` lines 206–217 assert, unchanged;
    2.  loads the models in process: `Config::load_in(&home)`, `Workspace::load(&cfg)`, `hippo_view::night::load(&cfg, &ws, now, offset)` with `now = OffsetDateTime::now_utc()` and `offset` the whole-hour `UtcOffset` that `midday_tz` names; and asserts what `view.rs` lines 148–199 assert, on `serde_json::to_value` of `night.morning` (lines 148–171), `night.strip` (172–175), `night.map` (176–184) and `night.guard(&|_| false, now, offset)` (189–199);
    3.  builds the note panel for `notes/Thumbnail pipeline.md` with `hippo_view::night::note::build(&note::Inputs { ws: &ws, map: &night.map, history: Some(&history), lessons: &lessons, rollup: rollup.as_ref(), now, offset }, Path::new("notes/Thumbnail pipeline.md"))`, where `history = hippo_core::dream::history(&ws)`, `lessons = hippo_core::lessons::list(&cfg.home)` and `rollup = Rollup::open(&cfg.home).ok().flatten()`, and asserts its one receipt and non-empty `links_in` (lines 185–188).
*   **`crates/hippo-view/tests/night.rs`** gains the empty-workspace case (`view.rs` lines 56–109, without `counts`), written with the existing `common::env()` helper: two notes with one link, no pass, `rules_waiting` 0, the map's two notes, one edge and two cards, the note's title and `links_in`, and Guard's headline "Nothing to look at". It needs no binary, so it runs on Linux.

From then on, new tests of `brief` and the delivery parity test in `coverage.md` (in review, not yet on main) go into `tests/brief.rs`, not `tests/view.rs`; coverage.md is updated to say so.

**What stays untouched on purpose.**

*   **Packs.** A pack's hash covers its files and `registry/reviews/` records that hash, so the pack READMEs that mention the feed (`packs/paper`, `packs/large-type`, `packs/high-contrast`) are not edited; changing them would make every listed review stale. The docs check skips `packs/`.
*   **The web theme contract.** `docs/themes.md` keeps the feed's page names in `hp-page-<name>` and `hippo-theme`'s `PAGES`: removing a page name raises the contract's version, which is a design change of its own. Its prose says the feed was never deployed and its names are kept for compatibility.
*   **`hippo-view`.** Only `night::counts::Counts` (`crates/hippo-view/src/night/counts.rs` lines 9–23) is used by `view` alone and goes; every other module serves the app, `brief`, `fleet` or `start`. Doc comments that name `hippo view`, the web replica or the demo (`night/mod.rs` lines 1–10 and 37–38, `night/map.rs` lines 6, 21, 116, 408 and 3936, and `night/counts.rs` lines 1–2, which stop mentioning the badges) are reworded.
*   **`card-site.png`.** The site's share image comes from `brand/share-card.html`, not from `hippo card`, and stays. The parent's "share card" (hippo-1.0.md line 488) is this image, not the card's PNG.
*   **The order of the parent's replacement.** The parent (line 488) replaces the screenshots with the recording, the share card and screens of the new app; its Stage 6 waits only for the recording. This design follows Stage 6: the app screenshots go once the recording ships, before the new app's screens exist.

**The docs check.** `crates/hippo/tests/docs_current.rs` lists files with `git ls-files -z -- '*.md' '*.html'` run from the repository root (`CARGO_MANIFEST_DIR/../..`), so untracked and ignored files (`.egm/`, `.hippo/`, `docs/site/book/`, `registry/out/`, `target/`) are never read. It drops the paths under `packs/` and `docs/designs/` and the root `CHANGELOG.md`, reads the rest, and fails on any flagged name, listing file and line. A name matches exactly and case-sensitively, as a substring of a line. The names are one per line in the test with a trailing comma, per pull request:

*   **Pull request 1:** `hippo-feed`, `hippo_feed`, `feed-local`.
*   **Pull request 2:** `hippo card`, `#hippo-card`, `LICENSE-DejaVu`.
*   **Pull request 4:** `hippo view`, `#hippo-view`, `demo.html`, `demo-data.sh`, `live demo`.

Notes that say a part was removed live in `CHANGELOG.md`, which is excluded; the check has no other exception. `ROADMAP.md`'s Stage 6 line is reworded so it names no flagged name (pull request 4 writes "Cuts, done: the community feed, the terminal views and the site's demo are removed; `CHANGELOG.md` lists them"). `git` is on every CI runner and developer machine; the test prints a note and skips when it is missing. The unit case runs the same code on a temporary directory it `git init`s, with a planted mention `git add`ed (fails, with file and line) and another in an untracked file (not read).

**Dependencies.** Removing `hippo-feed` drops its workspace dependencies (`Cargo.toml` lines 40–49: `axum`, `tokio`, `maud`, `url`, `ureq`, `governor`, `serde_urlencoded`, `getrandom`, `base64`, `pulldown-cmark`) and 115 packages from `Cargo.lock`. `getrandom` comes back with `coverage.md` (in review, not yet on main)'s claim files if that lands later; whichever pull request merges second rebases its lock. `deny.toml`'s `CDLA-Permissive-2.0` and `ISC` allowances lose their only users and go. `BSD-3-Clause` is used by `tiny-skia` and `tiny-skia-path` (the card) and by `subtle` and `matchit` (the feed), and `BSD-2-Clause` by `arrayref` (the card); with PR 1 first, both go in PR 2 when `cargo deny check` reports them unused. `tests/network_crates.rs`'s `EXEMPT` (line 71) becomes `["hippo-sync"]`.

## Alternatives Considered

### Alternative A: Keep `hippo-feed` out of the workspace instead of deleting it

*   **Pros**: the code stays in the tree for a later community site; no lock churn now.
*   **Cons**: code outside the workspace isn't built, tested or audited, so it rots silently and still reads as a feature to anyone browsing the repository. Git history keeps it anyway: `git checkout 2f75792 -- crates/hippo-feed` restores it.
*   **Reason for Rejection**: the 1.x hub is a different design ([org-brain.md](org-brain.md)), not this site. History is the archive.

### Alternative B: One pull request for every cut

*   **Pros**: one review, one lock update.
*   **Cons**: about 42 000 lines in one diff can't be reviewed in one sitting, and it would have to wait for Stage 5's recording because the demo is in it. Reverting `hippo card` alone would mean a partial revert.
*   **Reason for Rejection**: the repository's rule is one change per pull request, and three of the four parts don't need to wait.

### Alternative C: Remove the demo now, before Stage 5's recording exists

*   **Pros**: `hippo view` and the demo go at once, and the landing page stops pointing at an app that is going away.
*   **Cons**: the landing page and the README would lose their only way to show hippo working, for weeks, with nothing in its place.
*   **Reason for Rejection**: the parent says the demo and the screenshots go once the recording replaces them.

### Alternative D: Keep `hippo view` as a terminal dashboard

*   **Pros**: the morning view in a terminal, for people who don't run the app.
*   **Cons**: it duplicates `brief`, `status` and the app, and its only steady users are the demo and the compat check. Its views follow today's app, which 1.0 replaces; keeping it means rebuilding it for the new app's model.
*   **Reason for Rejection**: no one but the demo depends on it, and 1.0's terminal surface is `brief`, `status` and `doctor`.

### Alternative E: Remove the feed's page names from the web theme contract now

*   **Pros**: the contract lists only pages that exist.
*   **Cons**: removing a page name raises the contract's version (`docs/themes.md`, Versioning), which every listed theme pack declares; the registry would have to re-check and migrate them while packs are frozen.
*   **Reason for Rejection**: the names cost nothing to keep; a later pack-format design can drop them with its migration.

--------------------------------------------------------------------------------

## Non-Functional Requirements

*   **Security.** Removing `hippo-feed` takes the repository's only network server, TLS stack and HTTP client out of the workspace build, along with 115 packages `cargo deny` audits. `tests/network_crates.rs` keeps guarding the rest. Nothing in this design adds code.
*   **Rollback.** Each pull request reverts on its own with `git revert`, with two cares. A revert regenerates `Cargo.lock` (`cargo check --workspace` without `--locked`), and `CHANGELOG.md`'s Unreleased section is edited by hand. The docs check's names are one per line with a trailing comma, so reverting one pull request does not touch another's lines; reverting PR 1 after PR 2 or PR 4 keeps `docs_current.rs` and removes only the feed's names. `hippo card` has its own pull request for that reason.
*   **Compatibility.** No file format changes: notes, session records, packs, the registry index, the web theme contract and the index are untouched. A person's scripts that call `hippo view` or `hippo card` stop working; `CHANGELOG.md` names both under "Removed", with what to use instead.

## Risks and Mitigations

*   **The compat swap fails on the release.** `brief --task thumbnail` could differ on 0.8.6. Mitigation: it is in PR 3, which runs the `compat` workflow against 0.8.6 before merging; PR 4 only deletes code.
*   **The docs check misses a mention or flags a correct one.** It guards exact names only, and lists tracked files, so local build output cannot fail it. Mitigation: the per-pull-request edit lists, a review grep for `card`, `the feed`, `view` and `demo`, and removal notes kept in the excluded `CHANGELOG.md`.
*   **The kept night models lose their tests.** `tests/view.rs` was their only end-to-end test. Mitigation: PR 3 ports it to `tests/brief.rs` and `crates/hippo-view/tests/night.rs` before PR 4 deletes it.
*   **Release packaging breaks.** `scripts/release.sh` (lines 13 and 155) runs in CI only on a tag push. Mitigation: before merging PR 2, run `scripts/release.sh <version> <host target>` once by hand.

--------------------------------------------------------------------------------

## Detailed Implementation Plan

Line numbers are from `main` at 2f75792. Every pull request passes `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` and `cargo deny check`, and its description gives the lines it removes (`git diff --shortstat main`).

### Pull request 1: the feed

Independent of the other pull requests.

*   **Delete** `crates/hippo-feed/` (82 files, 33 558 lines), `fixtures/feed/` (8 files, 1 603 lines) and `docs/feed-local.md` (146 lines): the never-deployed community site, its fixtures and its local-run guide.
*   **`Cargo.toml`**: drop `crates/hippo-feed` from `members` (line 3) and the workspace dependencies only it uses (lines 40–49), after checking with `grep` that no other crate's `Cargo.toml` names each one.
*   **`Cargo.lock`**: regenerated by `cargo check --workspace` without `--locked`; 116 entries leave (`hippo-feed` itself and 115 packages, listed in the pull request). No other package changes version; the pull request checks this with `git diff Cargo.lock | grep '^+version'` returning nothing.
*   **`deny.toml`**: remove the `CDLA-Permissive-2.0` (lines 14–15) and `ISC` allowances, which only `webpki-roots`, `rustls-webpki`, `ring` and `untrusted` needed, so `cargo deny check` doesn't warn about allowances nothing uses. `BSD-2-Clause` and `BSD-3-Clause` stay until pull request 2.
*   **`crates/hippo/tests/network_crates.rs`**: `EXEMPT` (line 71) becomes `["hippo-sync"]`; the module doc (lines 4–5) and the assertion message (line 252) stop naming the feed.
*   **`crates/hippo/tests/docs_current.rs`** (new): the docs check from the [Technical Plan](#technical-plan) (`git ls-files`, exclusions, names one per line), with the names `hippo-feed`, `hippo_feed` and `feed-local`, and a unit case on a temporary directory it `git init`s: a planted mention that is `git add`ed fails with its file and line, and one in an untracked file is not read.
*   **Documents** (so the docs check passes): `ROADMAP.md` lines 35, 46 and 65 (line 46 says the feed is removed and names no flagged name); `docs/is-it-safe.md` line 109; `docs/site/src/architecture.md` line 36, `introduction.md` line 26, `contributing.md` line 43, `limits.md` line 11 and `themes.md` lines 5, 11 and 57; `docs/themes.md` lines 3, 5, 9, 41 and 49 (the prose says the feed was never deployed and its page names stay for compatibility; the page-name tables at lines 142–149 are unchanged); `fixtures/README.md` lines 22–23 and 80–86; `CHANGELOG.md`, a "Removed" entry under Unreleased.
*   **Comments**: `crates/hippo-theme/src/lib.rs` line 3, `docs/site/theme/docs.css` line 3 and `registry/site/registry.css` line 3 name the registry and the docs site, not the feed. Not edited: `packs/*/README.md` ([Technical Plan](#technical-plan)).

### Pull request 2: `hippo card`

Stacked on pull request 1 (it adds names to the docs check that PR 1 creates, and its package count assumes the feed is gone).

*   **Delete** `crates/hippo/src/cmd/card.rs` (305 lines and its 2 unit tests), `crates/hippo/src/card/` (`mod.rs`, `render.rs`, `font.rs`, `png.rs`; 1 378 lines and their 12 unit tests), and `crates/hippo/assets/fonts/` (the two DejaVu faces, `README.md`, `subset.py`, `LICENSE-DejaVu.txt`), which only the card embeds (`render.rs` lines 12–13). `brand/hippo-mark.svg` stays; other pages use it. `crates/hippo-core/src/incidents/tests.rs` still covers the overview's numbers the card drew.
*   **`crates/hippo/src/main.rs`**: remove `mod card;` (line 5), the help group entry (line 40), the `Card` variant (lines 126–127) and its dispatch (line 218). **`cmd/mod.rs`**: remove `pub mod card;` (line 8).
*   **`crates/hippo/src/cmd/start.rs`** lines 436–439: drop the suggestion to run `hippo card` from the overview. The "Try next" list then has two or three commands.
*   **`crates/hippo/Cargo.toml`** lines 26–28 and the workspace `Cargo.toml` lines 50–53 and 56: drop `tiny-skia`, `flate2` and `crc32fast` and their comment. `Cargo.lock` loses 12 packages; `deny.toml` loses `BSD-2-Clause` and `BSD-3-Clause` when `cargo deny check` reports them unused (see [the order](#technical-plan)).
*   **`scripts/release.sh`** lines 13 and 155: stop shipping `LICENSE-DejaVu.txt` in the tarballs. No CI job runs these lines before a tag push, so the author runs `scripts/release.sh <version> <host target>` once by hand before merging.
*   **Tests**: delete `the_card_shows_numbers_and_a_date_and_no_names` (`crates/hippo/tests/first_run.rs` lines 242–336) and the card step of `scripts/first-run-check.sh` (lines 157–163; the other steps keep their labels, so `07-doctor` stays as it is).
*   **Docs check**: add `hippo card`, `#hippo-card` and `LICENSE-DejaVu`.
*   **Documents**: `docs/site/src/commands.md` line 3 (the count, 29 becomes 28), line 32 (index row) and lines 193–210; `introduction.md` line 20; `architecture.md` line 55; `sharing.md` line 66; `quick-start.md` line 17 ("two or three commands"); `README.md` line 237 (drop the sentence about the card's DejaVu fonts and its licence link, keep the rest of the line); `ROADMAP.md` line 9; `CHANGELOG.md` under "Removed". `docs/designs/hippo-1.0.md`'s open question "Is `hippo card` kept?" (line 210) and Stage 6's step "Decide whether `hippo card` stays" (line 1491) are answered in place (design docs record decisions).

### Pull request 3: the synthetic home moves; `brief` and the night models get their own test; the compat check changes its read

Independent of the other pull requests.

*   **Move** `app/scripts/demo-home.sh` to `scripts/demo-home.sh` with `git mv`. Its root (line 107) becomes `$(cd "$(dirname "$0")/.." && pwd)`, one level up instead of two, and its usage comment (line 5) names the new path.
*   **Create `crates/hippo/tests/brief.rs`** and extend **`crates/hippo-view/tests/night.rs`** as in [Why the test move comes first](#technical-plan). **`tests/view.rs`** drops lines 206–217, and its module doc (lines 1–4: it no longer tests `brief` and `fleet`, and names the new path) and its script path (line 126) change. `view.rs` keeps its own helpers until pull request 4 deletes the file.
*   **`scripts/compat-check.sh`**: line 177 becomes `ok "$bin" "$sc" brief --task thumbnail` (no `--json`: only the exit code is checked), and the comment at line 13 reads "recall, stats, doctor, brief and ingest all exit 0". The pull request runs the `compat` workflow, which runs the command under the 0.8.6 binary (scenario 1) and the new one (scenario 2).
*   **Callers of the path**: `scripts/first-run-check.sh` lines 17 and 91; `docs/site/demo-data.sh` lines 3, 33 and 88; `docs/site/demo.html` line 4 (a comment); `docs/site/landing.html` line 10 (a comment); `app/hippo-app/src/shelving/tests.rs` line 2 (a comment); `fixtures/README.md` line 76; `fixtures/stub-model/model.sh` lines 20 and 66; `CONTRIBUTING.md` line 24; `AGENTS.md` line 6; `README.md` line 70; `app/README.md` lines 29 and 33. `docs/site/demo/data.js` line 2 is generated and changes the next time the demo's data is rebuilt.
*   **`docs/designs/coverage.md`** (not yet merged): its tests planned for `tests/view.rs` (lines 58, 991, 1028, 1057 and 1082) go into `tests/brief.rs`, and its mentions of `app/scripts/demo-home.sh` (lines 58, 739, 1032, 1061, 1076, 1083 and 1103) use the new path. Whichever of the two lands second makes this edit.

### Pull request 4: `hippo view`, the demo and the app screenshots (after Stage 5's recording)

Stacked on pull requests 1 and 3 (the docs check, and the tests that outlive `view.rs`). It starts once Stage 5's recording is on the landing page and in the README, and only deletes code. Its counts assume pull request 2 has merged.

*   **Delete** `crates/hippo/src/cmd/view.rs` (521 lines) and `crates/hippo/tests/view.rs` (what is left of it after pull request 3); `crates/hippo-view/src/night/counts.rs`'s `Counts` (lines 9–23), which only `view counts` uses.
*   **`crates/hippo/src/main.rs`**: the help group entry (line 37), the `View` variant (lines 150–152) and its dispatch (line 227). **`cmd/mod.rs`** line 36. **`cmd/app.rs`** line 40: the non-macOS error stops suggesting `hippo view`, and names `hippo brief` and `hippo status`.
*   **`crates/hippo-view/src/night/mod.rs`** lines 1–10 and 37–38, **`night/map.rs`** lines 6, 21, 116, 408 and 3936, **`night/counts.rs`** lines 1–2: doc comments name the app and `brief`, not `hippo view`, the web replica or the demo, and not the badges.
*   **Delete the demo**: `docs/site/demo.html`, `docs/site/demo-data.sh`, `docs/site/check-demo-render.mjs` and `docs/site/demo/` (`arrange.js`, `data.js`, `demo.css`, `demo.js`).
*   **`docs/site/build.sh`**: header lines 11–12 (the assets are the share image and the recording's files, not "the screenshots"), 14–15 and 22–24; the comment at lines 36–37 and the demo render check (line 39); the copy of `demo.html` and `demo/` (lines 62–66); the script allowance (lines 167–176) keeps only `index.html`'s own scripts; the summary (line 261) stops counting the demo.
*   **`docs/site/check-agent-marks.py`**: drop the docstring bullets for the demo (lines 10–11 and 14–15), the demo's marks block (lines 61–82) and the demo's data block (lines 95–111); keep `if errors:` and its body (lines 112–115). The final message (line 116) becomes `agent marks: {len(known)} known agents, each drawn with its own mark in brand/, the app and the landing page ({seen} marks)`. Line 17's claim that CI runs it through `build.sh` is corrected (CI runs it directly, `ci.yml` line 109); `build.sh` runs it too.
*   **`docs/site/check-tokens.mjs`**: it keeps comparing the app's `kit.rs` with `brand/tokens.json` until the new app's design replaces it. Drop lines 47–53 (the demo's CSS), 61 and 62 (its two comparisons), and make line 59 `const a = app[theme][name];`; line 60 stays. The header (lines 1–4) becomes "The night map's colours are brand/tokens.json. Fails when Hippo.app's theme (app/hippo-app/src/ui/night/kit.rs, Nt) differs from it."; line 70 becomes `` console.log(`tokens: ${checked} colours the same in Hippo.app and brand/tokens.json`); ``.
*   **`.github/workflows/ci.yml`** job `site-marks`: drop the `check-demo-render.mjs` step (line 110) and the live demo from the comment (lines 99–100).
*   **The app screenshots**: delete `docs/assets/app-morning-*`, `app-brain-*` (`.jpg` and `.webp`), `docs/assets/readme/app-inbox-*`, `app-agents-*` and `night-report.png` (output of `hippo view morning`). If [the landing page in the Hippo palette](https://github.com/VanitasCaesar1/hippo/pull/166) has merged first, the landing page's pictures are already gone and the `.jpg`s sit under `docs/assets/readme/`; this pull request deletes them there. One decision per place, on the files as they stand when this pull request starts:
    *   **`README.md`**: delete the hero `<picture>` block (lines 28–31); the caption (line 33) becomes the recording's caption, or goes if the recording has its own; the nav link "Live demo" (line 22) is deleted; line 70's second sentence ("The app screenshots follow your light or dark setting.") is deleted; "See it in action" becomes one row of two cells, `brief.png` and `incidents.png`, by deleting the cells at lines 75, 78, 82 and 83 and the empty rows.
    *   **`docs/site/landing.html`**: header comment lines 9–12 drop "and the app screenshots" and the sentence `"Try the live demo" opens demo.html.` (as PR 3 leaves line 10) and say the recording is Stage 5's; the demo button (line 67) and its caption (line 69) are deleted and the recording takes the button's place, "Read the source" (line 68) stays; the hero picture (lines 71–76) is replaced by the recording where it isn't already; in the "see" section (lines 122–132) the "Open Brain in the demo" button (line 125) and the Brain figure (lines 126–131) are deleted and the section keeps its text; the FAQ answer at line 164 loses its sentence about the live demo.
*   **Docs check**: add `hippo view`, `#hippo-view`, `demo.html`, `demo-data.sh` and `live demo`.
*   **Documents**: `docs/site/src/commands.md` line 3 (the count, 28 becomes 27), line 29 (index row) and lines 349–372 (its line 360 names the live demo); `registry.md` line 56 and `contributing.md` line 78 (the live demo); `brand/tokens.json` line 2 and `brand/agents/README.md` line 3; `ROADMAP.md` line 46 (Stage 6 done, worded as in [The docs check](#technical-plan)); `CHANGELOG.md` under "Removed".
*   **Not removed here**: `brief --json`'s `reaches` (`cmd/brief.rs` line 32), whose only reader today is the demo; `coverage.md` (in review, not yet on main) rebuilds it from a `Delivery`, and the new app reads it.

### Pull request 5: today's desktop app (amended 2026-12-08)

*   **Delete** `app/`, `.github/workflows/app.yml` and `app-release-check.yml`, `crates/hippo/src/cmd/app.rs`, `crates/hippo-core/src/app_install.rs`, `crates/hippo/tests/app.rs` and the app screenshots under `docs/assets/readme/`.
*   **`release.yml`** loses its app job; **`install.sh --app`** still parses and installs the CLI alone, saying the app is retired; `scripts/release.sh`, `bump-version.sh` and the site's token and agent-mark checks stop reading `app/`.
*   **Docs**: every page that described the app as present says it is retired, or loses the line; the live demo stays, called a replica of the retired app, until pull request 4. The docs check adds `app/hippo-app`.

### Pull request 6: `hippo-view`'s app-only modules

*   **Delete** the `hippo-view` modules that nothing but the app read once pull request 5 merges, with their tests.

### Verification

*   **Each pull request**: the four cargo commands above on Linux and macOS (CI; `cargo deny check` on Linux), and `git diff --shortstat main` in its description.
*   **Pull request 1**: `cargo tree --workspace -i tokio` and `-i ring` fail with "did not match any packages".
*   **Pull request 2**: `hippo card` exits 2 with clap's "unrecognized subcommand"; `scripts/first-run-check.sh` passes; `scripts/release.sh <version> <host target>` run once by hand builds a tarball without `LICENSE-DejaVu.txt`.
*   **Pull request 3**: `cargo test -p hippo --test brief` passes on macOS and `cargo test -p hippo-view --test night` on every OS; clippy passes on Linux with `brief.rs` compiled out; `scripts/first-run-check.sh` passes on macOS with the new path; the `compat` workflow passes against 0.8.6 with `brief --task thumbnail`.
*   **Pull request 4**: `docs/site/build.sh` passes; `python3 -I docs/site/check-agent-marks.py .` and `node docs/site/check-tokens.mjs .` pass; `hippo view` exits 2; the docs check passes with the new names.
