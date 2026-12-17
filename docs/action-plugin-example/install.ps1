# Builds the plugin and copies it to where Botcito looks for plugins.
param([string]$To = "$env:APPDATA\botcito\action-plugins")
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    cargo build --release --target wasm32-unknown-unknown --target-dir target
    if ($LASTEXITCODE -ne 0) { throw 'cargo could not build the plugin' }
    $id = (Get-Content plugin.json -Raw -Encoding UTF8 | ConvertFrom-Json).id
    $dir = Join-Path $To $id
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item plugin.json $dir
    Copy-Item (Get-ChildItem target\wasm32-unknown-unknown\release\*.wasm | Select-Object -First 1) "$dir\plugin.wasm"
    Write-Host "Installed in $dir"
} finally {
    Pop-Location
}
