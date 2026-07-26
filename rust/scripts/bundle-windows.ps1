# Build and package the StormForge native app for Windows.
#
# Steps: release build -> NSIS installer (rust/scripts/installer.nsi) -> also
# a plain portable zip (exe + LICENSE only) as a secondary artifact.
#
# Mirrors bundle-macos.sh: version is read from apps/native/Cargo.toml so it
# stays the single source of truth across both platform scripts.

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RustDir = Split-Path -Parent $ScriptDir
$RepoDir = Split-Path -Parent $RustDir

$AppName = "StormForge Native"
$BinaryName = "stormforge-native.exe"

$CargoToml = Join-Path $RustDir "apps\native\Cargo.toml"
$VersionLine = Select-String -Path $CargoToml -Pattern '^version = "(.*)"' | Select-Object -First 1
if (-not $VersionLine) {
    Write-Error "Could not read version from $CargoToml"
    exit 1
}
$Version = $VersionLine.Matches[0].Groups[1].Value

Write-Host "==> Building release binary (v$Version)"
cargo build --release -p stormforge-native --manifest-path (Join-Path $RustDir "Cargo.toml")
if ($LASTEXITCODE -ne 0) {
    Write-Error "cargo build failed"
    exit 1
}

$DistDir = Join-Path $RustDir "dist"
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

$BinaryPath = Join-Path $RustDir "target\release\$BinaryName"
$LicensePath = Join-Path $RepoDir "LICENSE"
$IconPath = Join-Path $RepoDir "build\icon.ico"

# --- NSIS installer -----------------------------------------------------
$MakeNsis = Get-Command "makensis" -ErrorAction SilentlyContinue
if (-not $MakeNsis) {
    $CandidatePath = "C:\Program Files (x86)\NSIS\makensis.exe"
    if (Test-Path $CandidatePath) {
        $MakeNsisExe = $CandidatePath
    } else {
        Write-Error "makensis was not found on PATH or at '$CandidatePath'. Install NSIS (e.g. 'choco install nsis -y') and retry."
        exit 1
    }
} else {
    $MakeNsisExe = $MakeNsis.Source
}

$InstallerOutfile = Join-Path $DistDir "StormForge-Native-$Version-windows-setup.exe"
$NsiScript = Join-Path $ScriptDir "installer.nsi"

Write-Host "==> Building NSIS installer -> $InstallerOutfile"
& $MakeNsisExe `
    "/DVERSION=$Version" `
    "/DOUTFILE=$InstallerOutfile" `
    "/DBINARY_PATH=$BinaryPath" `
    "/DICON_PATH=$IconPath" `
    "/DLICENSE_PATH=$LicensePath" `
    $NsiScript
if ($LASTEXITCODE -ne 0) {
    Write-Error "makensis failed"
    exit 1
}

# --- Portable zip (secondary artifact) -----------------------------------
$PortableZip = Join-Path $DistDir "StormForge-Native-$Version-windows-portable.zip"
Write-Host "==> Building portable zip -> $PortableZip"

$PortableStaging = Join-Path ([System.IO.Path]::GetTempPath()) ("stormforge-portable-" + [System.Guid]::NewGuid())
New-Item -ItemType Directory -Force -Path $PortableStaging | Out-Null
Copy-Item $BinaryPath (Join-Path $PortableStaging $BinaryName)
Copy-Item $LicensePath (Join-Path $PortableStaging "LICENSE")

if (Test-Path $PortableZip) {
    Remove-Item $PortableZip -Force
}
Compress-Archive -Path (Join-Path $PortableStaging "*") -DestinationPath $PortableZip
Remove-Item -Recurse -Force $PortableStaging

Write-Host "==> Done"
Get-Item $InstallerOutfile, $PortableZip | Format-Table Name, Length
