<#
.SYNOPSIS
    Gets a Windows machine ready to build Botcito (the app and its installer).

.DESCRIPTION
    Checks every build dependency and installs what is missing, then downloads
    all crates with `cargo fetch`. Safe to run again: anything already present is
    skipped. Works in Windows PowerShell 5.1 and PowerShell 7.

    Dependencies:
      winget          used to install everything else
      rustup          Rust toolchain manager (Rustlang.Rustup)
      Rust toolchain  the one pinned in rust-toolchain.toml, with its components and
                      the WebAssembly target of the interaction plugins
      MSVC C++ tools  linker for the MSVC target (Visual Studio Build Tools, C++ workload)
      Windows SDK     libraries, plus fxc.exe (gpui compiles its shaders) and rc.exe
      Inno Setup 6    builds the installer (installer\build.ps1)
      crates          everything in Cargo.lock for the Windows target (`cargo fetch --locked`)

.PARAMETER Check
    Only report what is missing. Installs and downloads nothing.

.EXAMPLE
    .\scripts\setup.ps1
.EXAMPLE
    .\scripts\setup.ps1 -Check
#>
[CmdletBinding()]
param(
    [switch]$Check
)

# Not 'Stop': Windows PowerShell 5.1 turns redirected stderr of native tools
# (cargo, rustup) into terminating errors. Failures are checked via exit codes.
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
$wingetUrl = 'https://aka.ms/getwinget'

$results = New-Object System.Collections.ArrayList
$script:needNewTerminal = $false

function Write-Status([string]$Name, [string]$Status, [string]$Detail = '') {
    $color = switch ($Status) {
        'ok'        { 'Green' }
        'installed' { 'Cyan' }
        'missing'   { 'Yellow' }
        default     { 'Red' }
    }
    Write-Host ('  {0,-16}' -f $Name) -NoNewline
    Write-Host ('{0,-10}' -f $Status) -ForegroundColor $color -NoNewline
    Write-Host $Detail
    [void]$results.Add([pscustomobject]@{ Name = $Name; Status = $Status })
}

function Write-Note([string]$Text) {
    Write-Host "                  $Text" -ForegroundColor DarkGray
}

# Reloads PATH from the registry (machine + user) so tools installed by winget
# are usable in this session, keeping entries that only exist in this session.
function Update-SessionPath {
    $machine = [Environment]::GetEnvironmentVariable('Path', 'Machine')
    $user = [Environment]::GetEnvironmentVariable('Path', 'User')
    $entries = New-Object System.Collections.Generic.List[string]
    foreach ($part in (($machine, $user, $env:Path) -join ';').Split(';')) {
        if ($part -and -not $entries.Contains($part)) { $entries.Add($part) }
    }
    $env:Path = $entries -join ';'
}

function Test-Winget {
    [bool](Get-Command winget -ErrorAction SilentlyContinue)
}

# Runs `winget install` for a package. Returns $true on success.
function Install-WingetPackage([string]$Id, [string[]]$ExtraArgs = @()) {
    if (-not (Test-Winget)) {
        Write-Host "  winget is not available, so $Id cannot be installed automatically." -ForegroundColor Red
        Write-Host "  Install 'App Installer' from the Microsoft Store or $wingetUrl, then run this again." -ForegroundColor Red
        return $false
    }
    $wingetArgs = @('install', '--id', $Id, '-e', '--accept-package-agreements', '--accept-source-agreements') + $ExtraArgs
    Write-Host "  > winget $($wingetArgs -join ' ')" -ForegroundColor DarkGray
    & winget @wingetArgs
    $code = $LASTEXITCODE
    Update-SessionPath
    # -1978335189 (0x8A15002B): no applicable upgrade, i.e. already installed.
    return ($code -eq 0 -or $code -eq -1978335189)
}

# ---------------------------------------------------------------- detection

function Find-Rustup {
    $cmd = Get-Command rustup -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $candidate = Join-Path $cargoHome 'bin\rustup.exe'
    if (Test-Path $candidate) {
        # Installed but not on PATH in this session yet.
        $env:Path = (Join-Path $cargoHome 'bin') + ';' + $env:Path
        $script:needNewTerminal = $true
        return $candidate
    }
    return $null
}

function Get-ToolchainSpec {
    $text = Get-Content (Join-Path $root 'rust-toolchain.toml') -Raw
    $channel = [regex]::Match($text, '(?m)^\s*channel\s*=\s*"([^"]+)"').Groups[1].Value
    $toolProfile = [regex]::Match($text, '(?m)^\s*profile\s*=\s*"([^"]+)"').Groups[1].Value
    $components = @()
    $m = [regex]::Match($text, '(?m)^\s*components\s*=\s*\[([^\]]*)\]')
    if ($m.Success) { $components = @([regex]::Matches($m.Groups[1].Value, '"([^"]+)"') | ForEach-Object { $_.Groups[1].Value }) }
    $targets = @()
    $m = [regex]::Match($text, '(?m)^\s*targets\s*=\s*\[([^\]]*)\]')
    if ($m.Success) { $targets = @([regex]::Matches($m.Groups[1].Value, '"([^"]+)"') | ForEach-Object { $_.Groups[1].Value }) }
    if (-not $toolProfile) { $toolProfile = 'minimal' }
    [pscustomobject]@{ Channel = $channel; Profile = $toolProfile; Components = $components; Targets = $targets }
}

function Get-HostArch {
    $arch = $env:PROCESSOR_ARCHITEW6432
    if (-not $arch) { $arch = $env:PROCESSOR_ARCHITECTURE }
    if ($arch -eq 'ARM64') { return 'arm64' } else { return 'x64' }
}

function Get-MsvcTarget {
    if ((Get-HostArch) -eq 'arm64') { 'aarch64-pc-windows-msvc' } else { 'x86_64-pc-windows-msvc' }
}

function Find-Vswhere {
    $path = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path $path) { return $path }
    $cmd = Get-Command vswhere -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    return $null
}

# Returns the install path of a Visual Studio (any edition, incl. Build Tools)
# that has the MSVC C++ compiler/linker for this machine's architecture.
function Find-MsvcInstall {
    $vswhere = Find-Vswhere
    if (-not $vswhere) { return $null }
    $component = if ((Get-HostArch) -eq 'arm64') { 'Microsoft.VisualStudio.Component.VC.Tools.ARM64' } else { 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64' }
    $path = & $vswhere -latest -products '*' -requires $component -property installationPath 2>$null | Select-Object -First 1
    if ($path) { return $path.Trim() }
    return $null
}

# Mirrors what the build needs from the Windows SDK: the newest SDK with
# um libraries for this architecture, and fxc.exe / rc.exe next to it
# (gpui_renderer_d3d11 compiles shaders with fxc.exe; embed-resource uses rc.exe).
function Find-WindowsSdk {
    $kitsRoot = $null
    foreach ($key in 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows Kits\Installed Roots') {
        $value = (Get-ItemProperty -Path $key -Name KitsRoot10 -ErrorAction SilentlyContinue).KitsRoot10
        if ($value) { $kitsRoot = $value; break }
    }
    if (-not $kitsRoot) { return $null }
    $arch = Get-HostArch
    $libDir = Join-Path $kitsRoot 'Lib'
    if (-not (Test-Path $libDir)) { return $null }
    $versions = Get-ChildItem $libDir -Directory |
        Where-Object { $_.Name -match '^10\.' -and (Test-Path (Join-Path $_.FullName "um\$arch\kernel32.lib")) } |
        Sort-Object { [version]$_.Name } -Descending
    foreach ($v in $versions) {
        $bin = Join-Path $kitsRoot "bin\$($v.Name)\$arch"
        if ((Test-Path (Join-Path $bin 'fxc.exe')) -and (Test-Path (Join-Path $bin 'rc.exe'))) {
            return [pscustomobject]@{ Version = $v.Name; Complete = $true }
        }
        # The newest SDK is the one the build picks; report it as incomplete.
        return [pscustomobject]@{ Version = $v.Name; Complete = $false }
    }
    return $null
}

function Find-InnoSetup {
    @(
        $env:ISCC,
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    ) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
}

# ---------------------------------------------------------------- steps

Write-Host ''
if ($Check) {
    Write-Host 'Botcito setup: checking dependencies (nothing will be installed)' -ForegroundColor White
} else {
    Write-Host 'Botcito setup' -ForegroundColor White
}
Write-Host ''

# winget
if (Test-Winget) {
    Write-Status 'winget' 'ok'
} else {
    Write-Status 'winget' 'missing' "needed only to install missing tools: $wingetUrl"
}

# rustup
$rustup = Find-Rustup
if ($rustup) {
    Write-Status 'rustup' 'ok' (& $rustup --version 2>$null | Select-Object -First 1)
} elseif ($Check) {
    Write-Status 'rustup' 'missing' 'winget install --id Rustlang.Rustup -e'
} else {
    if (Install-WingetPackage 'Rustlang.Rustup') {
        $rustup = Find-Rustup
    }
    if ($rustup) {
        Write-Status 'rustup' 'installed'
        $script:needNewTerminal = $true
    } else {
        Write-Status 'rustup' 'failed' 'install manually from https://rustup.rs'
    }
}

# Rust toolchain from rust-toolchain.toml
$spec = Get-ToolchainSpec
$toolchainReady = $false
$toolchainName = "Rust $($spec.Channel)"
if (-not $rustup) {
    Write-Status $toolchainName 'missing' 'needs rustup'
} else {
    $target = Get-MsvcTarget
    $wantTargets = @($spec.Targets + $target | Select-Object -Unique)
    $installedToolchains = @(& $rustup toolchain list 2>$null | ForEach-Object { ($_ -split '\s+')[0] })
    $hasToolchain = [bool]($installedToolchains | Where-Object { $_ -like "$($spec.Channel)-*" -or $_ -eq $spec.Channel })

    $missing = @()
    if ($hasToolchain) {
        $installedComponents = @(& $rustup component list --toolchain $spec.Channel --installed 2>$null)
        foreach ($c in $spec.Components) {
            if (-not ($installedComponents | Where-Object { $_ -like "$c-*" -or $_ -eq $c })) { $missing += "component $c" }
        }
        $installedTargets = @(& $rustup target list --toolchain $spec.Channel --installed 2>$null)
        foreach ($t in $wantTargets) {
            if ($installedTargets -notcontains $t) { $missing += "target $t" }
        }
    } else {
        $missing += 'toolchain'
    }

    if (-not $missing) {
        Write-Status $toolchainName 'ok' "components: $($spec.Components -join ', '); target: $($wantTargets -join ', ')"
        $toolchainReady = $true
    } elseif ($Check) {
        Write-Status $toolchainName 'missing' ($missing -join ', ')
    } else {
        $rustupArgs = @('toolchain', 'install', $spec.Channel, '--profile', $spec.Profile)
        if ($spec.Components) { $rustupArgs += @('--component', ($spec.Components -join ',')) }
        $rustupArgs += @('--target', ($wantTargets -join ','))
        Write-Host "  > rustup $($rustupArgs -join ' ')" -ForegroundColor DarkGray
        & $rustup @rustupArgs
        if ($LASTEXITCODE -eq 0) {
            Write-Status $toolchainName 'installed'
            $toolchainReady = $true
        } else {
            Write-Status $toolchainName 'failed' "rustup exited with $LASTEXITCODE"
        }
    }

    # The toolchain must use the MSVC host (gpui does not support windows-gnu).
    if ($toolchainReady) {
        $hostLine = & $rustup run $spec.Channel rustc -vV 2>$null | Where-Object { $_ -like 'host:*' }
        if ($hostLine -and $hostLine -notlike '*-msvc') {
            Write-Note "warning: Rust host is '$($hostLine.Substring(5).Trim())', not MSVC. Run: rustup set default-host $target"
        }
    }
}

# MSVC C++ Build Tools
$vsInstallerArgs = '--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'
$msvc = Find-MsvcInstall
if ($msvc) {
    Write-Status 'MSVC C++ tools' 'ok' $msvc
} elseif ($Check) {
    Write-Status 'MSVC C++ tools' 'missing' 'Visual Studio Build Tools with "Desktop development with C++"'
} else {
    Write-Host '  Installing Visual Studio Build Tools (C++ workload). This needs admin rights:' -ForegroundColor Yellow
    Write-Host '  accept the UAC prompt. It downloads a few GB and can take a while.' -ForegroundColor Yellow
    $ok = Install-WingetPackage 'Microsoft.VisualStudio.BuildTools' @('--override', $vsInstallerArgs)
    $msvc = Find-MsvcInstall
    if ($ok -and $msvc) {
        Write-Status 'MSVC C++ tools' 'installed' $msvc
    } else {
        Write-Status 'MSVC C++ tools' 'failed' 'install "Desktop development with C++" from https://visualstudio.microsoft.com/visual-cpp-build-tools/'
        if ((Find-Vswhere) -and -not $msvc) {
            Write-Note 'If Visual Studio is already installed, add the workload with the Visual Studio Installer (Modify).'
        }
    }
}

# Windows SDK (libraries + fxc.exe + rc.exe)
$sdk = Find-WindowsSdk
if ($sdk -and $sdk.Complete) {
    Write-Status 'Windows SDK' 'ok' "$($sdk.Version) (fxc.exe, rc.exe)"
} else {
    $why = if ($sdk) { "$($sdk.Version) is missing fxc.exe or rc.exe" } else { 'not found' }
    if ($Check) {
        Write-Status 'Windows SDK' 'missing' $why
    } else {
        Write-Host "  Windows SDK $why. Installing it needs admin rights: accept the UAC prompt." -ForegroundColor Yellow
        $ok = Install-WingetPackage 'Microsoft.WindowsSDK.10.0.26100'
        $sdk = Find-WindowsSdk
        if ($ok -and $sdk -and $sdk.Complete) {
            Write-Status 'Windows SDK' 'installed' $sdk.Version
        } else {
            Write-Status 'Windows SDK' 'failed' 'install it from https://developer.microsoft.com/windows/downloads/windows-sdk/'
        }
    }
}

# Inno Setup 6
$iscc = Find-InnoSetup
if ($iscc) {
    Write-Status 'Inno Setup 6' 'ok' $iscc
} elseif ($Check) {
    Write-Status 'Inno Setup 6' 'missing' 'winget install --id JRSoftware.InnoSetup -e --scope user'
} else {
    $ok = Install-WingetPackage 'JRSoftware.InnoSetup' @('--scope', 'user')
    $iscc = Find-InnoSetup
    if ($ok -and $iscc) {
        Write-Status 'Inno Setup 6' 'installed' $iscc
    } else {
        Write-Status 'Inno Setup 6' 'failed' 'install it from https://jrsoftware.org/isdl.php'
    }
}

# Crates
if (-not $toolchainReady) {
    Write-Status 'crates' 'missing' 'needs the Rust toolchain'
} else {
    Push-Location $root
    try {
        if ($Check) {
            # An offline fetch downloads nothing and fails if any needed crate is missing.
            & cargo fetch --locked --offline --target $target *> $null
            if ($LASTEXITCODE -eq 0) {
                Write-Status 'crates' 'ok' 'all crates in Cargo.lock are downloaded'
            } else {
                Write-Status 'crates' 'missing' 'run without -Check to download them (cargo fetch)'
            }
        } else {
            Write-Host "  > cargo fetch --locked --target $target" -ForegroundColor DarkGray
            & cargo fetch --locked --target $target
            if ($LASTEXITCODE -eq 0) {
                Write-Status 'crates' 'ok' 'cargo fetch done'
            } else {
                Write-Status 'crates' 'failed' "cargo fetch exited with $LASTEXITCODE"
            }
        }
    } finally {
        Pop-Location
    }
}

# ---------------------------------------------------------------- summary

Write-Host ''
# A missing winget only matters if something had to be installed, and then
# that install is reported as failed on its own.
$bad = @($results | Where-Object { ($_.Status -eq 'missing' -or $_.Status -eq 'failed') -and $_.Name -ne 'winget' })
$installedAny = @($results | Where-Object { $_.Status -eq 'installed' }).Count -gt 0

if ($script:needNewTerminal -or $installedAny) {
    Write-Host 'PATH was refreshed for this session. Open a new terminal so other windows see the new tools.' -ForegroundColor Yellow
}
if (-not $bad) {
    Write-Host 'Ready. Build with:  .\scripts\build.ps1 -NoInstaller   (installer: .\installer\build.ps1)' -ForegroundColor Green
    exit 0
}
if ($Check) {
    Write-Host 'Missing dependencies. Run .\scripts\setup.ps1 (or setup.cmd) to install them.' -ForegroundColor Yellow
} else {
    Write-Host 'Some dependencies could not be installed; see the messages above.' -ForegroundColor Red
}
exit 1
