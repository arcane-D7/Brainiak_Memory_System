; ============================================================================
; Brainiak NSIS Installer Hooks
; ============================================================================
; These macros are injected into the Tauri-generated NSIS installer.
;
; NSIS_HOOK_POSTINSTALL: After files are copied, installs the CLI and
;   Terminal binaries to ~/.cargo/bin and ~/.brainiak/bin respectively,
;   and adds ~/.brainiak/bin to the user's PATH.
;
; NSIS_HOOK_POSTUNINSTALL: After uninstall, removes the copied binaries
;   and cleans up the PATH entry.
; ============================================================================

!macro NSIS_HOOK_POSTINSTALL
  ; ── Install brainiak CLI to ~/.cargo/bin ──────────────────────────────
  DetailPrint "Installing brainiak CLI to ~/.cargo/bin..."

  ; Get the user's home directory
  ReadEnvStr $0 "USERPROFILE"
  StrCpy $1 "$0\.cargo\bin"

  ; Create ~/.cargo/bin if it doesn't exist
  CreateDirectory "$1"

  ; Copy CLI binary from the bundled resources
  CopyFiles /SILENT "$INSTDIR\bin\brainiak.exe" "$1\brainiak.exe"
  DetailPrint "  CLI installed to $1\brainiak.exe"

  ; ── Install brainiak-terminal to ~/.brainiak/bin ─────────────────────
  DetailPrint "Installing brainiak-terminal to ~/.brainiak/bin..."

  StrCpy $2 "$0\.brainiak\bin"
  CreateDirectory "$2"

  CopyFiles /SILENT "$INSTDIR\bin\brainiak-terminal.exe" "$2\brainiak-terminal.exe"
  DetailPrint "  Terminal installed to $2\brainiak-terminal.exe"

  ; ── Add ~/.brainiak/bin to user PATH ──────────────────────────────────
  DetailPrint "Adding ~/.brainiak/bin to user PATH..."

  ; Read current user PATH
  ReadRegStr $3 HKCU "Environment" "PATH"

  ; Check if the directory is already in PATH
  StrCpy $4 0
  StrLen $5 $2
  loop:
    StrCpy $6 $3 $5 $4
    StrCmp $6 $2 found_in_path 0
    IntOp $4 $4 + 1
    IntCmp $4 $5 not_in_path not_in_path loop
  found_in_path:
    DetailPrint "  ~/.brainiak/bin already in PATH"
    Goto path_done
  not_in_path:
    ; Append to PATH
    StrCpy $3 "$3;$2"
    WriteRegExpandStr HKCU "Environment" "PATH" "$3"
    DetailPrint "  Added $2 to user PATH"
    ; Broadcast WM_SETTINGCHANGE so other apps pick up the new PATH
    SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
  path_done:

  ; ── Create Start Menu shortcuts ───────────────────────────────────────
  DetailPrint "Creating shortcuts..."
  CreateShortcut "$SMPROGRAMS\Brainiak.lnk" "$INSTDIR\brainiak-desktop.exe" "" "$INSTDIR\brainiak-desktop.exe" 0
  DetailPrint "  Start Menu shortcut created"

  DetailPrint "Brainiak CLI and Terminal installed successfully."
!macroend


!macro NSIS_HOOK_POSTUNINSTALL
  ; ── Remove brainiak CLI from ~/.cargo/bin ─────────────────────────────
  DetailPrint "Removing brainiak CLI..."

  ReadEnvStr $0 "USERPROFILE"
  StrCpy $1 "$0\.cargo\bin\brainiak.exe"

  IfFileExists "$1" 0 +2
    Delete "$1"
  DetailPrint "  Removed $1"

  ; ── Remove brainiak-terminal from ~/.brainiak/bin ────────────────────
  StrCpy $2 "$0\.brainiak\bin\brainiak-terminal.exe"

  IfFileExists "$2" 0 +2
    Delete "$2"
  DetailPrint "  Removed $2"

  ; ── Remove ~/.brainiak/bin from user PATH ────────────────────────────
  ReadRegStr $3 HKCU "Environment" "PATH"

  ; Use NSIS string replacement to remove the path entry
  StrCpy $4 "$2"                          ; full path to terminal exe
  StrCpy $5 "$0\.brainiak\bin"            ; directory to remove from PATH

  ; Simple approach: if the dir is in PATH, remove it
  Push "$3"                               ; original string
  Push ";$5"                              ; search for ;dir
  Push ""                                 ; replace with nothing
  Call StrRep
  Pop $3

  Push "$3"
  Push "$5;"
  Push ""
  Call StrRep
  Pop $3

  Push "$3"
  Push "$5"
  Push ""
  Call StrRep
  Pop $3

  WriteRegExpandStr HKCU "Environment" "PATH" "$3"
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
  DetailPrint "  Removed $5 from user PATH"

  ; ── Remove Start Menu shortcut ────────────────────────────────────────
  Delete "$SMPROGRAMS\Brainiak.lnk"
  DetailPrint "  Removed Start Menu shortcut"

  DetailPrint "Brainiak CLI and Terminal removed."
!macroend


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
