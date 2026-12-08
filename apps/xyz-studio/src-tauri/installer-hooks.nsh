; NSIS hooks for the Studio installer (Tauri 2). The slug line is kept in sync with
; brand.toml by `cargo xtask rebrand`.
!define BRAND_SLUG "xyz"

!macro NSIS_HOOK_PREINSTALL
  ; Upgrading: ask a running engine to exit so its files can be replaced.
  IfFileExists "$INSTDIR\${BRAND_SLUG}-engine.exe" 0 +2
    nsExec::Exec '"$INSTDIR\${BRAND_SLUG}-engine.exe" --quit'
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; One UAC prompt: registers the logon task that runs the engine elevated (so remaps
  ; work in admin windows) and starts it. If declined, the engine runs without admin.
  ExecShellWait "runas" "$INSTDIR\${BRAND_SLUG}-engine.exe" "--install" SW_HIDE
  nsExec::Exec 'schtasks.exe /Query /TN "\${BRAND_SLUG}\Engine"'
  Pop $0
  StrCmp $0 "0" +2
    Exec '"$INSTDIR\${BRAND_SLUG}-engine.exe"'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Stop the engine and remove the logon task and firewall rule (needs admin: one UAC
  ; prompt). If declined, at least stop the engine so its files can be deleted.
  ExecShellWait "runas" "$INSTDIR\${BRAND_SLUG}-engine.exe" "--uninstall" SW_HIDE
  nsExec::Exec '"$INSTDIR\${BRAND_SLUG}-engine.exe" --quit'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; "Delete the application data" checkbox (unchecked by default = keep your profiles).
  StrCmp $DeleteAppDataCheckboxState "1" 0 +3
    RMDir /r "$APPDATA\${BRAND_SLUG}"
    RMDir /r "$LOCALAPPDATA\${BRAND_SLUG}"
!macroend
