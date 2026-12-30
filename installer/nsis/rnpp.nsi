; RNpp NSIS installer scaffold (Notepad++ v8.9.9.1 baseline compatible layout)
; STATUS: scaffold only — not built or tested on Windows yet.
!define APPNAME "RNpp"
!define VERSION "0.1.0"
!define INSTDIR_DEFAULT "$PROGRAMFILES64\${APPNAME}"
OutFile "RNpp-${VERSION}-x64-setup.exe"
InstallDir "${INSTDIR_DEFAULT}"
RequestExecutionLevel admin
Page directory
Page instfiles
Section "RNpp (required)"
  SetOutPath "$INSTDIR"
  File "..\..\target\release\rnpp-gui.exe"
  File "..\..\LICENSE"
  File "..\..\NOTICE"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateDirectory "$APPDATA\Notepad++\plugins"
SectionEnd
Section "Uninstall"
  Delete "$INSTDIR\rnpp-gui.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\NOTICE"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
