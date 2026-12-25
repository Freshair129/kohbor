<#
.SYNOPSIS
    Installs the Kohbor workflow guard as a machine-level Claude Code hook (owner decision W6, 2026-12-25).
.DESCRIPTION
    Run by the owner in an elevated Windows PowerShell:
        powershell -ExecutionPolicy Bypass -File <this file>
    Copies kohbor_guard.py to <TargetRoot>\kohbor-guard, writes its config, self-tests the copy, then adds only a
    "hooks" entry to <TargetRoot>\managed-settings.json (backup first, atomic, validated). Nothing that turns off
    user, project or plugin hooks is set. Running it again updates the copy and keeps the enforcement date.
.PARAMETER Uninstall
    Removes the guard's hooks entry and the installed copy.
.PARAMETER TargetRoot
    Default: C:\Program Files\ClaudeCode. Another folder (for tests) needs no administrator rights.
.PARAMETER ResetWindow
    Starts the log-only window of the test-build rule again.
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [switch]$Uninstall,
    [string]$TargetRoot,
    [string]$PythonPath,
    [string]$Primary = 'F:\kohbor',
    [string]$CoordDir = 'F:\kohbor-coord',
    [string]$LanesDir = 'F:\cargo-lanes',
    [string]$UserProfileDir = $env:USERPROFILE,
    [int]$EnforceHours = 48,
    [switch]$ResetWindow
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

$programFiles = $env:ProgramW6432
if (-not $programFiles) { $programFiles = $env:ProgramFiles }

if (-not $TargetRoot) {
    $TargetRoot = Join-Path $programFiles 'ClaudeCode'
}
$TargetRoot = [System.IO.Path]::GetFullPath($TargetRoot).TrimEnd('\')

if ($TargetRoot.StartsWith($programFiles, [System.StringComparison]::OrdinalIgnoreCase) -and -not $WhatIfPreference) {
    $principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw "Writing $TargetRoot needs an elevated PowerShell (Run as administrator)."
    }
}

$source = Join-Path $PSScriptRoot 'kohbor_guard.py'
$helper = Join-Path $PSScriptRoot 'guard_settings.py'
$guardDir = Join-Path $TargetRoot 'kohbor-guard'
$installed = Join-Path $guardDir 'kohbor_guard.py'
$config = Join-Path $guardDir 'kohbor_guard_config.json'
$settings = Join-Path $TargetRoot 'managed-settings.json'

$recovery = @"
If Claude Code does not start afterwards, in an elevated PowerShell run:
    Remove-Item -LiteralPath '$settings'
or copy the newest '$settings.bak-*' back over it.
"@

if (-not $PythonPath) {
    $found = Get-Command python.exe -All -ErrorAction SilentlyContinue |
        Where-Object { $_.Source -notlike '*\WindowsApps\*' } |
        Select-Object -First 1
    if (-not $found) {
        throw "python.exe was not found on PATH; pass -PythonPath <full path to python.exe>.`n$recovery"
    }
    $PythonPath = $found.Source
}
$python = & $PythonPath -I -c "import sys; print(sys.executable if sys.version_info >= (3, 9) else '')"
if ($LASTEXITCODE -ne 0 -or -not $python) { throw "Python 3.9 or newer is needed; '$PythonPath' did not qualify." }
if (-not (Test-Path -LiteralPath $python)) { throw "The interpreter '$python' does not exist." }

function Invoke-GuardHelper {
    param([string[]]$HelperArgs)
    & $python -I -B $helper @HelperArgs
    if ($LASTEXITCODE -ne 0) { throw "guard_settings.py $($HelperArgs[0]) failed (exit $LASTEXITCODE)." }
}

# Refuse early on a settings file that cannot be merged, before anything is copied or removed.
Invoke-GuardHelper @('check', '--settings', $settings)

if ($Uninstall) {
    if ($PSCmdlet.ShouldProcess($settings, 'remove the guard hooks (backup first)')) {
        Invoke-GuardHelper @('remove', '--settings', $settings)
    }
    foreach ($file in @($installed, $config, "$installed.new")) {
        if ((Test-Path -LiteralPath $file) -and $PSCmdlet.ShouldProcess($file, 'delete')) {
            Remove-Item -LiteralPath $file -Force
        }
    }
    if ((Test-Path -LiteralPath $guardDir) -and -not (Get-ChildItem -LiteralPath $guardDir -Force) -and
        $PSCmdlet.ShouldProcess($guardDir, 'delete the empty folder')) {
        Remove-Item -LiteralPath $guardDir -Force
    }
    Write-Host 'Guard uninstalled. Running Claude Code sessions drop the hook when they reload settings.'
    return
}

if ($PSCmdlet.ShouldProcess($installed, "copy the guard, write its config and self-test it")) {
    New-Item -ItemType Directory -Force -Path $guardDir | Out-Null
    $staged = "$installed.new"
    $stagedConfig = "$config.new"
    Copy-Item -LiteralPath $source -Destination $staged -Force
    $configArgs = @(
        'config', '--config', $stagedConfig, '--previous', $config, '--guard', $staged, '--root', $TargetRoot,
        '--primary', $Primary, '--coord', $CoordDir, '--lanes', $LanesDir,
        '--home', $UserProfileDir, '--hours', "$EnforceHours"
    )
    if ($ResetWindow) { $configArgs += '--reset-window' }
    try {
        Invoke-GuardHelper $configArgs
        # The copy is tested before it replaces a working one.
        Invoke-GuardHelper @('selftest', '--python', $python, '--guard', $staged, '--config', $stagedConfig)
    }
    catch {
        Remove-Item -LiteralPath $staged, $stagedConfig -Force -ErrorAction SilentlyContinue
        throw
    }
    Move-Item -LiteralPath $staged -Destination $installed -Force
    Move-Item -LiteralPath $stagedConfig -Destination $config -Force
}

if ($PSCmdlet.ShouldProcess($settings, 'add the guard hooks entry (backup first)')) {
    Invoke-GuardHelper @('merge', '--settings', $settings, '--python', $python, '--guard', $installed)
}

if (Test-Path -LiteralPath $installed) {
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $installed).Hash.ToLowerInvariant()
    Write-Host "Installed guard: $installed"
    Write-Host "SHA-256: $hash"
    Write-Host "Python: $python"
}

$policy = Get-ItemProperty -Path 'HKLM:\SOFTWARE\Policies\ClaudeCode' -ErrorAction SilentlyContinue
if ($policy) {
    Write-Warning 'HKLM\SOFTWARE\Policies\ClaudeCode exists: it outranks the file, so the hook may be ignored.'
}

Write-Host $recovery
Write-Host 'Check in a new session: /status lists "Enterprise managed settings (file)", /hooks lists both hooks.'
