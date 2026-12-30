#!/bin/sh
# Legacy Linux build. NOTE: Debian/Ubuntu NSIS 3.08 makensis emits an uninstaller
# truncated by 25 bytes (invalid PE on Windows). Use build.ps1 with Windows NSIS 3.11
# for shipping installers. Kept for cross-compile smoke checks only.
set -e
if [ "${FORCE_LINUX_NSIS:-0}" != "1" ]; then
  echo "Refusing Linux NSIS build: use installer/nsis/build.ps1 with NSIS 3.11 (set FORCE_LINUX_NSIS=1 to override)." >&2
  exit 2
fi
cd "$(dirname "$0")"
for a in x64 x86 arm64; do makensis -V2 -DARCH=$a rnpp.nsi; done
