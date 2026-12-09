; NSIS hooks for the Studio installer (Tauri 2). The slug line is kept in sync with
; brand.toml by `cargo xtask rebrand`.
!define BRAND_SLUG "radem"

!macro NSIS_HOOK_PREINSTALL
  ; Upgrading: ask a running engine to exit so its files can be replaced.
  IfFileExists "$INSTDIR\${BRAND_SLUG}-engine.exe" 0 +2
    nsExec::Exec '"$INSTDIR\${BRAND_SLUG}-engine.exe" --quit'
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Registers the logon task that runs the engine elevated (so remaps work in admin
  ; windows) and starts it. "For anyone" installs are already elevated, so no prompt;
  ; "only for me" installs show one UAC prompt here. If declined, the engine is
  ; started directly without admin rights.
  ExecShellWait "runas" "$INSTDIR\${BRAND_SLUG}-engine.exe" "--install" SW_HIDE
  nsExec::Exec 'schtasks.exe /Query /TN "\${BRAND_SLUG}\Engine"'
  Pop $0
  StrCmp $0 "0" +2
    Exec '"$INSTDIR\${BRAND_SLUG}-engine.exe"'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Stop the engine and remove the logon task and firewall rule (needs admin: no extra
  ; prompt for an all-users uninstall, one for a just-me uninstall). The --quit
  ; fallback makes sure the engine's files can be deleted even if that is declined.
  ExecShellWait "runas" "$INSTDIR\${BRAND_SLUG}-engine.exe" "--uninstall" SW_HIDE
  nsExec::Exec '"$INSTDIR\${BRAND_SLUG}-engine.exe" --quit'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; "Delete the application data" checkbox (unchecked by default = keep your profiles).
  ; All-users mode points $APPDATA at ProgramData; the data lives in the user's profile.
  SetShellVarContext current
  StrCmp $DeleteAppDataCheckboxState "1" 0 +3
    RMDir /r "$APPDATA\${BRAND_SLUG}"
    RMDir /r "$LOCALAPPDATA\${BRAND_SLUG}"
!macroend
