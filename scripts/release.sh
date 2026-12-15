#!/bin/sh
# Builds cyber's release binaries and publishes nothing.
#
#   scripts/release.sh <version> [target]…
#   scripts/release.sh <version> --no-build    # the preflight: check every place the version
#                                              # lives and the CHANGELOG, fill the formula
#
# Targets: aarch64-apple-darwin and x86_64-apple-darwin (built on macOS with
# cargo), x86_64-unknown-linux-musl and aarch64-unknown-linux-musl (static,
# built with cargo zigbuild, which needs zig on PATH). All four when none is
# named. For each target it writes cyber-<version>-<target>.tar.gz (a
# folder of that name holding cyber, LICENSE and README.md) and a .sha256
# beside it, into $CYBER_DIST_DIR, else <repository>/../cyber-dist/<version>.
# When all four tarballs are there, it fills the Homebrew formula
# (packaging/homebrew/cyber.rb.in) into the same folder. When the folder also
# holds Cyber-<version>-aarch64-apple-darwin.zip and
# Cyber-<version>-x86_64-apple-darwin.zip, the app's zips under their plain
# names, which app/scripts/notarise.sh and the release's app job give only to a
# bundle that is signed with a Developer ID, notarised and stapled, each with
# its .sha256, it fills the Homebrew cask (packaging/homebrew/cyber.cask.rb.in)
# as cyber.cask.rb. With either missing it says which and writes no cask; a zip
# named -unsigned or -not-notarised is not one of them.

set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
all="aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-musl aarch64-unknown-linux-musl"
repo=https://github.com/VanitasCaesar1/cyber

die() {
  echo "release.sh: $*" >&2
  exit 1
}

[ $# -ge 1 ] || die "usage: scripts/release.sh <version> [target]… | <version> --no-build"
version=$1
shift
build=yes
if [ "${1:-}" = --no-build ]; then
  build=no
  shift
fi
targets=${*:-$all}

# The version must be the workspace's, and the plugin's when there is one.
workspace=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml")
[ "$version" = "$workspace" ] || die "version $version is not the workspace's ($workspace in Cargo.toml)"
plugin=$root/plugin/.claude-plugin/plugin.json
if [ -f "$plugin" ]; then
  pv=$(sed -n 's/^ *"version": *"\(.*\)",*$/\1/p' "$plugin")
  [ "$version" = "$pv" ] || die "version $version is not the plugin's ($pv in plugin/.claude-plugin/plugin.json)"
fi
codex_plugin=$root/plugins/codex/.codex-plugin/plugin.json
if [ -f "$codex_plugin" ]; then
  cv=$(sed -n 's/^ *"version": *"\(.*\)",*$/\1/p' "$codex_plugin")
  [ "$version" = "$cv" ] || die "version $version is not the Codex plugin's ($cv in plugins/codex/.codex-plugin/plugin.json)"
fi
dsh_plugin=$root/plugins/dsh/package.json
if [ -f "$dsh_plugin" ]; then
  dv=$(sed -n 's/^ *"version": *"\(.*\)",*$/\1/p' "$dsh_plugin")
  [ "$version" = "$dv" ] || die "version $version is not the dsh plugin's ($dv in plugins/dsh/package.json)"
fi
opencode_plugin=$root/plugins/opencode/package.json
if [ -f "$opencode_plugin" ]; then
  ov=$(sed -n 's/^ *"version": *"\(.*\)",*$/\1/p' "$opencode_plugin")
  [ "$version" = "$ov" ] || die "version $version is not the OpenCode plugin's ($ov in plugins/opencode/package.json)"
fi
# The docs name the version in two places; both must be this release's.
grep -qx "cyber $version" "$root/docs/site/src/install.md" || die "install.md's sample --version output is not cyber $version"
grep -q "at version $version\." "$root/docs/site/src/limits.md" || die "limits.md does not say version $version"
# The release builds use --locked, so cyber's own entries in the lock file
# must be this version. Checked by name, offline: a lock file nobody
# regenerated fails here, before the tag, not in the tag build.
for lock in Cargo.lock app/Cargo.lock; do
  [ -f "$root/$lock" ] || continue
  bad=$(V=$version perl -0ne 'while (/\nname = "(cyber[-a-z]*)"\nversion = "([^"]+)"/g) { print "$1 $2\n" if $2 ne $ENV{V} }' "$root/$lock")
  [ -z "$bad" ] || { echo "$bad" >&2; die "$lock names the cyber crates above at the wrong version (want $version; run scripts/bump-version.sh)"; }
done
# The preflight is `--no-build` run by a person. The tag jobs in release.yml
# (GITHUB_ACTIONS is set) keep the equality checks above and skip what follows:
# the CHANGELOG check and the repo-wide prose check, because new text that names
# the previous version must not break a build after the tag is public.
changelog=$root/CHANGELOG.md
if [ "$build" = no ] && [ -z "${GITHUB_ACTIONS:-}" ] && [ -f "$changelog" ]; then
  # The CHANGELOG must have a section for this release with at least one entry.
  grep -qF "## [$version]" "$changelog" || die "CHANGELOG.md has no section for $version"
  entries=$(awk -v h="## [$version]" 'index($0, h) == 1 { on = 1; next } /^## \[/ { on = 0 } on && /^- /' "$changelog" | wc -l | tr -d ' ')
  [ "$entries" -gt 0 ] || die "the CHANGELOG.md section for $version has no entries"
  # The version before this one is the next heading down. No file outside
  # CHANGELOG.md, the lock files (their cyber crates are checked above by name;
  # the pathspec skips them because a third-party crate may share the number)
  # and the allowed cases below may still name it as a whole version;
  # scripts/bump-version.sh moves them all.
  previous=$(sed -n 's/^## \[\([0-9][0-9.]*\)\].*/\1/p' "$changelog" | grep -vx "$version" | head -n 1)
  if [ -n "$previous" ] && command -v git >/dev/null 2>&1 && git -C "$root" rev-parse --git-dir >/dev/null 2>&1; then
    stale=$(git -C "$root" grep -n -F "$previous" -- . ':!CHANGELOG.md' ':!Cargo.lock' ':!app/Cargo.lock' ':!scripts/bump-version.sh' |
      OLD=$previous perl -ne 'BEGIN { $o = quotemeta $ENV{OLD} }
        next unless /(?<![0-9.])$o(?![0-9]|\.[0-9])/;
        # Allowed on purpose: a design doc that says when something was decided
        # (the two plugin designs show an install pin, which is bumped), and a
        # Rust comment that says since when something is so.
        next if m{^docs/designs/(?!(?:dsh|opencode)-plugin\.md:)};
        # The 1.0 plan names the release its baseline is measured on.
        next if m{^docs/plan-1\.0\.md:};
        next if m{^[^:]+\.rs:[0-9]+:\s*//};
        # The compat and setup checks name older releases, the sample writer
        # version in the org contract fixtures is data, and one pack has a test
        # note that names that number for a dependency of its own.
        next if m{^scripts/(?:compat-check|setup-e2e/run)\.sh:};
        next if m{^(?:contracts/org/fixtures|packs/dependency-changes/tests)/};
        # The roadmap says in which release each thing was built, and the npm
        # lock files hold other packages version ranges.
        next if m{^ROADMAP\.md:};
        next if m{(?:^|/)package-lock\.json:};
        print' | cut -c1-160 || true)
    if [ -n "$stale" ]; then
      echo "$stale" >&2
      die "the files above still name version $previous (run scripts/bump-version.sh $previous $version)"
    fi
  fi
fi

dist=${CYBER_DIST_DIR:-$root/../cyber-dist/$version}
mkdir -p "$dist"
dist=$(cd "$dist" && pwd)
case $dist/ in "$root"/*) die "the dist folder $dist is inside the repository" ;; esac

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1"
  else
    shasum -a 256 "$1"
  fi
}

if [ "$build" = yes ]; then
  target_dir=${CARGO_TARGET_DIR:-$root/target}
  # Strip symbols from the release binary; nothing else about the profile changes.
  CARGO_PROFILE_RELEASE_STRIP=symbols
  export CARGO_PROFILE_RELEASE_STRIP
  # Keep the build machine's paths out of the binary (panic messages carry
  # source paths). With several matches rustc uses the last, so the most
  # specific prefix comes last. Paths with spaces are not supported here.
  RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/home --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$root=/cyber"
  export RUSTFLAGS
  for t in $targets; do
    case " $all " in *" $t "*) ;; *) die "unknown target $t (one of: $all)" ;; esac
    case $t in
      *-apple-darwin)
        [ "$(uname -s)" = Darwin ] || die "$t builds on macOS only"
        (cd "$root" && cargo build --release --locked -p cyber --target "$t")
        ;;
      *-linux-musl)
        command -v cargo-zigbuild >/dev/null 2>&1 || die "$t needs cargo-zigbuild (cargo install --locked cargo-zigbuild)"
        command -v zig >/dev/null 2>&1 || die "$t needs zig on PATH (https://ziglang.org/download/)"
        (cd "$root" && cargo zigbuild --release --locked -p cyber --target "$t")
        ;;
    esac
    bin=$target_dir/$t/release/cyber
    [ -x "$bin" ] || die "no binary at $bin"
    name=cyber-$version-$t
    stage=$(mktemp -d "${TMPDIR:-/tmp}/cyber-release.XXXXXX")
    mkdir "$stage/$name"
    cp "$bin" "$stage/$name/cyber"
    cp "$root/LICENSE" "$root/README.md" "$stage/$name/"
    # COPYFILE_DISABLE keeps macOS's tar from adding ._ files.
    (cd "$stage" && COPYFILE_DISABLE=1 tar -czf "$dist/$name.tar.gz" "$name")
    rm -rf "$stage"
    (cd "$dist" && sha256 "$name.tar.gz" >"$name.tar.gz.sha256")
    echo "wrote $dist/$name.tar.gz ($(wc -c <"$bin" | tr -d ' ') bytes unpacked)"
  done
fi

# The Homebrew cask, only when both chips have a notarised app zip.
arm_zip=Cyber-$version-aarch64-apple-darwin.zip
intel_zip=Cyber-$version-x86_64-apple-darwin.zip
missing_zips=
for z in "$arm_zip" "$intel_zip"; do
  [ -f "$dist/$z" ] && [ -f "$dist/$z.sha256" ] || missing_zips="$missing_zips $z"
done
if [ -z "$missing_zips" ]; then
  for z in "$arm_zip" "$intel_zip"; do
    h=$(cut -d ' ' -f 1 "$dist/$z.sha256")
    [ "$h" = "$(sha256 "$dist/$z" | cut -d ' ' -f 1)" ] || die "$z.sha256 does not match $z"
  done
  arm_hash=$(cut -d ' ' -f 1 "$dist/$arm_zip.sha256")
  intel_hash=$(cut -d ' ' -f 1 "$dist/$intel_zip.sha256")
  sed -e "s|@VERSION@|$version|g;s|@SHA_ARM@|$arm_hash|g;s|@SHA_INTEL@|$intel_hash|g" "$root/packaging/homebrew/cyber.cask.rb.in" >"$dist/cyber.cask.rb"
  if grep -q '@[A-Z_]*@' "$dist/cyber.cask.rb"; then
    die "a placeholder is left in $dist/cyber.cask.rb"
  fi
  echo "wrote $dist/cyber.cask.rb"
else
  rm -f "$dist/cyber.cask.rb"
  echo "cask not written: no notarised zip and checksum yet for$missing_zips"
fi

# The Homebrew formula, once all four are there.
missing=
for t in $all; do
  [ -f "$dist/cyber-$version-$t.tar.gz.sha256" ] || missing="$missing $t"
done
if [ -n "$missing" ]; then
  echo "formula not written: no tarball yet for$missing"
  exit 0
fi
script=
for t in $all; do
  hash=$(cut -d ' ' -f 1 "$dist/cyber-$version-$t.tar.gz.sha256")
  url=$repo/releases/download/v$version/cyber-$version-$t.tar.gz
  script="$script s|@URL_$t@|$url|; s|@SHA_$t@|$hash|;"
done
sed -e "s|@VERSION@|$version|g;$script" "$root/packaging/homebrew/cyber.rb.in" >"$dist/cyber.rb"
if grep -q '@[A-Z_]*[a-z0-9_-]*@' "$dist/cyber.rb"; then
  die "a placeholder is left in $dist/cyber.rb"
fi
echo "wrote $dist/cyber.rb"
