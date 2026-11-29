# FXdisk Release Packaging Script
# Builds release binary, packages Portable ZIP, compiles Inno Setup installer,
# and optionally publishes the release to GitHub Releases (-Publish).

param(
    [switch]$Publish
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$AppDir = Join-Path $RepoRoot "app"
$DistDir = Join-Path $RepoRoot "dist"
$IssPath = Join-Path $RepoRoot "installer\FXdisk.iss"
$Version = "1.1.0"

# Ensure cargo is on PATH
$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if (Test-Path $CargoBin) {
    $env:PATH = "$CargoBin;$env:PATH"
}

Write-Host "=== 1. Building FXdisk v$Version (release) ===" -ForegroundColor Cyan
Push-Location $AppDir
try {
    cargo test
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }

    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
}
finally {
    Pop-Location
}

$ReleaseExe = Join-Path $AppDir "target\release\fxdisk.exe"
if (-not (Test-Path $ReleaseExe)) {
    throw "Release binary not found at $ReleaseExe"
}

Write-Host "=== 2. Packaging Portable ZIP ===" -ForegroundColor Cyan
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
$PortableZip = Join-Path $DistDir "FXdisk_Portable_${Version}_x64.zip"
if (Test-Path $PortableZip) { Remove-Item $PortableZip -Force }

$PortableStage = Join-Path $DistDir "_portable_stage"
if (Test-Path $PortableStage) { Remove-Item $PortableStage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $PortableStage | Out-Null

Copy-Item $ReleaseExe (Join-Path $PortableStage "fxdisk.exe") -Force
if (Test-Path (Join-Path $RepoRoot "docs\help.html")) {
    New-Item -ItemType Directory -Force -Path (Join-Path $PortableStage "docs\assets") | Out-Null
    Copy-Item (Join-Path $RepoRoot "docs\help.html") (Join-Path $PortableStage "docs\help.html") -Force
    Copy-Item (Join-Path $RepoRoot "docs\assets\*") (Join-Path $PortableStage "docs\assets\") -Force
}
if (Test-Path (Join-Path $RepoRoot "README.md")) {
    Copy-Item (Join-Path $RepoRoot "README.md") (Join-Path $PortableStage "README.md") -Force
}
if (Test-Path (Join-Path $RepoRoot "LICENSE")) {
    Copy-Item (Join-Path $RepoRoot "LICENSE") (Join-Path $PortableStage "LICENSE") -Force
}

Compress-Archive -Path "$PortableStage\*" -DestinationPath $PortableZip -Force
Remove-Item $PortableStage -Recurse -Force
Write-Host "Created: $PortableZip" -ForegroundColor Green

Write-Host "=== 3. Compiling Inno Setup Installer ===" -ForegroundColor Cyan
$Iscc = (Get-Command "ISCC.exe" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -First 1)
if (-not $Iscc) {
    $CandidatePaths = @(
        "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
        "C:\Program Files\Inno Setup 6\ISCC.exe",
        (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe")
    )
    foreach ($Candidate in $CandidatePaths) {
        if (Test-Path $Candidate) {
            $Iscc = $Candidate
            break
        }
    }
}

if ($Iscc) {
    & $Iscc $IssPath
    if ($LASTEXITCODE -ne 0) { throw "ISCC.exe failed with exit code $LASTEXITCODE" }
    Write-Host "Created: $(Join-Path $DistDir "FXdisk_Setup_${Version}_x64.exe")" -ForegroundColor Green
} else {
    Write-Warning "Inno Setup 6 (ISCC.exe) not found in PATH or C:\Program Files (x86)\Inno Setup 6\. Install Inno Setup 6 and re-run to compile FXdisk_Setup_${Version}_x64.exe."
}

if ($Publish) {
    Write-Host "=== 4. Publishing v$Version to GitHub Releases ===" -ForegroundColor Cyan
    $GhCmd = Get-Command "gh" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -First 1
    if (-not $GhCmd) {
        $GhCandidates = @(
            "C:\Program Files\GitHub CLI\gh.exe",
            (Join-Path $env:LOCALAPPDATA "Programs\gh\bin\gh.exe")
        )
        foreach ($Candidate in $GhCandidates) {
            if (Test-Path $Candidate) { $GhCmd = $Candidate; break }
        }
    }
    if (-not $GhCmd) {
        throw "GitHub CLI (gh) not found. Install GitHub CLI (winget install GitHub.cli) and authenticate with 'gh auth login'."
    }

    $SetupExe = Join-Path $DistDir "FXdisk_Setup_${Version}_x64.exe"
    $NotesFile = Join-Path $RepoRoot "RELEASE_NOTES.md"
    $RepoSlug = "FXcodez/FXdisk"
    $Tag = "v$Version"

    if (-not (Test-Path $SetupExe)) { throw "Installer not found at $SetupExe" }
    if (-not (Test-Path $PortableZip)) { throw "Portable ZIP not found at $PortableZip" }
    if (-not (Test-Path $NotesFile)) { throw "Release notes not found at $NotesFile" }

    $prevErrPref = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    $null = & $GhCmd release view $Tag --repo $RepoSlug 2>&1
    $releaseExists = ($LASTEXITCODE -eq 0)
    $ErrorActionPreference = $prevErrPref

    if ($releaseExists) {
        & $GhCmd release edit $Tag --repo $RepoSlug --title "FXdisk $Tag" --notes-file $NotesFile
        if ($LASTEXITCODE -ne 0) { throw "gh release edit failed" }
        & $GhCmd release upload $Tag $SetupExe $PortableZip --repo $RepoSlug --clobber
        if ($LASTEXITCODE -ne 0) { throw "gh release upload failed" }
    } else {
        & $GhCmd release create $Tag $SetupExe $PortableZip --repo $RepoSlug --target main --title "FXdisk $Tag" --notes-file $NotesFile
        if ($LASTEXITCODE -ne 0) { throw "gh release create failed" }
    }
    Write-Host "Published $Tag to https://github.com/$RepoSlug/releases/tag/$Tag" -ForegroundColor Green
}
