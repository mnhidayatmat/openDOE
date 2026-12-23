; makensis /DVERSION=0.2.0 packaging\windows\installer.nsi
Unicode true
!include MUI2.nsh
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\openDOE"

Name "openDOE"
OutFile "..\..\target\dist\openDOE-${VERSION}-windows-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\openDOE"
RequestExecutionLevel user
AllowSkipFiles off
SetCompressor /SOLID lzma

!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\opendoe.exe"
!define MUI_FINISHPAGE_RUN_PARAMETERS "--open"
!define MUI_FINISHPAGE_RUN_TEXT "Start openDOE"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section
  SetOutPath "$INSTDIR"
  File "..\..\target\release\opendoe.exe"
  File "icon.ico"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  SetOutPath "$PROFILE"
  CreateShortcut "$SMPROGRAMS\openDOE.lnk" "$INSTDIR\opendoe.exe" "--open" "$INSTDIR\icon.ico"
  CreateShortcut "$DESKTOP\openDOE.lnk" "$INSTDIR\opendoe.exe" "--open" "$INSTDIR\icon.ico"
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
  Delete "$INSTDIR\opendoe.exe"
  IfErrors 0 +3
    MessageBox MB_OK|MB_ICONEXCLAMATION "openDOE is still running. Close its window, then uninstall again." /SD IDOK
    Abort
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\openDOE.lnk"
  Delete "$DESKTOP\openDOE.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
