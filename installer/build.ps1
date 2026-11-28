# Builds the SoftBezel installer with Inno Setup 6.
#
#   cargo build --release
#   powershell -NoProfile -ExecutionPolicy Bypass -File installer\build.ps1
#
# Output: target\installer\softbezel-setup-<version>.exe, version read from
# Cargo.toml: "dev" for the 0.0.0-dev placeholder (local builds), X.Y.Z when
# the CI has set the version from a release tag.

param([string]$Exe = "$PSScriptRoot\..\target\release\softbezel.exe")
$ErrorActionPreference = 'Stop'

$iscc = @(
  (Get-Command iscc.exe -ErrorAction SilentlyContinue).Source,
  "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
  "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
  "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 not found (winget install JRSoftware.InnoSetup)" }
if (-not (Test-Path $Exe)) { throw "Not found: $Exe (run cargo build --release)" }

$cargo = Get-Content "$PSScriptRoot\..\Cargo.toml" -Raw
if ($cargo -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw "Version not found in Cargo.toml" }
$version = $Matches[1]
if ($version -eq '0.0.0-dev') { $version = 'dev' }
# Numeric part only (1.2.3-beta.1 -> 1.2.3) for the version resource.
$versionInfo = if ($version -match '^(\d+\.\d+\.\d+)') { $Matches[1] } else { '0.0.0' }

& $iscc /Q "/DAppVersion=$version" "/DVersionInfo=$versionInfo" "/DExePath=$((Resolve-Path $Exe).Path)" "$PSScriptRoot\softbezel.iss"
if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }
Get-Item "$PSScriptRoot\..\target\installer\softbezel-setup-$version.exe"
