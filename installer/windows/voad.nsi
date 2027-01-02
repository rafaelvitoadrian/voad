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
!ifndef NUMERIC_VERSION
  !define NUMERIC_VERSION "${VERSION}.0"
!endif
VIProductVersion "${NUMERIC_VERSION}"
VIAddVersionKey "ProductName" "Voad Oracle Database IDE"
VIAddVersionKey "CompanyName" "Rafael Vito Adrian (Voad Open Source)"
VIAddVersionKey "FileDescription" "Voad Installer"
VIAddVersionKey "FileVersion" "${NUMERIC_VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 Rafael Vito Adrian. MIT License."

!define MUI_ICON "${ROOT}\assets\windows\voad.ico"
!define MUI_UNICON "${ROOT}\assets\windows\voad.ico"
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
  File "${ROOT}\README.md"
  File "${ROOT}\LICENSE"
  SetOutPath "$INSTDIR"
  File "${ROOT}\THIRD_PARTY_NOTICES.md"
  File "${ROOT}\target\release-work\DEPENDENCIES.txt"
  SetOutPath "$INSTDIR\assets\fonts"
  File "${ROOT}\assets\fonts\Inter-LICENSE.txt"
  File "${ROOT}\assets\fonts\DejaVu-LICENSE.txt"
  SetOutPath "$INSTDIR\vendor\oracle-rs"
  File "${ROOT}\vendor\oracle-rs\VOAD.md"
  File "${ROOT}\vendor\oracle-rs\LICENSE-APACHE"
  File "${ROOT}\vendor\oracle-rs\LICENSE-MIT"
  SetOutPath "$INSTDIR\docs\screenshots"
  File "${ROOT}\docs\screenshots\editor.png"
  File "${ROOT}\docs\screenshots\login.png"
  File "${ROOT}\docs\screenshots\schema-browser.png"
  File "${ROOT}\docs\screenshots\session-browser.png"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateDirectory "$SMPROGRAMS\Voad"
  CreateShortcut "$SMPROGRAMS\Voad\Voad.lnk" "$INSTDIR\voad.exe" "" "$INSTDIR\voad.exe" 0
  CreateShortcut "$SMPROGRAMS\Voad\Uninstall Voad.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\Uninstall.exe" 0
  CreateShortcut "$DESKTOP\Voad.lnk" "$INSTDIR\voad.exe" "" "$INSTDIR\voad.exe" 0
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
  Delete "$INSTDIR\vendor\oracle-rs\VOAD.md"
  Delete "$INSTDIR\vendor\oracle-rs\LICENSE-APACHE"
  Delete "$INSTDIR\vendor\oracle-rs\LICENSE-MIT"
  RMDir "$INSTDIR\vendor\oracle-rs"
  RMDir "$INSTDIR\vendor"
  Delete "$INSTDIR\assets\fonts\Inter-LICENSE.txt"
  Delete "$INSTDIR\assets\fonts\DejaVu-LICENSE.txt"
  RMDir "$INSTDIR\assets\fonts"
  RMDir "$INSTDIR\assets"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\DEPENDENCIES.txt"
  Delete "$INSTDIR\docs\screenshots\editor.png"
  Delete "$INSTDIR\docs\screenshots\login.png"
  Delete "$INSTDIR\docs\screenshots\schema-browser.png"
  Delete "$INSTDIR\docs\screenshots\session-browser.png"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR\docs\screenshots"
  RMDir "$INSTDIR\docs"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Voad\*.lnk"
  RMDir "$SMPROGRAMS\Voad"
  Delete "$DESKTOP\Voad.lnk"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voad"
  DeleteRegKey HKLM "Software\Voad"
SectionEnd
