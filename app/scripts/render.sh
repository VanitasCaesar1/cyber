#!/bin/sh
# Render every screen of the app headless, in both appearances, to a PNG and an
# element tree each (Rune's --snap and --tree), then check them.
#
#   app/scripts/render.sh <hippo-app binary> <output dir> [scale] [demo dir]
#
# The app reads a hippo home, so each render names one: an empty scratch home
# for the new-install screens, and, when a demo dir is given (what
# scripts/demo-home.sh made: <dir>/home and <dir>/profiles), that home for the
# rest. The real ~/.hippo and the real agent folders are never read: HOME and
# HIPPO_HOME point into scratch, and the variables that name an agent's folder
# are unset. Headless needs no display and no signing, and sends nothing anywhere.
# CI runs this on macOS and keeps the output as an artifact; so can a person.
set -eu

usage="usage: render.sh <hippo-app binary> <output dir> [scale] [demo dir]"
bin=${1:?$usage}
out=${2:?$usage}
scale=${3:-2}
demo=${4:-}
here=$(cd "$(dirname "$0")" && pwd)

mkdir -p "$out"
empty=$(mktemp -d)
trap 'rm -rf "$empty"' EXIT

# render <scene> <theme> <name> <hippo home> <HOME>
render() {
  env -u CLAUDE_CONFIG_DIR -u CODEX_HOME HIPPO_HOME="$4" HOME="$5" \
    "$bin" --scene "$1" --theme "$2" --scale "$scale" --settle \
    --snap "$out/$3.png" --tree "$out/$3.json" >"$out/$3.log" 2>&1 \
    || { echo "render failed: $3" >&2; cat "$out/$3.log" >&2; exit 1; }
}

# A home with a few chips, made here: a chip that fits, one near the cap, one over it, an empty
# one and one whose file name is not a chip name. Made-up text, nothing from anyone's files.
chips="$empty/chips-home/chips"
mkdir -p "$chips"
printf '# Craft\nUI work: native feel, motion and empty states.\nPress answers at once; exits take about 70%% of the enter time.\n' >"$chips/craft.md"
printf '# Ops\nRunbooks and releases.\n' >"$chips/ops.md"
{ printf '# Architect\n'; head -c 8950 /dev/zero | tr '\0' 'x'; printf '\n'; } >"$chips/architect.md"
awk 'BEGIN { print "# Migrations"; for (i = 1; i <= 165; i++) printf "Step %d: run the migrations before the tests, then seed.\n", i }' >"$chips/migrations.md"
: >"$chips/notes.md"
printf '# Scratch\n' >"$chips/old_notes.md"

# An undo record for two chips, as hippo chip write leaves them: craft was replaced, ops was made.
python3 -I - "$chips" "$empty/chips-home/chips-undo" <<'PY'
import json, pathlib, sys
chips, undo = (pathlib.Path(p) for p in sys.argv[1:3])
undo.mkdir(parents=True, exist_ok=True)
def record(before, after):
    return {"at": "2026-12-10T14:02:11Z", "before": before, "after": after}
craft = (chips / "craft.md").read_text()
ops = (chips / "ops.md").read_text()
(undo / "craft.json").write_text(json.dumps(record("# Craft\nUI work: native feel and motion.\n", craft)))
(undo / "ops.json").write_text(json.dumps(record(None, ops)))
PY

for theme in dark light; do
  render home "$theme" "empty-$theme" "$empty/home" "$empty"
  render loading "$theme" "loading-$theme" "$empty/home" "$empty"
  for scene in memory; do
    render "$scene" "$theme" "$scene-$theme" "$empty/home" "$empty"
  done
  # The search sheet, Home and Settings read the demo home when there is one.
  if [ -n "$demo" ]; then
    render home "$theme" "home-$theme" "$demo/home" "$demo/profiles"
    render search "$theme" "search-$theme" "$demo/home" "$demo/profiles"
    for scene in settings settings-agents settings-advanced; do
      render "$scene" "$theme" "$scene-$theme" "$demo/home" "$demo/profiles"
    done
  else
    render search "$theme" "search-$theme" "$empty/home" "$empty"
    for scene in settings settings-agents settings-advanced; do
      render "$scene" "$theme" "$scene-$theme" "$empty/home" "$empty"
    done
  fi
  render search-empty "$theme" "search-empty-$theme" "$empty/home" "$empty"
  # The Loadout over the chips made above, and with no chips folder at all.
  render loadout "$theme" "loadout-$theme" "$empty/chips-home" "$empty"
  render loadout "$theme" "loadout-empty-$theme" "$empty/home" "$empty"
  # The editor, its refusal over the cap, the sheets, the toast and the new-chip name. Each
  # reads the chips made above; none writes.
  for scene in loadout-edit loadout-overcap loadout-sheet-save loadout-sheet-fit \
    loadout-sheet-undo loadout-sheet-undo-new loadout-toast loadout-new; do
    render "$scene" "$theme" "$scene-$theme" "$empty/chips-home" "$empty"
  done
done
python3 -I "$here/check-renders.py" "$out" "$scale" "$([ -n "$demo" ] && echo 38 || echo 36)"
