#!/bin/sh
# Installs cyber from the latest GitHub release:
#
#   curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | sh
#
# It picks the binary for this machine, checks its sha256, and copies it to
# the install folder (default ~/.local/bin) by one rename. No sudo. It then
# records the binary's path and checksum in the home's install.json, which
# cyber doctor compares the binary against, and the path in the home's
# bin-path, which the plugins run (both files are 0600). The home is the one
# cyber finds: $CYBER_HOME, else ~/.cyber.
#
#   CYBER_VERSION       a version to install instead of the latest
#   CYBER_INSTALL_DIR   where the binary goes. Without it the script installs
#                           into the folder install.json records, while the file
#                           there is still the one it wrote, else ~/.local/bin
#   CYBER_BASE_URL      a folder holding the release files, such as
#                           file:///path/to/dist (then give CYBER_VERSION)
#   CYBER_INSTALL_OS, CYBER_INSTALL_ARCH
#                           stand in for uname -s and uname -m, for testing
#
# --app also installs Cyber.app on macOS, by running the new binary's
# `cyber app install` (with --version when CYBER_VERSION is set, and
# CYBER_BASE_URL passed through), reading answers from /dev/tty when it can be
# opened. A refused or failed app step is reported and the script still exits
# 0, because the CLI is installed. On Linux, --app installs the CLI only.

set -eu

app=no
for arg in "$@"; do
  case $arg in
    --app) app=yes ;;
    *) printf 'install.sh: unknown option %s (the only one is --app, which also installs Cyber.app on macOS)\n' "$arg" >&2; exit 2 ;;
  esac
done

repo=https://github.com/VanitasCaesar1/cyber

say() {
  printf '%s\n' "$*"
}

die() {
  printf 'install.sh: %s\n' "$*" >&2
  exit 1
}

unsupported() {
  die "there is no prebuilt cyber for $1 $2. With Rust installed, build it:
  cargo install --locked --git $repo cyber"
}

os=${CYBER_INSTALL_OS:-$(uname -s)}
arch=${CYBER_INSTALL_ARCH:-$(uname -m)}
case $os in
  Darwin)
    case $arch in
      arm64 | aarch64) target=aarch64-apple-darwin ;;
      x86_64)
        # An x86_64 shell under Rosetta on Apple silicon still gets the native binary.
        if [ -z "${CYBER_INSTALL_ARCH:-}" ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null || true)" = 1 ]; then
          target=aarch64-apple-darwin
        else
          target=x86_64-apple-darwin
        fi
        ;;
      *) unsupported "$os" "$arch" ;;
    esac
    ;;
  Linux)
    case $arch in
      x86_64 | amd64) target=x86_64-unknown-linux-musl ;;
      aarch64 | arm64) target=aarch64-unknown-linux-musl ;;
      *) unsupported "$os" "$arch" ;;
    esac
    ;;
  *) unsupported "$os" "$arch" ;;
esac

# fetch <url> <file>
fetch() {
  case $1 in
    file://*) cp "${1#file://}" "$2" ;;
    *)
      if command -v curl >/dev/null 2>&1; then
        curl -fsSL "$1" -o "$2"
      elif command -v wget >/dev/null 2>&1; then
        wget -q -O "$2" "$1"
      else
        die "needs curl or wget to download $1"
      fi
      ;;
  esac
}

# The latest release's version, from the tag GitHub redirects to.
latest() {
  if command -v curl >/dev/null 2>&1; then
    url=$(curl -fsLI -o /dev/null -w '%{url_effective}' "$repo/releases/latest") || return 1
  elif command -v wget >/dev/null 2>&1; then
    url=$(wget -S --spider "$repo/releases/latest" 2>&1 | sed -n 's/^ *[Ll]ocation: *//p' | tail -n 1) || return 1
  else
    die "needs curl or wget"
  fi
  case $url in
    */releases/tag/*) ;;
    *) return 1 ;;
  esac
  tag=${url##*/releases/tag/}
  tag=$(printf '%s' "$tag" | tr -d '\r')
  printf '%s\n' "${tag#v}"
}

# sum <file>: its sha256, lowercase hex.
sum() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d ' ' -f 1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  else
    die "needs sha256sum or shasum to check the download"
  fi
}

version=${CYBER_VERSION:-}
base_url=${CYBER_BASE_URL:-}
if [ -z "$version" ]; then
  [ -z "$base_url" ] || die "CYBER_BASE_URL needs CYBER_VERSION too"
  version=$(latest) || die "found no release at $repo/releases"
fi
major=${version%%.*}
case $major in
  '' | *[!0-9]*) die "cannot read the version $version" ;;
esac

# The home, by the rule every part of cyber uses: CYBER_HOME, else ~/.cyber.
if [ -n "${CYBER_HOME:-}" ]; then
  home=$CYBER_HOME
else
  home=$HOME/.cyber
fi

# json_field <file> <key>: the string the file's `"<key>": "…"` line holds,
# for install.json, which this script writes one key to a line.
json_field() {
  sed -n "s/^ *\"$2\": *\"\\(.*\\)\",\\{0,1\\}\$/\\1/p" "$1" 2>/dev/null | head -n 1 | sed 's/\\"/"/g; s/\\\\/\\/g'
}

# The folder to install into: the one named, else the folder install.json
# records while the file there still has the recorded sha256 (so it is still
# the file this script wrote: install.json is written by nothing else), else
# ~/.local/bin. A folder found through bin-path is never adopted: bin-path
# holds whichever cyber the hooks run, which can be Homebrew's or Cargo's.
dir=${CYBER_INSTALL_DIR:-}
given=yes
if [ -z "$dir" ]; then
  given=no
  dir=$HOME/.local/bin
  recorded=$(json_field "$home/install.json" binary)
  recorded_sum=$(json_field "$home/install.json" sha256)
  case $recorded in
    /*/cyber)
      if [ -f "$recorded" ] && [ -n "$recorded_sum" ] && [ "$(sum "$recorded")" = "$recorded_sum" ]; then
        dir=${recorded%/cyber}
      fi
      ;;
  esac
fi

# channel_of <path>: `brew` or `cargo` when the path, or a link it goes
# through, is in a Homebrew prefix or Cellar or in Cargo's bin folder.
channel_of() {
  p=$1
  hops=0
  while :; do
    case $p in
      */Cellar/* | /opt/homebrew/* | /home/linuxbrew/* | */.linuxbrew/*) echo brew; return 0 ;;
      "${CARGO_HOME:-$HOME/.cargo}"/bin/*) echo cargo; return 0 ;;
    esac
    [ -L "$p" ] || return 0
    t=$(readlink "$p") || return 0
    case $t in
      /*) p=$t ;;
      *) p=$(dirname "$p")/$t ;;
    esac
    hops=$((hops + 1))
    [ "$hops" -lt 10 ] || return 0
  done
}

# When the hooks run a Homebrew or Cargo cyber, a second copy in another
# folder would leave two installs. Stop before writing anything, unless a
# folder was named.
if [ "$given" = no ] && [ -f "$home/bin-path" ]; then
  bp=$(head -n 1 "$home/bin-path" | tr -d '\r')
  case $(channel_of "$bp") in
    brew)
      move="brew upgrade cyber"
      die "the hooks run a Homebrew cyber ($bp), so this script would leave two installs. Nothing was changed.
Upgrade it the way it came:
  $move
To move to this script's install on purpose, set CYBER_INSTALL_DIR to a folder, run this script again, then run
  cyber hooks install --all
from the new binary."
      ;;
    cargo)
      tag=
      if [ -n "${CYBER_VERSION:-}" ]; then tag=" --tag v$version"; fi
      die "the hooks run a Cargo cyber ($bp), so this script would leave two installs. Nothing was changed.
Upgrade it the way it came:
  cargo install --locked --git $repo$tag cyber
To move to this script's install on purpose, set CYBER_INSTALL_DIR to a folder, run this script again, then run
  cyber hooks install --all
from the new binary."
      ;;
  esac
fi

base=${base_url:-$repo/releases/download/v$version}
base=${base%/}
asset=cyber-$version-$target.tar.gz

tmp=$(mktemp -d "${TMPDIR:-/tmp}/cyber-install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT INT TERM

say "Downloading cyber $version for $target"
fetch "$base/$asset" "$tmp/$asset" || die "could not download $base/$asset"
fetch "$base/$asset.sha256" "$tmp/$asset.sha256" || die "could not download $base/$asset.sha256"

want=$(cut -d ' ' -f 1 "$tmp/$asset.sha256")
have=$(sum "$tmp/$asset")
[ -n "$want" ] && [ "$want" = "$have" ] || die "the checksum of $asset does not match (expected $want, got $have); nothing was installed"
say "Checked $asset against its published sha256"

(cd "$tmp" && tar -xzf "$asset")
bin=$tmp/cyber-$version-$target/cyber
[ -f "$bin" ] || die "$asset holds no cyber binary"

mkdir -p "$dir"

cp "$bin" "$dir/.cyber.new.$$"
chmod 755 "$dir/.cyber.new.$$"
mv -f "$dir/.cyber.new.$$" "$dir/cyber"
say "Installed cyber $version to $dir/cyber"

# What doctor checks the binary against, and the path the plugins run.
case $dir in
  /*) bin=$dir/cyber ;;
  *) bin=$(pwd)/$dir/cyber ;;
esac
binsum=$(sum "$bin")
json_string() {
  printf '"%s"' "$(printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g')"
}
(
  umask 077
  mkdir -p "$home"
  chmod 700 "$home"
  {
    printf '{\n'
    printf '  "version": %s,\n' "$(json_string "$version")"
    printf '  "target": %s,\n' "$(json_string "$target")"
    printf '  "binary": %s,\n' "$(json_string "$bin")"
    printf '  "sha256": %s,\n' "$(json_string "$binsum")"
    printf '  "asset": %s,\n' "$(json_string "$asset")"
    printf '  "asset_sha256": %s\n' "$(json_string "$have")"
    printf '}\n'
  } > "$home/.install.json.$$"
  mv -f "$home/.install.json.$$" "$home/install.json"
  printf '%s\n' "$bin" > "$home/.bin-path.$$"
  mv -f "$home/.bin-path.$$" "$home/bin-path"
) || die "installed $bin, but could not write $home/install.json and $home/bin-path"
say "Recorded its sha256 in $home/install.json"

# A launchd job holds on to the binary it was loaded with: once the file
# is replaced, macOS can refuse to start it (launchctl print says `job
# state = spawn failed`, `last exit reason = OS_REASON_CODESIGNING`) and
# the night pass stops. Reload each cyber job that runs this binary.
if [ "$os" = Darwin ]; then
  for plist in "$HOME"/Library/LaunchAgents/dev.cyber.*.plist; do
    [ -f "$plist" ] || continue
    program=$(plutil -extract ProgramArguments.0 raw -o - "$plist" 2>/dev/null) || continue
    [ "$program" = "$bin" ] || continue
    label=$(basename "$plist" .plist)
    uid=$(id -u)
    launchctl bootout "gui/$uid/$label" >/dev/null 2>&1 || true
    if launchctl bootstrap "gui/$uid" "$plist" >/dev/null 2>&1; then
      say "Reloaded $label, so launchd runs the new binary"
    else
      say "Reload $label, so launchd runs the new binary:"
      say "  launchctl bootout gui/\$(id -u)/$label; launchctl bootstrap gui/\$(id -u) $plist"
    fi
  done
fi

if [ "$app" = yes ]; then
  say ""
  if [ "$os" = Darwin ]; then
    set -- app install
    [ -z "${CYBER_VERSION:-}" ] || set -- "$@" --version "$version"
    if (exec </dev/tty) 2>/dev/null; then
      app_ok=yes; "$dir/cyber" "$@" </dev/tty || app_ok=no
    else
      app_ok=yes; "$dir/cyber" "$@" || app_ok=no
    fi
    [ "$app_ok" = yes ] || say "install.sh: the CLI is installed; the app was not (see above). Run cyber app install to try again."
  else
    say "install.sh: Cyber.app is for macOS; installed the CLI only."
  fi
fi

next=cyber
case ":$PATH:" in
  *":$dir:"*) ;;
  *)
    next=$dir/cyber
    say ""
    say "$dir is not on your PATH. To add it, run:"
    case ${SHELL:-} in
      */zsh) say "  echo 'export PATH=\"$dir:\$PATH\"' >> ~/.zshrc && exec zsh" ;;
      */bash) say "  echo 'export PATH=\"$dir:\$PATH\"' >> ~/.bashrc && exec bash" ;;
      */fish) say "  fish_add_path $dir" ;;
      *) say "  export PATH=\"$dir:\$PATH\"   (and add that line to your shell's startup file)" ;;
    esac
    ;;
esac

say ""
say "Next, run:"
say "  $next"
