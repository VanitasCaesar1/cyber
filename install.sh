#!/bin/sh
# Installs hippo from the latest GitHub release:
#
#   curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/hippo/main/install.sh | sh
#
# It picks the binary for this machine, checks its sha256, and copies it to
# the install folder (default ~/.local/bin) by one rename. No sudo. Then it
# makes `cyber`, a link to that hippo, beside it, by another rename. It then
# records the binary's path and checksum in the home's install.json, which
# hippo doctor compares the binary against, and the path in the home's
# bin-path, which the plugins run (both files are 0600). The home is the one
# hippo finds: $CYBER_HOME, else $HIPPO_HOME, else ~/.hippo when it is set up
# (it holds config.toml or guard/machine.toml), else ~/.cyber.
#
#   CYBER_VERSION       a version to install instead of the latest (0.9.0)
#   CYBER_INSTALL_DIR   where the binary goes. Without it the script installs
#                           into the folder install.json records, while the file
#                           there is still the one it wrote, else ~/.local/bin
#   CYBER_BASE_URL      a folder holding the release files, such as
#                           file:///path/to/dist (then give CYBER_VERSION)
#   CYBER_INSTALL_OS, CYBER_INSTALL_ARCH
#                           stand in for uname -s and uname -m, for testing
#
# Each has a HIPPO_* form (HIPPO_VERSION, HIPPO_INSTALL_DIR, ...), read when the
# CYBER_* one is not set.
#
# A version before 1.0 is a downgrade. The script then makes ~/.hippo a link to
# a ~/.cyber home (and stops, changing nothing, when something is already at
# ~/.hippo), removes the cyber link, and only then replaces hippo, so `cyber`
# never points at an older hippo. Use this script from the main branch for that,
# never an old release's own.
#
# --app, which installed Hippo.app, is still accepted and does nothing:
# that app is retired, and a new one comes with hippo 1.1.

set -eu

app=no
for arg in "$@"; do
  case $arg in
    --app) app=yes ;;
    *) printf 'install.sh: unknown option %s (the only one is --app, now retired)\n' "$arg" >&2; exit 2 ;;
  esac
done

repo=https://github.com/VanitasCaesar1/hippo

say() {
  printf '%s\n' "$*"
}

die() {
  printf 'install.sh: %s\n' "$*" >&2
  exit 1
}

unsupported() {
  die "there is no prebuilt hippo for $1 $2. With Rust installed, build it:
  cargo install --locked --git $repo hippo"
}

os=${CYBER_INSTALL_OS:-${HIPPO_INSTALL_OS:-$(uname -s)}}
arch=${CYBER_INSTALL_ARCH:-${HIPPO_INSTALL_ARCH:-$(uname -m)}}
case $os in
  Darwin)
    case $arch in
      arm64 | aarch64) target=aarch64-apple-darwin ;;
      x86_64)
        # An x86_64 shell under Rosetta on Apple silicon still gets the native binary.
        if [ -z "${CYBER_INSTALL_ARCH:-${HIPPO_INSTALL_ARCH:-}}" ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null || true)" = 1 ]; then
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

version=${CYBER_VERSION:-${HIPPO_VERSION:-}}
base_url=${CYBER_BASE_URL:-${HIPPO_BASE_URL:-}}
if [ -z "$version" ]; then
  [ -z "$base_url" ] || die "CYBER_BASE_URL needs CYBER_VERSION too"
  version=$(latest) || die "found no release at $repo/releases"
fi
major=${version%%.*}
case $major in
  '' | *[!0-9]*) die "cannot read the version $version" ;;
esac
# A version before 1.0 is a way back: 1.0's `cyber` must not outlive it.
pre1=no
[ "$major" -ge 1 ] || pre1=yes

# The home, by the rule every part of hippo uses: CYBER_HOME, else HIPPO_HOME,
# else ~/.hippo when it is set up, else ~/.cyber.
if [ -n "${CYBER_HOME:-}" ]; then
  home=$CYBER_HOME
  rule=cyber-home
elif [ -n "${HIPPO_HOME:-}" ]; then
  home=$HIPPO_HOME
  rule=hippo-home
elif [ -f "$HOME/.hippo/config.toml" ] || [ -f "$HOME/.hippo/guard/machine.toml" ]; then
  home=$HOME/.hippo
  rule=set-up-hippo
else
  home=$HOME/.cyber
  rule=new-install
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
# holds whichever hippo the hooks run, which can be Homebrew's or Cargo's.
dir=${CYBER_INSTALL_DIR:-${HIPPO_INSTALL_DIR:-}}
given=yes
if [ -z "$dir" ]; then
  given=no
  dir=$HOME/.local/bin
  recorded=$(json_field "$home/install.json" binary)
  recorded_sum=$(json_field "$home/install.json" sha256)
  case $recorded in
    /*/hippo)
      if [ -f "$recorded" ] && [ -n "$recorded_sum" ] && [ "$(sum "$recorded")" = "$recorded_sum" ]; then
        dir=${recorded%/hippo}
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

# When the hooks run a Homebrew or Cargo hippo, a second copy in another
# folder would leave two installs, 1.0's `cyber` in one and older hooks
# naming the other. Stop before writing anything, unless a folder was named.
if [ "$given" = no ] && [ -f "$home/bin-path" ]; then
  bp=$(head -n 1 "$home/bin-path" | tr -d '\r')
  case $(channel_of "$bp") in
    brew)
      if [ "$pre1" = yes ]; then
        move="put the hippo.rb of $version back in your tap, then run: brew reinstall hippo"
      else
        move="brew upgrade hippo"
      fi
      die "the hooks run a Homebrew hippo ($bp), so this script would leave two installs. Nothing was changed.
Upgrade it the way it came:
  $move
To move to this script's install on purpose, set CYBER_INSTALL_DIR to a folder, run this script again, then run
  hippo hooks install --all
from the new binary."
      ;;
    cargo)
      tag=
      if [ -n "${CYBER_VERSION:-${HIPPO_VERSION:-}}" ]; then tag=" --tag v$version"; fi
      die "the hooks run a Cargo hippo ($bp), so this script would leave two installs. Nothing was changed.
Upgrade it the way it came:
  cargo install --locked --git $repo$tag hippo
To move to this script's install on purpose, set CYBER_INSTALL_DIR to a folder, run this script again, then run
  hippo hooks install --all
from the new binary."
      ;;
  esac
fi

# A way back from a new install (home ~/.cyber) needs ~/.hippo to lead to it,
# since 0.9.0 reads only HIPPO_HOME, else ~/.hippo. Look before changing
# anything: stop when something else is at ~/.hippo.
link_home=no
if [ "$pre1" = yes ] && [ "$rule" = new-install ]; then
  if [ -L "$HOME/.hippo" ]; then
    case $(readlink "$HOME/.hippo") in
      .cyber | "$HOME/.cyber") ;;
      *) link_home=blocked ;;
    esac
  elif [ -e "$HOME/.hippo" ]; then
    link_home=blocked
  else
    link_home=yes
  fi
  if [ "$link_home" = blocked ]; then
    die "$HOME/.hippo already exists; look at it before rolling back. Nothing was changed.
Often it holds only what a stale 0.9.0 guard check wrote. To keep it aside and run this again:
  mv ~/.hippo ~/.hippo.aside"
  fi
fi

base=${base_url:-$repo/releases/download/v$version}
base=${base%/}
asset=hippo-$version-$target.tar.gz

tmp=$(mktemp -d "${TMPDIR:-/tmp}/hippo-install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT INT TERM

say "Downloading hippo $version for $target"
fetch "$base/$asset" "$tmp/$asset" || die "could not download $base/$asset"
fetch "$base/$asset.sha256" "$tmp/$asset.sha256" || die "could not download $base/$asset.sha256"

want=$(cut -d ' ' -f 1 "$tmp/$asset.sha256")
have=$(sum "$tmp/$asset")
[ -n "$want" ] && [ "$want" = "$have" ] || die "the checksum of $asset does not match (expected $want, got $have); nothing was installed"
say "Checked $asset against its published sha256"

(cd "$tmp" && tar -xzf "$asset")
bin=$tmp/hippo-$version-$target/hippo
[ -f "$bin" ] || die "$asset holds no hippo binary"

mkdir -p "$dir"

# Going back: the home link first, then no `cyber`, then the binary, so
# `cyber` never points at an older hippo and 0.9.0 finds its home.
if [ "$pre1" = yes ]; then
  if [ "$link_home" = yes ]; then
    (umask 077 && mkdir -p "$home")
    ln -s .cyber "$HOME/.hippo" || die "could not link $HOME/.hippo to $home; nothing else was changed"
    say "Linked $HOME/.hippo to $home, where hippo $version looks for its home"
  fi
  if [ -L "$dir/cyber" ]; then
    case $(readlink "$dir/cyber") in
      hippo | ./hippo | "$dir/hippo")
        rm -f "$dir/cyber" || die "could not remove $dir/cyber; hippo was not replaced"
        say "Removed the cyber link in $dir"
        ;;
      *) say "Left $dir/cyber alone: it is not a link to hippo" ;;
    esac
  elif [ -e "$dir/cyber" ]; then
    say "Left $dir/cyber alone: it is not a link to hippo"
  fi
fi

cp "$bin" "$dir/.hippo.new.$$"
chmod 755 "$dir/.hippo.new.$$"
mv -f "$dir/.hippo.new.$$" "$dir/hippo"
say "Installed hippo $version to $dir/hippo"

# From 1.0 on, `cyber` is a link to this hippo, made after it, by one rename.
# One that is not a link to hippo is somebody else's file: it is left alone.
if [ "$pre1" = no ]; then
  make_link=yes
  if [ -L "$dir/cyber" ]; then
    case $(readlink "$dir/cyber") in
      hippo) make_link=have ;;
      ./hippo | "$dir/hippo") ;;
      *) make_link=no ;;
    esac
  elif [ -e "$dir/cyber" ]; then
    make_link=no
  fi
  case $make_link in
    yes)
      if ln -s hippo "$dir/.cyber.new.$$" && mv -f "$dir/.cyber.new.$$" "$dir/cyber"; then :; else
        rm -f "$dir/.cyber.new.$$"
        die "installed $dir/hippo, but could not make the cyber link beside it"
      fi
      say "Linked $dir/cyber to hippo"
      ;;
    have) say "$dir/cyber already links to hippo" ;;
    no) say "Left $dir/cyber alone: it is not a link to hippo. Make the link yourself once you have looked: ln -sf hippo $dir/cyber" ;;
  esac
fi

# What doctor checks the binary against, and the path the plugins run.
case $dir in
  /*) bin=$dir/hippo ;;
  *) bin=$(pwd)/$dir/hippo ;;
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

# 0.9.0 reads only HIPPO_HOME. A home named by CYBER_HOME needs it set to the
# same folder, wherever CYBER_HOME is set: that is the person's shell, not ours.
if [ "$pre1" = yes ] && [ "$rule" = cyber-home ] && [ "${HIPPO_HOME:-}" != "$home" ]; then
  say ""
  say "hippo $version reads HIPPO_HOME, not CYBER_HOME. Set HIPPO_HOME=$home wherever CYBER_HOME is set (your shell profile, and any agent started with it)."
fi

# A launchd job holds on to the binary it was loaded with: once the file
# is replaced, macOS can refuse to start it (launchctl print says `job
# state = spawn failed`, `last exit reason = OS_REASON_CODESIGNING`) and
# the night pass stops. Reload each hippo job that runs this binary.
if [ "$os" = Darwin ]; then
  for plist in "$HOME"/Library/LaunchAgents/dev.hippo.*.plist; do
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
  say "Hippo.app is retired, so --app installs nothing more; a new desktop app comes with hippo 1.1."
fi

next=hippo
case ":$PATH:" in
  *":$dir:"*) ;;
  *)
    next=$dir/hippo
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
