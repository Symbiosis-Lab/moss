#!/bin/sh
# Installs the moss command-line tool for this user, no sudo needed:
#   curl -fsSL https://mosspub.com/install.sh | sh
#
# MOSS_VERSION=0.15.31     install that version instead of the latest
# MOSS_INSTALL_DIR=<dir>   install there instead of ~/.local/bin
# MOSS_NO_MODIFY_PATH=1    never add the folder to a shell profile
#
# Everything runs from main() at the bottom, so a download cut short
# runs nothing.

set -eu

say() { printf 'moss install: %s\n' "$*"; }
die() { printf 'moss install: %s\n' "$*" >&2; exit 1; }

asset_name() {
  case "$(uname -s)" in
    Darwin) echo moss-cli-mac ;;
    Linux)
      case "$(uname -m)" in
        x86_64 | amd64) echo moss-cli-linux-x86_64 ;;
        aarch64 | arm64) echo moss-cli-linux-aarch64 ;;
        *) die "no moss build for Linux $(uname -m); see https://mosspub.com/docs/" ;;
      esac ;;
    *) die "this script is for macOS and Linux; on Windows run: irm https://mosspub.com/install.ps1 | iex" ;;
  esac
}

# The tag is read once, so the binary and its checksum come from the same release.
release_tag() {
  if [ -n "${MOSS_VERSION:-}" ]; then
    echo "v${MOSS_VERSION#v}"
    return
  fi
  url=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$BASE/latest") \
    || die "could not reach $BASE/latest"
  tag=${url##*/}
  case "$tag" in v[0-9]*) echo "$tag" ;; *) die "could not read the latest version from $url" ;; esac
}

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | cut -d' ' -f1
  else die "need sha256sum or shasum to check the download"
  fi
}

profile_files() {
  case "$(basename "${SHELL:-sh}")" in
    zsh) echo "${ZDOTDIR:-$HOME}/.zshrc" ;;
    bash)
      echo "$HOME/.bashrc"
      if [ -f "$HOME/.bash_profile" ]; then echo "$HOME/.bash_profile"; else echo "$HOME/.profile"; fi ;;
    fish) echo "$HOME/.config/fish/conf.d/moss.fish" ;;
    *) echo "$HOME/.profile" ;;
  esac
}

add_to_path() {
  dir=$1
  case ":$PATH:" in *":$dir:"*) return ;; esac
  if [ -n "${MOSS_NO_MODIFY_PATH:-}" ]; then
    say "add $dir to PATH to run moss by name"
    return
  fi
  for f in $(profile_files); do
    case "$f" in
      *.fish) line="fish_add_path $dir # moss" ;;
      *) line="export PATH=\"$dir:\$PATH\" # moss" ;;
    esac
    if [ -f "$f" ] && grep -qF "$line" "$f"; then continue; fi
    mkdir -p "$(dirname "$f")"
    printf '\n%s\n' "$line" >>"$f"
    say "added $dir to PATH in $f"
  done
  say "open a new terminal to run moss by name"
}

main() {
  BASE=${MOSS_DOWNLOAD_BASE:-https://github.com/Symbiosis-Lab/moss/releases}
  command -v curl >/dev/null 2>&1 || die "need curl"
  asset=$(asset_name)
  tag=$(release_tag)
  dir=${MOSS_INSTALL_DIR:-${XDG_BIN_HOME:-$HOME/.local/bin}}
  bin="$dir/moss"

  if [ -x "$bin" ] && [ "$("$bin" --version 2>/dev/null || true)" = "moss ${tag#v}" ]; then
    say "moss ${tag#v} is already installed at $bin"
  else
    mkdir -p "$dir"
    tmp="$dir/.moss-download.$$"
    trap 'rm -f "$tmp" "$tmp.sums"' EXIT
    say "downloading $asset ${tag}"
    curl -fsSL -o "$tmp" "$BASE/download/$tag/$asset" || die "could not download $BASE/download/$tag/$asset"
    curl -fsSL -o "$tmp.sums" "$BASE/download/$tag/SHA256SUMS" || die "could not download SHA256SUMS for $tag"
    want=$(awk -v a="$asset" '$2 == a || $2 == "*" a { print $1 }' "$tmp.sums")
    [ -n "$want" ] || die "SHA256SUMS for $tag has no line for $asset"
    got=$(sha256_of "$tmp")
    [ "$got" = "$want" ] || die "checksum mismatch for $asset: expected $want, got $got; nothing installed"
    chmod +x "$tmp"
    mv -f "$tmp" "$bin"
    "$bin" --version >/dev/null || die "$bin was installed but does not run on this system"
    say "installed moss ${tag#v} at $bin"
  fi

  add_to_path "$dir"
  found=$(command -v moss 2>/dev/null || true)
  if [ -n "$found" ] && [ "$found" != "$bin" ] && ! "$found" guide --list >/dev/null 2>&1; then
    say "another program called moss comes first on PATH ($found); run this one as $bin"
  fi
  say "run: $bin guide"
}

main "$@"
