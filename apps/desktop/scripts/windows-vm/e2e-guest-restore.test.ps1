# The guest config restore (e2e-guest.ps1 -Mode restore) on a scratch APPDATA; e2e.sh runs it before
# a run swaps the shared VM user's real config.
param([string]$Guest)
$ErrorActionPreference = 'Stop'
$fail = 0
function W([string]$p, [string]$t) { [IO.File]::WriteAllText($p, $t) }
function Case([string]$name, [scriptblock]$setup, [scriptblock]$check) {
    $base = Join-Path $env:TEMP "moss-restore-$name"
    Remove-Item -Recurse -Force -EA SilentlyContinue $base
    $root = "$base\rig"; $appdata = "$base\appdata"
    New-Item -ItemType Directory -Force $root, "$appdata\host.moss.publisher" | Out-Null
    $cfg = "$appdata\host.moss.publisher\app-config.json"
    & $setup $root $cfg
    $env:APPDATA = $appdata
    powershell -NoProfile -ExecutionPolicy Bypass -File $Guest -Mode restore -Root $root
    $ok = & $check $root $cfg
    "$(if ($ok) { 'PASS' } else { 'FAIL' }) $name"
    if (-not $ok) { $script:fail = 1 }
    Remove-Item -Recurse -Force $base
}
Case 'saved' { param($r, $c) W $c '{"language":"en"}'; W "$r\app-config.saved.json" '{"language":"zh_hant"}' } `
    { param($r, $c) ([IO.File]::ReadAllText($c) -eq '{"language":"zh_hant"}') -and -not (Test-Path "$r\app-config.saved.json") }
Case 'absent' { param($r, $c) W $c '{"language":"en"}'; New-Item -ItemType File "$r\app-config.absent" | Out-Null } `
    { param($r, $c) -not (Test-Path $c) -and -not (Test-Path "$r\app-config.absent") }
Case 'clean' { param($r, $c) W $c '{"language":"zh_hant"}' } `
    { param($r, $c) [IO.File]::ReadAllText($c) -eq '{"language":"zh_hant"}' }
exit $fail
