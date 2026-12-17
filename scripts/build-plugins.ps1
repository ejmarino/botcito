<#
.SYNOPSIS
    Builds the bundled interaction plugins and puts them next to Botcito.

.DESCRIPTION
    Every folder of action-plugins\ with a plugin.json is a plugin, and its crate
    has the same name. Each one is built for WebAssembly and ends in
    <target>\<configuration>\action-plugins\<name>\ as plugin.json and plugin.wasm.
    <target> is the folder where cargo builds: target, or CARGO_TARGET_DIR.

.PARAMETER Configuration
    Which Botcito they are for: release (default) or debug. The plugins
    themselves are always optimized.

.EXAMPLE
    cargo build; .\scripts\build-plugins.ps1 -Configuration debug
#>
[CmdletBinding()]
param(
    [ValidateSet('release', 'debug')]
    [string]$Configuration = 'release'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$wasm = 'wasm32-unknown-unknown'

$plugins = @(Get-ChildItem "$root\action-plugins" -Directory |
    Where-Object { Test-Path (Join-Path $_.FullName 'plugin.json') } |
    ForEach-Object { $_.Name })

Push-Location $root
try {
    $packages = $plugins | ForEach-Object { '-p', $_ }
    cargo build --locked --profile plugin --target $wasm $packages
    if ($LASTEXITCODE -ne 0) { throw 'cargo could not build the plugins' }
    # Where cargo builds: target, unless CARGO_TARGET_DIR says otherwise.
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $target = (Resolve-Path $target).Path
    $to = Join-Path $target "$Configuration\action-plugins"
    # From scratch, so a plugin that was removed does not stay.
    if (Test-Path $to) { Remove-Item -Recurse -Force $to }
    foreach ($name in $plugins) {
        $dir = Join-Path $to $name
        New-Item -ItemType Directory -Force $dir | Out-Null
        Copy-Item "$root\action-plugins\$name\plugin.json" $dir
        Copy-Item (Join-Path $target "$wasm\plugin\$($name -replace '-', '_').wasm") "$dir\plugin.wasm"
    }
    Write-Host "Plugins: $($plugins -join ', ') in $to"
} finally {
    Pop-Location
}
