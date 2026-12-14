#!/bin/sh
# Checks a Cyber.app that bundle.sh built: the engine is where the app looks for
# it, it runs and speaks the contract the app is built for or a newer one (an
# engine pull request raises the contract before the app pull request that
# reads it; docs/designs/welcome-rebuild.md, C0), and the signature covers the
# whole bundle.
#
#   app/scripts/check-bundle.sh <Cyber.app or the zip bundle.sh wrote>
#
# A zip is unpacked into a new temporary folder first. The engine runs against a
# scratch CYBER_HOME and HOME, so the real home and the real ~/.local/bin are
# never touched. Needs macOS (codesign), and python3.
set -eu

die() {
  echo "check-bundle.sh: $*" >&2
  exit 1
}

[ $# -eq 1 ] || die "usage: app/scripts/check-bundle.sh <Cyber.app or zip>"
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
scratch=$(mktemp -d "${TMPDIR:-/tmp}/cyber-check-bundle.XXXXXX")
trap 'rm -rf "$scratch"' EXIT

case $1 in
  *.zip)
    ditto -x -k "$1" "$scratch/unpacked"
    [ "$(ls "$scratch/unpacked")" = Cyber.app ] || die "the zip does not hold exactly Cyber.app"
    app=$scratch/unpacked/Cyber.app
    ;;
  *.app)
    [ -d "$1" ] || die "$1 is not a folder"
    app=$(cd "$1" && pwd)
    ;;
  *) die "$1 is neither a zip nor a .app" ;;
esac

want=$(sed -n 's/^pub const ONBOARD_CONTRACT: u32 = \([0-9][0-9]*\);$/\1/p' "$root/app/cyber-app/src/onboard.rs")
[ -n "$want" ] || die "no ONBOARD_CONTRACT in app/cyber-app/src/onboard.rs"

helper=$app/Contents/Helpers/cyber
[ -f "$helper" ] && [ -x "$helper" ] || die "$helper is missing or not executable"
[ -x "$app/Contents/MacOS/cyber-app" ] || die "the app's executable is missing"

mkdir -p "$scratch/home" "$scratch/user"
out=$(env -u CLAUDE_CONFIG_DIR -u CODEX_HOME CYBER_HOME="$scratch/home" HOME="$scratch/user" "$helper" onboard status) ||
  die "the bundled engine's onboard status failed"
got=$(printf '%s\n' "$out" | python3 -I -c '
import json, sys
for line in sys.stdin:
    try:
        v = json.loads(line)
    except ValueError:
        continue
    if v.get("event") == "status":
        print(v["engine"]["contract"])
        break
') || die "no status line from the bundled engine: $out"
[ -n "$got" ] || die "no status line from the bundled engine: $out"
[ "$got" -ge "$want" ] 2>/dev/null || die "the bundled engine speaks contract $got; the app is built for $want or newer"

codesign --verify --strict --deep "$app" || die "the signature does not verify"
echo "ok: $helper is executable, speaks contract $got, and $app verifies"
