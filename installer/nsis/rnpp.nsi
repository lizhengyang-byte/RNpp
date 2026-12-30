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
  !define ARCHTAG "x86"
!else if "${ARCH}" == "arm64"
  !define ARCHTAG "arm64"
!else
  !define ARCHTAG "x64"
!endif
!define INSTDIR_DEFAULT "$LOCALAPPDATA\Programs\RNpp-${ARCHTAG}"
Name "RNpp ${VERSION} (${ARCHTAG})"
OutFile "RNpp-${VERSION}-${ARCHTAG}-setup.exe"
InstallDir "${INSTDIR_DEFAULT}"
RequestExecutionLevel user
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
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\RNpp-${ARCHTAG}" "DisplayName" "RNpp (${ARCHTAG})"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\RNpp-${ARCHTAG}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\RNpp-${ARCHTAG}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\RNpp-${ARCHTAG}" "InstallLocation" "$INSTDIR"
SectionEnd
Section "Uninstall"
  Delete "$INSTDIR\rnpp-gui.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\NOTICE"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\RNpp-${ARCHTAG}"
SectionEnd