# First-party loadouts

Each folder here is a loadout the maintainers assemble from skills under licences on the registry's list, review and list in `index.toml`. A release of Cyber carries these files inside the binary. Nothing here is installed by being in this folder; [docs/designs/installed-loadouts.md](../docs/designs/installed-loadouts.md) says how `cyber add <name>` installs one.

The five first-party loadouts are here: `web`, `ios`, `backend`, `data` and `writing`. Their reviews are in `reviews/`, a rejecting review included. Each skill folder carries its upstream `LICENSE` and, where the skill differs from upstream, a `NOTICE` or `CHANGES.md` naming the source commit and every change.

## A loadout's folder

```text
loadouts/<name>/
  loadout.toml
  instincts/<instinct>/instinct.toml
  instincts/<instinct>/skills/<skill>/SKILL.md
  instincts/<instinct>/skills/<skill>/…
```

- `loadout.toml` and each `instinct.toml` are in the formats of [loadouts.md](../docs/designs/loadouts.md). `instincts` names exactly the folders under `instincts/`, and each instinct's `skills` names exactly the folders under its `skills/`. No two instincts in one loadout carry a skill of the same name.
- At most 100 files, 512 KiB in all, 64 KiB per file, 6 folders deep and 200 bytes per path. All loadouts together stay under 2 MiB. Every path component starts with a letter or digit, so a file such as `_template.md` can't ship. A skill's `name`, and so its folder, is at most 32 characters.
- Every file is UTF-8 text with none of the characters pack validation denies. Markdown holds no HTML comment, and no `` !`…` `` line outside a fenced code block.
- Each `SKILL.md` starts with a frontmatter of one `key: value` per line: no repeated key, nested value, anchor or flow syntax, and a description of one line and at most 1,024 characters. `name` is the skill's folder name. `license` is an SPDX id on the `licenses` list in `registry/registry.toml`; a skill whose licence differs from this repository's also carries its `LICENSE` file. Other keys are dropped when the loadout is installed.

## Adding or changing one

1. Edit the folder and its entry in `index.toml`.
2. Run `CYBER_LOADOUTS_INDEX=1 cargo test -p cyber-core --test first_party_loadouts` to rewrite the entry's hash and bytes.
3. From a checkout of `main`, run `cargo run -p cyber-registry -- review --loadout loadouts/<name>`, which writes `loadouts/reviews/<name>-<hash>.json`, and set the entry's `reviewed` to the review's date.
4. Commit the folder, the entry and the review in one pull request. A rejecting review stays committed and blocks that content until it changes.
