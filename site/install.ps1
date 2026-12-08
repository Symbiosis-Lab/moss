# Installs the moss command-line tool for this user, no administrator needed:
#   irm https://mosspub.com/install.ps1 | iex
#
# $env:MOSS_VERSION = '0.15.30'   install that version instead of the latest
# $env:MOSS_INSTALL_DIR = '<dir>' install there instead of %LOCALAPPDATA%\Programs\moss
# $env:MOSS_NO_MODIFY_PATH = '1'  never add the folder to the user's Path
#
# Everything runs from Install-Moss at the bottom, so a download cut short
# runs nothing.

function Install-Moss {
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue'
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

  $base = if ($env:MOSS_DOWNLOAD_BASE) { $env:MOSS_DOWNLOAD_BASE } else { 'https://github.com/Symbiosis-Lab/moss/releases' }
  # x86_64 is the only Windows build; Windows on ARM runs it under emulation.
  $asset = 'moss-cli-windows-x86_64.exe'

  # The tag is read once, so the binary and its checksum come from the same release.
  if ($env:MOSS_VERSION) {
    $tag = 'v' + $env:MOSS_VERSION.TrimStart('v')
  } else {
    $request = [Net.WebRequest]::Create("$base/latest")
    $request.Method = 'HEAD'
    $response = $request.GetResponse()
    $tag = $response.ResponseUri.Segments[-1]
    $response.Close()
    if ($tag -notmatch '^v[0-9]') { throw "moss install: could not read the latest version from $($response.ResponseUri)" }
  }
  $version = $tag.Substring(1)

  $dir = if ($env:MOSS_INSTALL_DIR) { $env:MOSS_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\moss' }
  $bin = Join-Path $dir 'moss.exe'

  $current = $null
  if (Test-Path $bin) { try { $current = & $bin --version 2>$null } catch { } }
  if ($current -eq "moss $version") {
    Write-Host "moss install: moss $version is already installed at $bin"
  } else {
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $tmp = Join-Path $dir ".moss-download-$PID.exe"
    try {
      Write-Host "moss install: downloading $asset $tag"
      Invoke-WebRequest -UseBasicParsing -Uri "$base/download/$tag/$asset" -OutFile $tmp
      $sums = (Invoke-WebRequest -UseBasicParsing -Uri "$base/download/$tag/SHA256SUMS").Content
      if ($sums -is [byte[]]) { $sums = [Text.Encoding]::UTF8.GetString($sums) }
      $want = $null
      foreach ($line in $sums -split "`n") {
        $parts = $line.Trim() -split '\s+'
        if ($parts.Count -eq 2 -and $parts[1].TrimStart('*') -eq $asset) { $want = $parts[0].ToLower() }
      }
      if (-not $want) { throw "moss install: SHA256SUMS for $tag has no line for $asset" }
      $got = (Get-FileHash -Algorithm SHA256 -Path $tmp).Hash.ToLower()
      if ($got -ne $want) { throw "moss install: checksum mismatch for ${asset}: expected $want, got $got; nothing installed" }
      # A running exe cannot be overwritten, but it can be renamed aside.
      $old = "$bin.old"
      if (Test-Path $old) { Remove-Item -Force $old -ErrorAction SilentlyContinue }
      if (Test-Path $bin) { Move-Item -Force $bin $old }
      Move-Item -Force $tmp $bin
    } finally {
      if (Test-Path $tmp) { Remove-Item -Force $tmp }
    }
    & $bin --version | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "moss install: $bin was installed but does not run on this system" }
    Write-Host "moss install: installed moss $version at $bin"
  }

  $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
  $entries = if ($userPath) { $userPath -split ';' } else { @() }
  if ($entries -notcontains $dir) {
    if ($env:MOSS_NO_MODIFY_PATH) {
      Write-Host "moss install: add $dir to Path to run moss by name"
    } else {
      $joined = if ($userPath) { "$dir;$userPath" } else { $dir }
      [Environment]::SetEnvironmentVariable('Path', $joined, 'User')
      Write-Host "moss install: added $dir to your Path; open a new terminal to run moss by name"
    }
  }
  if (($env:Path -split ';') -notcontains $dir) { $env:Path = "$dir;$env:Path" }

  $found = Get-Command moss -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($found -and $found.Source -ne $bin) {
    & $found.Source guide --list *> $null
    if ($LASTEXITCODE -ne 0) { Write-Host "moss install: another program called moss comes first on Path ($($found.Source)); run this one as $bin" }
  }
  Write-Host "moss install: run: & '$bin' guide"
}

Install-Moss
