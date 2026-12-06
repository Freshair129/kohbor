<#
.SYNOPSIS
  DEMO ONLY. Prepares a fresh demo data dir with a generated voice-sidecars.json, warms Ollama, prints the exact steps, and starts the app in dev.
.DESCRIPTION
  The app runs as a DEMO instance (KOHBOR_DEMO=1, a NEW empty KOHBOR_DATA_DIR under the demo root, a random test token), so it never touches
  the real app data, the real consent, or the real GSI config. Voice stays OFF until you switch it on in Settings (consent and PTT are
  off by default; the fresh data dir resets them on every run).
  -NoLaunch : do everything except starting the app (prints the steps and the command).
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File demo\voice\run-demo.ps1
#>
param([ValidateSet('auto', 'cuda', 'cpu')][string]$SttDevice = 'auto', [ValidateSet('auto', 'th')][string]$Language = 'auto',
      [ValidateSet('edge', 'whisper')][string]$SttEngine = 'edge', [switch]$NoLaunch, [switch]$SkipWarm)
. "$PSScriptRoot\common.ps1"

& "$PSScriptRoot\check-env.ps1" | Out-Host
if ($LASTEXITCODE -ne 0) { Write-Host "`nSTOP: fix the FAIL lines above (setup-demo.ps1 fixes most) and run again."; exit 1 }

# fresh data dir every run: GSI token file of an existing dir would win, and consent must start OFF for the rehearsal
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$dataDir = Join-Path $DemoRoot "run\$stamp"
New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
$cfg = Join-Path $dataDir 'voice-sidecars.json'
$dev = New-VoiceSidecarsConfig -OutFile $cfg -SttDevice $SttDevice -Language $Language -SttEngine $SttEngine
& $VenvPython -I -B (Join-Path $PSScriptRoot 'validate_config.py') $cfg
if ($LASTEXITCODE -ne 0) { Write-Host 'STOP: generated config rejected.'; exit 1 }
if ($SttEngine -eq 'edge') { Write-Host 'STT: OpenThai Edge (ONNX Runtime, CPU, whole utterance after key-up; about 0.2-0.5 s per short clip on synthetic audio)' }
else { Write-Host "STT: faster-whisper fallback, device $dev" $(if ($dev -eq 'cpu') { '(CPU: expect 5-9 s per question; say so honestly in the pitch)' } else { '(GPU, small int8_float16)' }) }

$chars = [char[]]('abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789')
$token = -join (1..32 | ForEach-Object { $chars | Get-Random })
@{ data_dir = $dataDir; token = $token; started = $stamp } | ConvertTo-Json | Out-File -Encoding ascii (Join-Path $DemoRoot 'run\current.json')

if (-not $SkipWarm) { & "$PSScriptRoot\warm-ollama.ps1"; if ($LASTEXITCODE -ne 0) { Write-Host 'WARN: Ollama warm-up failed; the app will show the answer as unavailable.' } }

$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $DemoRoot 'target' }
$launch = "corepack pnpm@12.18.0 --dir apps/desktop tauri dev"
Write-Host @"

================ DEMO STEPS (details and Thai script: demo\voice\DEMO-SCRIPT.md) ================
Data dir : $dataDir
Config   : $cfg
Cargo    : CARGO_TARGET_DIR=$target (first build takes several minutes)

 1. This window starts the app ("$launch"). Wait for the Command Deck window.
 2. In a SECOND terminal, once the app is up, feed DEMO game state (a recorded session replayed to the DEMO instance, loop):
        powershell -ExecutionPolicy Bypass -File demo\voice\start-replay.ps1
 3. Settings > Hotkeys tab > the voice section (Thai title: "Talk to Kohbor"): switch microphone consent ON (read the disclosure), then switch push-to-talk ON.
 4. Hold Ctrl+Alt+V, ask in Thai or English, release. Answer is shown and spoken. Press again during the answer to preempt it.
 5. Same tab, the advice section: press the manual advice button. Then switch consent OFF and show that Ctrl+Alt+V no longer opens the mic.
 If a status chip says unavailable, that is the truth: do not hide it (see "if something fails" in DEMO-SCRIPT.md).
=================================================================================================
"@
if ($NoLaunch) { Write-Host "-NoLaunch: not starting the app. Environment to use:"; Write-Host "  KOHBOR_DEMO=1  KOHBOR_DATA_DIR=$dataDir  KOHBOR_TEST_TOKEN=<in $DemoRoot\run\current.json>  CARGO_TARGET_DIR=$target"; exit 0 }

Push-Location $RepoRoot
try {
    if (-not (Test-Path -LiteralPath 'apps\desktop\node_modules')) {
        Write-Host 'Installing frontend packages (public npm registry; frozen lockfile)...'
        corepack pnpm@12.18.0 --dir apps/desktop install --frozen-lockfile
        if ($LASTEXITCODE -ne 0) { throw 'pnpm install failed' }
    }
    $env:KOHBOR_DEMO = '1'; $env:KOHBOR_DATA_DIR = $dataDir; $env:KOHBOR_TEST_TOKEN = $token; $env:CARGO_TARGET_DIR = $target
    corepack pnpm@12.18.0 --dir apps/desktop tauri dev
}
finally { Pop-Location }
