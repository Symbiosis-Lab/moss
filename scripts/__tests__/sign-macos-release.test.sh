#!/usr/bin/env bash
# Fake only external tools. Each failed signer corrupts the staged binary.
set -euo pipefail
script="$PWD/scripts/sign-macos-release.sh"
one="$PWD/scripts/one-release-file.sh"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir"
export RUNNER_TEMP=$PWD APP=. APPLE_SIGNING_IDENTITY=test CODE_SIGNING_ENABLED=true
export PATH="$PWD:/usr/bin:/bin"
cat > tool <<'STUB'
#!/usr/bin/env bash
set -eu
case "$(basename "$0")" in
  sleep) echo "wait-$1" >> events; exit ;;
  ditto) cp -R "$1" "$2"; exit ;;
  lipo) [[ $2 != *.dmg ]] || exit 9; echo arm64 x86_64; exit ;;
  tauri)
    if [[ $1 == build ]]; then
      [[ " $* " == *" --no-bundle "* && " $* " == *" --profile release-optimized "* ]] || exit 9
      echo compile >> events
      mkdir -p target/universal-apple-darwin/release-optimized
      echo pristine > target/universal-apple-darwin/release-optimized/moss
      exit
    fi
    [[ $1 == bundle ]] || exit 9
    if [[ $CODE_SIGNING_ENABLED == false ]]; then
      [[ " $* " == *" --no-sign "* ]] || exit 9
    else
      [[ " $* " != *" --no-sign "* ]] || exit 9
    fi
    if [[ -n ${MOSS_MAC_PACK_DIR:-} ]]; then
      [[ $4 == --config && $(jq -r --arg dir "$MOSS_MAC_PACK_DIR" '.bundle.resources[$dir]' <<< "$5") == packs/ ]] || exit 9
    fi
    binary="$CARGO_TARGET_DIR/universal-apple-darwin/release/moss"
    mkdir -p "$(dirname "$binary")/bundle/macos/moss.app"
    ;;
  codesign)
    case "$1" in
      --verify) echo verify >> events; [[ $FAIL != invalid ]]; exit ;;
      --display)
        if [[ $3 == *.dmg ]]; then
          echo image >> events
          if [[ $FAIL == local ]]; then echo 'Signed Time=now'; else echo 'Timestamp=now'; fi
          exit
        fi
        echo "$4" >> events
        if [[ $FAIL == local && $4 == x86_64 ]]; then echo 'Signed Time=now'; else echo 'Timestamp=now'; fi
        exit ;;
    esac
    [[ " $* " == *" --timestamp "* ]] || exit 9
    binary="${!#}"
    if [[ $binary == *.dmg ]]; then
      [[ " $* " == *" --identifier host.moss.publisher.dmg "* && " $* " != *" --entitlements "* ]] || exit 9
    fi
    ;;
esac
grep -qx pristine "$binary"
echo sign >> events
echo changed > "$binary"
case "$FAIL" in
  identity) echo "no identity found" >&2; exit 7 ;;
  once) if [[ $(grep -c sign events) -gt 1 ]]; then exit 0; fi ;;
  persistent) ;;
  *) exit 0 ;;
esac
echo "$binary: A timestamp was expected but was not found." >&2
exit 8
STUB
chmod +x tool
for name in sleep ditto lipo tauri codesign; do ln -s tool "$name"; done

check() {
  local status=0
  : > events
  local input=cli
  if [[ $2 == dmg ]]; then input=moss.dmg; fi
  echo pristine > "$input"
  FAIL=$1 bash "$script" "$2" "$input" > log 2>&1 || status=$?
  if [[ $2 == dmg ]]; then
    if [[ $3 == 0 ]]; then grep -qx changed "$input"; else grep -qx pristine "$input"; fi
  fi
  if [[ $status != "$3" || $(paste -sd ' ' events) != "$4" ]]; then
    echo "$1 $2 failed with $status"
    cat log events
    exit 1
  fi
}
check once bundle 0 'compile sign wait-30 sign verify arm64 x86_64'
check once sign 0 'sign wait-30 sign verify arm64 x86_64'
check persistent bundle 8 'compile sign wait-30 sign wait-120 sign'
check identity bundle 7 'compile sign'
check invalid bundle 1 'compile sign verify'
check local bundle 1 'compile sign verify arm64 x86_64'
CODE_SIGNING_ENABLED=false check none bundle 0 'compile sign'
MOSS_MAC_PACK_DIR="$PWD/pack files" check none bundle 0 'compile sign verify arm64 x86_64'
check once dmg 0 'sign wait-30 sign verify image'
check local dmg 1 'sign verify image'
check invalid dmg 1 'sign verify'

mkdir images
reject_image() {
  if bash "$one" images/*.dmg >out 2>err || [[ -s out || ! -s err ]]; then
    echo "Expected image selection to fail on stderr" >&2
    exit 1
  fi
}
reject_image
touch "images/only image.dmg"
[[ $(bash "$one" images/*.dmg) == "images/only image.dmg" ]]
touch images/another.dmg
reject_image
mv images other
mkdir images
ln -s ../other/another.dmg images/link.dmg
reject_image
