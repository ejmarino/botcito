<#
.SYNOPSIS
    Builds the bundled interaction plugins and puts them next to Botcito.

.DESCRIPTION
    Every folder of action-plugins\ with a plugin.json is a plugin, and its crate
    has the same name. Each one is built for WebAssembly and ends in
    <target>\<configuration>\action-plugins\<name>\ as plugin.json and plugin.wasm.
    <target> is the folder where cargo builds: target, or CARGO_TARGET_DIR.
    It is the same as `cargo xtask plugins`, which does the work.

.PARAMETER Configuration
    Which Botcito they are for: release (default) or debug. The plugins
    themselves are always optimized.

.EXAMPLE
    cargo build; .\scripts\build-plugins.ps1 -Configuration debug   # cargo xtask plugins --debug
#>
[CmdletBinding()]
param(
    [ValidateSet('release', 'debug')]
    [string]$Configuration = 'release'
)

$ErrorActionPreference = 'Stop'
# The same as `cargo xtask plugins`, which does the work.
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    if ($Configuration -eq 'debug') { cargo xtask plugins --debug } else { cargo xtask plugins }
    if ($LASTEXITCODE -ne 0) { throw 'cargo xtask plugins failed' }
} finally {
    Pop-Location
}
