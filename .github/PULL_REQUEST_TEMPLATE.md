<!-- One change per pull request. If this branch holds two, split it. See CONTRIBUTING.md. No AI Co-authored-by trailer or "Generated with" line. -->

## What and why

<!-- What this changes and why. Link the issue (Fixes #123) or the design doc. If it is stacked on or must merge after another PR, say so here. -->

## Checked

<!-- The commands you ran, and where. Delete the lines that do not apply. -->

- [ ] `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked`
- [ ] For `app/`: the same commands and `cargo deny check` in `app/`, and the change seen in the running app
- [ ] For what a new user sees: `scripts/first-run-check.sh`
- [ ] On a real home with real agents (say which):

## Not verified

<!-- Anything you could not check, for example "Linux only, not macOS". Write "Nothing" if so. -->

## Design and docs

- [ ] Changes to a record format, the pack format or the security model go through a design doc in `docs/designs/`
- [ ] Changes people will notice update the docs site (`docs/site/src/`) and add a line under *Unreleased* in `CHANGELOG.md`
