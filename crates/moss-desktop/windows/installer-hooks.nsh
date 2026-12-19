; The bundler includes this file near the top of installer.nsi (moss's fork,
; same folder), before its own defines: the macros here may use them, since
; they expand where inserted.

!define MOSS_HOOKS_DIR "${__FILEDIR__}"

; moss-path.ps1 is the one writer of moss's Path entry; the installer copies
; it into the install folder, where App Settings' terminal switch runs it too.
; Exit code in $0.
!macro MOSS_PATH ACTION
  nsExec::ExecToLog '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\moss-path.ps1" ${ACTION}'
  Pop $0
  ${If} $0 == 10
  ${OrIf} $0 == 11
    ; New terminals started from Explorer pick up the change without a sign-out.
    SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
  ${EndIf}
!macroend

; The bundler installs every extra binary as <name>.exe; the console front
; door has to be moss.com so that `moss` resolves to it before moss.exe.
; An update keeps whatever Path state the person already has; any other
; install adds moss unless the person turned the switch off.
!macro NSIS_HOOK_POSTINSTALL
  Delete "$INSTDIR\moss.com"
  Rename "$INSTDIR\moss-com.exe" "$INSTDIR\moss.com"
  SetOutPath "$INSTDIR"
  ; A backslash: makensis on Windows splits a File spec at the last one.
  File "${MOSS_HOOKS_DIR}\moss-path.ps1"

  ${If} $UpdateMode <> 1
    !insertmacro MOSS_PATH install
  ${EndIf}
!macroend

; Before the bundler's own removal, so the install folder ends up empty. The
; markers go even when PowerShell could not run the script.
!macro NSIS_HOOK_PREUNINSTALL
  Delete "$INSTDIR\moss.com"
  !insertmacro MOSS_PATH uninstall
  Delete "$INSTDIR\moss-path.ps1"
  Delete "$INSTDIR\path-added"
  Delete "$INSTDIR\path-off"
!macroend
