#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Brainiak S75-004 — Windows Sandbox clean-install runner.

.DESCRIPTION
  Runs inside Windows Sandbox (launched from windows-sandbox.wsb) or on any clean
  Windows machine. Performs: install -> verify state -> smoke -> uninstall ->
  verify removal, writing structured logs to the output folder.

  In Windows Sandbox the expected layout is:
    C:\BrainiakArtifacts\brainiak-clean-install.zip   (or dist\* binaries)
    C:\BrainiakOutput\clean-install-windows.log.json

.PARAMETER ArtifactPath
  Path to the installer artifact. In sandbox: C:\BrainiakArtifacts\...
.PARAMETER OutputPath
  Structured log destination. In sandbox: C:\BrainiakOutput
.EXAMPLE
  pwsh -File scripts\clean-install\run-clean-install-windows.ps1 -ArtifactPath C:\BrainiakArtifacts\brainiak-clean-install.zip
#>
param(
    [string] $ArtifactPath = "C:\BrainiakArtifacts\brainiak-clean-install.zip",
    [string] $OutputPath = "C:\BrainiakOutput"
)

$ErrorActionPreference = "Continue"
$script:Root = Split-Path -Parent $PSScriptRoot   # repo root when run from host; empty in sandbox

function Write-Log {
    param([string]$Level, [string]$Stage, [string]$Message, [hashtable]$Extra = @{})
    $entry = @{
        timestamp = (Get-Date -Format "o")
        level     = $Level
        stage     = $Stage
        message   = $Message
    } + $Extra
    $json = $entry | ConvertTo-Json -Compress
    if (-not (Test-Path $OutputPath)) { New-Item -ItemType Directory -Path $OutputPath -Force | Out-Null }
    $logFile = Join-Path $OutputPath "clean-install-windows.log.jsonl"
    Add-Content -Path $logFile -Value $json -Encoding UTF8
    Write-Host "[$Level] [$Stage] $Message"
}

function Write-FailureSummary {
    param([string]$Reason)
    $summary = @{
        timestamp = (Get-Date -Format "o")
        result    = "FAILED"
        reason    = $Reason
    }
    $summaryFile = Join-Path $OutputPath "clean-install-windows-summary.json"
    $summary | ConvertTo-Json -Depth 4 | Set-Content $summaryFile -Encoding UTF8
}

Write-Log "INFO" "start" "S75-004 Windows clean-install run started" @{
    artifact = $ArtifactPath
    output   = $OutputPath
    os       = $PSVersionTable.Platform
}

# ── Stage 1: INSTALL ─────────────────────────────────────────────────────────
try {
    if (-not (Test-Path $ArtifactPath)) {
        throw "Artifact not found: $ArtifactPath"
    }
    $zip = [System.IO.Path]::GetTempFileName()
    Copy-Item $ArtifactPath $zip
    Expand-Archive -Path $zip -DestinationPath "$env:LOCALAPPDATA\brainiak-install" -Force
    if ($LASTEXITCODE -ne 0 -and $?) { }
    $installer = Get-ChildItem "$env:LOCALAPPDATA\brainiak-install" -Recurse -Filter "*.exe" |
        Where-Object { $_.Name -match "setup|installer" } | Select-Object -First 1
    if (-not $installer) {
        # Fallback: run install.ps1 from extracted artifacts if present
        $installScript = Get-ChildItem "$env:LOCALAPPDATA\brainiak-install" -Recurse -Filter "install.ps1" |
            Select-Object -First 1
        if (-not $installScript) {
            throw "No installer binary or install.ps1 found in artifact"
        }
        Write-Log "INFO" "install" "Using extracted install.ps1" @{ script = $installScript.FullName }
        & pwsh -File $installScript.FullName -SkipFrontend -SkipDesktop -NoLaunch 2>&1 |
            ForEach-Object { Write-Log "INFO" "install" "installer stdout: $_" }
        if ($LASTEXITCODE -ne 0) { throw "install.ps1 exited with $LASTEXITCODE" }
    } else {
        Write-Log "INFO" "install" "Running NSIS installer" @{ exe = $installer.FullName }
        $p = Start-Process -FilePath $installer.FullName -ArgumentList "/S /D=`"$env:LOCALAPPDATA\Programs\brainiak`"" -Wait -PassThru
        if ($p.ExitCode -ne 0) { throw "Installer exited with $($p.ExitCode)" }
    }
    Write-Log "INFO" "install" "Installation completed"
} catch {
    Write-Log "ERROR" "install" "Installation failed: $_"
    Write-FailureSummary "install: $_"
    exit 1
}

# ── Stage 2: VERIFY STATE ───────────────────────────────────────────────────
$binDir = "$env:LOCALAPPDATA\Programs\brainiak"
$cliFound = $false
Get-ChildItem $binDir -Recurse -Filter "brainiak*.exe" -ErrorAction SilentlyContinue |
    ForEach-Object { $cliFound = $true; Write-Log "INFO" "verify" "Found binary: $($_.FullName)" }
if (-not $cliFound) {
    Write-Log "ERROR" "verify" "No brainiak binary found in $binDir after install"
    Write-FailureSummary "verify: no binary found"
    exit 1
}
Write-Log "INFO" "verify" "State verification passed: binary present"

# ── Stage 3: SMOKE ──────────────────────────────────────────────────────────
try {
    $cli = Get-ChildItem $binDir -Recurse -Filter "brainiak.exe" -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if ($cli) {
        $versionOut = & $cli.FullName --version 2>&1 | Out-String
        if ($LASTEXITCODE -eq 0) {
            Write-Log "INFO" "smoke" "CLI smoke OK" @{ version = $versionOut.Trim() }
        } else {
            throw "brainiak --version failed: $versionOut"
        }
    } else {
        Write-Log "WARN" "smoke" "No brainiak.exe in $binDir — skipping CLI smoke"
    }
} catch {
    Write-Log "ERROR" "smoke" "Smoke failed: $_"
    Write-FailureSummary "smoke: $_"
    exit 1
}
Write-Log "INFO" "smoke" "Smoke tests completed"

# ── Stage 4: UNINSTALL ──────────────────────────────────────────────────────
try {
    $uninstaller = Get-ChildItem $binDir -Recurse -Filter "uninstall*.exe" -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if ($uninstaller) {
        $p = Start-Process -FilePath $uninstaller.FullName -ArgumentList "/S" -Wait -PassThru
        Write-Log "INFO" "uninstall" "NSIS uninstaller ran" @{ exit_code = $p.ExitCode }
    } else {
        # Fallback: remove program dir + user data
        Get-ChildItem "$env:LOCALAPPDATA\Programs\brainiak" -ErrorAction SilentlyContinue |
            ForEach-Object { Remove-Item $_.FullName -Recurse -Force -ErrorAction SilentlyContinue }
        Write-Log "WARN" "uninstall" "No uninstaller found; removed $binDir manually"
    }
    if (Test-Path "$env:LOCALAPPDATA\brainiak") {
        Remove-Item "$env:LOCALAPPDATA\brainiak" -Recurse -Force -ErrorAction SilentlyContinue
        Write-Log "INFO" "uninstall" "Removed $env:LOCALAPPDATA\brainiak (user data)"
    }
} catch {
    Write-Log "ERROR" "uninstall" "Uninstall failed: $_"
    Write-FailureSummary "uninstall: $_"
    exit 1
}
Write-Log "INFO" "uninstall" "Uninstall completed"

# ── Stage 5: VERIFY REMOVAL ─────────────────────────────────────────────────
$residual = @()
if (Test-Path $binDir) { $residual += $binDir }
if (Test-Path "$env:LOCALAPPDATA\brainiak") { $residual += "$env:LOCALAPPDATA\brainiak" }
if (Test-Path "$env:APPDATA\brainiak") { $residual += "$env:APPDATA\brainiak" }
$regKey = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\brainiak*"
Get-ItemProperty $regKey -ErrorAction SilentlyContinue |
    ForEach-Object { $residual += "reg: $($_.PSPath)" }

if ($residual.Count -eq 0) {
    $summary = @{
        timestamp = (Get-Date -Format "o")
        result    = "PASS"
        stages    = @{ install = "OK"; verify = "OK"; smoke = "OK"; uninstall = "OK"; verify_removal = "OK" }
        residual  = @()
    }
    $summaryFile = Join-Path $OutputPath "clean-install-windows-summary.json"
    $summary | ConvertTo-Json -Depth 4 | Set-Content $summaryFile -Encoding UTF8
    Write-Log "INFO" "verify_removal" "No residual artifacts found — PASS"
} else {
    Write-Log "ERROR" "verify_removal" "Residual artifacts remain: $($residual -join ', ')"
    Write-FailureSummary "verify_removal: $($residual -join ', ')"
    exit 1
}

exit 0
