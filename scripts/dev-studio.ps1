<# Runs Studio in development mode (live reload) against your real mouse.

   1. stops the installed engine (it refuses the dev window's origin, by design)
   2. builds and starts a DEBUG engine that allows http://localhost:1420
      (same data folder, same profiles; runs without admin rights, in its own console)
   3. runs `npm run tauri dev`; close the Studio window when you're done
   4. stops the debug engine and starts the installed one again (its sign-in task)

   Usage (PowerShell in D:\razer-replacement):  .\scripts\dev-studio.ps1 #>
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$slug = 'radem'
$installed = @("$env:ProgramFiles\$slug\$slug-engine.exe", "$env:LOCALAPPDATA\$slug\$slug-engine.exe") |
  Where-Object { Test-Path $_ } | Select-Object -First 1
$debugEngine = Join-Path $root "target\debug\$slug-engine.exe"

Write-Host "Building the debug engine..." -ForegroundColor Cyan
Push-Location $root
cargo build -p radem-engine-app
if ($LASTEXITCODE -ne 0) { Pop-Location; throw "engine build failed" }
Pop-Location

if ($installed) {
  Write-Host "Stopping the installed engine..." -ForegroundColor Cyan
  # (Start-Process -Wait: the installed engine has no console, so `&` wouldn't wait)
  Start-Process -FilePath $installed -ArgumentList '--quit' -Wait -WindowStyle Hidden
}

Write-Host "Starting the debug engine (dev origin allowed)..." -ForegroundColor Cyan
$env:RADEM_DEV_ORIGIN = 'http://localhost:1420'
$eng = Start-Process -FilePath $debugEngine -PassThru
Start-Sleep -Seconds 2

try {
  Write-Host "Starting Studio in dev mode (close its window to finish)..." -ForegroundColor Cyan
  Push-Location (Join-Path $root 'apps\radem-studio')
  npm run tauri dev
} finally {
  Pop-Location
  Write-Host "Stopping the debug engine..." -ForegroundColor Cyan
  Start-Process -FilePath $debugEngine -ArgumentList '--quit' -Wait -WindowStyle Hidden
  $eng.WaitForExit(5000) | Out-Null
  Write-Host "Starting the installed engine again..." -ForegroundColor Cyan
  schtasks.exe /Run /TN "\$slug\Engine" | Out-Null
  if ($LASTEXITCODE -ne 0 -and $installed) { Start-Process -FilePath $installed }
  Write-Host "Done." -ForegroundColor Green
}
