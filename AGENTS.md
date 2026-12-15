# Agent instructions

- `ROADMAP.md` says what is built and what is next (the docs site's `roadmap.md` includes it); `docs/site/src/architecture.md` says how it works.
- The product is called Cyber: the binary, the crates, the format tag `CYBER_V1`, the home (`$CYBER_HOME`, else `~/.cyber`), the workspace's `.cyber/` and `cyber.toml`, the MCP key and the `cyber_*` tool names all say `cyber`, and nothing reads an older name. Docs name the home as "your home (`cyber doctor` shows it)", never a literal path inside it.
- Design before code: a new feature or contract gets a design doc in `docs/designs/`, written for a public reader and reviewed before the code. Record formats, the pack format and the security model change only through one.
- Files are the contract (`CYBER_V1`). Changing the shape of a note's frontmatter, a session record, a pack manifest, a dreaming report, the registry index or the web theme contract ([`docs/themes.md`](docs/themes.md)) is a design change, not a refactor.
- No comments in code, doc comments included. `crates/cyber/tests/no_comments.rs` fails when a Rust file has more than `crates/cyber/tests/comments.baseline` allows, and when it has fewer (lower the baseline with `CYBER_COMMENTS_BASELINE=1 cargo test -p cyber --test no_comments`). Only `// SAFETY:` on an `unsafe` block is allowed. A command's or flag's help goes in `#[command(about = "…")]` or `#[arg(help = "…")]`, not `///`.
- Rust, stable toolchain. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` must pass before a pull request. CI runs them on Linux, and on macOS unless a pull request changes only docs, Markdown, the app, the brand files or the plugins (`scripts/ci-legs.sh`), plus `gitleaks` and `cargo deny check`.
- No dreaming pass, pack loader or registry path may write without a fresh-context review recorded as a receipt. For packs, the receipt is the pack review: in `origin.json` for a pack `cyber add` or `cyber packs update` wrote, and in `registry/reviews/` for a listed pack. Never simulate a reviewer inside the writing context. In code, `notes::apply(&Confirmed)` is the only path by which dreaming writes a note, and only a confirming receipt yields a `Confirmed`.
- Redact on ingest: tokens, keys and personal data never enter the index. Every adapter ships with a redaction test.
- Invariant 7 (`docs/site/src/architecture.md`): `agent_files::apply` writes no permission or settings file. An agent's settings, hooks or MCP file is written only by `hooks::install_file` and `uninstall_file`, `SettingsPlan::apply`, `hooks::remove_project_copies`, `cyber mcp install --write`, `fleet::managed::install` and `fleet::managed::uninstall` (run only by `sudo cyber fleet hooks install|uninstall` for users the node map pins as unattended; they write only what [`fleet-hooks.md`](docs/designs/fleet-hooks.md#what-cyber-writes) lists: Claude Code's `managed-settings.d/50-cyber-fleet.json`, Cyber's plugin folder, the node map, Cyber's own entries in Codex's `/etc/codex/hooks.json`, and an `/etc/codex/requirements.toml` holding only `[features] hooks = true`, only when none exists, and never a permission rule or another policy key), and `skills::set` and `skills::undo`, and `skills::set_many` and `skills::undo_loadout` through `cyber loadout apply` (keys `skillOverrides.<name>` in a Claude Code profile's `settings.json`, for the person only). No path writes an agent's permission rules; a new writer or key needs a design that amends the list.
- Packs do not execute. A pass may read only what its `reads` declares; the loader enforces it.
- Never copy private data, transcripts or notes from any other project into this repository, including as test fixtures.
- The desktop app (1.0, [`docs/designs/desktop.md`](docs/designs/desktop.md)) follows [The app's interface](CONTRIBUTING.md#the-apps-interface) in `CONTRIBUTING.md`.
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
