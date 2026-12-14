#!/bin/sh
# Signs Cyber.app with a Developer ID, has Apple notarise it, staples the ticket
# and writes the zip a notarised release ships. Publishes nothing.
#
#   app/scripts/notarise.sh <Cyber-….zip | Cyber.app> [out-dir]
#
# The input is a zip from bundle.sh or the release's dist-app artifact (signed
# or not), or an unpacked Cyber.app. It is never changed: the work is done on a
# copy. The output, Cyber-<version>-<target>.zip with a .sha256 beside it, goes
# into out-dir (default: the zip's folder, else the current one), replacing a
# file of that name. That plain name, with no -unsigned or -not-notarised, is
# what says the bundle inside is notarised and stapled; release.sh fills the
# Homebrew cask only for it.
#
# Everything comes from the environment; nothing here is a default or is written
# anywhere. The script refuses to start when any is missing, and names it.
#   CYBER_SIGN_IDENTITY   a Developer ID Application identity, as `security
#                         find-identity -v -p codesigning` prints it, in a
#                         keychain that is unlocked
#   CYBER_NOTARY_KEY      the path of the App Store Connect API key (AuthKey_….p8)
#   CYBER_NOTARY_KEY_ID   that key's id
#   CYBER_NOTARY_ISSUER   the issuer id of the key's team
#
# Order, as docs/designs/app-download.md says: the engine at
# Contents/Helpers/cyber is signed first, then the app, both with the hardened
# runtime and a secure timestamp. Signing again an app that bundle.sh already
# signed with the identity does no harm. Then the bundle is verified, zipped and
# submitted with `notarytool submit --wait`, a result other than Accepted prints
# Apple's log and stops, and the ticket is stapled and checked with
# `stapler validate` and `spctl`, on the folder and again on the zip as it will
# be downloaded. Last, check-bundle.sh runs on that zip, so the app's
# --self-check and the engine's contract are checked on the notarised bundle too
# (an x86_64 zip on Apple silicon runs under Rosetta).
set -eu

die() {
  echo "notarise.sh: $*" >&2
  exit 1
}

usage="usage: app/scripts/notarise.sh <Cyber-….zip | Cyber.app> [out-dir]"
[ $# -ge 1 ] && [ $# -le 2 ] || die "$usage"
[ "$(uname -s)" = Darwin ] || die "notarising needs macOS"

missing=
[ -n "${CYBER_SIGN_IDENTITY:-}" ] || missing="$missing CYBER_SIGN_IDENTITY"
[ -n "${CYBER_NOTARY_KEY:-}" ] || missing="$missing CYBER_NOTARY_KEY"
[ -n "${CYBER_NOTARY_KEY_ID:-}" ] || missing="$missing CYBER_NOTARY_KEY_ID"
[ -n "${CYBER_NOTARY_ISSUER:-}" ] || missing="$missing CYBER_NOTARY_ISSUER"
[ -z "$missing" ] || die "not set:$missing"
[ -f "$CYBER_NOTARY_KEY" ] || die "CYBER_NOTARY_KEY is not a file: $CYBER_NOTARY_KEY"
[ "$CYBER_SIGN_IDENTITY" != - ] || die "CYBER_SIGN_IDENTITY is - (ad hoc); notarising needs a Developer ID Application identity"
for tool in codesign ditto spctl lipo plutil shasum; do
  command -v "$tool" >/dev/null 2>&1 || die "$tool is not on PATH"
done
xcrun --find notarytool >/dev/null 2>&1 || die "xcrun cannot find notarytool (install Xcode 13 or later, or its command line tools)"
xcrun --find stapler >/dev/null 2>&1 || die "xcrun cannot find stapler"

input=$1
[ -e "$input" ] || die "$input does not exist"

work=$(mktemp -d "${TMPDIR:-/tmp}/cyber-notarise.XXXXXX")
trap 'rm -rf "$work"' EXIT
stage=$work/stage
mkdir "$stage"

case $input in
  *.zip)
    ditto -x -k "$input" "$stage"
    [ "$(ls "$stage")" = Cyber.app ] || die "the zip does not hold exactly Cyber.app"
    default_out=$(cd "$(dirname "$input")" && pwd)
    ;;
  *.app)
    [ -d "$input" ] || die "$input is not a folder"
    [ "$(basename "$input")" = Cyber.app ] || die "$input is not named Cyber.app"
    ditto "$input" "$stage/Cyber.app"
    default_out=$(pwd)
    ;;
  *) die "$input is neither a zip nor a .app" ;;
esac
bundle=$stage/Cyber.app
helper=$bundle/Contents/Helpers/cyber
[ -f "$helper" ] && [ -x "$helper" ] || die "$helper is missing or not executable"
[ -x "$bundle/Contents/MacOS/cyber-app" ] || die "the app's executable is missing"

out=${2:-$default_out}
mkdir -p "$out"
out=$(cd "$out" && pwd)

version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$bundle/Contents/Info.plist")
case $version in *[!0-9A-Za-z.+-]* | "") die "version $version is not a plain version" ;; esac
case $(lipo -archs "$bundle/Contents/MacOS/cyber-app") in
  arm64) target=aarch64-apple-darwin ;;
  x86_64) target=x86_64-apple-darwin ;;
  *) die "the app is neither arm64 nor x86_64 alone" ;;
esac
name=Cyber-$version-$target

echo "signing $name with $CYBER_SIGN_IDENTITY"
codesign --force --options runtime --timestamp --sign "$CYBER_SIGN_IDENTITY" "$helper"
codesign --force --options runtime --timestamp --sign "$CYBER_SIGN_IDENTITY" "$bundle"
codesign --verify --strict --deep "$bundle" || die "the signature does not verify"
codesign -dv "$bundle" 2>&1 | grep -q '^Authority=Developer ID Application' ||
  die "the app is not signed by a Developer ID Application certificate; Apple would refuse it"

ditto -c -k --keepParent "$bundle" "$work/submit.zip"
echo "submitting to Apple; this waits for the result"
set +e
xcrun notarytool submit "$work/submit.zip" \
  --key "$CYBER_NOTARY_KEY" --key-id "$CYBER_NOTARY_KEY_ID" --issuer "$CYBER_NOTARY_ISSUER" \
  --wait --output-format json >"$work/result.json"
submit_status=$?
set -e
cat "$work/result.json"
echo
id=$(plutil -extract id raw -o - "$work/result.json" 2>/dev/null || true)
state=$(plutil -extract status raw -o - "$work/result.json" 2>/dev/null || true)
if [ "$state" != Accepted ]; then
  if [ -n "$id" ]; then
    xcrun notarytool log "$id" \
      --key "$CYBER_NOTARY_KEY" --key-id "$CYBER_NOTARY_KEY_ID" --issuer "$CYBER_NOTARY_ISSUER" || true
  fi
  die "Apple did not accept the submission (status: ${state:-none}, notarytool exit $submit_status)"
fi

xcrun stapler staple "$bundle"
xcrun stapler validate "$bundle" || die "the stapled ticket does not validate"
spctl -a -t exec -vv "$bundle" 2>&1 | tee "$work/spctl.txt"
grep -q 'source=Notarized Developer ID' "$work/spctl.txt" || die "spctl does not report Notarized Developer ID"

ditto -c -k --keepParent "$bundle" "$work/$name.zip"
mkdir "$work/again"
ditto -x -k "$work/$name.zip" "$work/again"
xcrun stapler validate "$work/again/Cyber.app" || die "the ticket did not survive the zip"
codesign --verify --strict --deep "$work/again/Cyber.app" || die "the signature did not survive the zip"
"$(dirname "$0")/check-bundle.sh" "$work/$name.zip" || die "the notarised zip fails check-bundle.sh"

mv -f "$work/$name.zip" "$out/$name.zip"
(cd "$out" && shasum -a 256 "$name.zip" >"$name.zip.sha256")
echo "wrote $out/$name.zip (signed, notarised and stapled)"
