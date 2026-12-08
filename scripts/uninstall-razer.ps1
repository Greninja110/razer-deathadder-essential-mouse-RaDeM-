<#
.SYNOPSIS
  Completely removes Razer Synapse / Razer Central software, services, drivers and leftovers.

.DESCRIPTION
  Must run elevated. Steps:
    1. stop Razer processes
    2. run Razer's official uninstaller (interactive; follow its window) unless -SkipOfficialUninstaller
    3. stop and delete remaining Razer services
    4. remove Razer virtual/control device nodes (RZCONTROL, RZVIRTUAL, "Razer Device" class)
    5. delete every driver package whose provider is "Razer" (pnputil /delete-driver /uninstall /force)
    6. remove Razer startup entries and scheduled tasks
    7. delete Razer folders
    8. (optional, default ON) stop Windows from auto-downloading manufacturer apps for devices
       (this is how Synapse re-installs itself when a Razer device is plugged in).
       Revert: set HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Device Metadata\PreventDeviceMetadataFromNetwork = 0
    9. rescan devices so Windows' built-in HID drivers take over
  Everything is logged to -LogPath.
#>
param(
  [string]$LogPath = "$env:TEMP\razer-removal.log",
  [switch]$SkipOfficialUninstaller,
  [bool]$BlockAutoReinstall = $true
)

$ErrorActionPreference = 'Continue'
Start-Transcript -Path $LogPath -Force | Out-Null

function Step($msg) { Write-Host "`n=== $msg ===" -ForegroundColor Cyan }

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) { Write-Error "Run this script elevated (as Administrator)."; Stop-Transcript | Out-Null; exit 1 }

Step "1. Stopping Razer processes"
Get-Process | Where-Object { $_.ProcessName -match 'razer|synapse|rzsdk|rzchroma|GameManagerService' -or ($_.Path -and $_.Path -match '\\Razer\\') } |
  ForEach-Object { Write-Host "kill $($_.ProcessName) ($($_.Id))"; Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue }

if (-not $SkipOfficialUninstaller) {
  Step "2. Running Razer's official uninstaller(s)"
  $keys = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
          'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
          'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
  $apps = Get-ItemProperty $keys -ErrorAction SilentlyContinue | Where-Object { $_.Publisher -match 'Razer' -or $_.DisplayName -match '^Razer' }
  foreach ($a in $apps) {
    $cmd = if ($a.QuietUninstallString) { $a.QuietUninstallString } else { $a.UninstallString }
    if (-not $cmd) { continue }
    Write-Host "Uninstalling $($a.DisplayName) $($a.DisplayVersion): $cmd"
    if ($cmd -match '^\s*"([^"]+)"\s*(.*)$') { $exe = $Matches[1]; $argList = $Matches[2] } else { $exe, $argList = $cmd -split ' ', 2 }
    if ($exe -match 'msiexec') { $argList = ($argList -replace '/I', '/X') + ' /qb' }
    if (Test-Path $exe) {
      $p = Start-Process -FilePath $exe -ArgumentList $argList -PassThru
      $p.WaitForExit()
      # Razer's installer hands off to child processes; wait for all of them.
      while (Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -match 'RazerInstaller|RazerUninstall|Uninstall' -and $_.Path -match 'Razer' }) { Start-Sleep 2 }
    } else { Write-Host "  uninstaller not found, skipping" }
  }
}

Step "3. Removing Razer services"
Get-CimInstance Win32_Service | Where-Object { $_.Name -match 'razer|^rz' -or $_.DisplayName -match 'Razer' -or $_.PathName -match '\\Razer\\' } |
  ForEach-Object {
    Write-Host "service $($_.Name) ($($_.DisplayName))"
    Stop-Service -Name $_.Name -Force -ErrorAction SilentlyContinue
    sc.exe delete "$($_.Name)" | Out-Host
  }

Step "4. Removing Razer device nodes"
Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object { $_.InstanceId -match '^(RZCONTROL|RZVIRTUAL)\\' -or $_.Class -eq 'Razer Device' } |
  ForEach-Object { Write-Host "remove-device $($_.InstanceId)"; pnputil /remove-device "$($_.InstanceId)" | Out-Host }

Step "5. Deleting Razer driver packages"
$published = $null; $provider = $null; $drivers = @()
pnputil /enum-drivers | ForEach-Object {
  if ($_ -match 'Published Name:\s+(\S+)') { $published = $Matches[1] }
  elseif ($_ -match 'Provider Name:\s+(.+)$') { if ($Matches[1].Trim() -match '^Razer') { $drivers += $published } }
}
foreach ($d in ($drivers | Select-Object -Unique)) { Write-Host "delete-driver $d"; pnputil /delete-driver $d /uninstall /force | Out-Host }

Step "6. Removing startup entries and scheduled tasks"
foreach ($k in 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Run', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run') {
  $item = Get-ItemProperty $k -ErrorAction SilentlyContinue
  if ($item) { $item.PSObject.Properties | Where-Object { $_.Value -is [string] -and $_.Value -match 'razer' } |
    ForEach-Object { Write-Host "run-key $k\$($_.Name)"; Remove-ItemProperty -Path $k -Name $_.Name -ErrorAction SilentlyContinue } }
}
Get-ScheduledTask -ErrorAction SilentlyContinue | Where-Object { $_.TaskName -match 'razer' -or $_.TaskPath -match 'razer' } |
  ForEach-Object { Write-Host "task $($_.TaskPath)$($_.TaskName)"; Unregister-ScheduledTask -TaskName $_.TaskName -TaskPath $_.TaskPath -Confirm:$false }

Step "7. Deleting Razer folders"
$folders = @(
  "$env:ProgramFiles\Razer", "${env:ProgramFiles(x86)}\Razer", "${env:ProgramFiles(x86)}\Razer Chroma SDK",
  "$env:ProgramData\Razer", "$env:ProgramData\Razer Chroma SDK", "$env:windir\Installer\Razer"
)
# per-user folders for every profile on the machine
Get-ChildItem 'C:\Users' -Directory -ErrorAction SilentlyContinue | ForEach-Object {
  $folders += "$($_.FullName)\AppData\Local\Razer", "$($_.FullName)\AppData\Roaming\Razer"
}
foreach ($f in $folders) { if (Test-Path $f) { Write-Host "delete $f"; Remove-Item -LiteralPath $f -Recurse -Force -ErrorAction Continue } }

if ($BlockAutoReinstall) {
  Step "8. Blocking automatic manufacturer-app downloads (prevents Synapse auto-reinstall)"
  $k = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Device Metadata'
  if (-not (Test-Path $k)) { New-Item -Path $k -Force | Out-Null }
  Set-ItemProperty -Path $k -Name PreventDeviceMetadataFromNetwork -Value 1 -Type DWord
  Write-Host "PreventDeviceMetadataFromNetwork = 1"
}

Step "9. Rescanning devices"
pnputil /scan-devices | Out-Host

Step "Leftover check"
Get-Process | Where-Object { $_.ProcessName -match 'razer|synapse' } | Format-Table ProcessName, Id | Out-Host
Get-Service | Where-Object { $_.DisplayName -match 'razer' } | Format-Table Name, Status | Out-Host
Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -match 'VID_1532' } | Format-Table Status, Class, FriendlyName, InstanceId -AutoSize | Out-Host
Write-Host "`nDone. Log: $LogPath  - a reboot is recommended."
Stop-Transcript | Out-Null
