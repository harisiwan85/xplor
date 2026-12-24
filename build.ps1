param(
    [switch]$DebugBuild,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$CargoArgs
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$env:PATH = (Join-Path $root "tools\binutils") + ";" + $env:PATH
Push-Location $root
try {
    if ($DebugBuild) {
        cargo build @CargoArgs
    } else {
        cargo build --release @CargoArgs
    }
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}

$exe = if ($DebugBuild) { Join-Path $root "target\debug\xplor.exe" } else { Join-Path $root "target\release\xplor.exe" }
Write-Host "Built $exe"
