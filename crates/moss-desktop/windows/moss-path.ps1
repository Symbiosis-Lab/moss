# The one writer of moss's entry in the per-user Path (HKCU\Environment\Path).
# It adds or removes the folder it lives in, leaving every other entry, the
# separators and the value's type as they were. The installer runs it after
# copying it into the install folder; App Settings' "Use moss in a terminal"
# switch runs the same copy. The value can exceed NSIS's 1024-character
# strings, so it never passes through the installer.
#
# Two marker files beside the script hold the state:
#   path-added  moss made the entry, so uninstalling may remove it;
#   path-off    the person turned the switch off, so a reinstall leaves Path alone.
#
# Usage: moss-path.ps1 install|on|off|uninstall
# Exit codes: 0 nothing to do, 10 added, 11 removed, 1 failed.

param([string]$action)
$ErrorActionPreference = 'Stop'
try {
  $dir = $PSScriptRoot
  $added = Join-Path $dir 'path-added'
  $off = Join-Path $dir 'path-off'

  $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
  # Read unexpanded, or %USERPROFILE%-style entries would be written back expanded.
  $old = $key.GetValue('Path', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
  $kind = if ($null -ne $old) { $key.GetValueKind('Path') } else { [Microsoft.Win32.RegistryValueKind]::ExpandString }
  # @() keeps a one-entry Path an array.
  $parts = @(if ($old) { $old -split ';' })
  $at = -1
  for ($i = 0; $i -lt $parts.Count; $i++) { if ($parts[$i].TrimEnd('\') -ieq $dir.TrimEnd('\')) { $at = $i } }

  function Add-Entry {
    if ($at -ge 0) { return 0 }
    $new = if (-not $old) { $dir } elseif ($old.EndsWith(';')) { "$old$dir;" } else { "$old;$dir" }
    # Marker first: an entry moss made is never left unmarked.
    New-Item -ItemType File -Force $added | Out-Null
    $key.SetValue('Path', $new, $kind)
    return 10
  }
  function Remove-Entry {
    if ($at -lt 0) { Remove-Item -Force -ErrorAction SilentlyContinue $added; return 0 }
    # Dropping the token and joining removes exactly one adjacent separator, so
    # add-then-remove gives back the original bytes.
    $rest = @(for ($i = 0; $i -lt $parts.Count; $i++) { if ($i -ne $at) { $parts[$i] } })
    if ($rest.Count -eq 0) { $key.DeleteValue('Path') } else { $key.SetValue('Path', ($rest -join ';'), $kind) }
    Remove-Item -Force -ErrorAction SilentlyContinue $added
    return 11
  }

  switch ($action) {
    'install' { if (Test-Path $off) { exit 0 } else { exit (Add-Entry) } }
    'on' { Remove-Item -Force -ErrorAction SilentlyContinue $off; exit (Add-Entry) }
    'off' { New-Item -ItemType File -Force $off | Out-Null; exit (Remove-Entry) }
    # An entry the person made themselves is never marked, so it survives.
    'uninstall' { if (Test-Path $added) { exit (Remove-Entry) } else { exit 0 } }
    default { exit 1 }
  }
} catch {
  Write-Output $_.Exception.Message
  exit 1
}
