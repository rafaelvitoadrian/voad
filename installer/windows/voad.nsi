Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "1.0.0"
!endif
!ifndef OUTFILE
  !define OUTFILE "voad-setup-unsigned.exe"
!endif
!ifndef SRCEXE
  !define SRCEXE "voad.exe"
!endif
!ifndef ROOT
  !define ROOT "..\.."
!endif

Name "Voad ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$PROGRAMFILES64\Voad"
InstallDirRegKey HKLM "Software\Voad" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Voad Oracle Database IDE"
VIAddVersionKey "CompanyName" "Rafael Vito Adrian (Voad Open Source)"
VIAddVersionKey "FileDescription" "Voad Installer"
VIAddVersionKey "FileVersion" "${VERSION}.0"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 Rafael Vito Adrian. MIT License."

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${ROOT}\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Voad" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "${SRCEXE}"
  !ifdef WEBVIEW2DLL
    File "${WEBVIEW2DLL}"
  !endif
  File "${ROOT}\README.md"
  File "${ROOT}\LICENSE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateDirectory "$SMPROGRAMS\Voad"
  CreateShortcut "$SMPROGRAMS\Voad\Voad.lnk" "$INSTDIR\voad.exe"
  CreateShortcut "$SMPROGRAMS\Voad\Uninstall Voad.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\Voad.lnk" "$INSTDIR\voad.exe"
  WriteRegStr HKLM "Software\Voad" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voad" "DisplayName" "Voad Oracle Database IDE"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voad" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voad" "Publisher" "Rafael Vito Adrian"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voad" "URLInfoAbout" "https://github.com/rafaelvitoadrian/voad"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voad" "DisplayIcon" "$INSTDIR\voad.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voad" "UninstallString" "$\"$INSTDIR\Uninstall.exe$\""
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voad" "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voad" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\voad.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Voad\*.lnk"
  RMDir "$SMPROGRAMS\Voad"
  Delete "$DESKTOP\Voad.lnk"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voad"
  DeleteRegKey HKLM "Software\Voad"
SectionEnd
