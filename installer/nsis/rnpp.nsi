; RNpp NSIS installer (x64 / x86 / arm64)
; Build: makensis /DARCH=x64 rnpp.nsi   (ARCH in x64|x86|arm64)
; Requires /DBINDIR=<dir with rnpp-gui.exe> or default relative target paths.
!ifndef ARCH
  !define ARCH "x64"
!endif
!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef BINDIR
  !if "${ARCH}" == "x64"
    !define BINDIR "..\..\target\x86_64-pc-windows-gnu\release"
  !else if "${ARCH}" == "x86"
    !define BINDIR "..\..\target\i686-pc-windows-gnu\release"
  !else
    !define BINDIR "..\..\target\aarch64-pc-windows-gnullvm\release"
  !endif
!endif
!if "${ARCH}" == "x86"
  !define INSTDIR_DEFAULT "$PROGRAMFILES32\RNpp"
  !define ARCHTAG "x86"
!else if "${ARCH}" == "arm64"
  !define INSTDIR_DEFAULT "$PROGRAMFILES64\RNpp"
  !define ARCHTAG "arm64"
!else
  !define INSTDIR_DEFAULT "$PROGRAMFILES64\RNpp"
  !define ARCHTAG "x64"
!endif
Name "RNpp ${VERSION} (${ARCHTAG})"
OutFile "RNpp-${VERSION}-${ARCHTAG}-setup.exe"
InstallDir "${INSTDIR_DEFAULT}"
RequestExecutionLevel admin
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Section "RNpp (required)" SecMain
  SetOutPath "$INSTDIR"
  File "${BINDIR}\rnpp-gui.exe"
  File "..\..\LICENSE"
  File "..\..\NOTICE"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\RNpp" "DisplayName" "RNpp (${ARCHTAG})"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\RNpp" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\RNpp" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\RNpp" "InstallLocation" "$INSTDIR"
SectionEnd
Section "Uninstall"
  Delete "$INSTDIR\rnpp-gui.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\NOTICE"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\RNpp"
SectionEnd