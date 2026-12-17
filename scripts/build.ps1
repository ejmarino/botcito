<#
.SYNOPSIS
    Checks the build dependencies, then builds the release binary, the interaction
    plugins and the installer.

.PARAMETER NoInstaller
    Build only target\release (botcito.exe and the folders next to it), skipping
    Inno Setup.
#>
[CmdletBinding()]
param(
    [switch]$NoInstaller
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

& "$PSScriptRoot\setup.ps1" -Check
if ($LASTEXITCODE -ne 0) { throw 'Missing dependencies. Run .\scripts\setup.ps1 first.' }

if ($NoInstaller) {
    Push-Location $root
    try {
        cargo build --release
        if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
        & "$PSScriptRoot\build-plugins.ps1"
        Write-Host "Binary: $root\target\release\botcito.exe"
    } finally {
        Pop-Location
    }
} else {
    # installer\build.ps1 builds the same itself, and then runs Inno Setup.
    & "$root\installer\build.ps1"
}
