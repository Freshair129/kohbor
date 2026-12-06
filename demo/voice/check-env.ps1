<#
.SYNOPSIS
  DEMO ONLY. Reports whether this machine can run the voice demo. Honest pass/fail list; changes nothing.
.DESCRIPTION
  Checks Python 3.12, the demo venv and its packages, the models, GPU and VRAM headroom, Ollama (up, model present,
  resident), and ports. Exit code 1 when any FAIL line exists. WARN means "works but check it".
  -Deep also verifies the model sha256 values (a few seconds).
#>
param([switch]$Deep)
. "$PSScriptRoot\common.ps1"
$script:fails = 0; $script:warns = 0
function Say([string]$Level, [string]$Text) {
    if ($Level -eq 'FAIL') { $script:fails++ } elseif ($Level -eq 'WARN') { $script:warns++ }
    Write-Host ("[{0}] {1}" -f $Level, $Text)
}

Write-Host "Kohbor voice DEMO environment check (DEMO ONLY, not for distribution)"
Write-Host "demo root: $DemoRoot    repo: $RepoRoot`n"

# --- Python and venv
$py = Find-Python312
if ($py) { Say PASS "Python 3.12 interpreter found: $py" } else { Say WARN "No Python 3.12 found (py -3.12 / uv / known path). setup-demo.ps1 will try 'uv venv --python 3.12'." }
if (Test-Path -LiteralPath $VenvPython) {
    $v = (& $VenvPython -c 'import sys;print(sys.version.split()[0])')
    Say PASS "venv present: $VenvPython (Python $v)"
    $probe = @'
import importlib.metadata as m, json
want = ["faster-whisper","ctranslate2","onnxruntime","numpy","sentencepiece","fastthaig2p","pythainlp","tltk","scipy","nvidia-cublas-cu12","nvidia-cudnn-cu12"]
out = {}
for w in want:
    try: out[w] = m.version(w)
    except Exception: out[w] = None
print(json.dumps(out))
'@
    $pk = $probe | & $VenvPython -I - | ConvertFrom-Json
    foreach ($n in $pk.PSObject.Properties) {
        if ($n.Value) { Say PASS ("package {0} {1}" -f $n.Name, $n.Value) } else { Say FAIL ("package {0} is NOT installed (run setup-demo.ps1)" -f $n.Name) }
    }
    # Forbidden-by-instruction packages must be absent (GPL espeak-ng path, Piper).
    foreach ($bad in @('piper-tts', 'espeakng-loader', 'phonemizer', 'kokoro-onnx')) {
        $r = & $VenvPython -I -c "import importlib.metadata as m,sys
try: m.version('$bad'); print('present')
except Exception: print('absent')"
        if ($r -eq 'present') { Say FAIL "package $bad is installed but is excluded for this demo (GPL/NC path)" }
    }
} else { Say FAIL "venv missing at $VenvDir (run setup-demo.ps1)" }

# --- Sidecar scripts in the repo
foreach ($s in @($SttEdgeScript, $SttScript, $TtsScript)) {
    if (Test-Path -LiteralPath $s) { Say PASS "sidecar script: $s" } else { Say FAIL "sidecar script missing: $s" }
}

# --- Models
foreach ($f in $SttEdgeFiles.Keys) {
    $p = Join-Path $SttEdgeDir $f
    if (-not (Test-Path -LiteralPath $p)) { Say FAIL "STT (OpenThai Edge) file missing: $p (run setup-demo.ps1)"; continue }
    if ($Deep -and (Get-FileSha256 $p) -ne $SttEdgeFiles[$f]) { Say FAIL "STT (OpenThai Edge) file sha256 mismatch: $p" }
    else { Say PASS ("STT (OpenThai Edge) file: {0} ({1:N1} MB)" -f $p, ((Get-Item -LiteralPath $p).Length / 1MB)) }
}
foreach ($f in $SttEdgeLicenceFiles.Keys) {
    $p = Join-Path $SttEdgeDir $f
    if (-not (Test-Path -LiteralPath $p)) { Say FAIL "OpenThai Edge $f missing next to the weights: $p (licence duty; run setup-demo.ps1)"; continue }
    if ($Deep -and (Get-FileSha256 $p) -ne $SttEdgeLicenceFiles[$f]) { Say WARN "OpenThai Edge $f differs from the 2026-12-06 revision" } else { Say PASS "OpenThai Edge $f present next to the weights" }
}
$sttBin = Join-Path $SttModelDir 'model.bin'
if (Test-Path -LiteralPath $sttBin) {
    $msg = "STT fallback model (faster-whisper small): $sttBin ({0:N0} MB)" -f ((Get-Item -LiteralPath $sttBin).Length / 1MB)
    if ($Deep -and (Get-FileSha256 $sttBin) -ne $SttModelBinSha) { Say WARN "$msg sha256 differs from the 2026-12-04 spike value" } else { Say PASS $msg }
} else { Say WARN "STT fallback model (faster-whisper small) not present: $sttBin (only needed for run-demo.ps1 -SttEngine whisper; setup-demo.ps1 -WithWhisper fetches it)" }
foreach ($f in $TtsFiles.Keys) {
    $p = Join-Path $TtsModelDir $f
    if (-not (Test-Path -LiteralPath $p)) { Say FAIL "TTS file missing: $p (run setup-demo.ps1)"; continue }
    if ($Deep -and (Get-FileSha256 $p) -ne $TtsFiles[$f]) { Say FAIL "TTS file sha256 mismatch: $p" } else { Say PASS "TTS file: $p" }
}
$ready = Join-Path $ModelsDir 'README-DEMO-ONLY.txt'
if (Test-Path -LiteralPath $ready) { Say PASS "models folder carries the DEMO ONLY notice" } else { Say WARN "no README-DEMO-ONLY.txt in $ModelsDir (setup-demo.ps1 writes it)" }

# --- Ollama first (the GPU headroom depends on whether the answer model is already resident)
$ver = Invoke-Ollama '/api/version'
$resident = $false
if ($ver) {
    Say PASS "Ollama is up at ${OllamaAddr} (version $($ver.version))"
    $tags = Invoke-Ollama '/api/tags'
    if ($tags -and ($tags.models | Where-Object { $_.name -eq $OllamaModel })) { Say PASS "model present: $OllamaModel" } else { Say FAIL "model $OllamaModel is NOT in the Ollama list (this kit never pulls or unloads Ollama models)" }
    $ps = Invoke-Ollama '/api/ps'
    $res = $ps.models | Where-Object { $_.name -eq $OllamaModel }
    if ($res) { $resident = $true; Say PASS ("{0} is resident ({1:N1} GB VRAM): first answer will not pay a model load" -f $OllamaModel, ($res.size_vram / 1GB)) }
    else { Say WARN "$OllamaModel is not resident: the first answer loads it (seconds, about 5.8 GB VRAM at ctx 8192)" }
} else { Say FAIL "Ollama is not reachable at ${OllamaAddr}" }

# --- GPU
$g = Get-GpuInfo
if ($g) {
    Say PASS ("GPU: {0}, {1} MiB total, {2} MiB used, {3} MiB free" -f $g.Name, $g.TotalMiB, $g.UsedMiB, $g.FreeMiB)
    $free = $g.FreeMiB
    if (-not $resident) { $free = $g.FreeMiB - $OllamaLoadMiB; Say WARN "projected headroom after $OllamaModel loads: about $free MiB (measured 5.8 GB resident; a game and the overlay take more)" }
    Say PASS "default STT (OpenThai Edge) runs on the CPU and needs no VRAM; headroom $free MiB only matters for the faster-whisper fallback (needs $SttGpuNeedMiB MiB)"
} else { Say PASS "nvidia-smi not available: default STT (OpenThai Edge) runs on the CPU anyway" }

# --- Ports and tools
if (Test-PortListening 1420) { Say WARN "port 1420 (Vite dev server) is already in use: close the other dev app first" } else { Say PASS "port 1420 free for the dev server" }
$gsi = 3000..3010 | Where-Object { Test-PortListening $_ }
if ($gsi) { Say WARN ("GSI ports in use: {0} (another Kohbor or a GSI tool; the demo takes the first free port in 3000..3010)" -f ($gsi -join ',')) } else { Say PASS "GSI ports 3000..3010 all free" }
foreach ($t in @('node', 'cargo', 'git')) {
    if (Get-Command $t -ErrorAction SilentlyContinue) { Say PASS "tool on PATH: $t" } else { Say FAIL "tool missing on PATH: $t (needed to run the app in dev)" }
}
if (Test-Path -LiteralPath (Join-Path $RepoRoot 'apps\desktop\node_modules')) { Say PASS "apps/desktop/node_modules present" } else { Say WARN "apps/desktop/node_modules missing: run-demo.ps1 will run 'corepack pnpm install' (needs the public npm registry)" }
if (Test-Path -LiteralPath 'F:\gsi-log') { Say PASS "recorded GSI sessions found at F:\gsi-log (DEMO game state source)" } else { Say WARN "F:\gsi-log not found: no recorded GSI session to replay as DEMO game state" }

Write-Host ""
Write-Host ("Summary: {0} FAIL, {1} WARN. {2}" -f $fails, $warns, $(if ($fails) { 'Not ready.' } else { 'Ready to run (WARN lines still apply).' }))
exit $(if ($fails) { 1 } else { 0 })
