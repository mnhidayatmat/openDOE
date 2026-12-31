; makensis /DVERSION=0.3.0 packaging\windows\installer.nsi
Unicode true
!include MUI2.nsh
!ifndef PROGRAM
  !define PROGRAM "..\..\target\release\opendoe-desktop.exe"
!endif
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\openDOE"

Name "openDOE"
OutFile "..\..\target\dist\openDOE-${VERSION}-windows-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\openDOE"
RequestExecutionLevel user
AllowSkipFiles off
SetCompressor /SOLID lzma

!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\openDOE.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start openDOE"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section
  SetOutPath "$INSTDIR"
  ; An update can't replace the program while it runs.
  ClearErrors
  Delete "$INSTDIR\openDOE.exe"
  IfErrors 0 +4
    MessageBox MB_OK|MB_ICONEXCLAMATION "openDOE is still running. Quit it, then install again." /SD IDOK
    SetErrorLevel 2
    Quit
  File "/oname=openDOE.exe" "${PROGRAM}"
  ; Only builds with the GNU tools need this file. Microsoft's tools put it inside the program.
  !ifdef LOADER
    File "/oname=WebView2Loader.dll" "${LOADER}"
  !endif
  File "icon.ico"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  SetOutPath "$PROFILE"
  CreateShortcut "$SMPROGRAMS\openDOE.lnk" "$INSTDIR\openDOE.exe" "" "$INSTDIR\icon.ico"
  CreateShortcut "$DESKTOP\openDOE.lnk" "$INSTDIR\openDOE.exe" "" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${KEY}" "DisplayName" "openDOE"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

; Studies and simulation folders stay.
Section "Uninstall"
  ClearErrors
  Delete "$INSTDIR\openDOE.exe"
  IfErrors 0 +3
    MessageBox MB_OK|MB_ICONEXCLAMATION "openDOE is still running. Quit it, then uninstall again." /SD IDOK
    Abort
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  RMDir /r "$LOCALAPPDATA\openDOE\webview"
  RMDir "$LOCALAPPDATA\openDOE"
  Delete "$SMPROGRAMS\openDOE.lnk"
  Delete "$DESKTOP\openDOE.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
