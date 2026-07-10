; ============================================================================
; Brainiak NSIS Installer Hooks
; ============================================================================
; These macros are injected into the Tauri-generated NSIS installer.
;
; Features:
;   - Install type selection: Full (all modules) or Custom (pick modules)
;   - Version synchronization check during updates
;   - CLI installed to ~/.cargo/bin/brainiak.exe
;   - Terminal installed to ~/.brainiak/bin/brainiak-terminal.exe
;   - ~/.brainiak/bin added to user PATH
;   - Start Menu shortcut
;
; Registry keys:
;   HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Brainiak
;     "DisplayVersion"  - installed desktop version (set by Tauri)
;   HKCU\Software\brainiak\Brainiak
;     "CLIVersion"      - installed CLI version
;     "TerminalVersion" - installed terminal version
;     "InstallType"     - "full" or "custom"
; ============================================================================

; ── Variables for module selection ──────────────────────────────────────────
Var InstallType
Var InstallCLI
Var InstallTerminal
Var InstallDesktop
Var ChkCLI
Var ChkTerminal
Var ChkDesktop
Var LblSyncWarning

; ── String replacement helper ─────────────────────────────────────────────
; Usage: Push "string", Push "search", Push "replace", Call StrRep, Pop result
!macro StrRepMacro
  Exch $R0   ; replace
  Exch
  Exch $R1   ; search
  Exch
  Exch 2
  Exch $R2   ; string
  Push $R3
  Push $R4
  Push $R5
  Push $R6
  Push $R7
  Push $R8
  Push $R9

  StrCpy $R3 ""
  StrCpy $R4 ""
  StrCpy $R5 ""
  StrLen $R7 $R1
  StrCpy $R8 0

  loop:
    StrCpy $R9 $R2 $R7 $R8
    StrCmp $R9 $R1 found
    StrCmp $R9 "" done
    IntOp $R8 $R8 + 1
    Goto loop

  found:
    StrCpy $R9 $R2 $R8
    StrCpy $R3 "$R3$R9$R0"
    IntOp $R8 $R8 + $R7
    StrCpy $R2 $R2 "" $R8
    StrCpy $R8 0
    Goto loop

  done:
    StrCpy $R3 "$R3$R2"

  StrCpy $R0 $R3
  Pop $R9
  Pop $R8
  Pop $R7
  Pop $R6
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Exch $R0
!macroend

!ifndef StrRep
  !define StrRep "!insertmacro StrRepMacro"
!endif

Function StrRep
  !insertmacro StrRepMacro
FunctionEnd

Function un.StrRep
  !insertmacro StrRepMacro
FunctionEnd


; ============================================================================
; NSIS_HOOK_PREINSTALL — runs before files are copied
; ============================================================================
; Shows a custom page to select which modules to install.
; If upgrading, checks version synchronization and warns if mismatched.
!macro NSIS_HOOK_PREINSTALL
  ; Default: install everything
  StrCpy $InstallType "full"
  StrCpy $InstallCLI "1"
  StrCpy $InstallTerminal "1"
  StrCpy $InstallDesktop "1"

  ; ── Check for existing installation ────────────────────────────────────
  ; Tauri writes DisplayVersion to the Windows uninstall registry key
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Brainiak" "DisplayVersion"
  ReadRegStr $1 HKCU "Software\brainiak\Brainiak" "CLIVersion"
  ReadRegStr $2 HKCU "Software\brainiak\Brainiak" "TerminalVersion"

  StrCmp $0 "" fresh_install 0

  ; ── Existing installation detected — this is an update ─────────────────
  ; Show module selection dialog with version sync info
  nsDialogs::Create 1018
  Pop $R0

  ${NSD_CreateLabel} 0 0 100% 40u "Brainiak is already installed.$\r$\n$\r$\nInstalled versions:$\r$\n  Desktop: $0$\r$\n  CLI: $1$\r$\n  Terminal: $2"
  Pop $R0

  ; Check if versions are synchronized
  StrCpy $R3 ""
  StrCmp $0 $1 0 sync_mismatch
  StrCmp $1 $2 0 sync_mismatch
  StrCpy $R3 "All modules are synchronized (v$0)."
  Goto sync_check_done

  sync_mismatch:
  StrCpy $R3 "WARNING: Module versions are NOT synchronized!$\r$\nThis update will sync all selected modules to the same version."

  sync_check_done:
  ${NSD_CreateLabel} 0 50u 100% 32u "$R3"
  Pop $LblSyncWarning
  ; Set warning color to red if mismatched
  StrCmp $R3 "All modules are synchronized (v$0)." +4 0
  CreateFont $R4 "MS Shell Dlg" 8 700
  SendMessage $LblSyncWarning ${WM_SETFONT} $R4 0
  SetCtlColors $LblSyncWarning FF0000 transparent

  ${NSD_CreateLabel} 0 90u 100% 12u "Select modules to install/update:"
  Pop $R0

  ${NSD_CreateCheckbox} 10u 110u 100% 12u "Desktop (Brainiak Dashboard)"
  Pop $ChkDesktop
  ${NSD_SetState} $ChkDesktop ${BST_CHECKED}

  ${NSD_CreateCheckbox} 10u 130u 100% 12u "CLI (brainiak command-line tool)"
  Pop $ChkCLI
  ${NSD_SetState} $ChkCLI ${BST_CHECKED}

  ${NSD_CreateCheckbox} 10u 150u 100% 12u "Terminal (brainiak-terminal)"
  Pop $ChkTerminal
  ${NSD_SetState} $ChkTerminal ${BST_CHECKED}

  ${NSD_CreateLabel} 0 180u 100% 16u "Note: It is recommended to keep all modules$\r$\nat the same version for compatibility."
  Pop $R0

  nsDialogs::Show

  ; Read checkbox states after dialog closes
  ${NSD_GetState} $ChkDesktop $InstallDesktop
  ${NSD_GetState} $ChkCLI $InstallCLI
  ${NSD_GetState} $ChkTerminal $InstallTerminal

  ; Determine install type
  StrCmp $InstallDesktop "1" 0 custom_install
  StrCmp $InstallCLI "1" 0 custom_install
  StrCmp $InstallTerminal "1" 0 custom_install
  StrCpy $InstallType "full"
  Goto preinstall_done

  custom_install:
  StrCpy $InstallType "custom"

  Goto preinstall_done

  fresh_install:
  ; Fresh install — default to full, no dialog needed
  ; (Tauri's standard install flow handles this)

  preinstall_done:
!macroend


; ============================================================================
; NSIS_HOOK_POSTINSTALL — runs after files are copied
; ============================================================================
; Installs selected modules to their target directories.
!macro NSIS_HOOK_POSTINSTALL
  ReadEnvStr $0 "USERPROFILE"

  ; ── Install CLI (if selected) ──────────────────────────────────────────
  StrCmp $InstallCLI "1" 0 skip_cli
    DetailPrint "Installing brainiak CLI to ~/.cargo/bin..."
    StrCpy $1 "$0\.cargo\bin"
    CreateDirectory "$1"
    CopyFiles /SILENT "$INSTDIR\bin\brainiak.exe" "$1\brainiak.exe"
    DetailPrint "  CLI installed to $1\brainiak.exe"

    ; Write CLI version to registry (same as desktop version)
    ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Brainiak" "DisplayVersion"
    WriteRegStr HKCU "Software\brainiak\Brainiak" "CLIVersion" "$R0"
  skip_cli:

  ; ── Install Terminal (if selected) ──────────────────────────────────────
  StrCmp $InstallTerminal "1" 0 skip_terminal
    DetailPrint "Installing brainiak-terminal to ~/.brainiak/bin..."
    StrCpy $2 "$0\.brainiak\bin"
    CreateDirectory "$2"
    CopyFiles /SILENT "$INSTDIR\bin\brainiak-terminal.exe" "$2\brainiak-terminal.exe"
    DetailPrint "  Terminal installed to $2\brainiak-terminal.exe"

    ; Add ~/.brainiak/bin to user PATH (using StrRep for reliable check)
    ReadRegStr $3 HKCU "Environment" "PATH"
    ; Wrap PATH with semicolons for reliable substring matching
    StrCpy $4 ";$3;"
    Push $4
    Push ";$2;"
    Push ""
    Call StrRep
    Pop $5
    StrCmp $5 $4 0 path_already_exists
      ; Path not found in PATH, append it
      StrCpy $3 "$3;$2"
      WriteRegExpandStr HKCU "Environment" "PATH" "$3"
      DetailPrint "  Added $2 to user PATH"
      SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
      Goto path_done
    path_already_exists:
      DetailPrint "  ~/.brainiak/bin already in PATH"
    path_done:

    ; Write Terminal version to registry (same as desktop version)
    ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Brainiak" "DisplayVersion"
    WriteRegStr HKCU "Software\brainiak\Brainiak" "TerminalVersion" "$R0"
  skip_terminal:

  ; ── Write install type to registry ──────────────────────────────────────
  WriteRegStr HKCU "Software\brainiak\Brainiak" "InstallType" "$InstallType"

  ; ── Create Start Menu shortcut (if Desktop selected) ────────────────────
  StrCmp $InstallDesktop "1" 0 skip_shortcut
    DetailPrint "Creating shortcuts..."
    CreateShortcut "$SMPROGRAMS\Brainiak.lnk" "$INSTDIR\brainiak-desktop.exe" "" "$INSTDIR\brainiak-desktop.exe" 0
    DetailPrint "  Start Menu shortcut created"
  skip_shortcut:

  ; ── Version sync summary ────────────────────────────────────────────────
  ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Brainiak" "DisplayVersion"
  ReadRegStr $R1 HKCU "Software\brainiak\Brainiak" "CLIVersion"
  ReadRegStr $R2 HKCU "Software\brainiak\Brainiak" "TerminalVersion"
  DetailPrint ""
  DetailPrint "=== Installation Summary ==="
  DetailPrint "  Install type: $InstallType"
  DetailPrint "  Desktop:  $R0"
  StrCmp $InstallCLI "1" 0 +2
  DetailPrint "  CLI:      $R1"
  StrCmp $InstallTerminal "1" 0 +2
  DetailPrint "  Terminal: $R2"
  DetailPrint "============================="

  ; ── Warn if custom install with version mismatch ────────────────────────
  StrCmp $InstallType "full" postinstall_done 0
  StrCmp $InstallCLI "1" 0 check_terminal_sync
  StrCmp $R1 $R0 0 warn_mismatch
  check_terminal_sync:
  StrCmp $InstallTerminal "1" 0 postinstall_done
  StrCmp $R2 $R0 0 warn_mismatch
  Goto postinstall_done

  warn_mismatch:
  DetailPrint ""
  DetailPrint "WARNING: Module versions are not synchronized!"
  DetailPrint "  Desktop=$R0, CLI=$R1, Terminal=$R2"
  DetailPrint "  Please reinstall all modules to ensure compatibility."
  MessageBox MB_ICONEXCLAMATION|MB_OK "Module version mismatch detected!$\r$\n$\r$\nSome modules were not updated and may be at a different version.$\r$\nFor best compatibility, install all modules at the same version."

  postinstall_done:
!macroend


; ============================================================================
; NSIS_HOOK_POSTUNINSTALL — runs after files are removed
; ============================================================================
!macro NSIS_HOOK_POSTUNINSTALL
  ReadEnvStr $0 "USERPROFILE"

  ; ── Remove CLI ──────────────────────────────────────────────────────────
  DetailPrint "Removing brainiak CLI..."
  StrCpy $1 "$0\.cargo\bin\brainiak.exe"
  IfFileExists "$1" 0 +2
    Delete "$1"
  DetailPrint "  Removed $1"

  ; ── Remove Terminal ──────────────────────────────────────────────────────
  DetailPrint "Removing brainiak-terminal..."
  StrCpy $2 "$0\.brainiak\bin\brainiak-terminal.exe"
  IfFileExists "$2" 0 +2
    Delete "$2"
  DetailPrint "  Removed $2"

  ; ── Remove ~/.brainiak/bin from PATH ────────────────────────────────────
  StrCpy $5 "$0\.brainiak\bin"
  ReadRegStr $3 HKCU "Environment" "PATH"

  Push "$3"
  Push ";$5"
  Push ""
  Call un.StrRep
  Pop $3

  Push "$3"
  Push "$5;"
  Push ""
  Call un.StrRep
  Pop $3

  Push "$3"
  Push "$5"
  Push ""
  Call un.StrRep
  Pop $3

  WriteRegExpandStr HKCU "Environment" "PATH" "$3"
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
  DetailPrint "  Removed $5 from user PATH"

  ; ── Remove Start Menu shortcut ──────────────────────────────────────────
  Delete "$SMPROGRAMS\Brainiak.lnk"
  DetailPrint "  Removed Start Menu shortcut"

  ; ── Clean up registry version keys ──────────────────────────────────────
  DeleteRegValue HKCU "Software\brainiak\Brainiak" "CLIVersion"
  DeleteRegValue HKCU "Software\brainiak\Brainiak" "TerminalVersion"
  DeleteRegValue HKCU "Software\brainiak\Brainiak" "InstallType"

  DetailPrint "Brainiak CLI and Terminal removed."
!macroend
