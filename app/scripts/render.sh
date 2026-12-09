#!/bin/sh
# Render every screen of the app headless, in both appearances, to a PNG and an
# element tree each (Rune's --snap and --tree), then check them.
#
#   app/scripts/render.sh <hippo-app binary> <output dir> [scale]
#
# Headless needs no display and no signing, never opens the real ~/.hippo
# (the app reads nothing of it yet) and sends nothing anywhere. CI runs this on
# macOS and keeps the output as an artifact; so can a person or an agent.
set -eu

bin=${1:?usage: render.sh <hippo-app binary> <output dir> [scale]}
out=${2:?usage: render.sh <hippo-app binary> <output dir> [scale]}
scale=${3:-2}
here=$(cd "$(dirname "$0")" && pwd)

mkdir -p "$out"
for scene in home memory activity settings; do
  for theme in dark light; do
    name="$scene-$theme"
    "$bin" --scene "$scene" --theme "$theme" --scale "$scale" --settle \
      --snap "$out/$name.png" --tree "$out/$name.json" >"$out/$name.log" 2>&1 \
      || { echo "render failed: $name" >&2; cat "$out/$name.log" >&2; exit 1; }
  done
done
python3 -I "$here/check-renders.py" "$out" "$scale"
