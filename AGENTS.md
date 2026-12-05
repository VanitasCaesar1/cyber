# Agent instructions

- `ROADMAP.md` says what is built and what is next (the docs site's `roadmap.md` includes it); `docs/site/src/architecture.md` says how it works.
- Design before code: a new feature or contract gets a design doc in `docs/designs/`, written for a public reader and reviewed before the code. Record formats, the pack format and the security model change only through one.
- Files are the contract (`HIPPO_V1`). Changing the shape of a note's frontmatter, a session record, a pack manifest, a dreaming report, the registry index or the web theme contract ([`docs/themes.md`](docs/themes.md)) is a design change, not a refactor.
- Rust, stable toolchain. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` must pass before a pull request. CI runs them on Linux and macOS, plus `gitleaks` and `cargo deny check`. For a change under `app/` (Hippo.app, its own Cargo workspace, macOS only), run `cargo fmt --all --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked` and `cargo deny check` in `app/`, and check the change by running the app (`app/scripts/demo-home.sh` seeds synthetic data), not only by its tests.
- No dreaming pass, pack loader or registry path may write without a fresh-context review recorded as a receipt. For packs, the receipt is the pack review: in `origin.json` for a pack `hippo add` or `hippo packs update` wrote, and in `registry/reviews/` for a listed pack. Never simulate a reviewer inside the writing context. In code, `notes::apply(&Confirmed)` is the only path by which dreaming writes a note, and only a confirming receipt yields a `Confirmed`.
- Redact on ingest: tokens, keys and personal data never enter the index. Every adapter ships with a redaction test.
- Packs do not execute. A pass may read only what its `reads` declares; the loader enforces it.
- Never copy private data, transcripts or notes from any other project into this repository, including as test fixtures.
- A change to what Hippo.app shows follows [The app's interface](CONTRIBUTING.md#the-apps-interface) in `CONTRIBUTING.md`.
- Keep `README.md` honest about status.

## Git and GitHub

People read [`CONTRIBUTING.md`](CONTRIBUTING.md); this is the same ground, shorter.

- One change per pull request, squash-merged to `main`, small diffs. Split unrelated work into separate branches from `main` before committing; stack a pull request on another only when it needs that code, and say so in its description.
- Branches are `<area>/<short-topic>`. Commit subjects follow `area: what changed` in lower case (see `git log`), at most 72 characters, with the why in the body. Every commit builds and passes the checks.
- Use `.github/PULL_REQUEST_TEMPLATE.md` and the issue templates. Say which checks you ran and what you did not verify, and link issues with `Fixes #n`.
- Use the Git identity of the person you work for. No AI author or co-author: no `Co-authored-by` trailer for an AI, and no "Generated with" line in commits or pull request descriptions.
- Commit, push, open, merge or close pull requests only when the person you work for asks. Never push to `main` or force-push a shared branch.
- The same goes for issues: open, comment on, label or close one only when asked. When you find something worth tracking, draft the issue (title and body) and let them file it or tell you to.
- Label issues you file or triage with the repo's scheme: one kind (`bug`, `enhancement`, `maintenance`), `area:` labels, `os:` when platform specific, `urgency:` for bugs, and a `triage:` state (see `CONTRIBUTING.md`).
- Tags, releases and the Homebrew formula are the owner's. Do not publish.
- Report security problems privately (Security tab, "Report a vulnerability"), never in a public issue.
