# Entries awaiting review

An entry here is not listed: `check` and `build` do not read this folder. It waits for a change its fresh-context review asked for.

Every first-party pack waits here after the rename to Cyber (docs/designs/rename.md, [The whole rename, in 1.0](../../docs/designs/rename.md#the-whole-rename-in-10)): its content changed, so its pin and its review must be made again against the renamed `main`.

To list an entry once its pack is fixed and the fix is on `main`:

```sh
scripts/registry-repin.sh VanitasCaesar1/cyber "$(git rev-parse HEAD)"
cargo run -p cyber-registry --locked -- review --entry registry/packs/<name>.toml
cargo run -p cyber-registry --locked -- check
```

The first command pins every entry in this folder to that commit and moves it to `registry/packs/`, so run it when only fixed entries are here. The review is written to `registry/reviews/`. The entry and its review go in one pull request.
