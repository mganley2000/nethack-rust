# Build nethack.exe and stage a Windows x64 zip for distribution.
param(
    [ValidateSet('release', 'debug')]
    [string]$Configuration = 'release',
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$RustRoot = Split-Path -Parent $PSScriptRoot
$RepoRoot = Split-Path -Parent $RustRoot
$DistRoot = Join-Path $RepoRoot 'dist'
$StageName = 'nethack-rust-win-x64'
$Stage = Join-Path $DistRoot $StageName
$DatSrc = Join-Path $RepoRoot 'dat'
$LicenseSrc = Join-Path $DatSrc 'license'
$ExeName = 'nethack.exe'
$TargetDir = if ($Configuration -eq 'release') { 'release' } else { 'debug' }
# Pin target dir so builds match the staged path even when the shell sets CARGO_TARGET_DIR.
$CargoTarget = Join-Path $RustRoot 'target'
$ExeSrc = Join-Path $CargoTarget "$TargetDir\$ExeName"

if (-not (Test-Path (Join-Path $DatSrc 'dungeon.lua'))) {
    Write-Error "Missing $DatSrc\dungeon.lua — run from a full repo checkout."
}

Push-Location $RustRoot
try {
    if (-not $SkipBuild) {
        $env:CARGO_TARGET_DIR = $CargoTarget
        if ($Configuration -eq 'release') {
            cargo build --release -p nethack-cli --bin nethack
        } else {
            cargo build -p nethack-cli --bin nethack
        }
    }
} finally {
    Pop-Location
}

if (-not (Test-Path $ExeSrc)) {
    Write-Error "Binary not found: $ExeSrc"
}

if (Test-Path $Stage) {
    Remove-Item -Recurse -Force $Stage
}
New-Item -ItemType Directory -Force -Path (Join-Path $Stage 'nethack-data\bones') | Out-Null

Copy-Item $ExeSrc (Join-Path $Stage $ExeName)
Copy-Item $DatSrc (Join-Path $Stage 'dat') -Recurse
Copy-Item $LicenseSrc (Join-Path $Stage 'license')
Copy-Item (Join-Path $RustRoot 'PLAYING.md') (Join-Path $Stage 'PLAYING.md')

@'
NetHack Rust — console build (Windows x64)

Unofficial port; not affiliated with or endorsed by the NetHack Dev Team.

1. Unzip this folder anywhere.
2. Open PowerShell or Command Prompt here.
3. Run:  nethack.exe --role Valkyrie --race human --name Player

Keep nethack.exe and the dat\ folder together.
Saves go in nethack-data\ (created automatically).

Full guide: PLAYING.md in this folder.
License: see the "license" file (NetHack General Public License).
Complete source: https://github.com/mganley2000/nethack-rust
(Also see SOURCE.txt in this folder.)
'@ | Set-Content -Path (Join-Path $Stage 'README.txt') -Encoding UTF8

@'
NetHack Rust — source code
============================

This Windows binary is a derivative of NetHack, licensed under the
NetHack General Public License. The "license" file in this folder is
the full license text.

Complete machine-readable source (C reference tree, dat/, and Rust port):

  https://github.com/mganley2000/nethack-rust

Clone or download from that repository to obtain everything needed to
build nethack.exe from source.

Official NetHack: https://www.nethack.org/
Upstream sources: https://github.com/NetHack/NetHack

This port is not affiliated with or endorsed by the NetHack Dev Team.
'@ | Set-Content -Path (Join-Path $Stage 'SOURCE.txt') -Encoding UTF8

$ZipPath = Join-Path $DistRoot "$StageName.zip"
if (Test-Path $ZipPath) {
    Remove-Item -Force $ZipPath
}
Compress-Archive -Path $Stage -DestinationPath $ZipPath -Force

Write-Host "Staged: $Stage"
Write-Host "Zip:    $ZipPath"