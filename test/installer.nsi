; Stands in for the installer Tauri writes, with Omoio's own hooks and words, so
; what they do can be tried without building Omoio. It installs one small
; file. test/installer.ps1 builds and runs it.
Unicode true
!include MUI2.nsh
!include FileFunc.nsh
!include WordFunc.nsh
!include LogicLib.nsh
!define PRODUCTNAME "Omoio test"
!define VERSION "1.0.0"
!define MAINBINARYNAME "omoio-test"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\OmoioTest"
!define OMOIO_UNINSTKEY "${UNINSTKEY}"
!define ESTIMATEDSIZE "2048"
!macro CheckIfAppIsRunning program name
!macroend
!include "..\src-tauri\installer-hooks.nsh"

Name "${PRODUCTNAME}"
OutFile "${OUT}"
RequestExecutionLevel user
!insertmacro MUI_PAGE_INSTFILES
!macro WORDS language
  !insertmacro MUI_LANGUAGE "${language}"
  !include "..\src-tauri\installer\${language}.nsh"
!macroend
!insertmacro WORDS "English"
!insertmacro WORDS "German"
!insertmacro WORDS "Spanish"
!insertmacro WORDS "French"
!insertmacro WORDS "Italian"
!insertmacro WORDS "Danish"

Section Install
  SetOutPath $INSTDIR
  !insertmacro NSIS_HOOK_PREINSTALL
  File "/oname=${MAINBINARYNAME}.exe" "${NEW}"
SectionEnd
