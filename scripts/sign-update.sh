#!/usr/bin/env bash
# Signs update payloads for the app's updater, binding each signature to the
# release version.
#
#   VERSION=X.Y.Z TAURI_SIGNING_PRIVATE_KEY_BASE64=... scripts/sign-update.sh <file>...
#
# Writes <file>.sig beside each file. The key is the key file exactly as
# `tauri signer generate` writes it, which is already base64; encoding it again
# fails with "Missing encoded key in secret key". The password is empty. Without
# a key, a dry run (DRY_RUN=true) leaves the files unsigned and a release fails.
#
# The app sets requireSignedVersion, so it refuses a signature whose trusted
# comment does not carry `version:<VERSION>`: a signature without it would
# leave every installed copy unable to update. That is checked here, before
# anything is published.
set -euo pipefail

: "${VERSION:?VERSION is required}"
if [ -z "${TAURI_SIGNING_PRIVATE_KEY_BASE64:-}" ]; then
  if [ "${DRY_RUN:-}" = true ]; then
    echo "unsigned dry run: no updater signatures"
    exit 0
  fi
  echo "::error::TAURI_SIGNING_PRIVATE_KEY_BASE64 is not set: a release cannot ship without updater signatures"
  exit 1
fi

for FILE in "$@"; do
  [ -f "$FILE" ] || { echo "::error::$FILE does not exist"; exit 1; }
  pnpm dlx "${TAURI_CLI:-@tauri-apps/cli@2.12.4}" signer sign \
    -k "$TAURI_SIGNING_PRIVATE_KEY_BASE64" -p "" --app-version "$VERSION" "$FILE"
  if ! base64 --decode < "$FILE.sig" | grep '^trusted comment:' | tr '\t' '\n' | grep -qx "version:$VERSION"; then
    echo "::error::$FILE.sig does not bind version $VERSION in its trusted comment"
    exit 1
  fi
  echo "signed $FILE"
done
