<#
.SYNOPSIS
  DEMO ONLY. Loads the configured answer model into Ollama (if it is not resident) and keeps it for 60 minutes.
.DESCRIPTION
  Measured 2026-12-06: a COLD qwen3.5:9b needs about 60-90 s to load, far above the app's 10 s first-byte timeout, so the app
  would show the answer as unavailable on the first question. Run this before the demo. It touches only the model named in
  the demo config, with the app's options (think:false, num_ctx 8192). It never unloads or loads any other model.
#>
. "$PSScriptRoot\common.ps1"
$tags = Invoke-Ollama '/api/tags'
if (-not $tags) { Write-Host "[FAIL] Ollama is not reachable at $OllamaAddr"; exit 1 }
if (-not ($tags.models | Where-Object { $_.name -eq $OllamaModel })) { Write-Host "[FAIL] $OllamaModel is not installed in Ollama (this kit never pulls models)"; exit 1 }
$body = @{ model = $OllamaModel; stream = $false; think = $false; keep_alive = '60m'
           options = @{ num_ctx = 8192; num_predict = 1 }; messages = @(@{ role = 'user'; content = 'ok' }) } | ConvertTo-Json -Depth 5
$sw = [Diagnostics.Stopwatch]::StartNew()
try { Invoke-RestMethod -Uri "http://$OllamaAddr/api/chat" -Method Post -Body ([Text.Encoding]::UTF8.GetBytes($body)) -ContentType 'application/json' -TimeoutSec 300 | Out-Null }
catch { Write-Host "[FAIL] warm-up request failed: $($_.Exception.Message)"; exit 1 }
Write-Host ("[PASS] {0} is resident after {1:N1} s (kept 60 min)" -f $OllamaModel, $sw.Elapsed.TotalSeconds)
$ps = Invoke-Ollama '/api/ps'
$ps.models | ForEach-Object { Write-Host ("  ollama ps: {0} {1:N1} GB VRAM" -f $_.name, ($_.size_vram / 1GB)) }
