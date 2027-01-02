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

Name "Netlane"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\netlane"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
; The programs have much in common, and with this it is stored once.
SetCompressorDictSize 64
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Netlane"
VIAddVersionKey "FileDescription" "Netlane setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "Arif Febriana"
VIAddVersionKey "LegalCopyright" "Copyright 2026 Arif Febriana"

; Raise it together with TERMS.txt and src/about.rs. People who agreed to this version are not asked again.
!define TERMS_VERSION 3

!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\netlane-gui.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(RUN)"
!define MUI_PAGE_HEADER_TEXT "$(TERMS)"
!define MUI_PAGE_HEADER_SUBTEXT "$(TERMS_SUB)"
!define MUI_LICENSEPAGE_TEXT_TOP "$(TERMS_TOP)"
!define MUI_LICENSEPAGE_TEXT_BOTTOM "$(TERMS_BOTTOM)"
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipKnownTerms
!insertmacro MUI_PAGE_LICENSE "..\TERMS.txt"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
; The setup takes the language of Windows, and English if it does not know it.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Indonesian"

; Rules for these texts: docs/ui-text.md.
LangString RUN ${LANG_ENGLISH} "Open Netlane"
LangString RUN ${LANG_INDONESIAN} "Buka Netlane"
LangString TERMS ${LANG_ENGLISH} "Terms of use"
LangString TERMS ${LANG_INDONESIAN} "Ketentuan penggunaan"
LangString TERMS_SUB ${LANG_ENGLISH} "Read the terms before you install Netlane."
LangString TERMS_SUB ${LANG_INDONESIAN} "Baca ketentuan ini sebelum memasang Netlane. Hanya tersedia dalam bahasa Inggris."
LangString TERMS_TOP ${LANG_ENGLISH} "Scroll down to read all of the terms."
LangString TERMS_TOP ${LANG_INDONESIAN} "Gulir ke bawah untuk membaca seluruh ketentuan."
LangString TERMS_BOTTOM ${LANG_ENGLISH} "To install Netlane, you need to agree to these terms."
LangString TERMS_BOTTOM ${LANG_INDONESIAN} "Untuk memasang Netlane, Anda perlu menyetujui ketentuan ini."
LangString STILL_RUNNING ${LANG_ENGLISH} "Netlane is still running. Right-click its icon beside the clock, choose Quit Netlane, then try again."
LangString STILL_RUNNING ${LANG_INDONESIAN} "Netlane masih berjalan. Klik kanan ikonnya di samping jam, pilih Keluar dari Netlane, lalu coba lagi."
LangString IN_USE ${LANG_ENGLISH} "Netlane is still in use. Close it, then try again."
LangString IN_USE ${LANG_INDONESIAN} "Netlane masih digunakan. Tutup dulu, lalu coba lagi."
LangString AUTOSTART_NAME ${LANG_ENGLISH} "Start with Windows"
LangString AUTOSTART_NAME ${LANG_INDONESIAN} "Mulai bersama Windows"
LangString DESKTOP_NAME ${LANG_ENGLISH} "Icon on the desktop"
LangString DESKTOP_NAME ${LANG_INDONESIAN} "Ikon di desktop"
LangString LIVESTREAM_NAME ${LANG_ENGLISH} "Livestream (YouTube, Twitch)"
LangString LIVESTREAM_NAME ${LANG_INDONESIAN} "Livestream (YouTube, Twitch)"
LangString DELETE_NAME ${LANG_ENGLISH} "Delete my games, settings and history"
LangString DELETE_NAME ${LANG_INDONESIAN} "Hapus game, setelan, dan riwayat saya"
LangString TOO_OLD ${LANG_ENGLISH} "Netlane needs Windows 10 or newer. Nothing was installed."
LangString TOO_OLD ${LANG_INDONESIAN} "Netlane memerlukan Windows 10 atau yang lebih baru. Tidak ada yang dipasang."
LangString UNDO ${LANG_ENGLISH} "Netlane changed settings of Windows or your graphics card for your games. These changes are undone now, and Windows will ask for permission."
LangString UNDO ${LANG_INDONESIAN} "Netlane mengubah setelan Windows atau kartu grafis untuk game Anda. Perubahan ini akan dibatalkan sekarang, dan Windows akan meminta izin."
LangString NOT_UNDONE ${LANG_ENGLISH} "The changes for your games are still active, so Netlane wasn't uninstalled. Try again and allow the change when Windows asks."
LangString NOT_UNDONE ${LANG_INDONESIAN} "Perubahan untuk game Anda masih aktif, sehingga Netlane belum dihapus. Coba lagi dan izinkan perubahan saat Windows meminta."

Function SkipKnownTerms
  ReadRegDWORD $0 HKCU "${UNINSTALL_KEY}" "TermsVersion"
  ${If} $0 = ${TERMS_VERSION}
    Abort
  ${EndIf}
FunctionEnd

; Waits up to five seconds for the window, and leaves $0 at 0 when it is gone.
!macro CloseExtra TITLE
  FindWindow $0 "" "${TITLE}"
  ${If} $0 <> 0
    SendMessage $0 ${WM_CLOSE} 0 0 /TIMEOUT=2000
    StrCpy $1 0
    ${DoWhile} $1 < 20
      Sleep 250
      FindWindow $0 "" "${TITLE}"
      ${If} $0 = 0
        Sleep 500
        StrCpy $1 20
      ${EndIf}
      IntOp $1 $1 + 1
    ${Loop}
    ${If} $0 <> 0
      MessageBox MB_RETRYCANCEL|MB_ICONINFORMATION "$(STILL_RUNNING)" /SD IDCANCEL IDRETRY again
      Abort "$(STILL_RUNNING)"
    ${EndIf}
  ${EndIf}
!macroend

; A running program cannot be replaced or deleted.
!macro CloseNetlane un
Function ${un}CloseNetlane
  again:
  ; The extras, see src/extras.rs. One with a stream online asks the player first.
  !insertmacro CloseExtra "Netlane Screen Mirroring"
  !insertmacro CloseExtra "Netlane Livestream"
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
  MessageBox MB_RETRYCANCEL|MB_ICONINFORMATION "$(STILL_RUNNING)" /SD IDCANCEL IDRETRY again
  Abort "$(STILL_RUNNING)"
FunctionEnd
!macroend
!insertmacro CloseNetlane ""
!insertmacro CloseNetlane "un."

Section "Netlane"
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
  CreateShortcut "$SMPROGRAMS\Netlane.lnk" "$INSTDIR\netlane-gui.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Netlane"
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

Section "$(AUTOSTART_NAME)" AUTOSTART
  WriteRegStr HKCU "${RUN_KEY}" "netlane" '"$INSTDIR\netlane-gui.exe" --background'
SectionEnd

Section /o "$(DESKTOP_NAME)" DESKTOP_ICON
  CreateShortcut "$DESKTOP\Netlane.lnk" "$INSTDIR\netlane-gui.exe"
SectionEnd

; It can go on in the background after scrcpy, and then its file cannot be replaced.
!macro StopPhoneHelper
  ${If} ${FileExists} "$INSTDIR\scrcpy\adb.exe"
    nsExec::Exec /TIMEOUT=10000 '"$INSTDIR\scrcpy\adb.exe" kill-server'
    Pop $0
  ${EndIf}
!macroend

; Programs of their own, which are only there if the player wants them. See src/extras.rs.
!macro InstallMirror
  File "${FILES}\netlane-mirror.exe"
  CreateShortcut "$SMPROGRAMS\Netlane Screen Mirroring.lnk" "$INSTDIR\netlane-mirror.exe"
!macroend

; Selecting the group selects both parts.
SectionGroup /e "Screen Mirroring" MIRROR
Section /o "scrcpy (Android)" MIRROR_ANDROID
  !insertmacro StopPhoneHelper
  !insertmacro InstallMirror
  SetOutPath "$INSTDIR\scrcpy"
  File "${FILES}\scrcpy\*.*"
  SetOutPath "$INSTDIR"
SectionEnd

Section /o "UxPlay (iPhone)" MIRROR_IPHONE
  !insertmacro InstallMirror
  ; Files of an older version would be loaded too.
  RMDir /r "$INSTDIR\uxplay"
  SetOutPath "$INSTDIR\uxplay"
  File /r "${FILES}\uxplay\*.*"
  SetOutPath "$INSTDIR"
SectionEnd
SectionGroupEnd

Section /o "$(LIVESTREAM_NAME)" LIVESTREAM
  File "${FILES}\netlane-livestream.exe"
  CreateShortcut "$SMPROGRAMS\Netlane Livestream.lnk" "$INSTDIR\netlane-livestream.exe"
SectionEnd

!macro DeleteMirrorAndroid
  !insertmacro StopPhoneHelper
  RMDir /r "$INSTDIR\scrcpy"
!macroend

!macro DeleteMirrorIphone
  RMDir /r "$INSTDIR\uxplay"
  Delete "$APPDATA\netlane\uxplay.cache"
!macroend

!macro DeleteMirror
  Delete "$INSTDIR\netlane-mirror.exe"
  Delete "$SMPROGRAMS\Netlane Screen Mirroring.lnk"
!macroend

!macro DeleteLivestream
  Delete "$INSTDIR\netlane-livestream.exe"
  Delete "$SMPROGRAMS\Netlane Livestream.lnk"
  ; The keys that Windows keeps for it, see src/stream/mod.rs.
  System::Call "advapi32::CredDeleteW(w 'netlane-stream-youtube', i 1, i 0)"
  System::Call "advapi32::CredDeleteW(w 'netlane-stream-twitch', i 1, i 0)"
  System::Call "advapi32::CredDeleteW(w 'netlane-stream-other', i 1, i 0)"
!macroend

; Takes away what the player no longer wants.
Section "-Unwanted"
  ${IfNot} ${SectionIsSelected} ${MIRROR_ANDROID}
    !insertmacro DeleteMirrorAndroid
  ${EndIf}
  ${IfNot} ${SectionIsSelected} ${MIRROR_IPHONE}
    !insertmacro DeleteMirrorIphone
    ${IfNot} ${SectionIsSelected} ${MIRROR_ANDROID}
      !insertmacro DeleteMirror
    ${EndIf}
  ${EndIf}
  ${IfNot} ${SectionIsSelected} ${LIVESTREAM}
    !insertmacro DeleteLivestream
  ${EndIf}
SectionEnd

; An update keeps what the player has chosen before, also in the window of netlane.
Function .onInit
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONINFORMATION "$(TOO_OLD)" /SD IDOK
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
  ${If} ${FileExists} "$DESKTOP\Netlane.lnk"
    !insertmacro SelectSection ${DESKTOP_ICON}
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\scrcpy\scrcpy.exe"
    !insertmacro SelectSection ${MIRROR_ANDROID}
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\uxplay\uxplay.exe"
    !insertmacro SelectSection ${MIRROR_IPHONE}
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\netlane-livestream.exe"
    !insertmacro SelectSection ${LIVESTREAM}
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

Section "un.Netlane"
  SectionIn RO
  Call un.CloseNetlane
  ; Changes for the game must not outlive the program that can undo them.
  ReadEnvStr $2 "ProgramData"
  ${If} ${FileExists} "$2\netlane\applied.json"
  ${OrIf} ${FileExists} "$2\netlane\gpu.json"
  ${OrIf} ${FileExists} "$2\netlane\frames.json"
    MessageBox MB_OK|MB_ICONINFORMATION "$(UNDO)" /SD IDOK
    undo:
    ExecShellWait "runas" "$INSTDIR\netlane-gui.exe" "restore" SW_HIDE
    ${If} ${FileExists} "$2\netlane\applied.json"
    ${OrIf} ${FileExists} "$2\netlane\gpu.json"
    ${OrIf} ${FileExists} "$2\netlane\frames.json"
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(NOT_UNDONE)" /SD IDCANCEL IDRETRY undo
      Abort "$(NOT_UNDONE)"
    ${EndIf}
  ${EndIf}
  remove:
  ClearErrors
  Delete "$INSTDIR\netlane-gui.exe"
  Delete "$INSTDIR\netlane.exe"
  ${If} ${Errors}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(IN_USE)" /SD IDCANCEL IDRETRY remove
    Abort "$(IN_USE)"
  ${EndIf}
  !insertmacro DeleteMirrorAndroid
  !insertmacro DeleteMirrorIphone
  !insertmacro DeleteMirror
  !insertmacro DeleteLivestream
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
  Delete "$SMPROGRAMS\Netlane.lnk"
  Delete "$DESKTOP\Netlane.lnk"
  DeleteRegValue HKCU "${RUN_KEY}" "netlane"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd

Section /o "un.$(DELETE_NAME)"
  Delete "$APPDATA\netlane\games.toml"
  Delete "$APPDATA\netlane\sessions.jsonl"
  Delete "$APPDATA\netlane\data\app.ron"
  RMDir "$APPDATA\netlane\data"
  RMDir "$APPDATA\netlane"
SectionEnd
