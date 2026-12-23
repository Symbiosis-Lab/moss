#!/usr/bin/env bash
# Run an e2e spec, or the whole suite, in the moss-win11 VM against an NSIS installer built on this Mac.
#   scripts/windows-vm/e2e.sh <moss_x64-setup.exe> [spec | all]
# A VM it finds stopped is started, and shut down again at the end unless another session holds it.
# Exit 0: it passed. 1: a step failed. 2: the rig failed before a verdict.
set -uo pipefail

SETUP=${1:?usage: e2e.sh <moss_x64-setup.exe> [spec | all]}
SPEC=${2:-tests/e2e/features/panel-chrome.feature:16}
SESSION=${MOSS_VM_SESSION:-$(whoami)-$$}
TIMEOUT_MIN=${MOSS_VM_TIMEOUT_MIN:-20}
TAURI_DRIVER_VERSION=2.1.0
ROOT='C:\Users\moss\e2e-rig'
DEST=C:/Users/moss/e2e-rig  # scp reads a backslashed guest path back as a different file
LOCK="C:\\Users\\moss\\qa\\LOCK-$SESSION.txt"
REPO=$(cd "$(dirname "$0")/../.." && pwd)
OUT="$REPO/target/windows-e2e"
SSH_OPTS=(-o ConnectTimeout=20 -o LogLevel=ERROR -p 2222)
VM=moss@127.0.0.1
PASSWORD_FILE=$HOME/VMs/iso/moss-guest-tools.password  # there once the VM has a password of its own

rig() { echo "rig failed: $*" >&2; exit 2; }
vm() { ssh "${SSH_OPTS[@]}" "$VM" "$@"; }
put() { scp -q -P 2222 -o ConnectTimeout=20 -o LogLevel=ERROR "$@"; }

[[ -f $SETUP ]] || rig "no installer at $SETUP"
answers() { [[ $(vm hostname 2>/dev/null | tr -d '\r') == moss-win11 ]]; }
held() { vm "Get-ChildItem C:\\Users\\moss\\qa -Filter 'LOCK-*.txt' | ? Name -ne 'LOCK-$SESSION.txt' | % Name" 2>/dev/null | tr -d '\r'; }
started=
finish() {
  vm "Remove-Item -EA SilentlyContinue '$LOCK'" >/dev/null 2>&1
  [[ -n $started && -z $(held) ]] || return 0
  vm "shutdown /s /t 0" >/dev/null 2>&1
  for ((i = 0; i < 60; i++)); do [[ $(utmctl status moss-win11 2>/dev/null) == stopped ]] && return 0; sleep "${MOSS_VM_POLL_SEC:-5}"; done
  echo "moss-win11 is still up after 5 min; stop it: utmctl stop moss-win11" >&2
}
trap finish EXIT
if ! answers && [[ $(utmctl status moss-win11 2>/dev/null) == stopped ]]; then
  [[ -s $PASSWORD_FILE ]] || rig "moss-win11 is stopped and $PASSWORD_FILE is missing: the VM must be reached by SSH key through 127.0.0.1 only, with its user's password in that file"
  utmctl start moss-win11 || rig "moss-win11 did not start (utmctl's error is above)"
  started=1
  for ((i = 0; i < 60; i++)); do answers && break; sleep "${MOSS_VM_POLL_SEC:-5}"; done
fi
answers || rig "moss-win11 does not answer on 127.0.0.1:2222 (is the VM up, with SSH forwarded to 2222?)"

# tauri-driver.exe, cross-built once per checkout.
DRIVER="$OUT/td/x86_64-pc-windows-msvc/release/tauri-driver.exe"
if [[ ! -f $DRIVER ]]; then
  mkdir -p "$OUT/td-src"
  curl -fsSL "https://crates.io/api/v1/crates/tauri-driver/$TAURI_DRIVER_VERSION/download" | tar xz -C "$OUT/td-src" ||
    rig "could not fetch tauri-driver $TAURI_DRIVER_VERSION"
  (cd "$OUT/td-src/tauri-driver-$TAURI_DRIVER_VERSION" &&
    CARGO_TARGET_DIR="$OUT/td" cargo xwin build --release --target x86_64-pc-windows-msvc) ||
    rig "tauri-driver.exe did not build (is cargo-xwin installed?)"
fi

# The VM is shared: refuse while someone else's lock is there, and hold our own.
others=$(held)
[[ -z $others ]] || rig "the VM is held: $others"
vm "New-Item -ItemType Directory -Force C:\\Users\\moss\\qa,$ROOT | Out-Null; Set-Content '$LOCK' 'e2e.sh $SPEC'" || rig "could not write $LOCK"

# Stage the e2e tests, the fixture site and the wdio dependencies at this checkout's versions.
STAGE="$OUT/stage"
rm -rf "$STAGE" && mkdir -p "$STAGE" || rig "cannot write $STAGE"
(cd "$REPO" && node -e '
  const v = (p) => require(`./node_modules/${p}/package.json`).version;
  const deps = ["@wdio/cli", "@wdio/cucumber-framework", "@wdio/globals", "@wdio/local-runner",
    "@wdio/spec-reporter", "port-authority", "tsx"];
  console.log(JSON.stringify({ private: true, type: "module",
    dependencies: Object.fromEntries(deps.map((d) => [d, v(d)])) }, null, 2));
' > "$STAGE/package.json") || rig "node_modules is missing here: run pnpm install"
# A zip, which the guest reads as UTF-8: Windows tar decodes names in the guest's zh-TW code page and
# skips the Chinese ones. Only the fixtures the steps name.
(cd "$REPO" && zip -qr "$STAGE/stage.zip" tests/e2e tests/fixtures/{basic-site,hooks-site,registry,search-site} -x '*.DS_Store') &&
  (cd "$STAGE" && zip -q stage.zip package.json) || rig "could not pack the tests"

put "$STAGE/stage.zip" "$VM:$DEST/stage.zip" &&
  put "$SETUP" "$VM:$DEST/moss-setup.exe" &&
  put "$DRIVER" "$VM:$DEST/tauri-driver.exe" &&
  put "$REPO/scripts/windows-vm/e2e-guest.ps1" "$REPO/scripts/windows-vm/e2e-guest-restore.test.ps1" "$VM:$DEST/" || rig "could not copy into the VM"

vm "powershell -NoProfile -ExecutionPolicy Bypass -File $ROOT\\e2e-guest.ps1 -Mode prepare -Root $ROOT" || rig "the guest could not prepare (output above)"
vm "powershell -NoProfile -ExecutionPolicy Bypass -File $ROOT\\e2e-guest-restore.test.ps1 -Guest $ROOT\\e2e-guest.ps1" ||
  rig "the guest's config restore failed its check: e2e-guest-restore.test.ps1"

# wdio must run in the logged-on desktop, which only an /IT scheduled task reaches;
# conhost --headless keeps its console off the app's window.
TASK="moss-e2e-$SESSION"
# Cleared here, not by the task: the poll below would read the last run's result.
vm "Remove-Item -EA SilentlyContinue $ROOT\\done.txt, $ROOT\\wdio.log" || rig "could not clear the last result"
vm "schtasks /Create /TN $TASK /TR \"conhost.exe --headless powershell -NoProfile -ExecutionPolicy Bypass -File $ROOT\\e2e-guest.ps1 -Mode run -Root $ROOT -Spec $SPEC\" /SC ONCE /ST 00:00 /IT /RL HIGHEST /F | Out-Null; schtasks /Run /TN $TASK | Out-Null" ||
  rig "could not start the desktop task"

code=
for ((i = 0; i < TIMEOUT_MIN * 12; i++)); do
  code=$(vm "Get-Content -EA SilentlyContinue $ROOT\\done.txt" 2>/dev/null | tr -d '\r')
  [[ -n $code ]] && break
  sleep 5
done
vm "schtasks /End /TN ${TASK} 2>&1 | Out-Null; schtasks /Delete /TN ${TASK} /F | Out-Null" >/dev/null 2>&1  # /End: a timed-out run must not hold the VM
# /End skips the run's finally, so the app config it swapped is put back from here.
vm "powershell -NoProfile -ExecutionPolicy Bypass -File $ROOT\\e2e-guest.ps1 -Mode restore -Root $ROOT" || rig "could not restore the guest's app-config.json"
rm -f "$OUT/wdio.log"
put "$VM:$DEST/wdio.log" "$OUT/wdio.log" || rig "no wdio log came back"
tail -c 6000 "$OUT/wdio.log"
echo "log: $OUT/wdio.log"
[[ -n $code ]] || rig "no result after $TIMEOUT_MIN min (is anyone logged on to the desktop?)"
[[ $code == 0 ]] && { echo "spec passed: $SPEC"; exit 0; }
# A spec verdict needs a step that ran and failed (the spec reporter's mark);
# a session that never came up, or a hook that threw, is the rig's.
grep -q '✖' "$OUT/wdio.log" || rig "wdio exited $code without a failed step"
echo "spec failed: $SPEC (wdio exit $code)"
exit 1
