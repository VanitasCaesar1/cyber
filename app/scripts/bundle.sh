#!/bin/sh
# Builds Cyber.app in release mode and packs it as a zip. Publishes nothing.
#
#   app/scripts/bundle.sh [--engine <path>] <version> [target]
#
# target is aarch64-apple-darwin (the default) or x86_64-apple-darwin. It
# writes Cyber-<version>-<target>-unsigned.zip, and a .sha256 beside it, into
# $CYBER_DIST_DIR, else <repository>/../cyber-dist/<version>. The bundle holds
# the app's binary, an Info.plist (with the engine contract the app is built for,
# `CyberOnboardContract`, the minimum macOS, and `CyberSelfCheck`, which `cyber-app
# --self-check` and check-bundle.sh read), the icon (app/cyber-app/assets/Cyber.icns,
# made by brand/icons/render.mjs; docs/designs/cyber-mark.md) and the engine,
# `cyber`, at Contents/Helpers/cyber (docs/designs/welcome-rebuild.md, "The
# engine in the app"; docs/designs/desktop.md, "The engine the app uses").
#
# The engine is built here from the repository's root workspace for the same
# target (cargo build --release --locked -p cyber), in its own target folder
# ($CARGO_TARGET_DIR/engine when that is set, else <repository>/target), or taken
# as it is from --engine <path> or $CYBER_ENGINE (a built `cyber` for the same
# target). It is signed before the app is, and the finished bundle is checked
# with `codesign --verify --strict --deep`. app/scripts/check-bundle.sh checks
# the unpacked zip.
#
# Signing, from the environment, the same for the helper and the app:
#   - nothing set: signed ad hoc (`codesign --sign -`), which Apple silicon
#     needs to run the code. It carries no identity and is not notarised, so
#     the first open needs System Settings > Privacy & Security > Open Anyway
#     when a browser downloaded the zip. The zip's name ends in -unsigned.
#   - CYBER_SIGN_IDENTITY set (a Developer ID Application identity already in
#     a keychain the caller unlocked): signed with it, hardened runtime and a
#     secure timestamp. The name drops -unsigned.
# Notarising is not done here: app/scripts/notarise.sh does it, in the release's
# app job and on the maintainer's Mac, on the zip this writes
# (docs/designs/app-download.md, "Signing order").
# Nothing here reads a certificate or a password; the caller's keychain does.

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
app_dir=$root/app

die() {
  echo "bundle.sh: $*" >&2
  exit 1
}

usage="usage: app/scripts/bundle.sh [--engine <path>] <version> [aarch64-apple-darwin|x86_64-apple-darwin]"
engine=${CYBER_ENGINE:-}
if [ "${1:-}" = --engine ]; then
  [ $# -ge 2 ] || die "$usage"
  engine=$2
  shift 2
fi
[ $# -ge 1 ] && [ $# -le 2 ] || die "$usage"
version=$1
target=${2:-aarch64-apple-darwin}
case $target in aarch64-apple-darwin | x86_64-apple-darwin) ;; *) die "unknown target $target" ;; esac
[ "$(uname -s)" = Darwin ] || die "Cyber.app builds on macOS only"
[ -z "$engine" ] || { [ -f "$engine" ] && [ -x "$engine" ]; } || die "no engine at $engine"
case $version in *[!0-9A-Za-z.+-]* | "") die "version $version is not a plain version" ;; esac

dist=${CYBER_DIST_DIR:-$root/../cyber-dist/$version}
mkdir -p "$dist"
dist=$(cd "$dist" && pwd)
case $dist/ in "$root"/*) die "the dist folder $dist is inside the repository" ;; esac

identity=${CYBER_SIGN_IDENTITY:--}
if [ "$identity" = - ]; then suffix=-unsigned; else suffix=; fi
name=Cyber-$version-$target$suffix

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1"
  else
    shasum -a 256 "$1"
  fi
}

# The app and the engine both run on macOS 11 or later: the cask says so, and
# check-bundle.sh reads it back with otool.
MACOSX_DEPLOYMENT_TARGET=11.0
export MACOSX_DEPLOYMENT_TARGET

# Same build as the engine's release: symbols stripped, the build machine's
# paths out of the binary.
CARGO_PROFILE_RELEASE_STRIP=symbols
export CARGO_PROFILE_RELEASE_STRIP
RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/home --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$root=/cyber"
export RUSTFLAGS
target_dir=${CARGO_TARGET_DIR:-$app_dir/target}
(cd "$app_dir" && cargo build --release --locked --target "$target")
bin=$target_dir/$target/release/cyber-app
[ -x "$bin" ] || die "no binary at $bin"
contract=$(sed -n 's/^pub const ONBOARD_CONTRACT: u32 = \([0-9][0-9]*\);$/\1/p' "$app_dir/cyber-app/src/onboard.rs")
[ -n "$contract" ] || die "no ONBOARD_CONTRACT in app/cyber-app/src/onboard.rs"

if [ -z "$engine" ]; then
  engine_target_dir=${CARGO_TARGET_DIR:+$CARGO_TARGET_DIR/engine}
  engine_target_dir=${engine_target_dir:-$root/target}
  (cd "$root" && cargo build --release --locked -p cyber --target "$target" \
    --manifest-path "$root/Cargo.toml" --target-dir "$engine_target_dir")
  engine=$engine_target_dir/$target/release/cyber
fi
[ -f "$engine" ] && [ -x "$engine" ] || die "no engine at $engine"

stage=$(mktemp -d "${TMPDIR:-/tmp}/cyber-app.XXXXXX")
trap 'rm -rf "$stage"' EXIT
bundle=$stage/Cyber.app
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources" "$bundle/Contents/Helpers"
cp "$bin" "$bundle/Contents/MacOS/cyber-app"
cp "$engine" "$bundle/Contents/Helpers/cyber"
chmod 755 "$bundle/Contents/Helpers/cyber"
cp "$app_dir/cyber-app/assets/Cyber.icns" "$bundle/Contents/Resources/Cyber.icns"
cat >"$bundle/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Cyber</string>
  <key>CFBundleDisplayName</key><string>Cyber</string>
  <key>CFBundleIdentifier</key><string>dev.cyber.app</string>
  <key>CFBundleExecutable</key><string>cyber-app</string>
  <key>CFBundleIconFile</key><string>Cyber</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>CyberOnboardContract</key><integer>$contract</integer>
  <key>CyberSelfCheck</key><integer>1</integer>
</dict>
</plist>
PLIST
plutil -lint "$bundle/Contents/Info.plist" >/dev/null || die "Info.plist is not valid"

# The helper is signed first, then the app, so the app's seal covers the signed helper.
if [ "$identity" = - ]; then
  codesign --force --sign - "$bundle/Contents/Helpers/cyber"
  codesign --force --sign - "$bundle"
else
  codesign --force --options runtime --timestamp --sign "$identity" "$bundle/Contents/Helpers/cyber"
  codesign --force --options runtime --timestamp --sign "$identity" "$bundle"
fi
codesign --verify --strict --deep "$bundle" || die "the signature does not verify"

# ditto keeps what a Finder zip keeps (symbolic links, permissions); the zip
# holds one top-level Cyber.app.
rm -f "$dist/$name.zip"
ditto -c -k --keepParent "$bundle" "$dist/$name.zip"
(cd "$dist" && sha256 "$name.zip" >"$name.zip.sha256")
echo "wrote $dist/$name.zip ($(wc -c <"$bin" | tr -d ' ') bytes unpacked)"
