#!/bin/sh
# Moves every place hippo's version lives from one release to the next.
#
#   scripts/bump-version.sh <old> <new>        e.g. 1.4.2 1.5.0
#
# It edits only the files listed below (an allow-list), so CHANGELOG.md and
# the design docs that cite old versions on purpose are never touched. Then it
# regenerates Cargo.lock for hippo's own crates, which needs cargo and no
# network. The plugin
# package-lock.json files are edited with sed, because npm can re-resolve
# dependencies and add changes nobody asked for.
#
# It changes nothing else: write the CHANGELOG section for <new> yourself,
# then run `scripts/release.sh <new> --no-build` to check the result.

set -eu

root=$(cd "$(dirname "$0")/.." && pwd)

die() {
  echo "bump-version.sh: $*" >&2
  [ -z "${changed:-}" ] || echo "bump-version.sh: files may be half-edited; restore them with git checkout -- . and retry" >&2
  exit 1
}

[ $# -eq 2 ] || die "usage: scripts/bump-version.sh <old> <new>"
old=$1
new=$2
semver='^[0-9]+\.[0-9]+\.[0-9]+$'
echo "$old" | grep -Eq "$semver" || die "old version '$old' is not x.y.z"
echo "$new" | grep -Eq "$semver" || die "new version '$new' is not x.y.z"
[ "$old" != "$new" ] || die "old and new are both $old"

# Every file below must name the old version at least once, as a whole version
# (1.4.2 is not found inside 1.4.23). A file that does not is an error: the
# list is out of date, or the old version is not the current one.
files="
Cargo.toml
plugin/.claude-plugin/plugin.json
plugins/codex/.codex-plugin/plugin.json
plugins/dsh/package.json
plugins/opencode/package.json
plugins/dsh/package-lock.json
plugins/opencode/package-lock.json
docs/site/src/install.md
docs/site/src/limits.md
docs/site/landing.html
ROADMAP.md
install.sh
plugins/dsh/README.md
plugins/opencode/README.md
plugins/opencode/e2e/run.sh
docs/designs/dsh-plugin.md
docs/designs/opencode-plugin.md
.github/ISSUE_TEMPLATE/bug_report.yml
"

cd "$root"
for f in $files; do
  [ -f "$f" ] || die "$f is missing"
  OLD=$old perl -ne 'BEGIN { $o = quotemeta $ENV{OLD} } $f = 1 if /(?<![0-9.])$o(?![0-9]|\.[0-9])/; END { exit($f ? 0 : 1) }' "$f" ||
    die "$f does not name version $old"
done

changed=1
# One version line in the manifest, so nothing else that looks like a version
# moves: Cargo.toml's [workspace.package]. The plugins' lock files carry their
# version in their first package entry (lines 3 and 9).
OLD=$old NEW=$new perl -0pi -e 'BEGIN { $o = quotemeta $ENV{OLD} } s/(^\[workspace\.package\]\n(?:[^\[]*\n)?version = ")$o(")/$1$ENV{NEW}$2/m or die "no workspace version\n"' Cargo.toml
for f in plugins/dsh/package-lock.json plugins/opencode/package-lock.json; do
  OLD=$old NEW=$new perl -pi -e 'BEGIN { $o = quotemeta $ENV{OLD} } s/^(\s*"version": ")$o(")/$1$ENV{NEW}$2/ if $. == 3 || $. == 9' "$f"
  [ "$(sed -n '3p;9p' "$f" | grep -cF "\"version\": \"$new\"")" -eq 2 ] ||
    die "$f: lines 3 and 9 do not both name $new now; the file's layout changed, so edit it by hand"
done

# The remaining files name the version as text. Whole versions only, and never
# the line in a file that is not on the list.
for f in $files; do
  case $f in Cargo.toml | plugins/*/package-lock.json) continue ;; esac
  OLD=$old NEW=$new perl -pi -e 'BEGIN { $o = quotemeta $ENV{OLD} } s/(?<![0-9.])$o(?![0-9]|\.[0-9])/$ENV{NEW}/g' "$f"
done

# The release builds use --locked, so the lock file must move with the
# version. cargo regenerates it (workspace crates only, no network).
(cd "$root" && cargo update -w)

echo "bumped $old to $new. Next: add the CHANGELOG section for $new, then run scripts/release.sh $new --no-build"
