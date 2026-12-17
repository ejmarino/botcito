# Builds the release binary, the interaction plugins and the installer: dist\botcito-setup-<version>.exe
# Requires Inno Setup 6 (winget install --id JRSoftware.InnoSetup -e --scope user).
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

$iscc = @(
    $env:ISCC,
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) {
    throw 'Inno Setup 6 not found. Install it with: winget install --id JRSoftware.InnoSetup -e --scope user (or set $env:ISCC).'
}

$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value

Push-Location $root
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    & "$root\scripts\build-plugins.ps1"
    # Where cargo builds: target, unless CARGO_TARGET_DIR says otherwise.
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $build = Join-Path (Resolve-Path $target) 'release'
    & $iscc "/DAppVersion=$version" "/DBuildDir=$build" "$PSScriptRoot\botcito.iss"
    if ($LASTEXITCODE -ne 0) { throw 'ISCC failed' }
    Write-Host "Installer: $root\dist\botcito-setup-$version.exe"
} finally {
    Pop-Location
}
