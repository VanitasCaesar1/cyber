# Contributing

Thanks for looking. Cyber is one person's project (see [`AGENTS.md`](AGENTS.md)). The core, CLI, dreaming, eval and packs are built; a new desktop app is planned for 1.0. What helps most now: packs for the notes your team keeps, adapters for agents Cyber does not read yet, docs that are wrong or unclear, and bug reports from machines that are not mine.

## Get it running

You need Rust (the version in `rust-toolchain.toml`) and git. On macOS the synthetic home below also uses the system `sqlite3`.

```sh
git clone https://github.com/VanitasCaesar1/cyber
cd cyber
cargo build -p cyber
scripts/first-run-check.sh
```

To profile Cyber, build with `cargo build --profile profiling -p cyber`; the [contributing page on the docs site](docs/site/src/contributing.md#profiling) says how to sample it.

`first-run-check.sh` walks a new user's first run on synthetic data in a temporary home and fails on any dead end. It sends nothing anywhere and touches nothing outside its temporary folder.

To poke at Cyber by hand without touching your own agents' history or your own home, point `HOME` and `CYBER_HOME` at a scratch folder and build a synthetic home there:

```sh
scratch=$(mktemp -d)
HOME=$scratch CYBER_BIN=$PWD/target/debug/cyber scripts/demo-home.sh "$scratch/demo"
export HOME=$scratch CYBER_HOME=$scratch/demo/home
target/debug/cyber            # the overview
target/debug/cyber doctor
target/debug/cyber recall export
```

The home's model command is a stub in `fixtures/stub-model/`, so nothing goes to a real model. `cyber ask` still prints its ranked sources; the written answer fails with a stub error, which is expected. Do not run `cyber schedule install` or `cyber hooks install` against a scratch home: they write to launchd and to your real agents' settings (`CYBER_HOME` moves only Cyber's own files). To try `cyber hooks install`, use `--dry-run`, or point `HOME` (and `CLAUDE_CONFIG_DIR`, `CODEX_HOME`) at a scratch folder as well.

## Where to start

- **A pack.** A pack lives in your own public GitHub repository, and a pull request here adds one entry file that pins it. Read [`registry/README.md`](registry/README.md) and [Writing a pack](docs/site/src/writing-packs.md). No pack by another author exists yet, so the first one will find the rough edges.
- **An adapter.** Cyber reads Claude Code and Codex transcripts, DeepSeek Harness (dsh) session logs ([its design](docs/designs/dsh-adapter.md) shows what an adapter decides), OpenCode's database ([its design](docs/designs/opencode-adapter.md) covers a database that holds many sessions), Muse Code session logs ([its design](docs/designs/muse-adapter.md) covers a closed-source tool) and Command Code sessions. Cursor and Gemini folders are detected but not read. Open an issue first to agree on the record shape. A new adapter comes with a redaction test.
- **Docs.** The docs site's source is [`docs/site/src/`](docs/site/src/SUMMARY.md). If a page says one thing and Cyber does another, that is a bug in one of them.
- Issues labelled [`good first issue`](https://github.com/VanitasCaesar1/cyber/labels/good%20first%20issue) or [`help wanted`](https://github.com/VanitasCaesar1/cyber/labels/help%20wanted), when there are any.

Read the [roadmap](ROADMAP.md) and [Architecture](docs/site/src/architecture.md) before a larger change.

## Issues

- One problem or request per issue. Search open and closed issues first, and add to an existing one rather than opening a duplicate.
- Use the templates. A bug needs what happened, what you expected, the steps, `cyber --version`, your OS and CPU, how you installed Cyber, which agent and version wrote the transcripts, and the output of `cyber doctor`. `doctor` prints paths on your machine; edit out anything you do not want public. A feature request starts with the problem it solves.
- The title states the problem ("doctor says ok while launchd cannot start the job"), not the fix.
- Never paste transcripts, notes, keys or tokens into an issue. If a bug only shows with real data, describe its shape or make up a small file that shows it.
- Labels: the template sets the kind (`bug`, `enhancement` or `maintenance`) and `triage: pending`. Triage then adds one or more `area:` labels, an `os:` label when it is platform specific and an `urgency:` label for bugs, and moves `triage:` on to `needs info`, `needs human` or `reviewed`. `upstream` marks a fix that needs a change in an agent Cyber reads, `regression` a break in a released version, and `agent-able` an issue a coding agent can check on its own.
- Security problems go through private vulnerability reporting ("Report a vulnerability" on the Security tab), not issues. See [`SECURITY.md`](SECURITY.md).

## Before a large change

Open an issue first. A new feature or contract starts as a design doc in [`docs/designs/`](docs/designs/README.md), written for a public reader and reviewed before the code. Record formats, the pack format and the security model change only through one.

## Branches and commits

- Branch from an up-to-date `main`, named `<area>/<short-topic>`: `fix/doctor-launchd-state`, `docs/contributing-rules`, `site/demo-strip`.
- Every commit builds and passes the checks below. The subject says what changed in the repo's style, `area: what changed` in lower case (for example `doctor: a launchd job that cannot start is a problem`), in 72 characters or fewer. The body says why.
- Commits carry your own Git identity. If an AI tool helped, you are still the author: no AI `Co-authored-by` trailer, and no "Generated with" line in commits or pull request descriptions.
- Fold fix-up commits in before you ask for review; a pull request should not carry "wip" or "fix typo" commits.
- Never commit `.env` files, keys, tokens, a Cyber home (`cyber doctor` shows where yours is) or anything from your own agents' history.

## Pull requests

- **One change per pull request.** A feature, a fix, a refactor or a docs change, never a mix, small enough to review in one sitting. If your branch holds two changes, split it into two pull requests.
- If a pull request needs another one's code, base it on that branch and say so at the top ("Stacked on #3"). Say when one must merge after another.
- Fill in the template: what changed and why, the commands you ran, and what you did not verify. A pass on Linux or in CI is not a pass on a Mac with real agents, so say which it was. Link the issue with `Fixes #n` or the design doc.
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` must pass. CI runs the same commands on Linux and macOS, plus `gitleaks` and `cargo deny check`. A pull request that changes only docs, Markdown, the app, the brand files or the plugins skips the macOS run of these commands, and a plugin's macOS tests run only when that plugin or `fixtures/` changes (`scripts/ci-legs.sh`); a push to `main` runs every leg. If a check fails for a reason unrelated to your change, say so in the pull request.
- A change to what a new user sees (`cyber` alone, `start`, `init`, `doctor`, errors and empty results) also runs `scripts/first-run-check.sh` after `cargo build -p cyber`.
- A change to `index.sqlite` (tables, `user_version`, what a binary writes there) also runs `scripts/compat-check.sh <old-cyber> target/debug/cyber` against the latest release's binary: an older Cyber must still read the index.
- New adapters include a redaction test. New record formats include a round-trip test.
- A change that moves the eval numbers updates the pinned lines in `crates/cyber/tests/eval.rs` and says why in the pull request. Answers in `fixtures/eval/set.toml` are never changed to match output.
- Before merging a change to `crates/cyber-core/packs/core/`, a maintainer runs `cargo run --release -p cyber -- eval fixtures/eval --with-model`, with `model_command` pinned to the latest baseline's `--model`, and compares the `dreaming:` line with that baseline in `docs/eval/`. CI does not measure prompts or personas.
- Add a line under *Unreleased* in [`CHANGELOG.md`](CHANGELOG.md) for anything a user would notice.
- Answer every review comment with a change or a reason. Pull requests are squash-merged; the squash commit takes the pull request's title and description.
- [CodeRabbit](https://coderabbit.ai) reviews each pull request with the rules in [`.coderabbit.yaml`](.coderabbit.yaml). Its comments count as review comments, and its pre-merge checks warn but do not block. Make its suggested changes yourself: don't tick its commit checkbox or use `@coderabbitai local commit`, since that would put an AI author on the branch. If no review appears, comment `@coderabbitai review`.

Tags and releases are made by the owner. To prepare one, branch `release/<version>` and run `scripts/bump-version.sh <old> <new>`. It rewrites the version in every file that names it (the manifest, the lock file, the plugin lock files, the docs, `install.sh`, the landing page and the issue template) and leaves `CHANGELOG.md` and the other design docs alone. Then write the CHANGELOG section for the new version and run `scripts/release.sh <new> --no-build`. In every mode, including the tag jobs, it fails when a manifest or a cyber crate in `Cargo.lock` is not the new version. Run by hand as `--no-build` (not in GitHub Actions) it also fails when the CHANGELOG section is missing or has no entries, or when a file outside the CHANGELOG, the lock files, design docs and Rust comments still names the previous version.

After the tag, the release's `app` job builds Cyber.app for Apple silicon and for Intel. When the repository's secrets are not all there, the release has no plain-named app zips (`Cyber-<version>-aarch64-apple-darwin.zip` and `Cyber-<version>-x86_64-apple-darwin.zip`) and no `cyber.cask.rb`. Then, from a checkout at the tag (`release.sh --no-build` checks the CHANGELOG and the workspace version, so the checkout must be that release's):

1. Download the two app artifacts: `gh run download <run-id> -n dist-app-aarch64-apple-darwin -n dist-app-x86_64-apple-darwin -D <folder>`.
2. Set `CYBER_SIGN_IDENTITY`, `CYBER_NOTARY_KEY`, `CYBER_NOTARY_KEY_ID` and `CYBER_NOTARY_ISSUER` ([`app/README.md`](app/README.md#notarise-on-your-own-mac)) and run `app/scripts/notarise.sh <zip> <dist-folder>` once per zip, so both plain-named zips and their `.sha256` files land in the dist folder.
3. Copy the release's CLI tarballs there too, or set `CYBER_DIST_DIR` to the folder that holds them, and run `scripts/release.sh <version> --no-build`. It writes `cyber.cask.rb` only when both plain-named zips are there, and says which is missing otherwise.
4. Upload the zips, their checksums and `cyber.cask.rb` to the release with `gh release upload`, and copy the cask to the tap's `Casks/cyber.rb`.
5. Before announcing, install the cask on a Mac account that has never run Cyber, and open the app.

## Style

- Plain language in docs. Say what the code does, not how clever it is.
- No comments in code, doc comments included: a fact the code doesn't show goes in a name, a type, a test or the design doc. A test (`crates/cyber/tests/no_comments.rs`) holds every Rust file to its count in `crates/cyber/tests/comments.baseline`, which only goes down. `// SAFETY:` on an `unsafe` block is the one kind allowed, and a command's or flag's help goes in `#[command(about = "…")]` or `#[arg(help = "…")]`.
- No fixtures that contain real transcripts, notes, keys or personal data from any project. Make them up. Every `*.jsonl` fixture begins with the line `{"synthetic": true}`.
- Prefer deleting code to adding it.

## The app's interface

Cyber's desktop app ([1.0](docs/designs/desktop.md)) should behave the way macOS already taught people, and say only what a person needs to act. A change to what its window shows follows these rules.

The system the screens are built from (colour roles, space, buttons, states, errors, toasts, rows, icons and copy) is [app-system.md](docs/designs/app-system.md). The app crate's `tests/ui_rules.rs` checks what a machine can, with known violations in its `ui-debt.toml`, which may only shrink. The look itself, type included, is [app-console.md](docs/designs/app-console.md).

Copy (the subtractive rules of [unslop-ui](https://github.com/felipebasurto/unslop-ui), MIT, cut to what the app has):

- No small label over a heading. A small uppercase heading that is itself the section's heading, and table headers, are fine.
- No numbering unless the order is real, as in onboarding's steps.
- No caption that narrates what a standard control does. A hint for something people can't guess goes where they look for it, such as a tooltip.
- A chain of facts joined by `·` keeps the facts a person acts on.
- No badge, dot or "live" word that isn't drawn from real state.
- Sentence case, plain words, no em dashes, no exclamation marks, on the type scale in [the design](docs/designs/app-console.md#type). Geist Mono is for what is literally typed: paths, commands, ids and a chip's text. Anything taken from the person's files or names (a repository, profile, chip, skill, file name, command, path or id) keeps its case.
- Welcome is the one exception, by the founder's decision of 2026-12-14: it follows the approved prototype's console look (uppercase mono labels, square hairline panels, bracket corners on the focused button, tick meters, green done steps and the background grid), and the rest of the app does not ([design](docs/designs/app-console.md)).

Behaviour:

- Loading: where the layout is known (rows, lanes), show its shape rather than a line of text, and only after about 200 ms, so a fast read doesn't flash.
- A local, reversible action (Settle, Snooze, the theme) shows at once; if saving fails, it goes back and one plain sentence says so.
- Numbers that change in place or sit in a column (headroom, usage, counts, times) use tabular digits.
- Escape closes an overlay or popover, a click outside closes a popover, and focus returns to what opened it.
- For a person's own reversible actions, prefer Undo to a confirmation. In the app, Undo is per item, in the toast; ⌘Z belongs to a focused text field. Keep the confirmation where the action runs a command that writes notes: Revert asks first.
- With Reduce Motion on, an animation becomes a cross-fade or nothing.

## Conduct

This project follows the [Contributor Covenant](CODE_OF_CONDUCT.md).

## Licence

By contributing you agree your contribution is licensed under the [MIT licence](LICENSE).
