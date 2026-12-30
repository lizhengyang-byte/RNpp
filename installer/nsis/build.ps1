# Build RNpp NSIS installers on Windows (requires NSIS 3.11 makensis.exe).
# Usage: pwsh installer/nsis/build.ps1 [-Makensis C:\path\makensis.exe]
param(
  [string]$Makensis = "makensis.exe",
  [string]$Version = "0.1.0"
)
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Resolve-Path (Join-Path $here "..\..")
$map = @{
  x64   = Join-Path $root "target\x86_64-pc-windows-gnu\release"
  x86   = Join-Path $root "target\i686-pc-windows-gnu\release"
  arm64 = Join-Path $root "target\aarch64-pc-windows-gnullvm\release"
}
Push-Location $here
try {
  foreach ($a in "x64","x86","arm64") {
    & $Makensis /V2 "/DARCH=$a" "/DVERSION=$Version" "/DBINDIR=$($map[$a])" rnpp.nsi
    if ($LASTEXITCODE -ne 0) { throw "makensis failed for $a (rc=$LASTEXITCODE)" }
  }
} finally { Pop-Location }
Get-ChildItem $here -Filter "RNpp-$Version-*-setup.exe" | Select-Object Name, Length
