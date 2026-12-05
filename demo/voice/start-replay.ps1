<#
.SYNOPSIS
  DEMO ONLY. Replays a recorded GSI session into the running DEMO instance so the voice answers have game state without a live match.
.DESCRIPTION
  Uses tools/gsi_replay.py (see docs/operations/GSI-REPLAY.md): loopback only, --demo acknowledged, the token and data dir of the current
  run-demo.ps1 run. The replay is real RECORDED data of the owner (hero, gold, items), not synthetic and not live: say so when you show it.
  Speed 1 by default so the game clock moves like a match; the voice context needs a snapshot younger than 5 s, so keep this running (-Loop).
#>
param([string]$Session = 'F:\gsi-log\01-mid-20261103T143037Z-6f2d49ae', [int]$Port = 0, [double]$Speed = 1.0)
. "$PSScriptRoot\common.ps1"
$cur = Get-Content -Raw (Join-Path $DemoRoot 'run\current.json') | ConvertFrom-Json
if ($Port -eq 0) {
    $procIds = @(Get-Process -Name 'kohbor-desktop' -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
    $c = Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | Where-Object { $_.LocalPort -ge 3000 -and $_.LocalPort -le 3010 -and $procIds -contains $_.OwningProcess } | Select-Object -First 1
    if (-not $c) { Write-Host 'Could not find the DEMO app GSI listener (3000..3010). Is the app running? Or pass -Port from its listener_bound log line.'; exit 1 }
    $Port = $c.LocalPort
}
Write-Host "Replaying $Session to 127.0.0.1:$Port at ${Speed}x (loop). Ctrl+C stops."
$env:KOHBOR_DEMO = '1'; $env:KOHBOR_DATA_DIR = $cur.data_dir; $env:KOHBOR_TEST_TOKEN = $cur.token
python -I -B (Join-Path $RepoRoot 'tools\gsi_replay.py') replay $Session --port $Port --demo --speed $Speed --start-at phase:GAME_IN_PROGRESS --loop
