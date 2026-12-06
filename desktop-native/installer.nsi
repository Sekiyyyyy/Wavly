!include "MUI2.nsh"

Name "Wavly"
OutFile "Wavly-Setup.exe"
Unicode True
InstallDir "$LOCALAPPDATA\Programs\Wavly"
InstallDirRegKey HKCU "Software\Wavly" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "icons\icon.ico"
!define MUI_UNICON "icons\icon.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "icons\nsis-sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "icons\nsis-sidebar.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "icons\nsis-header.bmp"
!define MUI_HEADERIMAGE_UNBITMAP "icons\nsis-header.bmp"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Wavly.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch Wavly"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "Install"
  SetOutPath "$INSTDIR"
  File "target\release\Wavly.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\Wavly"
  CreateShortcut "$SMPROGRAMS\Wavly\Wavly.lnk" "$INSTDIR\Wavly.exe" "" "$INSTDIR\Wavly.exe" 0
  CreateShortcut "$DESKTOP\Wavly.lnk" "$INSTDIR\Wavly.exe" "" "$INSTDIR\Wavly.exe" 0

  WriteRegStr HKCU "Software\Wavly" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wavly" "DisplayName" "Wavly"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wavly" "DisplayIcon" "$INSTDIR\Wavly.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wavly" "DisplayVersion" "1.15.0"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wavly" "Publisher" "Wavly"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wavly" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wavly" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wavly" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\Wavly.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$DESKTOP\Wavly.lnk"
  Delete "$SMPROGRAMS\Wavly\Wavly.lnk"
  RMDir "$SMPROGRAMS\Wavly"
  DeleteRegKey HKCU "Software\Wavly"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wavly"
SectionEnd
