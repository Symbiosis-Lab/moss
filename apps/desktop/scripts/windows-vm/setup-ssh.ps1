# First-logon bootstrap for the moss Windows test VM.
# Runs once from E:\setup-ssh.ps1 (the modified UTM guest-tools ISO). Everything is
# logged to C:\moss-setup.log; C:\moss-setup-done marks success.
Start-Transcript -Path C:\moss-setup.log -Append
$ErrorActionPreference = 'Continue'

# Never sleep, never lock: this is a headless test box driven over SSH.
powercfg /change standby-timeout-ac 0
powercfg /change monitor-timeout-ac 0
powercfg /change hibernate-timeout-ac 0
# Autologon stops at the sign-in screen once Windows' 42-day password age passes.
Set-LocalUser -Name moss -PasswordNeverExpires $true

Set-ExecutionPolicy RemoteSigned -Scope LocalMachine -Force

# The NetKVM driver was installed during setup; wait for NAT to come up.
$online = $false
for ($i = 0; $i -lt 30 -and -not $online; $i++) {
  try { Invoke-WebRequest -UseBasicParsing -Uri https://www.msftconnecttest.com/connecttest.txt -TimeoutSec 10 | Out-Null; $online = $true }
  catch { Start-Sleep -Seconds 10 }
}
Write-Host "online=$online"

# OpenSSH server: Feature-on-Demand first (needs Windows Update reachable), MSI fallback.
$installed = $false
for ($i = 0; $i -lt 3 -and -not $installed; $i++) {
  try {
    Add-WindowsCapability -Online -Name 'OpenSSH.Server~~~~0.0.1.0' -ErrorAction Stop | Out-Null
    $installed = (Get-WindowsCapability -Online -Name 'OpenSSH.Server*').State -eq 'Installed'
  } catch { Write-Host "capability attempt $i failed: $_"; Start-Sleep -Seconds 30 }
}
if (-not $installed) {
  $msi = "$env:TEMP\OpenSSH-ARM64.msi"
  # The asset name carries its version, so the release's own list names it.
  $release = Invoke-RestMethod -UseBasicParsing -Uri 'https://api.github.com/repos/PowerShell/Win32-OpenSSH/releases/latest'
  $asset = $release.assets | Where-Object { $_.name -like 'OpenSSH-ARM64*.msi' } | Select-Object -First 1
  if (-not $asset) { throw 'no OpenSSH ARM64 installer in the latest Win32-OpenSSH release' }
  Invoke-WebRequest -UseBasicParsing -Uri $asset.browser_download_url -OutFile $msi
  Start-Process msiexec.exe -ArgumentList "/i `"$msi`" /qn" -Wait
}

New-Item -ItemType Directory -Force -Path C:\ProgramData\ssh | Out-Null
$ak = 'C:\ProgramData\ssh\administrators_authorized_keys'
Copy-Item E:\authorized_keys $ak -Force
icacls $ak /inheritance:r /grant 'Administrators:F' /grant 'SYSTEM:F'

# Keys only: sshd keeps a config it finds, and writes one that allows passwords when there is none.
Set-Content -Encoding ascii -Path C:\ProgramData\ssh\sshd_config -Value @'
PubkeyAuthentication yes
PasswordAuthentication no
KbdInteractiveAuthentication no
Subsystem sftp sftp-server.exe
Match Group administrators
  AuthorizedKeysFile __PROGRAMDATA__/ssh/administrators_authorized_keys
'@

New-Item -Path 'HKLM:\SOFTWARE\OpenSSH' -Force | Out-Null
New-ItemProperty -Path 'HKLM:\SOFTWARE\OpenSSH' -Name DefaultShell -PropertyType String -Force `
  -Value 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' | Out-Null

# The forward arrives from the VM's own subnet; the installer's rule lets in any address.
Remove-NetFirewallRule -Name 'OpenSSH-Server-In-TCP', sshd -ErrorAction SilentlyContinue
New-NetFirewallRule -Name sshd -DisplayName 'OpenSSH Server' -Enabled True -Direction Inbound -Protocol TCP -Action Allow -LocalPort 22 -RemoteAddress LocalSubnet | Out-Null
Set-Service -Name sshd -StartupType Automatic
Restart-Service sshd
Write-Host ("sshd: " + (Get-Service sshd).Status)

# Developer conveniences for driving the box: long paths on, no first-run Edge nag on WebView2 use.
New-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem' -Name LongPathsEnabled -Value 1 -PropertyType DWord -Force | Out-Null

New-Item -ItemType File -Force -Path C:\moss-setup-done | Out-Null
Stop-Transcript
