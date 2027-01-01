; Installs netlane for the present user, without administrator rights.
; Built by tools/package-windows.sh, which passes VERSION, FILES and OUTPUT.
Target amd64-unicode
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "Sections.nsh"
!include "WinVer.nsh"

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\netlane"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
; Class of the hidden window in src/sys/tray.rs, and its message QUIT_REQUESTED.
!define TRAY_CLASS "netlane-tray"
!define QUIT_REQUESTED 0x8003

Name "netlane"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\netlane"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "netlane"
VIAddVersionKey "FileDescription" "netlane setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "Arif Febriana"
VIAddVersionKey "LegalCopyright" "Copyright 2026 Arif Febriana"

; Raise it together with TERMS.txt. People who agreed to this version are not asked again.
!define TERMS_VERSION 1

!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\netlane-gui.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open netlane now"
!define MUI_PAGE_HEADER_TEXT "Terms of use"
!define MUI_PAGE_HEADER_SUBTEXT "Short and in plain words. Please read them once."
!define MUI_LICENSEPAGE_TEXT_TOP "Scroll down to see all of it."
!define MUI_LICENSEPAGE_TEXT_BOTTOM "If you agree, click I Agree. Without that, netlane cannot be installed."
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipKnownTerms
!insertmacro MUI_PAGE_LICENSE "..\TERMS.txt"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function SkipKnownTerms
  ReadRegDWORD $0 HKCU "${UNINSTALL_KEY}" "TermsVersion"
  ${If} $0 = ${TERMS_VERSION}
    Abort
  ${EndIf}
FunctionEnd

; A running program cannot be replaced or deleted.
!macro CloseNetlane un
Function ${un}CloseNetlane
  again:
  FindWindow $0 "${TRAY_CLASS}"
  ${If} $0 = 0
    Return
  ${EndIf}
  SendMessage $0 ${QUIT_REQUESTED} 0 0 /TIMEOUT=2000
  StrCpy $1 0
  ${DoWhile} $1 < 20
    Sleep 250
    FindWindow $0 "${TRAY_CLASS}"
    ${If} $0 = 0
      ; The window is gone a moment before the program is.
      Sleep 1000
      Return
    ${EndIf}
    IntOp $1 $1 + 1
  ${Loop}
  ; Versions before 0.9.0 do not know the message.
  MessageBox MB_RETRYCANCEL|MB_ICONINFORMATION "netlane is still running. Right-click its icon beside the clock, choose Quit, then click Retry." /SD IDCANCEL IDRETRY again
  Abort "netlane is still running."
FunctionEnd
!macroend
!insertmacro CloseNetlane ""
!insertmacro CloseNetlane "un."

Section "netlane"
  SectionIn RO
  Call CloseNetlane
  SetOutPath "$INSTDIR"
  File "${FILES}\netlane-gui.exe"
  File "${FILES}\netlane.exe"
  File "${FILES}\README.md"
  File "${FILES}\OFL.txt"
  File "${FILES}\LICENSE"
  File "${FILES}\NOTICE"
  File "${FILES}\TERMS.txt"
  File "${FILES}\CONTRIBUTORS.md"
  File "${FILES}\THIRD-PARTY.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\netlane.lnk" "$INSTDIR\netlane-gui.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "netlane"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\netlane-gui.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Arif Febriana"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://github.com/yoyoucay/netlane"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  ; An update without a window has shown nothing, so the next setup asks.
  ${IfNot} ${Silent}
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "TermsVersion" ${TERMS_VERSION}
  ${EndIf}
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Start with Windows" AUTOSTART
  WriteRegStr HKCU "${RUN_KEY}" "netlane" '"$INSTDIR\netlane-gui.exe" --background'
SectionEnd

Section /o "Icon on the desktop" DESKTOP_ICON
  CreateShortcut "$DESKTOP\netlane.lnk" "$INSTDIR\netlane-gui.exe"
SectionEnd

; An update keeps what the player has chosen before, also in the window of netlane.
Function .onInit
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONINFORMATION "netlane needs Windows 10 or newer. Nothing was installed." /SD IDOK
    Abort
  ${EndIf}
  ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "DisplayVersion"
  ${If} $0 == ""
    Return
  ${EndIf}
  ReadRegStr $0 HKCU "${RUN_KEY}" "netlane"
  ${If} $0 == ""
    !insertmacro UnselectSection ${AUTOSTART}
  ${EndIf}
  ${If} ${FileExists} "$DESKTOP\netlane.lnk"
    !insertmacro SelectSection ${DESKTOP_ICON}
  ${EndIf}
FunctionEnd

; netlane passes /OPEN when it updates itself, see src/update.rs.
Function .onInstSuccess
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/OPEN" $1
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\netlane-gui.exe"'
  ${EndIf}
FunctionEnd

Section "un.netlane"
  SectionIn RO
  Call un.CloseNetlane
  ; Changes for the game must not outlive the program that can undo them.
  ReadEnvStr $2 "ProgramData"
  ${If} ${FileExists} "$2\netlane\applied.json"
  ${OrIf} ${FileExists} "$2\netlane\gpu.json"
    MessageBox MB_OK|MB_ICONINFORMATION "netlane has changed settings of Windows or of your graphics card for your games. It undoes them now. Windows asks for permission." /SD IDOK
    undo:
    ExecShellWait "runas" "$INSTDIR\netlane-gui.exe" "restore" SW_HIDE
    ${If} ${FileExists} "$2\netlane\applied.json"
    ${OrIf} ${FileExists} "$2\netlane\gpu.json"
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "The changes are still active. netlane stays installed until they are undone." /SD IDCANCEL IDRETRY undo
      Abort "The changes for your games are still active."
    ${EndIf}
  ${EndIf}
  remove:
  ClearErrors
  Delete "$INSTDIR\netlane-gui.exe"
  Delete "$INSTDIR\netlane.exe"
  ${If} ${Errors}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "netlane is still in use. Close it, then click Retry." /SD IDCANCEL IDRETRY remove
    Abort "netlane is still in use."
  ${EndIf}
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\OFL.txt"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\NOTICE"
  Delete "$INSTDIR\TERMS.txt"
  Delete "$INSTDIR\CONTRIBUTORS.md"
  Delete "$INSTDIR\THIRD-PARTY.txt"
  Delete "$INSTDIR\uninstall.exe"
  ; Without /r, so that a folder with files of the player stays.
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\netlane.lnk"
  Delete "$DESKTOP\netlane.lnk"
  DeleteRegValue HKCU "${RUN_KEY}" "netlane"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd

Section /o "un.Also delete my games, settings and history"
  Delete "$APPDATA\netlane\games.toml"
  Delete "$APPDATA\netlane\sessions.jsonl"
  Delete "$APPDATA\netlane\data\app.ron"
  RMDir "$APPDATA\netlane\data"
  RMDir "$APPDATA\netlane"
SectionEnd
