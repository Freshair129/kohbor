# DEMO ONLY helpers shared by check-env.ps1, setup-demo.ps1, run-demo.ps1, start-replay.ps1.
# Dot-source it: . "$PSScriptRoot\common.ps1". ASCII only (Windows PowerShell 5.1 reads BOM-less files as ANSI).
# Nothing here writes into the repository. Weights, venv and run data live under $DemoRoot (outside git).

$ErrorActionPreference = 'Stop'
$script:RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$script:DemoRoot = if ($env:KOHBOR_DEMO_ROOT) { $env:KOHBOR_DEMO_ROOT } else { 'F:\kohbor-demo' }
$script:VenvDir = Join-Path $DemoRoot 'venv'
$script:VenvPython = Join-Path $VenvDir 'Scripts\python.exe'
$script:ModelsDir = Join-Path $DemoRoot 'models'
$script:SttModelDir = Join-Path $ModelsDir 'stt\faster-whisper-small'
$script:TtsModelDir = Join-Path $ModelsDir 'tts\kokoro-thai-fastthai'
$script:SttScript = Join-Path $RepoRoot 'tools\voice\faster_whisper_sidecar.py'
$script:TtsScript = Join-Path $RepoRoot 'tools\voice\kokoro_tts_sidecar.py'
$script:OllamaAddr = '127.0.0.1:11434'
$script:OllamaModel = 'qwen3.5:9b'
# VRAM the STT (small, int8_float16) needed beyond the baseline in the 2026-12-04 trial was +530 MiB; keep a margin.
$script:SttGpuNeedMiB = 900
# Resident size of qwen3.5:9b at ctx 8192 measured by `ollama ps` in the 2026-12-04 spikes.
$script:OllamaLoadMiB = 5900

# Known places where earlier spikes left identical files (sha256 checked before reuse). Copy, never move.
$script:SttReuse = @('F:\g-voice-stt-models\c4-faster-whisper-small')
$script:TtsReuse = @('F:\kohbor-coord\spikes\voice-tts-20261204\dl\fastthai')

# name -> sha256 (from the AWS release digests and the 2026-12-04 spikes)
$script:TtsFiles = [ordered]@{
    'config.json'      = 'ea8e1a52dd433e27d953255d2bf340fc754ec62a60686d112136c4eee603709f'
    'kokoro_thai.onnx' = 'a41a5ea020919e47df03226aebe72a64833bc666dfd6eeca6744d8c248270038'
    'thai_som.npy'     = 'bdec2300889bd5db59c81a4f0e1604c78124abf6096d6e84d4db1bbeef122240'
}
$script:TtsUrlBase = 'https://github.com/awslabs/FastThaiG2P/releases/download/v0.3.0/'
$script:SttFiles = @('config.json', 'model.bin', 'tokenizer.json', 'vocabulary.txt')
$script:SttModelBinSha = '3e305921506d8872816023e4c273e75d2419fb89b24da97b4fe7bce14170d671'
$script:SttUrlBase = 'https://huggingface.co/Systran/faster-whisper-small/resolve/main/'

function Get-FileSha256([string]$Path) { (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant() }

function Get-GpuInfo {
    # Returns $null when nvidia-smi is missing or fails; never throws.
    try {
        $smi = Get-Command nvidia-smi -ErrorAction Stop
        $row = (& $smi.Source --query-gpu=name,memory.total,memory.used --format=csv,noheader,nounits) | Select-Object -First 1
        $p = $row -split ',\s*'
        [pscustomobject]@{ Name = $p[0]; TotalMiB = [int]$p[1]; UsedMiB = [int]$p[2]; FreeMiB = [int]$p[1] - [int]$p[2] }
    } catch { $null }
}

function Invoke-Ollama([string]$Path) {
    # Loopback only. Returns $null when Ollama is not reachable.
    try { Invoke-RestMethod -Uri ("http://{0}{1}" -f $OllamaAddr, $Path) -TimeoutSec 4 } catch { $null }
}

function Test-PortListening([int]$Port) {
    $c = Get-NetTCPConnection -State Listen -LocalPort $Port -ErrorAction SilentlyContinue
    return [bool]$c
}

function Find-Python312 {
    # Order: py launcher, uv, the interpreter the spikes used. Returns a path or $null.
    try { $p = (& py -3.12 -c 'import sys;print(sys.executable)' 2>$null); if ($LASTEXITCODE -eq 0 -and $p) { return $p.Trim() } } catch {}
    foreach ($uv in @('uv', "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\astral-sh.uv_Microsoft.Winget.Source_8wekyb3d8bbwe\uv.exe")) {
        try { $p = (& $uv python find 3.12 2>$null); if ($LASTEXITCODE -eq 0 -and $p) { return $p.Trim() } } catch {}
    }
    $known = 'F:\paiya-wt\i2-patch-01a1d5f6\verify-python\python\cpython-3.12.10-windows-x86_64-none\python.exe'
    if (Test-Path -LiteralPath $known) { return $known }
    return $null
}

function Get-SttDevice([string]$Requested) {
    # auto: GPU when there is room beside the resident LLM, else CPU (reported by callers, never hidden).
    if ($Requested -eq 'cuda' -or $Requested -eq 'cpu') { return $Requested }
    $g = Get-GpuInfo
    if (-not $g) { return 'cpu' }
    $free = $g.FreeMiB
    $ps = Invoke-Ollama '/api/ps'
    if (-not ($ps -and ($ps.models | Where-Object { $_.name -eq $OllamaModel }))) { $free -= $OllamaLoadMiB }
    if ($free -ge $SttGpuNeedMiB) { return 'cuda' }
    return 'cpu'
}

function Write-Utf8NoBom([string]$Path, [string]$Text) {
    [System.IO.File]::WriteAllText($Path, $Text, (New-Object System.Text.UTF8Encoding($false)))
}

function New-VoiceSidecarsConfig {
    # Writes voice-sidecars.json in the exact schema of apps/desktop/src-tauri/src/voice/config.rs:
    # absolute program paths, 127.0.0.1 only, six timeouts, no secrets. English TTS is not configured (Thai-only demo).
    param([Parameter(Mandatory)][string]$OutFile, [string]$SttDevice = 'auto', [string]$Language = 'auto')
    $dev = Get-SttDevice $SttDevice
    $compute = if ($dev -eq 'cuda') { 'int8_float16' } else { 'int8' }
    $sttArgs = @('-I', '-B', $SttScript, '--model-path', $SttModelDir, '--compute-type', $compute, '--device', $dev)
    if ($Language -ne 'auto') { $sttArgs += @('--language', $Language) }
    $ttsArgs = @('-I', '-B', $TtsScript,
        '--th-model', (Join-Path $TtsModelDir 'kokoro_thai.onnx'),
        '--th-voice', (Join-Path $TtsModelDir 'thai_som.npy'),
        '--th-config', (Join-Path $TtsModelDir 'config.json'), '--threads', '4')
    $cfg = [ordered]@{
        stt = [ordered]@{ program = $VenvPython; args = $sttArgs }
        tts = [ordered]@{ program = $VenvPython; args = $ttsArgs }
        ollama_addr = $OllamaAddr
        ollama_model = $OllamaModel
        timeouts_ms = [ordered]@{
            stt_ms = 15000; tts_clause_ms = 10000; answer_ms = 25000
            ollama_connect_ms = 2500; ollama_first_byte_ms = 10000; ollama_total_ms = 30000
        }
    }
    $dir = Split-Path -Parent $OutFile
    if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    Write-Utf8NoBom $OutFile (($cfg | ConvertTo-Json -Depth 6) + "`n")
    return $dev
}
