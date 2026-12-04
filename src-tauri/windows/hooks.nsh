; Thocci NSIS installer & uninstaller hooks (included by Tauri's installer.nsi).
;
; Keep this file ASCII-only and guard all data-removal logic with `$UpdateMode <> 1`
; so passive/silent in-app updates never wipe user preferences or imported soundpacks.

!macro NSIS_HOOK_POSTINSTALL
  ; Populate silent uninstall command alongside UninstallString for Windows
  ; Settings -> Apps -> Installed apps and Control Panel -> Programs and Features.
  WriteRegStr SHCTX "${UNINSTKEY}" "QuietUninstallString" "$\"$INSTDIR\uninstall.exe$\" /S"

  ; Remove any prior script/portable Control Panel entry so Control Panel never
  ; shows duplicate "Thocci" rows after installing the official Windows installer.
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Thocci-Local"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Gracefully quit a running Thocci desktop app (tray + daemon) before Tauri's
  ; Restart Manager check runs, and stop any CLI-owned daemon if present.
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    nsExec::Exec '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
    Pop $0
  ${EndIf}
  ${If} ${FileExists} "$PROFILE\.local\bin\thocci.exe"
    nsExec::Exec '"$PROFILE\.local\bin\thocci.exe" off'
    Pop $0
  ${EndIf}
  Sleep 250
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Never wipe local Thocci settings or imported soundpacks during an in-app update.
  ${If} $UpdateMode <> 1
    SetShellVarContext current

    ; Always remove transient runtime state files from `%LOCALAPPDATA%\thocci`.
    Delete "$LOCALAPPDATA\thocci\thocci.pid"
    Delete "$LOCALAPPDATA\thocci\control.port"
    Delete "$LOCALAPPDATA\thocci\daemon.owner"
    Delete "$LOCALAPPDATA\thocci\thocci.log"

    ; When the user checked "Delete app data" (or passed /DELETEAPPDATA), also
    ; purge Thocci's persisted preferences and imported WAV soundpacks.
    ; Note: on case-insensitive NTFS, `$LOCALAPPDATA\thocci` is the same directory
    ; as `$LOCALAPPDATA\Thocci` (`$INSTDIR`), so cleaning these files allows the
    ; folder to be removed completely.
    ${If} $DeleteAppDataCheckboxState = 1
      Delete "$LOCALAPPDATA\thocci\volume"
      Delete "$LOCALAPPDATA\thocci\pack"
      Delete "$LOCALAPPDATA\thocci\stereo"
      Delete "$LOCALAPPDATA\thocci\ui-prefs.json"
      RMDir /r "$LOCALAPPDATA\thocci\soundpacks"
      RMDir "$LOCALAPPDATA\thocci"
      RMDir "$INSTDIR"
    ${EndIf}

    ; Clean up any stale script-install Control Panel entry if local binaries are gone.
    ${IfNot} ${FileExists} "$PROFILE\.local\bin\thocci-app.exe"
    ${AndIfNot} ${FileExists} "$PROFILE\.local\bin\thocci.exe"
      DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Thocci-Local"
    ${EndIf}
  ${EndIf}
!macroend
