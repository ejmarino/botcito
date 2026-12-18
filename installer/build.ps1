# Builds the release binary, the interaction plugins and the installer: dist\botcito-setup-<version>.exe
# Requires Inno Setup 6 (winget install --id JRSoftware.InnoSetup -e --scope user).
# The same as `cargo xtask installer`.
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    cargo xtask installer
    if ($LASTEXITCODE -ne 0) { throw 'cargo xtask installer failed' }
} finally {
    Pop-Location
}
