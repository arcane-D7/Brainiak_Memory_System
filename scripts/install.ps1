#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Brainiak installer — stops running instances, rebuilds everything, installs binaries, starts fresh.

.DESCRIPTION
  1. Detects all running brainiak processes (brainiak.exe, brainiak-desktop.exe)
  2. Gracefully kills them (taskkill)
  3. Builds the dashboard frontend (pnpm build)
  4. Builds the Tauri desktop app (pnpm tauri build)
  5. Builds and installs the CLI (cargo install --path apps/cli)
  6. Copies the desktop binary to ~/.cargo/bin
  7. Optionally launches the dashboard

.PARAMETER SkipFrontend
  Skip the dashboard frontend build step.

.PARAMETER SkipDesktop
  Skip the Tauri desktop build step.

.PARAMETER NoLaunch
  Do not launch the dashboard after installation.

.PARAMETER PopulateKnowledge
  After launching, populate the global knowledge base with project facts.

.EXAMPLE
  .\scripts\install.ps1
  Full install + launch.

.EXAMPLE
  .\scripts\install.ps1 -NoLaunch -PopulateKnowledge
  Install only, populate knowledge, don't launch.
#>

param(
    [switch] $SkipFrontend,
    [switch] $SkipDesktop,
    [switch] $NoLaunch,
    [switch] $PopulateKnowledge
)

$ErrorActionPreference = "Stop"
$script:Root = Split-Path -Parent $PSScriptRoot

# Ensure we're in the project root
Push-Location $script:Root

# ── Colour helpers ──────────────────────────────────────────────────────────
function Write-Step   { param($t) Write-Host "`n>>> $t" -ForegroundColor Cyan }
function Write-OK     { param($t) Write-Host "  ✓ $t" -ForegroundColor Green }
function Write-Warn   { param($t) Write-Host "  ⚠ $t" -ForegroundColor Yellow }
function Write-Err    { param($t) Write-Host "  ✗ $t" -ForegroundColor Red }

# ── Build-meta helpers ───────────────────────────────────────────────────────
function Get-BuildMeta {
    $metaPath = Join-Path $script:Root "build-meta.json"
    if (Test-Path $metaPath) {
        return Get-Content $metaPath -Raw | ConvertFrom-Json
    }
    return [PSCustomObject]@{ release = "0.1.0"; build = 0; last_built = "unknown" }
}

function Set-BuildMeta ($meta) {
    $metaPath = Join-Path $script:Root "build-meta.json"
    $meta | ConvertTo-Json -Depth 2 | Set-Content $metaPath -Encoding UTF8
}

function Step-BuildCounter {
    Write-Step "0/6  Bumping dev build counter…"
    $meta = Get-BuildMeta
    $meta.build    = [int]$meta.build + 1
    $meta.last_built = (Get-Date -Format "yyyy-MM-dd")
    Set-BuildMeta $meta
    Write-OK "Dev build: $($meta.release)+dev.$($meta.build)  (built $($meta.last_built))"
}

Step-BuildCounter

# ══════════════════════════════════════════════════════════════════════════════
# 1. DETECT & KILL running instances
# ══════════════════════════════════════════════════════════════════════════════
Write-Step "1/6  Detecting running Brainiak processes…"

$procs = @(Get-Process -Name "brainiak", "brainiak-desktop" -ErrorAction SilentlyContinue)
if ($procs.Count -gt 0) {
    Write-Warn "Found $($procs.Count) running process(es):"
    $procs | ForEach-Object { Write-Host "       $($_.ProcessName) (PID $($_.Id))" }
    
    # Try graceful close first via the API (port 7747)
    try {
        $null = Invoke-RestMethod -Uri "http://127.0.0.1:7747/health" -TimeoutSec 2 -ErrorAction Stop
        Write-OK "API is alive — sending graceful shutdown…"
        try { $null = Invoke-RestMethod -Uri "http://127.0.0.1:7747/api/v1/ops/shutdown" -Method POST -TimeoutSec 3 -ErrorAction SilentlyContinue } catch {}
        Start-Sleep 2
    } catch {
        Write-Warn "API not reachable — using force kill."
    }
    
    # Force kill any remaining
    taskkill /F /IM brainiak.exe /IM brainiak-desktop.exe 2>$null | Out-Null
    Start-Sleep 2
    
    # Verify all gone
    $remaining = @(Get-Process -Name "brainiak", "brainiak-desktop" -ErrorAction SilentlyContinue)
    if ($remaining.Count -eq 0) {
        Write-OK "All processes terminated."
    } else {
        Write-Err "Some processes could not be killed: $($remaining.ProcessName -join ', ')"
        exit 1
    }
} else {
    Write-OK "No running Brainiak processes detected."
}

# ══════════════════════════════════════════════════════════════════════════════
# 2. BUILD dashboard frontend
# ══════════════════════════════════════════════════════════════════════════════
if (-not $SkipFrontend) {
    Write-Step "2/6  Building dashboard frontend…"
    
    Push-Location "$script:Root\apps\dashboard"
    try {
        pnpm install 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "pnpm install failed" }
        
        $tsResult = pnpm exec tsc --noEmit 2>&1
        if ($LASTEXITCODE -ne 0) {
            Write-Warn "TypeScript errors (non-fatal):`n$tsResult"
        } else {
            Write-OK "TypeScript check passed."
        }
        
        pnpm build 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "pnpm build failed" }
        Write-OK "Dashboard built → apps/dashboard/dist/"
    } finally {
        Pop-Location
    }
} else {
    Write-Step "2/6  Skipping frontend build (-SkipFrontend)."
}

# ══════════════════════════════════════════════════════════════════════════════
# 3. BUILD Tauri desktop app
# ══════════════════════════════════════════════════════════════════════════════
if (-not $SkipDesktop) {
    Write-Step "3/6  Building Tauri desktop app…"
    
    Push-Location "$script:Root\apps\desktop"
    try {
        pnpm install 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "pnpm install failed" }
        
        pnpm tauri build 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "pnpm tauri build failed" }
        
        $desktopBin = "$script:Root\target\release\brainiak-desktop.exe"
        if (-not (Test-Path $desktopBin)) {
            throw "Desktop binary not found at $desktopBin"
        }
        Write-OK "Desktop built → $desktopBin"
    } finally {
        Pop-Location
    }
} else {
    Write-Step "3/6  Skipping desktop build (-SkipDesktop)."
}

# ══════════════════════════════════════════════════════════════════════════════
# 4. BUILD & INSTALL CLI
# ══════════════════════════════════════════════════════════════════════════════
Write-Step "4/6  Building & installing CLI…"

cargo install --path "$script:Root\apps\cli" --bin brainiak --force 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { throw "cargo install CLI failed" }
Write-OK "CLI installed → $env:USERPROFILE\.cargo\bin\brainiak.exe"

# ══════════════════════════════════════════════════════════════════════════════
# 5. COPY desktop binary
# ══════════════════════════════════════════════════════════════════════════════
Write-Step "5/6  Installing desktop binary…"

$desktopSrc = "$script:Root\target\release\brainiak-desktop.exe"
$desktopDst = "$env:USERPROFILE\.cargo\bin\brainiak-desktop.exe"

if (Test-Path $desktopSrc) {
    Copy-Item -Force $desktopSrc $desktopDst
    Write-OK "Desktop installed → $desktopDst"
} else {
    Write-Warn "Desktop binary not found at $desktopSrc — skipping."
    Write-Warn "Run without -SkipDesktop to build it, or install manually."
}

# ══════════════════════════════════════════════════════════════════════════════
# 6. VERIFY & LAUNCH
# ══════════════════════════════════════════════════════════════════════════════
Write-Step "6/6  Verification…"

$cliVersion = & brainiak --version 2>&1
Write-OK "CLI: $cliVersion"
$devVersion = & brainiak version --dev 2>&1
Write-OK "Dev: $devVersion"

if (-not $NoLaunch) {
    Write-OK "Launching dashboard…"
    Start-Process brainiak -ArgumentList "dashboard" -WindowStyle Normal
    
    Start-Sleep 4
    
    # Populate knowledge if requested
    if ($PopulateKnowledge) {
        Write-Step "Populating global knowledge…"
        try {
            $key = & brainiak api-key 2>&1
            $r = Invoke-RestMethod -Uri "http://127.0.0.1:7747/api/v1/ops/knowledge/populate/projects" `
                -Method POST -Headers @{Authorization="Bearer $key"} -ErrorAction Stop
            Write-OK "Knowledge populated: $($r.facts_inserted) facts from $($r.projects_analyzed) projects."
        } catch {
            Write-Warn "Knowledge population skipped (API not ready or already populated): $_"
        }
    }
    
    Write-Host ""
    Write-Host "  ┌─────────────────────────────────────────────────────┐" -ForegroundColor Green
    Write-Host "  │  Brainiak dashboard is running at port 7747          │" -ForegroundColor Green
    Write-Host "  │  A desktop window should have opened automatically.  │" -ForegroundColor Green
    Write-Host "  │  Navigate to: Intelligence → Knowledge               │" -ForegroundColor Green
    Write-Host "  └─────────────────────────────────────────────────────┘" -ForegroundColor Green
    Write-Host ""
} else {
    Write-OK "Installation complete (launch skipped)."
    Write-Host "  Run 'brainiak dashboard' to start." -ForegroundColor Yellow
}

Pop-Location
