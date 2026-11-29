#!/usr/bin/env powershell
#
# Builds the maoTerminal installer: a release build of the OSS channel (warp-oss.exe) packaged
# with Inno Setup using maoterminal-installer.iss.
#
# Usage, from the repository root:
#   .\script\windows\build_maoterminal.ps1 -Version 0.5.0
#
# Output: script\windows\Output\maoTerminal-<Version>-Setup.exe
#
# Requirements: the toolchain described in F:\TERMINAL\CLAUDE.md and Inno Setup 6
# (by default in F:\dev\InnoSetup6).

Param(
    [String]$Version = '0.5.0',
    [String]$InnoSetupDir = 'F:\dev\InnoSetup6',
    # Reuse an already built release binary and only rebuild the installer.
    [Switch]$SkipBuildBinary
)

$ErrorActionPreference = 'Stop'

$RepoRoot = (Get-Item "$PSScriptRoot\..\..").FullName
Set-Location $RepoRoot

if (-not (Test-Path "$InnoSetupDir\ISCC.exe")) {
    throw "Inno Setup compiler not found at $InnoSetupDir\ISCC.exe"
}

# Keep temporary build files off C: and make ISCC and patch.exe available.
$env:TEMP = 'F:\dev\tmp'
$env:TMP = 'F:\dev\tmp'
$env:Path = "$InnoSetupDir;C:\Program Files\Git\usr\bin;$env:Path"
$env:GIT_RELEASE_TAG = "v$Version"

$BundleArgs = @{
    CHANNEL                   = 'oss'
    INSTALLER_SCRIPT_OVERRIDE = "$PSScriptRoot\maoterminal-installer.iss"
}
if ($SkipBuildBinary) {
    $BundleArgs.SKIP_BUILD_BINARY = $true
    # bundle.ps1 needs a binary to generate the settings schema when it does not build one.
    $env:SETTINGS_SCHEMA_EXECUTABLE = "$RepoRoot\target\x86_64-pc-windows-msvc\rlto\warp-oss.exe"
}

& "$PSScriptRoot\bundle.ps1" @BundleArgs
if (-not $?) {
    throw 'bundle.ps1 failed'
}

$OutputDir = "$PSScriptRoot\Output"
$Installer = "$OutputDir\maoTerminal-$Version-Setup.exe"
Move-Item -Path "$OutputDir\WarpOssSetup.exe" -Destination $Installer -Force
Write-Output "maoTerminal installer: $Installer"
