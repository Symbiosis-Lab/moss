#!/usr/bin/env bash
# Build a moss-cli release binary, named exactly like the GitHub release
# asset the npm wrapper and Homebrew formula already expect
# (packages/moss/lib/fetch.js's resolveAsset(), scripts/release-channels.json).
# moss-cli has no window system in its dependency graph at all, so the same
# recipe covers a coding agent's container and a desktop machine alike.
#
# Usage (run from the repo root, after `pnpm install --frozen-lockfile`):
#   scripts/build-cli-release-asset.sh darwin-universal   # needs both Apple rustup targets
#   scripts/build-cli-release-asset.sh linux-x86_64       # static musl, needs cargo-zigbuild + zig
#   scripts/build-cli-release-asset.sh linux-aarch64      # static musl, needs cargo-zigbuild + zig
#   scripts/build-cli-release-asset.sh windows-x86_64     # native build on Windows (Git Bash)
#
# Every platform builds through scripts/build-moss-cli.sh, so the binary
# carries the browser editor's bundle: `moss edit --serve` refuses to start
# in a binary built without it.
#
# darwin-universal builds moss-cli for x86_64-apple-darwin and
# aarch64-apple-darwin in one cargo call and lipo's the two into one universal
# binary — the standard way to ship one macOS binary for both Apple silicon
# and Intel.
# The Linux binaries are static musl, cross-built by cargo-zigbuild from any
# host, so they have no glibc floor and run in any distro or container without
# root. moss-cli has no GUI toolkit in its graph, so nothing needs GTK/WebKit.
#
# Writes the finished, executable binary to the CURRENT directory as
# moss-<platform> and prints its own --version line so the caller's log shows
# what shipped. `--locked` so a release build never silently re-resolves
# Cargo.lock.
#
# `--target-dir` is passed explicitly on every cargo invocation, pointing at
# this repo's own `target/` (derived from this script's own path, not from
# `pwd` or Cargo's config-file search). A caller that checks this repo out as
# a subdirectory of a larger workspace — as the desktop app's release
# workflow does — would otherwise have `cargo build` walk up from `pwd` and
# pick up an ancestor `.cargo/config.toml`'s `build.target-dir` if one is
# ever added there, silently moving where the binary lands and breaking the
# hardcoded `target/<triple>/release-optimized/moss-cli` paths below. An explicit
# `--target-dir` cannot be overridden by an ancestor config.

set -euo pipefail

PLATFORM="${1:-}"
if [ -z "$PLATFORM" ]; then
  echo "usage: $0 <darwin-universal|linux-x86_64|linux-aarch64|windows-x86_64>" >&2
  exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(dirname "$SCRIPT_DIR")"
TARGET_DIR="$REPO_ROOT/target"

case "$PLATFORM" in
  darwin-universal)
    OUT="moss-darwin-universal"
    bash "$SCRIPT_DIR/build-moss-cli.sh" --locked --profile release-optimized \
      --target x86_64-apple-darwin --target aarch64-apple-darwin --target-dir "$TARGET_DIR"
    lipo -create -output "$OUT" \
      "$TARGET_DIR/x86_64-apple-darwin/release-optimized/moss-cli" \
      "$TARGET_DIR/aarch64-apple-darwin/release-optimized/moss-cli"
    lipo -info "$OUT"
    # An export table is half a megabyte per slice that nothing reads.
    for ARCH in x86_64 arm64; do
      LISTED=$(xcrun dyld_info -arch "$ARCH" -exports "$OUT")
      if grep -q '^ *0x' <<<"$LISTED"; then
        echo "$OUT ($ARCH) exports symbols; crates/moss-cli/build.rs should link it with -no_exported_symbols" >&2
        exit 1
      fi
    done
    ;;
  linux-x86_64|linux-aarch64)
    OUT="moss-$PLATFORM"
    TRIPLE="${PLATFORM#linux-}-unknown-linux-musl"
    MOSS_CARGO_BUILD=zigbuild bash "$SCRIPT_DIR/build-moss-cli.sh" --locked --profile release-optimized \
      --target "$TRIPLE" --target-dir "$TARGET_DIR"
    cp "$TARGET_DIR/$TRIPLE/release-optimized/moss-cli" "$OUT"
    if ! file "$OUT" | grep -Eq 'static(-pie)? linked|statically linked'; then
      echo "$OUT is not statically linked: $(file "$OUT")" >&2
      exit 1
    fi
    ;;
  windows-x86_64)
    OUT="moss-windows-x86_64.exe"
    bash "$SCRIPT_DIR/build-moss-cli.sh" --locked --profile release-optimized --target-dir "$TARGET_DIR"
    cp "$TARGET_DIR/release-optimized/moss-cli.exe" "$OUT"
    ;;
  *)
    echo "unknown platform: $PLATFORM (want darwin-universal, linux-x86_64, linux-aarch64 or windows-x86_64)" >&2
    exit 1
    ;;
esac

chmod +x "$OUT"
HOST="$(uname -s | tr '[:upper:]' '[:lower:]')-$(uname -m | sed 's/^arm64$/aarch64/')"
case "$PLATFORM" in
  linux-*) [ "$PLATFORM" = "$HOST" ] || { echo "built $OUT (cross-built on $HOST, not run here)"; exit 0; } ;;
esac
"./$OUT" --version
echo "built $OUT"
