# Guest half of scripts/windows-vm/e2e.sh.
# prepare (over SSH): tools, staged tests, npm deps, the moss install.
# run (in the desktop session, through a scheduled task): wdio, exit code to done.txt.
# restore (over SSH, after the task ends): puts back the app config a killed run left in English.
param(
    [Parameter(Mandatory)][ValidateSet('prepare', 'run', 'restore')][string]$Mode,
    [string]$Root = 'C:\Users\moss\e2e-rig',
    [string]$Spec = ''
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$tools = "$Root\tools"
$work = "$Root\work"
$NodeVersion = 'v22.23.5'

# The VM user is shared: run swaps moss's config for an English one, and restore puts the
# original back byte for byte, or removes the file if there was none.
$appConfig = "$env:APPDATA\host.moss.publisher\app-config.json"
$saved = "$Root\app-config.saved.json"
$absent = "$Root\app-config.absent"

function Restore-AppConfig {
    if (Test-Path $saved) { Move-Item -Force $saved $appConfig }
    elseif (Test-Path $absent) { Remove-Item -Force -EA SilentlyContinue $appConfig; Remove-Item -Force $absent }
}

if ($Mode -eq 'restore') { Restore-AppConfig; exit 0 }

function Fetch([string]$url, [string]$zip, [string]$dest) {
    Invoke-WebRequest -UseBasicParsing $url -OutFile $zip
    Expand-Archive -Force $zip $dest
    Remove-Item $zip
}

if ($Mode -eq 'prepare') {
    New-Item -ItemType Directory -Force $tools | Out-Null
    $arm = $env:PROCESSOR_ARCHITECTURE -eq 'ARM64'

    $nodeDir = "$tools\node-$NodeVersion-win-$(if ($arm) { 'arm64' } else { 'x64' })"
    if (-not (Test-Path "$nodeDir\node.exe")) {
        Fetch "https://nodejs.org/dist/$NodeVersion/$(Split-Path -Leaf $nodeDir).zip" "$tools\node.zip" $tools
    }

    # msedgedriver must match the WebView2 runtime's version exactly.
    $wv2 = (Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}').pv
    $edgeDir = "$tools\edgedriver-$wv2"
    if (-not (Test-Path "$edgeDir\msedgedriver.exe")) {
        Fetch "https://msedgedriver.microsoft.com/$wv2/edgedriver_$(if ($arm) { 'arm64' } else { 'win64' }).zip" "$tools\edge.zip" $edgeDir
    }

    # node_modules survives between runs; reinstall only when package.json changes.
    New-Item -ItemType Directory -Force $work | Out-Null
    Get-ChildItem $work -Exclude node_modules | Remove-Item -Recurse -Force
    # The Mac's zip sets no UTF-8 flag, so the names are read as UTF-8 here.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory("$Root\stage.zip", $work, [Text.Encoding]::UTF8)
    $hash = (Get-FileHash "$work\package.json").Hash
    if ((Get-Content "$work\node_modules\.stamp" -EA SilentlyContinue) -ne $hash) {
        $env:Path = "$nodeDir;$env:Path"
        Push-Location $work
        & "$nodeDir\npm.cmd" install --no-audit --no-fund --loglevel=error
        $npm = $LASTEXITCODE
        Pop-Location
        if ($npm) { throw "npm install exited $npm" }
        Set-Content "$work\node_modules\.stamp" $hash
    }

    # The installer would otherwise stop on Windows' "Open File - Security Warning".
    Unblock-File "$Root\moss-setup.exe"
    Start-Process "$Root\moss-setup.exe" -ArgumentList '/S' -Wait
    $app = "$env:LOCALAPPDATA\moss\moss.exe"
    if (-not (Test-Path $app)) { throw "the installer left no $app" }

    @{ node = "$nodeDir\node.exe"; app = $app; driver = "$Root\tauri-driver.exe"; native = "$edgeDir\msedgedriver.exe" } |
        ConvertTo-Json | Set-Content "$Root\run.json"
    "prepared: WebView2 $wv2, moss $((Get-Item $app).VersionInfo.FileVersion)"
    exit 0
}

$cfg = Get-Content "$Root\run.json" | ConvertFrom-Json
$env:MOSS_E2E_APP = $cfg.app
$env:MOSS_E2E_TAURI_DRIVER = $cfg.driver
$env:MOSS_E2E_NATIVE_DRIVER = $cfg.native
# The guest's locale is zh-TW and the steps match English strings, so moss runs in English
# (a user-chosen language is never re-detected: ensure_language_detected in app_config.rs).
# A save left by a run that was killed is the original: put it back before saving again.
Restore-AppConfig
if (Test-Path $appConfig) {
    Copy-Item -Force $appConfig $saved
    $config = Get-Content -Raw $appConfig | ConvertFrom-Json
} else {
    New-Item -ItemType Directory -Force (Split-Path $appConfig) | Out-Null
    New-Item -ItemType File -Force $absent | Out-Null
    $config = [pscustomobject]@{}
}
$config | Add-Member -Force NoteProperty language 'en'
$config | Add-Member -Force NoteProperty language_source 'user'
[IO.File]::WriteAllText($appConfig, ($config | ConvertTo-Json -Depth 32), (New-Object Text.UTF8Encoding $false))
try {
    Push-Location $work
    # cmd's redirection keeps node's UTF-8; PowerShell 5's would re-encode as UTF-16.
    $specArg = if ($Spec -eq 'all') { '' } else { "--spec $Spec" }
    cmd.exe /c "`"$($cfg.node)`" node_modules\tsx\dist\cli.mjs node_modules\@wdio\cli\bin\wdio.js run tests\e2e\wdio.conf.ts $specArg > `"$Root\wdio.log`" 2>&1"
    $code = $LASTEXITCODE
    Pop-Location
} finally {
    Restore-AppConfig
}
Set-Content "$Root\done.txt" $code
