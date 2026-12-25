#!/usr/bin/env bash
# Signs update payloads for the app's updater, binding each signature to the
# release version.
#
#   VERSION=X.Y.Z UPDATER_KEY_ID=... TAURI_SIGNING_PRIVATE_KEY_BASE64=... scripts/sign-update.sh <file>...
#
# Writes <file>.sig beside each file. With TAURI_SIGNING_OLD_KEY_BASE64 it also
# writes <file>.old-key.sig, by the one key apps up to 0.15.32 trust. The key is the key file exactly as
# `tauri signer generate` writes it, which is already base64. A key encoded
# once more is decoded here, since a stored secret cannot be read back and
# fixed. The password is empty. Without a key, a dry run (DRY_RUN=true) leaves
# the files unsigned and a release fails.
#
# Installed apps take an update only when its signature is by the key they
# already trust, UPDATER_KEY_ID, so a signature by any other key fails here.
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
: "${UPDATER_KEY_ID:?UPDATER_KEY_ID is required}"

if [ -n "${TAURI_SIGNING_OLD_KEY_BASE64:-}" ]; then
  env -u TAURI_SIGNING_OLD_KEY_BASE64 TAURI_SIGNING_PRIVATE_KEY_BASE64="$TAURI_SIGNING_OLD_KEY_BASE64" \
    UPDATER_KEY_ID="${OLD_UPDATER_KEY_ID:-78A8A7FB6895BF72}" bash "$0" "$@"
  for FILE in "$@"; do mv "$FILE.sig" "$FILE.old-key.sig"; done
fi

is_key_file() {
  local text
  text=$(printf '%s' "$1" | base64 --decode 2>/dev/null) || return 1
  [[ $text == "untrusted comment:"* ]]
}
KEY=$TAURI_SIGNING_PRIVATE_KEY_BASE64
if ! is_key_file "$KEY"; then
  KEY=$(printf '%s' "$KEY" | base64 --decode 2>/dev/null | tr -d '\r\n ') || KEY=
  is_key_file "$KEY" || { echo "::error::TAURI_SIGNING_PRIVATE_KEY_BASE64 is not a tauri signer key file in base64"; exit 1; }
  echo "::add-mask::$KEY"
fi

for FILE in "$@"; do
  [ -f "$FILE" ] || { echo "::error::$FILE does not exist"; exit 1; }
  pnpm dlx "${TAURI_CLI:-@tauri-apps/cli@2.12.4}" signer sign \
    -k "$KEY" -p "" --app-version "$VERSION" "$FILE"
  SIG=$(base64 --decode < "$FILE.sig")
  if ! grep -qx "version:$VERSION" < <(grep '^trusted comment:' <<<"$SIG" | tr '\t' '\n'); then
    echo "::error::$FILE.sig does not bind version $VERSION in its trusted comment"
    exit 1
  fi
  SIGNER=$(sed -n 2p <<<"$SIG" | base64 --decode | od -An -v -tx1 -j2 -N8 \
    | awk '{ for (i = NF; i > 0; i--) printf "%s", toupper($i) }')
  if [ "$SIGNER" != "$UPDATER_KEY_ID" ]; then
    echo "::error::$FILE.sig is signed by key $SIGNER; installed apps trust $UPDATER_KEY_ID"
    exit 1
  fi
  echo "signed $FILE with $SIGNER"
done
