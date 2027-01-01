# Makes the package of Drawdoo that Umodo starts it from: the app umodo-drawdoo.exe, which draws over the whole screen too
# (free mode).
#
#   pwsh -File pack.ps1 -To <Umodo's main folder> -Pack <umodo-pack.exe, from Umodo-Core> [-Version 0.1.0] [-NoBuild]
param([Parameter(Mandatory)][string]$To, [Parameter(Mandatory)][string]$Pack, [string]$Version = '0.1.0', [switch]$NoBuild)
$ErrorActionPreference = 'Stop'
if (-not $NoBuild) {
    Push-Location $PSScriptRoot
    try { cargo build --release --locked -p umodo-drawdoo; if ($LASTEXITCODE) { throw "cargo build failed ($LASTEXITCODE)" } } finally { Pop-Location }
}
$built = Join-Path $(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }) 'release'
$with = Join-Path ([IO.Path]::GetTempPath()) "drawdoo-package-$PID"
try {
    New-Item -ItemType Directory -Force $with | Out-Null
    Copy-Item (Join-Path $PSScriptRoot 'assets') $with -Recurse
    & $Pack (Join-Path $built 'umodo-drawdoo.exe') --to $To --with $with --version $Version
    if ($LASTEXITCODE) { throw "umodo-pack failed ($LASTEXITCODE)" }
} finally { Remove-Item $with -Recurse -Force -ErrorAction Ignore }
