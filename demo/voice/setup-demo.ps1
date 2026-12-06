<#
.SYNOPSIS
  DEMO ONLY. Creates the venv, installs pinned requirements, and puts the models into the ignored demo folder. Idempotent.
.DESCRIPTION
  Everything lands under $DemoRoot (default F:\kohbor-demo, outside git): venv\, models\. Models already on this machine
  (earlier spikes) are COPIED after a sha256 check; only missing ones are downloaded from public hubs (GitHub release,
  Hugging Face), no account, no key. Nothing is written into the repository. Run it again any time: finished steps are skipped.
  STT: OpenThai2.1 ASR Edge is the default (about 0.24 GB, fetched from Hugging Face with sha256 checks, LICENSE and NOTICE copied next to
  the weights). faster-whisper small (0.46 GB) is only fetched with -WithWhisper (fallback engine).
  Licence note: DEMO ONLY, not for distribution. Kokoro-Thai code is Apache-2.0, its training-data provenance is UNCONFIRMED.
  Piper Thai (CC BY-NC-SA), espeak-ng and anything GPL are deliberately not installed.
#>
param([switch]$Force, [switch]$WithWhisper)
. "$PSScriptRoot\common.ps1"
function Step([string]$t) { Write-Host "`n== $t" }

Step "demo root $DemoRoot"
New-Item -ItemType Directory -Force -Path $DemoRoot, $ModelsDir | Out-Null

Step 'venv'
if ((Test-Path -LiteralPath $VenvPython) -and -not $Force) { Write-Host "venv exists: $VenvPython (skipped)" }
else {
    $py = Find-Python312
    if ($py) { & $py -m venv $VenvDir }
    else {
        $uv = Get-Command uv -ErrorAction SilentlyContinue
        if (-not $uv) { throw 'No Python 3.12 and no uv found. Install Python 3.12 (python.org) and run again.' }
        Write-Host 'No Python 3.12 found: asking uv to fetch one from its public index.'
        & $uv.Source venv --python 3.12 $VenvDir
    }
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $VenvPython)) { throw 'venv creation failed' }
}

Step 'pinned packages (requirements-demo.txt; needs git on PATH for the FastThaiG2P pin)'
$req = Join-Path $PSScriptRoot 'requirements-demo.txt'
& $VenvPython -m pip install --disable-pip-version-check -q -r $req
if ($LASTEXITCODE -ne 0) { throw 'pip install failed' }
& $VenvPython -m pip freeze | Out-Host

function Get-Model([string]$Dir, [hashtable]$Sha, [string[]]$ReuseDirs, [string]$UrlBase) {
    New-Item -ItemType Directory -Force -Path $Dir | Out-Null
    foreach ($name in $Sha.Keys) {
        $dest = Join-Path $Dir $name
        $want = $Sha[$name]
        if ((Test-Path -LiteralPath $dest) -and ((-not $want) -or ((Get-FileSha256 $dest) -eq $want))) { Write-Host "ok (present): $dest"; continue }
        $copied = $false
        foreach ($r in $ReuseDirs) {
            $src = Join-Path $r $name
            if ((Test-Path -LiteralPath $src) -and ((-not $want) -or ((Get-FileSha256 $src) -eq $want))) {
                Copy-Item -LiteralPath $src -Destination $dest -Force; Write-Host "reused (copied, hash ok): $src"; $copied = $true; break
            }
        }
        if ($copied) { continue }
        Write-Host "downloading: $UrlBase$name"
        Invoke-WebRequest -Uri ($UrlBase + $name) -OutFile $dest -UseBasicParsing
        if ($want -and ((Get-FileSha256 $dest) -ne $want)) { Remove-Item -LiteralPath $dest -Force; throw "sha256 mismatch after download: $name" }
    }
}

Step 'TTS model: Kokoro-Thai (AWS FastThaiG2P v0.3.0 release)'
Get-Model $TtsModelDir $TtsFiles $TtsReuse $TtsUrlBase

Step 'STT model: OpenThai2.1 ASR Edge (onnx files, OpenThai Community License 1.0; model is not in git, fetched here)'
Get-Model $SttEdgeDir $SttEdgeFiles $SttEdgeReuse ($SttEdgeUrlBase + 'onnx/')
Get-Model $SttEdgeDir $SttEdgeLicenceFiles $SttEdgeLicenceReuse $SttEdgeUrlBase

if ($WithWhisper) {
    Step 'STT fallback model: faster-whisper small (CTranslate2, Systran)'
    $sttSha = [ordered]@{ 'config.json' = $null; 'model.bin' = $SttModelBinSha; 'tokenizer.json' = $null; 'vocabulary.txt' = $null }
    Get-Model $SttModelDir $sttSha $SttReuse $SttUrlBase
} else { Write-Host 'faster-whisper fallback model not fetched (add -WithWhisper to get it)' }

Step 'notice files'
$notice = @"
DEMO ONLY - NOT FOR DISTRIBUTION - LICENCE / PROVENANCE UNCONFIRMED

This folder holds voice and speech-recognition model weights for the owner's own machine and pitch rehearsal.
They must NOT be committed to git, copied into an installer, uploaded, or given to anyone.

- tts\kokoro-thai-fastthai : AWS FastThaiG2P v0.3.0 Kokoro-Thai (code and release Apache-2.0).
  The training data and voice (voicepack thai_som) provenance is NOT confirmed. Owner/legal must confirm before any shipping.
- stt\openthai-edge : OpenThai2.1 ASR Edge by iApp Technology, OpenThai Community License 1.0 (LICENSE and NOTICE sit next to the weights; keep them).
  Free commercial use only while the organisation's group revenue is <= USD 10M a year; passing the weights on means passing the licence,
  NOTICE and the line 'Built on [name] by iApp Technology, released under the OpenThai Community License 1.0.' Owner accepted these terms
  2026-12-06 (docs/governance/DECISION-LOG.md); legal review not done.
- stt\faster-whisper-small (only with -WithWhisper): OpenAI Whisper small converted by Systran for CTranslate2 (MIT per model card; not re-verified here).
- Excluded on purpose: Piper Thai (CC BY-NC-SA), espeak-ng and phonemizer (GPL), Windows OneCore voices.
Decision record: PM decision under delegation, 2026-12-06, not owner-confirmed on licence.
"@
Write-Utf8NoBom (Join-Path $ModelsDir 'README-DEMO-ONLY.txt') $notice
Write-Utf8NoBom (Join-Path $DemoRoot 'README-DEMO-ONLY.txt') $notice
Write-Host "wrote README-DEMO-ONLY.txt"

Step 'sidecar config for this machine'
$cfgPath = Join-Path $DemoRoot 'voice-sidecars.json'
$dev = New-VoiceSidecarsConfig -OutFile $cfgPath
Write-Host "wrote $cfgPath (STT: OpenThai Edge on $dev). run-demo.ps1 writes a fresh copy into each demo data dir."

Write-Host "`nDone. Next: .\check-env.ps1 -Deep   then   .\run-demo.ps1"
