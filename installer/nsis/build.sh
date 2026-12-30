#!/bin/sh
# Build RNpp NSIS installers for x64/x86/arm64 on Linux (needs makensis).
set -e
cd "$(dirname "$0")"
for a in x64 x86 arm64; do makensis -V2 -DARCH=$a rnpp.nsi; done
