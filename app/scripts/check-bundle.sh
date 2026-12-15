#!/bin/sh
# Checks a Cyber.app that bundle.sh built: the engine is where the app looks for
# it, it runs and speaks the contract the app is built for or a newer one (an
# engine pull request raises the contract before the app pull request that
# reads it; docs/designs/welcome-rebuild.md, C0), the app and the engine ask for
# macOS 11 or later, the app's own headless self-check passes, and the signature
# covers the whole bundle.
#
#   app/scripts/check-bundle.sh <Cyber.app or the zip bundle.sh wrote>
#
# A zip is unpacked into a new temporary folder first. The engine runs against a
# scratch CYBER_HOME and HOME, so the real home and the real ~/.local/bin are
# never touched. The app's contract is the one its Info.plist names, not the
# checkout's. An x86_64 bundle on an Apple-silicon Mac runs under Rosetta
# (arch -x86_64). Needs macOS (codesign, otool, plutil), and python3.
set -eu

die() {
  echo "check-bundle.sh: $*" >&2
  exit 1
}

[ $# -eq 1 ] || die "usage: app/scripts/check-bundle.sh <Cyber.app or zip>"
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

want=$(plutil -extract CyberOnboardContract raw -o - "$app/Contents/Info.plist" 2>/dev/null) ||
  die "Info.plist has no CyberOnboardContract"
case $want in "" | *[!0-9]*) die "CyberOnboardContract $want is not a number" ;; esac

helper=$app/Contents/Helpers/cyber
[ -f "$helper" ] && [ -x "$helper" ] || die "$helper is missing or not executable"
[ -x "$app/Contents/MacOS/cyber-app" ] || die "the app's executable is missing"

app_exe=$app/Contents/MacOS/cyber-app
run_arch=
case $(lipo -archs "$app_exe" 2>/dev/null) in
  x86_64)
    if [ "$(uname -m)" = arm64 ]; then run_arch="arch -x86_64"; fi
    ;;
esac

for bin in "$app_exe" "$helper"; do
  minos=$(otool -l "$bin" | awk '/LC_BUILD_VERSION/ {b=1} b && $1 == "minos" {print $2; exit}')
  [ "$minos" = 11.0 ] || die "$bin asks for macOS ${minos:-none}, not 11.0 (minos)"
done

mkdir -p "$scratch/home" "$scratch/user"
# shellcheck disable=SC2086
out=$(env -u CLAUDE_CONFIG_DIR -u CODEX_HOME CYBER_HOME="$scratch/home" HOME="$scratch/user" $run_arch "$helper" onboard status) ||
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

self_out=$scratch/self-check.out
# shellcheck disable=SC2086
env -u CLAUDE_CONFIG_DIR -u CODEX_HOME CYBER_HOME="$scratch/home" HOME="$scratch/user" $run_arch "$app_exe" --self-check >"$self_out" 2>&1 &
pid=$!
(
  sleep 20
  kill -9 "$pid" 2>/dev/null
) >/dev/null 2>&1 &
timer=$!
status=0
wait "$pid" || status=$?
kill "$timer" 2>/dev/null || true
wait "$timer" 2>/dev/null || true
if [ "$status" -ne 0 ]; then
  if [ "$status" -eq 137 ]; then die "cyber-app --self-check did not finish in 20 s"; fi
  die "cyber-app --self-check exited $status: $(cat "$self_out")"
fi
cat "$self_out"
echo "ok: $helper is executable, speaks contract $got, asks for macOS 11.0, and $app verifies"
