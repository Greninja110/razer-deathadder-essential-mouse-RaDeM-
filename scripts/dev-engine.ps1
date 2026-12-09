<# Dev helper for manual tests: runs the release engine against target\testdata.
   Usage:  .\scripts\dev-engine.ps1 start | stop | status | log #>
param([Parameter(Mandatory)][ValidateSet('start','stop','status','log')][string]$Cmd)
$root = Split-Path -Parent $PSScriptRoot
$exe  = Join-Path $root 'target\release\radem-engine.exe'
$data = Join-Path $root 'target\testdata'
$logs = Join-Path $env:LOCALAPPDATA 'radem\logs'
switch ($Cmd) {
  'start'  { Start-Process -FilePath $exe -ArgumentList '--data-dir', $data; Start-Sleep 1; Get-Process radem-engine | Format-Table Id, @{n='PrivateMB';e={[math]::Round($_.PrivateMemorySize64/1MB,1)}} }
  'stop'   { Get-Process radem-engine -ErrorAction SilentlyContinue | Stop-Process; 'stopped' }
  'status' { Get-Process radem-engine -ErrorAction SilentlyContinue | Format-Table Id, @{n='PrivateMB';e={[math]::Round($_.PrivateMemorySize64/1MB,1)}}, CPU }
  'log'    { Get-ChildItem $logs -Filter 'engine*.log' | Sort-Object LastWriteTime | Select-Object -Last 1 | Get-Content -Tail 30 }
}
