# Creates (or updates) the VirtualBox machine "Ferrite OS" and attaches the ISO. Your files live on its virtual disk.
param([string]$Iso, [string]$Name = 'Ferrite OS', [int]$Memory = 128, [string]$SerialLog, [switch]$Start)
$vb = "$env:ProgramFiles\Oracle\VirtualBox\VBoxManage.exe"
if (-not (Test-Path $vb)) { Write-Host 'VirtualBox was not found.'; exit 1 }
if (-not $Iso) {
    $Iso = @("$PSScriptRoot\ferrite-os.iso", "$PSScriptRoot\..\dist\ferrite-os.iso") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $Iso) { Write-Host 'ferrite-os.iso was not found next to this script.'; exit 1 }
}
$Iso = (Resolve-Path $Iso).Path
$exists = (& $vb list vms) -match ('^"' + [regex]::Escape($Name) + '"')
if (-not $exists) {
    & $vb createvm --name $Name --ostype Other_64 --register | Out-Null
    $cfg = (& $vb showvminfo $Name --machinereadable | Select-String '^CfgFile="(.*)"').Matches[0].Groups[1].Value -replace '\\\\', '\'
    $disk = Join-Path (Split-Path $cfg) 'ferrite-data.vdi'
    & $vb createmedium disk --filename $disk --size 256 --format VDI | Out-Null
    & $vb storagectl $Name --name IDE --add ide --controller PIIX4 --bootable on
    & $vb storageattach $Name --storagectl IDE --port 0 --device 0 --type hdd --medium $disk
}
& $vb modifyvm $Name --firmware efi64 --memory $Memory --vram 32 --cpus 1 --graphicscontroller vmsvga --mouse ps2 --keyboard ps2 `
    --nic1 nat --nictype1 82540EM --rtc-use-utc off --audio-enabled off --boot1 dvd --boot2 disk --ioapic on
& $vb storageattach $Name --storagectl IDE --port 1 --device 0 --type dvddrive --medium $Iso
if ($SerialLog) { & $vb modifyvm $Name --uart1 0x3F8 4 --uartmode1 file $SerialLog }
Write-Host "Ready: $Name"
if ($Start) { & $vb startvm $Name }
