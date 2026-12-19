#!/usr/bin/env bash
# Build the ISO that sets the Windows test VM up by itself, from UTM's guest tools.
#   scripts/windows-vm/make-guest-iso.sh <utm-guest-tools.iso> <public key file> [out.iso]
# The VM's password is new each time. It is kept beside the ISO, for the sign-in screen only:
# SSH takes the key and nothing else.
set -euo pipefail
umask 077

TOOLS=${1:?usage: make-guest-iso.sh <utm-guest-tools.iso> <public key file> [out.iso]}
KEY=${2:?usage: make-guest-iso.sh <utm-guest-tools.iso> <public key file> [out.iso]}
OUT=${3:-$HOME/VMs/iso/moss-guest-tools.iso}
HERE=$(cd "$(dirname "$0")" && pwd)
[[ ! -e $OUT ]] || { echo "$OUT exists; move it away first" >&2; exit 1; }
ssh-keygen -l -f "$KEY" >/dev/null
[[ $(head -c 10 "$KEY") != "-----BEGIN" ]] || { echo "$KEY is a private key" >&2; exit 1; }

work=$(mktemp -d)
trap 'hdiutil detach -quiet "$work/tools" 2>/dev/null || true; rm -rf "$work"' EXIT
mkdir "$work/tools" "$work/iso"
hdiutil attach -quiet -readonly -nobrowse -mountpoint "$work/tools" "$TOOLS"
cp -R "$work/tools/." "$work/iso/"
chmod -R u+w "$work/iso"

# Windows asks for three kinds of character; the fixed tail has them.
password="$(openssl rand -hex 12)-Aa1"
sed "s/@PASSWORD@/$password/" "$HERE/Autounattend.xml" > "$work/Autounattend.xml"
cp -f "$work/Autounattend.xml" "$HERE/setup-ssh.ps1" "$work/iso/"
cp "$KEY" "$work/iso/authorized_keys"

mkdir -p "$(dirname "$OUT")"
hdiutil makehybrid -quiet -iso -joliet -udf -default-volume-name UTMGT -o "$OUT" "$work/iso"
echo "$password" > "${OUT%.iso}.password"
echo "$OUT (password: ${OUT%.iso}.password)"
