#!/bin/sh
# Builds Cyber.app in release mode and packs it as a zip. Publishes nothing.
#
#   app/scripts/bundle.sh <version> [target]
#
# target is aarch64-apple-darwin (the default) or x86_64-apple-darwin. It
# writes Cyber-<version>-<target>-unsigned.zip, and a .sha256 beside it, into
# $HIPPO_DIST_DIR, else <repository>/../hippo-dist/<version>. The bundle holds
# the one binary, an Info.plist and the icon (app/hippo-app/assets/Cyber.icns,
# made by brand/icons/render.mjs; docs/designs/cyber-mark.md), and no copy of
# the CLI in 1.0 (docs/designs/desktop.md, "The engine the app uses").
#
# Signing, from the environment:
#   - nothing set: signed ad hoc (`codesign --sign -`), which Apple silicon
#     needs to run the code. It carries no identity and is not notarised, so
#     the first open needs System Settings > Privacy & Security > Open Anyway
#     when a browser downloaded the zip. The zip's name ends in -unsigned.
#   - HIPPO_SIGN_IDENTITY set (a Developer ID Application identity already in
#     a keychain the caller unlocked): signed with it, hardened runtime and a
#     secure timestamp. The name drops -unsigned. Notarising is not done here
#     (1.x).
# Nothing here reads a certificate or a password; the caller's keychain does.

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
app_dir=$root/app

die() {
  echo "bundle.sh: $*" >&2
  exit 1
}

[ $# -ge 1 ] && [ $# -le 2 ] || die "usage: app/scripts/bundle.sh <version> [aarch64-apple-darwin|x86_64-apple-darwin]"
version=$1
target=${2:-aarch64-apple-darwin}
case $target in aarch64-apple-darwin | x86_64-apple-darwin) ;; *) die "unknown target $target" ;; esac
[ "$(uname -s)" = Darwin ] || die "Cyber.app builds on macOS only"
case $version in *[!0-9A-Za-z.+-]* | "") die "version $version is not a plain version" ;; esac

dist=${HIPPO_DIST_DIR:-$root/../hippo-dist/$version}
mkdir -p "$dist"
dist=$(cd "$dist" && pwd)
case $dist/ in "$root"/*) die "the dist folder $dist is inside the repository" ;; esac

identity=${HIPPO_SIGN_IDENTITY:--}
if [ "$identity" = - ]; then suffix=-unsigned; else suffix=; fi
name=Cyber-$version-$target$suffix

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1"
  else
    shasum -a 256 "$1"
  fi
}

# Same build as the engine's release: symbols stripped, the build machine's
# paths out of the binary.
CARGO_PROFILE_RELEASE_STRIP=symbols
export CARGO_PROFILE_RELEASE_STRIP
RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/home --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$root=/hippo"
export RUSTFLAGS
target_dir=${CARGO_TARGET_DIR:-$app_dir/target}
(cd "$app_dir" && cargo build --release --locked --target "$target")
bin=$target_dir/$target/release/hippo-app
[ -x "$bin" ] || die "no binary at $bin"

stage=$(mktemp -d "${TMPDIR:-/tmp}/hippo-app.XXXXXX")
trap 'rm -rf "$stage"' EXIT
bundle=$stage/Cyber.app
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
cp "$bin" "$bundle/Contents/MacOS/hippo-app"
cp "$app_dir/hippo-app/assets/Cyber.icns" "$bundle/Contents/Resources/Cyber.icns"
cat >"$bundle/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Cyber</string>
  <key>CFBundleDisplayName</key><string>Cyber</string>
  <key>CFBundleIdentifier</key><string>dev.hippo.app</string>
  <key>CFBundleExecutable</key><string>hippo-app</string>
  <key>CFBundleIconFile</key><string>Cyber</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
</dict>
</plist>
PLIST
plutil -lint "$bundle/Contents/Info.plist" >/dev/null || die "Info.plist is not valid"

if [ "$identity" = - ]; then
  codesign --force --sign - "$bundle"
else
  codesign --force --options runtime --timestamp --sign "$identity" "$bundle"
fi
codesign --verify --strict "$bundle" || die "the signature does not verify"

# ditto keeps what a Finder zip keeps (symbolic links, permissions); the zip
# holds one top-level Cyber.app.
rm -f "$dist/$name.zip"
ditto -c -k --keepParent "$bundle" "$dist/$name.zip"
(cd "$dist" && sha256 "$name.zip" >"$name.zip.sha256")
echo "wrote $dist/$name.zip ($(wc -c <"$bin" | tr -d ' ') bytes unpacked)"
