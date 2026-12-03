# Walks moss's one-click installer through every case in the Windows VM and
# prints one fact line per step; screenshots go beside the report. Run it in
# the logged-on desktop, through a scheduled task:
#   schtasks /Create /TN moss-installer-check /TR "conhost.exe --headless powershell -NoProfile -ExecutionPolicy Bypass -File C:\Users\moss\qa\installer-check.ps1 -Setup C:\Users\moss\qa\moss-setup.exe" /SC ONCE /ST 00:00 /IT /RL HIGHEST /F
#   schtasks /Run /TN moss-installer-check
# It needs shot.ps1 beside it, removes any installed moss first, and puts the
# user's Path back as it found it.

# -Older is the same installer built with an older version number
# (tauri build --config '{"version":"0.0.1"}'), for the downgrade question.
param([Parameter(Mandatory = $true)][string]$Setup, [Parameter(Mandatory = $true)][string]$Older, [string]$Out)
$ErrorActionPreference = 'Continue'
# Windows PowerShell leaves $PSScriptRoot empty in parameter defaults.
if (-not $Out) { $Out = Join-Path $PSScriptRoot 'installer-check' }
$Inst = "$env:LOCALAPPDATA\moss"
New-Item -ItemType Directory -Force $Out | Out-Null
Remove-Item "$Out\done.txt" -ErrorAction SilentlyContinue

& {
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices;
public class Ui {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string cls, string title);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public MOUSEINPUT mi; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] i, int size);
  public static uint Mouse(uint flags) { var a = new INPUT[1]; a[0].mi.dwFlags = flags; return SendInput(1, a, Marshal.SizeOf(typeof(INPUT))); }
  public struct RECT { public int L, T, R, B; }
}
"@
[void][Ui]::SetProcessDPIAware()
function Shot($n) { & "$PSScriptRoot\shot.ps1" -OutPath "$Out\$n.png" | Out-Null }
# An installer's question is a visible #32770 window titled "moss" with a static
# text (id 0xFFFF); hidden ones by that description exist too. Neither SendKeys nor BM_CLICK from a headless task reaches it,
# nor a WM_COMMAND sent the moment it appears; one posted a moment later does.
function FindPrompt {
  $h = [IntPtr]::Zero
  while ($true) {
    $h = [Ui]::FindWindowEx([IntPtr]::Zero, $h, '#32770', 'moss')
    if ($h -eq [IntPtr]::Zero -or ([Ui]::IsWindowVisible($h) -and [Ui]::GetDlgItem($h, 0xFFFF) -ne [IntPtr]::Zero)) { return $h }
  }
}
function WaitPrompt { foreach ($i in 1..180) { $h = FindPrompt; if ($h -ne [IntPtr]::Zero) { Start-Sleep 2; return $h }; Start-Sleep 1 }; [IntPtr]::Zero }
function Press($h, $id) { [void][Ui]::PostMessage($h, 0x0111, [IntPtr]$id, [Ui]::GetDlgItem($h, $id)) }
$envKey = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
function RawPath { $envKey.GetValue('Path', $null, 'DoNotExpandEnvironmentNames') }
function SetPath($v) { $envKey.SetValue('Path', $v, 'ExpandString') }
function OnPath { ((RawPath) -split ';') -contains $Inst }
function Stop-Moss { Get-Process moss -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 2 }
# The uninstaller copies itself to a temporary file and the original exits at
# once, so wait for its last step (the Installed apps entry) instead.
function Gone { foreach ($i in 1..300) { if (-not (Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\moss')) { Start-Sleep 2; return }; Start-Sleep 1 } }
function Facts($tag) {
  "[$tag] exe=$(Test-Path "$Inst\moss.exe") com=$(Test-Path "$Inst\moss.com") script=$(Test-Path "$Inst\moss-path.ps1") added=$(Test-Path "$Inst\path-added") off=$(Test-Path "$Inst\path-off") onPath=$(OnPath) startMenu=$(Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\moss.lnk") desktopLnk=$(Test-Path "$env:USERPROFILE\Desktop\moss.lnk") uninstallKey=$(Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\moss') running=$(@(Get-Process moss -ErrorAction SilentlyContinue).Count) settingsKept=$(Test-Path "$env:APPDATA\host.moss.publisher")"
}
function Run($argList, $tag, [switch]$Watch) {
  $t0 = Get-Date
  $p = if ($argList) { Start-Process $Setup -ArgumentList $argList -PassThru } else { Start-Process $Setup -PassThru }
  if ($Watch) { foreach ($i in 1..8) { Start-Sleep 4; Shot "$tag-$i"; if ($p.HasExited) { break } } }
  $p.WaitForExit(); "$tag exit=$($p.ExitCode) seconds=$([int]((Get-Date) - $t0).TotalSeconds)"
}

# A. No moss, and a 2,390-character Path to give back byte for byte.
Stop-Moss
if (Test-Path "$Inst\uninstall.exe") { Start-Process "$Inst\uninstall.exe" -ArgumentList '/S' -Wait; Gone }
$orig = RawPath; $origKind = $envKey.GetValueKind('Path')
$long = ($orig.TrimEnd(';') + ';' + ((1..400 | ForEach-Object { "C:\pad$_" }) -join ';'))
$long = $long.Substring(0, [Math]::Min($long.Length, 2390)).TrimEnd(';')
SetPath $long
Facts 'A-clean'

# B. A fresh install, by hand: the window, then moss opens.
Run $null 'B-install' -Watch; Start-Sleep 15; Shot 'B-after'; Facts 'B-installed'

# C. Again while moss is open: Cancel leaves everything; OK quits moss and installs.
$p = Start-Process $Setup -PassThru; $h = WaitPrompt; "C prompt shown=$($h -ne [IntPtr]::Zero)"; Shot 'C-prompt'
Press $h 2; $p.WaitForExit(); "C cancel exit=$($p.ExitCode)"; Facts 'C-cancelled'
$p = Start-Process $Setup -PassThru; $h = WaitPrompt; Press $h 1; $p.WaitForExit()
"C ok exit=$($p.ExitCode)"; Start-Sleep 15; Facts 'C-reinstalled'

# C2. An older installer opened by hand over this moss asks first; Cancel changes nothing.
Stop-Moss
$p = Start-Process $Older -PassThru; $h = WaitPrompt; "C2 downgrade question shown=$($h -ne [IntPtr]::Zero)"; Shot 'C2-downgrade'
Press $h 2; $p.WaitForExit(); "C2 cancel exit=$($p.ExitCode) version=$((Get-Item "$Inst\moss.exe").VersionInfo.ProductVersion)"

# D. App Settings' switch, clicked with real input: off, then on. The gear and
# the switches are found through UI Automation (the terminal switch is the
# form's third role="switch"); synthetic mouse_event clicks and guessed
# coordinates did not reach the launcher. Each write starts PowerShell, which
# can take minutes in this VM, so Path is polled.
Stop-Moss; Start-Process "$Inst\moss.exe"
$A = [System.Windows.Automation.AutomationElement]; $TS = [System.Windows.Automation.TreeScope]
function Launcher {
  $ids = @(Get-Process moss -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
  foreach ($e in $A::RootElement.FindAll($TS::Children, [System.Windows.Automation.Condition]::TrueCondition)) {
    if ($ids -contains $e.Current.ProcessId -and $e.FindFirst($TS::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::AutomationIdProperty, 'launcher-settings-button')))) { return $e }
  }
}
function RealClick($el) {
  $r = $el.Current.BoundingRectangle; $x = [int]($r.X + $r.Width / 2); $y = [int]($r.Y + $r.Height / 2)
  [void][Ui]::SetForegroundWindow([IntPtr]$launcher.Current.NativeWindowHandle); Start-Sleep -Milliseconds 300
  [void][Ui]::SetCursorPos($x - 20, $y); Start-Sleep -Milliseconds 150; [void][Ui]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 150
  [void][Ui]::Mouse(2); [void][Ui]::Mouse(4)
}
function WaitPath($want) { foreach ($i in 1..300) { if ((OnPath) -eq $want -and -not @(Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like '*moss-path.ps1*' }).Count) { return }; Start-Sleep 1 } }
$launcher = $null; foreach ($i in 1..120) { Start-Sleep 2; $launcher = Launcher; if ($launcher) { break } }
"D launcher shown=$([bool]$launcher)"; Start-Sleep 5
RealClick $launcher.FindFirst($TS::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::AutomationIdProperty, 'launcher-settings-button'))); Start-Sleep 5
$toggles = @($launcher.FindAll($TS::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::IsTogglePatternAvailableProperty, $true))))
"D switches found=$($toggles.Count)"; Shot 'D-settings'
RealClick $toggles[2]; WaitPath $false; Shot 'D-switched-off'; Facts 'D-off'
RealClick $toggles[2]; WaitPath $true; Shot 'D-switched-on'; Facts 'D-on'
RealClick $toggles[2]; WaitPath $false; Facts 'D-off-again'

# E. Off survives a reinstall; then on again for the rest.
Stop-Moss; Run @('/S') 'E-reinstall'; Facts 'E-reinstalled-still-off'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$Inst\moss-path.ps1" on; "E on exit=$LASTEXITCODE"

# F. An update, as the updater runs it after moss quit: Path untouched, moss reopens.
Stop-Moss; $before = RawPath
Run @('/P', '/UPDATE', '/R') 'F-update' -Watch; Start-Sleep 15; Facts 'F-updated'; "F path unchanged=$((RawPath) -ceq $before)"

# G. Silent, as winget runs it: no window, moss not opened.
Stop-Moss; Run @('/S') 'G-silent'; Start-Sleep 5; Facts 'G-silent'

# H. Uninstall by hand: the window, then everything gone and Path given back.
Stop-Moss
Start-Process "$Inst\uninstall.exe"
foreach ($i in 1..8) { Start-Sleep 3; Shot "H-uninstall-$i" }
Gone
Facts 'H-uninstalled'; "H path restored byte for byte=$((RawPath) -ceq $long) kind=$($envKey.GetValueKind('Path'))"

# I. A Path entry the person made survives install and uninstall.
SetPath ($long + ';' + $Inst)
Run @('/S') 'I-install'; Facts 'I-installed-over-own-entry'
Start-Process "$Inst\uninstall.exe" -ArgumentList '/S'; Gone
Facts 'I-uninstalled'; "I own entry kept=$(OnPath)"

$envKey.SetValue('Path', $orig, $origKind); "restored original Path=$((RawPath) -ceq $orig)"
} *> "$Out\report.txt"
'done' | Out-File "$Out\done.txt"
