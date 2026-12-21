# Create github.com/mganley2000/nethack-rust (once), push main, optional release zip.
# Prereq: gh auth login   (https://cli.github.com/)
param(
    [switch]$SkipRelease
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$Gh = Join-Path $RepoRoot '.tools\gh\bin\gh.exe'
if (-not (Test-Path $Gh)) {
    $Gh = 'gh'
}

Push-Location $RepoRoot
try {
    & $Gh auth status

    $remote = 'rust-origin'
    $url = 'https://github.com/mganley2000/nethack-rust.git'
    if (-not (git remote | Select-String -Quiet "^$remote$")) {
        git remote add $remote $url
    }

    $exists = $false
    try {
        & $Gh repo view mganley2000/nethack-rust 2>$null | Out-Null
        $exists = $true
    } catch { }

    if (-not $exists) {
        & $Gh repo create mganley2000/nethack-rust --public `
            --description 'Rust port of NetHack 5.x — console playable; Godot UI planned'
    }

    git push -u $remote main

    if (-not $SkipRelease) {
        $zip = Join-Path $RepoRoot 'dist\nethack-rust-win-x64.zip'
        if (-not (Test-Path $zip)) {
            & (Join-Path $PSScriptRoot 'package.ps1')
        }
        $releaseNotes = @'
Windows x64 console build of **nethack-rust** (unofficial NetHack Rust port).

**Not affiliated with or endorsed by the NetHack Dev Team.**

## Play

1. Download and unzip `nethack-rust-win-x64.zip`.
2. Run `nethack.exe` from that folder (keep `dat\` beside the exe).
3. See `README.txt` and `PLAYING.md` in the zip.

Example: `nethack.exe --role Valkyrie --race human --name Player`

## License

NetHack-derived; distributed under the NetHack General Public License. The zip includes the full `license` text.

## Source

Complete source to build this binary:

https://github.com/mganley2000/nethack-rust

The zip also contains `SOURCE.txt` with the same URL.
'@
        & $Gh release create v0.1.3 $zip --repo mganley2000/nethack-rust `
            --title 'Windows x64 console build' `
            --notes $releaseNotes
    }

    Write-Host 'Done: https://github.com/mganley2000/nethack-rust'
} catch {
    Write-Error $_
} finally {
    Pop-Location
}