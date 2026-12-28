#!/usr/bin/env bash
# A glob must identify the same single file at signing and collection.
if [[ $# != 1 || ! -f $1 || -L $1 || $1 == *$'\n'* || $1 == *$'\r'* ]]; then
  echo "::error::Expected exactly one regular release file, got: $*" >&2
  exit 1
fi
printf '%s\n' "$1"
