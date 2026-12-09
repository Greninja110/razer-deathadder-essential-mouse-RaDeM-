<# Read-only health check after installing (M7). Changes nothing.
   Usage:  powershell -ExecutionPolicy Bypass -File .\scripts\verify-install.ps1 #>
param([string]$Slug = 'radem')

$ok = 0; $bad = 0
function Check($name, [bool]$pass, $detail = '') {
  if ($pass) { $script:ok++; Write-Host "  PASS  $name $detail" -ForegroundColor Green }
  else       { $script:bad++; Write-Host "  FAIL  $name $detail" -ForegroundColor Red }
}

Write-Host "`n$Slug installation check`n"

$dir = @((Join-Path $env:ProgramFiles $Slug), (Join-Path $env:LOCALAPPDATA $Slug)) | Where-Object { Test-Path (Join-Path $_ "$Slug-engine.exe") } | Select-Object -First 1
if (-not $dir) { $dir = Join-Path $env:ProgramFiles $Slug }
Check 'installed files' ((Test-Path "$dir\$Slug-engine.exe") -and (Test-Path "$dir\$Slug.exe")) $dir

$task = schtasks.exe /Query /TN "\$Slug\Engine" /XML 2>$null
Check 'sign-in task exists' ($LASTEXITCODE -eq 0)
Check 'task runs with highest privileges' ([string]$task -match 'HighestAvailable')

$p = Get-Process "$Slug-engine" -ErrorAction SilentlyContinue | Select-Object -First 1
Check 'engine running' ($null -ne $p)
if ($p) {
  $mb = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
  Check 'engine memory under 25 MB' ($mb -lt 25) "($mb MB private)"
  $proc = Get-CimInstance Win32_Process -Filter "ProcessId=$($p.Id)"
  Write-Host "        engine path: $($proc.ExecutablePath)"
}

$data = Join-Path $env:APPDATA $Slug
$token = (Get-Content "$data\token" -ErrorAction SilentlyContinue) -join ''
$port = 29821
try { $port = (Get-Content "$data\settings.json" -Raw | ConvertFrom-Json).api.port } catch {}
try {
  $h = Invoke-RestMethod "http://127.0.0.1:$port/v1/health" -TimeoutSec 3
  Check 'API answers' $true "(port $port, version $($h.version))"
  $s = Invoke-RestMethod "http://127.0.0.1:$port/v1/status" -Headers @{ Authorization = "Bearer $token" } -TimeoutSec 3
  Check 'mouse connected' ([bool]$s.connected) "($($s.device), profile '$($s.activeProfile)', $($s.dpi[0]) dpi)"
} catch { Check 'API answers' $false $_.Exception.Message }

$razer = Get-Process | Where-Object { $_.ProcessName -match 'razer|synapse|rzsdk' }
Check 'no Razer software running' ($null -eq $razer) (($razer | ForEach-Object ProcessName) -join ', ')
$rsvc = Get-Service | Where-Object { $_.Name -match 'razer|rzsdk' -or $_.DisplayName -match 'Razer' }
Check 'no Razer services' ($null -eq $rsvc) (($rsvc | ForEach-Object Name) -join ', ')

$fw = Get-NetFirewallRule -DisplayName "$Slug API (LAN)" -ErrorAction SilentlyContinue
Write-Host "        LAN firewall rule: $(if ($fw) { 'present (LAN access on)' } else { 'absent (LAN access off)' })"

Write-Host "`n$ok passed, $bad failed`n"
