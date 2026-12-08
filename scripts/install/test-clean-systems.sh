#!/usr/bin/env bash
# Runs install.sh in stock Linux images as a non-root user, against a release
# folder on this machine, then runs the installed moss: twice, so the second
# run must find it installed.
#
#   scripts/install/test-clean-systems.sh <release-dir> <version> [image ...]
#
# <release-dir> holds download/v<version>/{moss-cli-linux-<arch>,SHA256SUMS}.
# Images default to ubuntu:22.04, debian:12 and alpine:3; they run at the
# host's architecture. curl is added as root first, since these images ship
# without it and the one-line install assumes it.

set -euo pipefail

RELEASE=$(cd "$1" && pwd)
VERSION=$2
shift 2
IMAGES=("$@")
[ ${#IMAGES[@]} -gt 0 ] || IMAGES=(ubuntu:22.04 debian:12 alpine:3)
SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)

for image in "${IMAGES[@]}"; do
  echo "== $image"
  docker run --rm -v "$RELEASE:/release:ro" -v "$SCRIPT_DIR/../../site/install.sh:/install.sh:ro" "$image" sh -c '
    set -e
    if command -v apt-get >/dev/null; then apt-get update -qq >/dev/null && apt-get install -y -qq curl ca-certificates >/dev/null
    else apk add -q curl; fi
    adduser --disabled-password --gecos "" agent >/dev/null 2>&1 || adduser -D agent
    su agent -c "
      set -e
      cd \$HOME
      export SHELL=/bin/bash MOSS_DOWNLOAD_BASE=file:///release MOSS_VERSION='"$VERSION"'
      grep PRETTY_NAME /etc/os-release; uname -m; id
      sh /install.sh
      sh /install.sh
      ~/.local/bin/moss --version
      ~/.local/bin/moss guide --list | head -3
      mkdir site && printf \"# Hello\n\nFirst page.\n\" > site/index.md
      ~/.local/bin/moss build site --no-plugins --json | tail -c 300; echo
      grep -c \"# moss\" ~/.bashrc
    "
  '
done
