; An install whose files were deleted by hand, without its uninstaller, still
; has its keys in the registry. The generated script then offers "Uninstall
; before installing", which runs an uninstaller that isn't there and ends in
; "Unable to uninstall" (PageReinstall and PageLeaveReinstall, installer.nsi
; lines 188 to 381 at tauri-cli-v2.11.4, read 6 November 2026). So before
; that page, an install that is gone is forgotten: when neither its
; uninstaller nor its main program is where its keys say, the keys an
; install writes (lines 682 to 718) are removed as the uninstaller removes
; them (lines 853 to 879). An install on a drive that isn't there now, such
; as an external one unplugged, is left alone. The page then finds nothing (lines 217 to 220),
; the installer goes on as a fresh install, and Windows' list of installed
; apps loses the dead entry. No file or folder is touched. An install still
; there, Omoio's own updates (/UPDATE) and a silent install go as before.
;
; Modern UI 2 runs MUI_CUSTOMFUNCTION_GUIINIT from its own .onGUIInit, just
; before the first page shows, and the define has to come before the
; language macros (NSIS Modern UI 2 readme, "General Custom Functions"),
; which this file does: it is included at line 35, the languages at line
; 470, and the template sets no GUIINIT of its own. .onInit has already run
; by then, so SHCTX is this user's part of the registry (line 497).
;
; This file is included before the template defines its key names (lines 40
; to 68), so they are spelled out here, from productName and publisher in
; tauri.conf.json, and NSIS_HOOK_PREINSTALL stops the build if they ever
; differ from the template's.

!define MUI_CUSTOMFUNCTION_GUIINIT ForgetGoneInstall
; A test script names keys of its own first, so it never touches Omoio's.
!ifndef OMOIO_UNINSTKEY
  !define OMOIO_UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Omoio"
  !define OMOIO_MANUKEY "Software\Omoio"
  !define OMOIO_MANUPRODUCTKEY "Software\Omoio\Omoio"
!endif

Function ForgetGoneInstall
  ${If} ${Silent}
    Return
  ${EndIf}
  Push $0
  Push $1
  Push $2
  Push $3
  ClearErrors
  ${GetOptions} $CMDLINE "/UPDATE" $0
  ${If} ${Errors}
    ReadRegStr $0 SHCTX "${OMOIO_UNINSTKEY}" "UninstallString"
    ReadRegStr $1 SHCTX "${OMOIO_UNINSTKEY}" "InstallLocation"
    ReadRegStr $2 SHCTX "${OMOIO_UNINSTKEY}" "MainBinaryName"
    ; Both paths are written in quotes (lines 702 and 703).
    ${WordReplace} $0 '"' "" "+" $0
    ${WordReplace} $1 '"' "" "+" $1
    ${GetRoot} $1 $3
    ${If} $0 != ""
    ${AndIf} $1 != ""
    ${AndIf} $2 != ""
    ${AndIf} ${FileExists} "$3\*.*"
    ${AndIfNot} ${FileExists} "$0"
    ${AndIfNot} ${FileExists} "$1\$2"
      DeleteRegKey SHCTX "${OMOIO_UNINSTKEY}"
      DeleteRegKey SHCTX "${OMOIO_MANUPRODUCTKEY}"
      DeleteRegKey /ifempty SHCTX "${OMOIO_MANUKEY}"
    ${EndIf}
  ${EndIf}
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

!macro NSIS_HOOK_PREINSTALL
  !if "${OMOIO_UNINSTKEY}${OMOIO_MANUKEY}${OMOIO_MANUPRODUCTKEY}" != "${UNINSTKEY}${MANUKEY}${MANUPRODUCTKEY}"
    !error "installer-hooks.nsh names other registry keys than the installer writes"
  !endif
!macroend

; Uninstall behaviour, which the generated script gets wrong for this app in
; two ways.
;
; First, it deletes the executable and then calls RMDir without /r, which only
; removes an empty folder. Omoio keeps the emulators it downloaded inside its
; own install folder, so that call fails quietly and leaves them behind. With
; Omoio installed in another folder they still sit in $LOCALAPPDATA\Omoio,
; which is where every one of them goes, so its folders there go by name.
;
; Second, the "delete application data" checkbox removes $APPDATA\<bundle id>,
; and this app stores nothing there. Its library, save backups, logs and cover
; art live in $APPDATA\Omoio, so ticking the box removed nothing at all while
; telling the user otherwise.
;
; The emulators hold the games' own saves (RPCS3's dev_hdd0, Cemu's
; portable\mlc01) and the user's Wii U keys, so they go only with the user's
; other things, when the checkbox that already exists is ticked. Left unticked,
; they stay for a reinstall to find.
;
; Figures lent for a duel are never kept, so any still there go either way,
; by the name Omoio gives them (duel_loans.rs). Their folder goes if that
; empties it.
;
; The user's games are never touched. The install folder is one the user can
; type, and a games folder can be made inside it, so what goes goes by name:
; each folder and file here is one Omoio makes. The emulators are always in
; $LOCALAPPDATA\Omoio, wherever Omoio itself was installed. An RMDir without
; /r removes a folder only once it is empty.
;
; RPCS3 finds games by itself in the games folder inside its own, so that one
; may hold the player's, and only what RPCS3 puts in it goes.
;
; Up to 0.4.0 the games folder could be chosen inside one of Omoio's own.
; Omoio leaves a file in each that holds games (own_folders.rs), and such a
; folder stays whole.
!define OMOIO_HOLDS_GAMES "holds-your-games.txt"

!macro OMOIO_REMOVE_FOLDER folder
  ${IfNot} ${FileExists} "${folder}\${OMOIO_HOLDS_GAMES}"
    RMDir /r "${folder}"
  ${EndIf}
!macroend

; The desktop shortcuts to games that Omoio made (src/start_game.rs) run its
; main program, so any shortcut there that does goes with it. The template
; removes only Omoio's own (lines 842 to 848). IsShortcutTarget, the
; template's (utils.nsh, line 160), uses $0 to $3.
;
; The installer's "Uninstall before installing", chosen from the start in an
; upgrade run by hand, starts this uninstaller too, without /UPDATE (lines 348
; to 361), and only Omoio's own shortcuts are made again after it. It gives
; _?=, which NSIS takes off the command line but which has the uninstaller run
; where it is, as uninstall.exe. Run any other way, it runs as a copy of
; itself in the temp folder, Un.exe (both seen in a test build with NSIS 3.11,
; 22 December 2026). So under its own name it leaves the games' shortcuts,
; unless the library they start games from goes as well.
!macro OMOIO_REMOVE_GAME_SHORTCUTS desktop program
  FindFirst $4 $5 "${desktop}\*.lnk"
  ${DoUntil} $5 == ""
    !insertmacro IsShortcutTarget "${desktop}\$5" "${program}"
    Pop $0
    ${If} $0 = 1
      Delete "${desktop}\$5"
    ${EndIf}
    FindNext $4 $5
  ${Loop}
  FindClose $4
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    SetShellVarContext current
    ${If} $EXEFILE != "uninstall.exe"
    ${OrIf} $DeleteAppDataCheckboxState = 1
      !insertmacro OMOIO_REMOVE_GAME_SHORTCUTS "$DESKTOP" "$INSTDIR\${MAINBINARYNAME}.exe"
    ${EndIf}

    Delete "$APPDATA\Omoio\duel-loans\omoio-loan-*.sky"
    RMDir "$APPDATA\Omoio\duel-loans"

    ${If} $DeleteAppDataCheckboxState = 1
      ${IfNot} ${FileExists} "$LOCALAPPDATA\Omoio\rpcs3\${OMOIO_HOLDS_GAMES}"
        RMDir /r "$LOCALAPPDATA\Omoio\rpcs3\games\shortcuts"
        Delete "$LOCALAPPDATA\Omoio\rpcs3\games\Disc Games Can Be Put Here For Automatic Detection.txt"
        FindFirst $0 $1 "$LOCALAPPDATA\Omoio\rpcs3\*"
        ${DoUntil} $1 == ""
          ${If} $1 != "."
          ${AndIf} $1 != ".."
          ${AndIf} $1 != "games"
            RMDir /r "$LOCALAPPDATA\Omoio\rpcs3\$1"
            Delete "$LOCALAPPDATA\Omoio\rpcs3\$1"
          ${EndIf}
          FindNext $0 $1
        ${Loop}
        FindClose $0
        RMDir "$LOCALAPPDATA\Omoio\rpcs3\games"
        RMDir "$LOCALAPPDATA\Omoio\rpcs3"
      ${EndIf}
      !insertmacro OMOIO_REMOVE_FOLDER "$LOCALAPPDATA\Omoio\cemu"
      !insertmacro OMOIO_REMOVE_FOLDER "$LOCALAPPDATA\Omoio\dolphin"
      !insertmacro OMOIO_REMOVE_FOLDER "$LOCALAPPDATA\Omoio\azahar"
      !insertmacro OMOIO_REMOVE_FOLDER "$LOCALAPPDATA\Omoio\tools"
      !insertmacro OMOIO_REMOVE_FOLDER "$LOCALAPPDATA\Omoio\picture-copy"
      RMDir "$LOCALAPPDATA\Omoio"
      RMDir "$INSTDIR"

      !insertmacro OMOIO_REMOVE_FOLDER "$APPDATA\Omoio\covers"
      !insertmacro OMOIO_REMOVE_FOLDER "$APPDATA\Omoio\figure-pictures"
      !insertmacro OMOIO_REMOVE_FOLDER "$APPDATA\Omoio\figures"
      !insertmacro OMOIO_REMOVE_FOLDER "$APPDATA\Omoio\logs"
      !insertmacro OMOIO_REMOVE_FOLDER "$APPDATA\Omoio\runs"
      !insertmacro OMOIO_REMOVE_FOLDER "$APPDATA\Omoio\saves"
      Delete "$APPDATA\Omoio\*.json"
      Delete "$APPDATA\Omoio\*.json.*"
      Delete "$APPDATA\Omoio\picture-copy.txt"
      Delete "$APPDATA\Omoio\unpacking.txt"
      RMDir "$APPDATA\Omoio"
    ${EndIf}
  ${EndIf}
!macroend
