param([string]$Target = '', [switch]$NoPackage)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    if ($Target) { cargo build --release --locked --target $Target; $binary = Join-Path $root "target/$Target/release/lumen.exe" }
    else { cargo build --release --locked; $binary = Join-Path $root 'target/release/lumen.exe' }
    if (-not (Test-Path $binary)) { throw "Build finished but binary was not found: $binary" }
    if (-not $NoPackage) {
        $dist = Join-Path $root 'dist'
        New-Item -ItemType Directory -Force $dist | Out-Null
        $name = if ($Target) { "lumen-$Target.exe" } else { 'lumen.exe' }
        Copy-Item $binary (Join-Path $dist $name) -Force
        $size = (Get-Item (Join-Path $dist $name)).Length
        Write-Host "Packaged dist/$name ($size bytes)"
    }
} finally { Pop-Location }
