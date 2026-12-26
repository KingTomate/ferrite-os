# Builds dist\ferrite-os.iso
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Push-Location $root
try {
    $cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe"
    $ErrorActionPreference = 'Continue'
    & $cargo build --release -p ferrite --target x86_64-unknown-uefi
    if ($LASTEXITCODE) { throw 'kernel build failed' }
    New-Item -ItemType Directory -Force dist | Out-Null
    & $cargo run --release -q -p mkiso -- target\x86_64-unknown-uefi\release\ferrite.efi dist\ferrite-os.iso
    if ($LASTEXITCODE) { throw 'ISO build failed' }
} finally { Pop-Location }
