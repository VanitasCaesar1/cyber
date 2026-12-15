#!/bin/sh
# Which systems each ci.yml job runs on. A pull request skips a macOS leg
# that none of its files can change; a push to main runs every leg.
# Usage: ci-legs.sh <event> <base sha> <head sha>; prints key=value lines
# for $GITHUB_OUTPUT. Linux legs always run.
set -eu

both='["ubuntu-latest","macos-latest"]'
linux='["ubuntu-latest"]'

if [ "$1" != pull_request ]; then
  printf 'check_os=%s\ndsh_os=%s\nopencode_os=%s\n' "$both" "$both" "$both"
  exit 0
fi

check=$linux
dsh=$linux
opencode=$linux
changed=$(git diff --name-only "$2...$3")
while IFS= read -r f; do
  [ -n "$f" ] || continue
  case $f in
    app/* | docs/* | brand/* | plugins/* | *.md) ;;
    *) check=$both ;;
  esac
  case $f in
    plugins/dsh/* | fixtures/* | .github/workflows/ci.yml | scripts/ci-legs.sh) dsh=$both ;;
  esac
  case $f in
    plugins/opencode/* | fixtures/* | .github/workflows/ci.yml | scripts/ci-legs.sh) opencode=$both ;;
  esac
done <<LIST
$changed
LIST

printf 'check_os=%s\ndsh_os=%s\nopencode_os=%s\n' "$check" "$dsh" "$opencode"
