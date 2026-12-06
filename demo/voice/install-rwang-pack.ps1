<#
.SYNOPSIS
  DEMO ONLY. Verifies the rwang announcer pack and stages it inside the CURRENT DEMO data dir, so you can import it on the Packs page.
.DESCRIPTION
  Pack: synthetic voice rwang, INTERNAL DEMO ONLY, not for distribution, licence/provenance unresolved. The zip stays outside git
  (default F:\kohbor-demo\packs\kohbor-rwang-demo-r1.zip). The media store belongs to the running app and an external tool must not write
  into it (MEDIA-PACK-SPEC MP-06), so this script does NOT touch media\revisions or registry files: it copies the zip to
  <demo data dir>\import\ and the app imports it from there (Packs page, then activate).
  Checks, all before any write: sha256 and size against demo\voice\rwang-pack-mapping.json, mapping against contracts\event-catalog.json
  (no critical events), zip descriptor events and audio profile (mono 48 kHz PCM16) against the mapping, and that the target is a run dir
  under <demo root>\run (never the real app data dir). Idempotent: running again reports already-staged.
  -DataDir : demo data dir; default is the one run-demo.ps1 wrote to <demo root>\run\current.json.
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File demo\voice\install-rwang-pack.ps1
#>
param([string]$Zip = '', [string]$DataDir = '')
. "$PSScriptRoot\common.ps1"

if (-not $Zip) { $Zip = Join-Path $DemoRoot 'packs\kohbor-rwang-demo-r1.zip' }
if (-not $DataDir) {
    $cur = Join-Path $DemoRoot 'run\current.json'
    if (-not (Test-Path -LiteralPath $cur)) { Write-Host "STOP: $cur not found. Run demo\voice\run-demo.ps1 first (it creates the fresh DEMO data dir)."; exit 1 }
    $DataDir = (Get-Content -Raw -LiteralPath $cur | ConvertFrom-Json).data_dir
}
$python = if (Test-Path -LiteralPath $VenvPython) { $VenvPython } else { 'python' }
$out = & $python -I -B (Join-Path $PSScriptRoot 'rwang_pack.py') `
    --zip $Zip --mapping (Join-Path $PSScriptRoot 'rwang-pack-mapping.json') `
    --catalog (Join-Path $RepoRoot 'contracts\event-catalog.json') --data-dir $DataDir --demo-root $DemoRoot
if ($LASTEXITCODE -ne 0) { Write-Host 'STOP: nothing was installed (see REFUSED above).'; exit 1 }
$r = $out | ConvertFrom-Json
Write-Host "rwang pack: $($r.action)"
Write-Host "  staged : $($r.target)"
Write-Host "  sha256 : $($r.sha256) (matches rwang-pack-mapping.json)"
Write-Host "  events : $($r.events -join ', ')"
Write-Host @"

NEXT (in the running DEMO app; the script cannot do this, nobody has listened to the clips yet):
  1. Packs page > import a pack > pick the staged file above > check the summary says synthetic voice rwang, INTERNAL DEMO ONLY.
  2. Activate it (idle, no match). Critical events (health_danger, risk_alert, risk_revision) are NOT in this pack: they need owner authorization.
  3. Trigger: see the rwang step added to demo\voice\DEMO-SCRIPT.md (step 11).
Data dir: $DataDir (DEMO only; the real app data dir was not touched)
"@
exit 0
