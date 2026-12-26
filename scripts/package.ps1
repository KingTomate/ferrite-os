# Packs the ISO and the VirtualBox setup into dist\ferrite-os-virtualbox.zip
$root = Split-Path $PSScriptRoot
Compress-Archive -Force -DestinationPath "$root\dist\ferrite-os-virtualbox.zip" -Path "$root\dist\ferrite-os.iso", "$PSScriptRoot\create-vm.ps1", "$PSScriptRoot\setup-virtualbox.cmd"
