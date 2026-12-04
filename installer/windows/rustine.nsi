; Rustine for Windows: a per-user installer, built with NSIS (makensis) on
; Linux or Windows. See the Makefile's "installer" target.
;
;   makensis -INPUTCHARSET UTF8 -DVERSION=0.3.0 -DROOT=/path/to/repository \
;            -DGAME=/path/of/the/game -DOUT=/path/setup.exe \
;            [-DNOTICES=/path/THIRD-PARTY-NOTICES.txt] rustine.nsi
;
; GAME is where the Windows game was exported (scripts/game.sh): its
; executable, rustine.exe, and the library of its Rust, rustine_godot.dll.
;
; Nothing here needs administrator rights: the game goes to
; %LOCALAPPDATA%\Programs\Rustine and its uninstall entry to the user's own
; registry. That is also what lets the game update itself:
;
;   rustine-setup.exe /S /UPDATE /STAY
;
; installs silently over a game that stays open: a running executable
; cannot be written over, but it can be renamed, so it is moved aside
; (rustine.old.exe) and the new one put in its place; so is the library
; it runs (rustine_godot.dll.old). The installer says
; how far it is in a file next to itself (install.progress, 0 to 100),
; leaves the desktop alone and starts nothing: the game shows the progress
; and starts the new one when its player says so. The new game removes
; what was moved aside.
;
;   rustine-setup.exe /S /UPDATE
;
; is what games up to 0.16 run: it waits for the game to close, replaces
; it and starts it again.
;
; Anywhere but over a game that stays open, the installer, and the
; uninstaller, first ask a game that runs to quit, the way a game started
; while it runs asks it to come to the front (crates/game/src/instance.rs):
; a game put away in the notification area is out of sight. Older games
; do not hear it: they are waited for.

Unicode true
Target amd64-unicode
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!ifndef VERSION
  !error "VERSION is not set: makensis -DVERSION=x.y.z ..."
!endif
!ifndef GAME
  !error "GAME is not set: makensis -DGAME=/path/of/the/game ..."
!endif
!ifndef OUT
  !define OUT "rustine-setup-${VERSION}.exe"
!endif
; The repository, for the icon and the licence.
!ifndef ROOT
  !define ROOT "../.."
!endif

!define APP "Rustine"
!define ICON "${ROOT}/godot/icon.ico"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"
!define SETTINGS_KEY "Software\${APP}"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
; The name and the picture the game's notifications go under, which it
; says there itself (crates/game/src/registry.rs).
!define APP_ID_KEY "Software\Classes\AppUserModelId\${APP}"
; How long an update waits for the running game to close, in half seconds.
!define CLOSE_TRIES 60
; Where the game holds its lock and hears what is asked of it, beside its
; logs (crates/game/src/instance.rs).
!define GAME_DATA "$LOCALAPPDATA\${APP}\data"

Name "${APP}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "${SETTINGS_KEY}" "InstallDir"
BrandingText "${APP} ${VERSION}"
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APP} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "GPL-3.0-or-later"

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\rustine.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(RunGame)"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
; The installer speaks the language of Windows when it is one of these, and
; the first of them otherwise.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "German"

LangString RunGame ${LANG_ENGLISH} "Start ${APP}"
LangString RunGame ${LANG_FRENCH} "Lancer ${APP}"
LangString RunGame ${LANG_GERMAN} "${APP} starten"
LangString StillOpen ${LANG_ENGLISH} "${APP} is still open."
LangString StillOpen ${LANG_FRENCH} "${APP} est encore ouvert."
LangString StillOpen ${LANG_GERMAN} "${APP} ist noch geöffnet."
LangString CloseThenRetry ${LANG_ENGLISH} "${APP} is still open. Close the game, then try again."
LangString CloseThenRetry ${LANG_FRENCH} "${APP} est encore ouvert. Ferme le jeu, puis réessaie."
LangString CloseThenRetry ${LANG_GERMAN} "${APP} ist noch geöffnet. Schließe das Spiel und versuch es dann noch einmal."
; The name of the lighter-graphics shortcut; the website names it too.
LangString LightMode ${LANG_ENGLISH} "light mode"
LangString LightMode ${LANG_FRENCH} "mode léger"
LangString LightMode ${LANG_GERMAN} "leichter Modus"

; That shortcut under each of its names: an update may run in another
; language than the installation did.
!macro DeleteLightShortcuts
  Delete "$SMPROGRAMS\${APP}\${APP} (light mode).lnk"
  Delete "$SMPROGRAMS\${APP}\${APP} (mode léger).lnk"
  Delete "$SMPROGRAMS\${APP}\${APP} (leichter Modus).lnk"
!macroend

Var Update
Var Stay

Function .onInit
  ; /UPDATE: the game is updating itself. /STAY: and stays open meanwhile.
  StrCpy $Update "0"
  StrCpy $Stay "0"
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $Update "1"
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/STAY" $1
  ${IfNot} ${Errors}
    StrCpy $Stay "1"
  ${EndIf}
FunctionEnd

; Says how far the installation is, for the game that waits for it.
!macro Mark PERCENT
  ${If} $Stay == "1"
    ClearErrors
    FileOpen $9 "$EXEDIR\install.progress" w
    ${IfNot} ${Errors}
      FileWrite $9 "${PERCENT}"
      FileClose $9
    ${EndIf}
  ${EndIf}
!macroend

; Moves the executable of a game that runs out of the way of the new one.
; One left by an earlier update goes first: that game has long closed.
Function MoveGameAside
  Delete "$INSTDIR\rustine.old.exe"
  ${If} ${FileExists} "$INSTDIR\rustine.exe"
    ClearErrors
    Rename "$INSTDIR\rustine.exe" "$INSTDIR\rustine.old.exe"
    ${If} ${Errors}
      SetErrorLevel 3
      Abort "$(StillOpen)"
    ${EndIf}
  ${EndIf}
FunctionEnd

; What the installer and the uninstaller both do (the uninstaller's own
; functions are named "un.").
!macro GameFunctions UN
; Asks a game that runs from here to quit. One that does not run is asked
; nothing: an ask nobody hears waits for the next game, which lets it go.
Function ${UN}AskGameToQuit
  ${IfNot} ${FileExists} "$INSTDIR\rustine.exe"
    Return
  ${EndIf}
  ClearErrors
  FileOpen $0 "$INSTDIR\rustine.exe" a
  ${IfNot} ${Errors}
    FileClose $0
    Return
  ${EndIf}
  ; Written whole, then put in place: the game never reads it half done.
  ClearErrors
  FileOpen $0 "${GAME_DATA}\instance.ask.setup" w
  ${If} ${Errors}
    Return
  ${EndIf}
  FileWrite $0 "quit"
  FileClose $0
  Delete "${GAME_DATA}\instance.ask"
  Rename "${GAME_DATA}\instance.ask.setup" "${GAME_DATA}\instance.ask"
FunctionEnd

; Waits until rustine.exe can be written: a running game holds it.
Function ${UN}WaitForGame
  StrCpy $1 0
  ${Do}
    ${IfNot} ${FileExists} "$INSTDIR\rustine.exe"
      ${ExitDo}
    ${EndIf}
    ClearErrors
    FileOpen $0 "$INSTDIR\rustine.exe" a
    ${IfNot} ${Errors}
      FileClose $0
      ${ExitDo}
    ${EndIf}
    IntOp $1 $1 + 1
    ${If} $1 > ${CLOSE_TRIES}
      ; Nobody to ask during a silent update: give up, the game will try
      ; again at its next start.
      ${If} ${Silent}
        SetErrorLevel 2
        Abort "$(StillOpen)"
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(CloseThenRetry)" IDRETRY +3
      SetErrorLevel 2
      Abort "$(StillOpen)"
      StrCpy $1 0
    ${EndIf}
    Sleep 500
  ${Loop}
FunctionEnd
!macroend
!insertmacro GameFunctions ""
!insertmacro GameFunctions "un."

; A library the game runs. The game that stays open during an update is
; using the one that is there: like the game itself, it is then moved
; aside, and the new game removes it (or the next update does).
!macro Library NAME
  Delete "$INSTDIR\${NAME}.old"
  ClearErrors
  File "/oname=${NAME}" "${GAME}/${NAME}"
  ${If} ${Errors}
    Rename "$INSTDIR\${NAME}" "$INSTDIR\${NAME}.old"
    ClearErrors
    File "/oname=${NAME}" "${GAME}/${NAME}"
    ${If} ${Errors}
      ${If} $Stay == "1"
        ; Back to the game that was there, and to its library.
        Delete "$INSTDIR\rustine.exe"
        Rename "$INSTDIR\rustine.old.exe" "$INSTDIR\rustine.exe"
        Delete "$INSTDIR\${NAME}"
        Rename "$INSTDIR\${NAME}.old" "$INSTDIR\${NAME}"
      ${EndIf}
      SetErrorLevel 3
      Abort
    ${EndIf}
  ${EndIf}
!macroend

; A file of an older game that is not part of this one. One that the game
; staying open is using is moved aside, as above.
!macro Gone NAME
  Delete "$INSTDIR\${NAME}.old"
  Delete "$INSTDIR\${NAME}"
  ${If} ${FileExists} "$INSTDIR\${NAME}"
    Rename "$INSTDIR\${NAME}" "$INSTDIR\${NAME}.old"
  ${EndIf}
!macroend

; What the games up to 0.26 built with NVIDIA DLSS left beside themselves.
!macro NoDlss
  !insertmacro Gone "nvngx_dlss.dll"
  !insertmacro Gone "nvngx_dlssd.dll"
  Delete "$INSTDIR\NVIDIA-DLSS-LICENSE.txt"
  Delete "$INSTDIR\NVIDIA-DLSS-NOTICES.txt"
!macroend

Section "${APP}"
  !insertmacro Mark 5
  ${If} $Stay == "1"
    Call MoveGameAside
  ${Else}
    Call AskGameToQuit
    Call WaitForGame
  ${EndIf}
  !insertmacro Mark 15
  SetOutPath "$INSTDIR"
  ; A game that could not be written is said, not asked about: nobody is
  ; there to answer during an update.
  SetOverwrite try
  ClearErrors
  File "/oname=rustine.exe" "${GAME}/rustine.exe"
  ${If} ${Errors}
    ${If} $Stay == "1"
      ; Back to the game that was there.
      Delete "$INSTDIR\rustine.exe"
      Rename "$INSTDIR\rustine.old.exe" "$INSTDIR\rustine.exe"
    ${EndIf}
    SetErrorLevel 3
    Abort
  ${EndIf}
  !insertmacro Library "rustine_godot.dll"
  ; Over a game that had DLSS: nothing of NVIDIA's stays.
  !insertmacro NoDlss
  SetOverwrite on
  !insertmacro Mark 75
  File "/oname=LICENSE.txt" "${ROOT}/LICENSE"
!ifdef NOTICES
  File "/oname=THIRD-PARTY-NOTICES.txt" "${NOTICES}"
!endif
  WriteUninstaller "$INSTDIR\uninstall.exe"
  !insertmacro Mark 85

  CreateDirectory "$SMPROGRAMS\${APP}"
  CreateShortcut "$SMPROGRAMS\${APP}\${APP}.lnk" "$INSTDIR\rustine.exe"
  ; For a computer the full graphics are too much for.
  !insertmacro DeleteLightShortcuts
  CreateShortcut "$SMPROGRAMS\${APP}\${APP} ($(LightMode)).lnk" "$INSTDIR\rustine.exe" "--low"
  ${If} $Update == "0"
    CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\rustine.exe"
  ${EndIf}
  !insertmacro Mark 92

  WriteRegStr HKCU "${SETTINGS_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\rustine.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"
  !insertmacro Mark 100
SectionEnd

Function .onInstSuccess
  ; An update started from a game that closed goes back to the game. One
  ; that stayed open starts the new game itself, when its player says so.
  ${If} $Update == "1"
  ${AndIf} $Stay == "0"
    Exec '"$INSTDIR\rustine.exe"'
  ${EndIf}
FunctionEnd

; The player's settings and logs (%APPDATA%\Rustine, %LOCALAPPDATA%\Rustine)
; are theirs: uninstalling leaves them.
Section "Uninstall"
  Call un.AskGameToQuit
  Call un.WaitForGame
  Delete "$INSTDIR\rustine.exe"
  Delete "$INSTDIR\rustine.old.exe"
  Delete "$INSTDIR\rustine_godot.dll"
  Delete "$INSTDIR\rustine_godot.dll.old"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  !insertmacro NoDlss
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}\${APP}.lnk"
  !insertmacro DeleteLightShortcuts
  RMDir "$SMPROGRAMS\${APP}"
  Delete "$DESKTOP\${APP}.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${SETTINGS_KEY}"
  ; The game's start with the computer, which it wrote where its settings
  ; asked for it (crates/game/src/autostart.rs).
  DeleteRegValue HKCU "${RUN_KEY}" "${APP}"
  DeleteRegKey HKCU "${APP_ID_KEY}"
SectionEnd
