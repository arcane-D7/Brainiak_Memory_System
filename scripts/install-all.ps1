#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Brainiak unified installer — installs CLI, Terminal, and Desktop in one pass.
  Does NOT install the VS Code BYOK Bridge extension (broken, do not use).

.DESCRIPTION
  1. Detects and kills running brainiak processes
  2. Builds the dashboard frontend (pnpm build)
  3. Builds the Tauri desktop app (pnpm tauri build)
  4. Builds and installs the CLI (cargo install --path apps/cli)
  5. Builds and installs the Terminal (cargo build + copy to ~/.brainiak/bin)
  6. Copies the desktop binary to ~/.cargo/bin
  7. Verifies all three binaries
  8. Optionally launches the dashboard

.PARAMETER SkipFrontend
  Skip the dashboard frontend build step.

.PARAMETER SkipDesktop
  Skip the Tauri desktop build step.

.PARAMETER SkipTerminal
  Skip the brainiak-terminal build and install step.

.PARAMETER NoLaunch
  Do not launch the dashboard after installation.

.PARAMETER Force
  Overwrite existing terminal binary without prompting.

.EXAMPLE
  .\scripts\install-all.ps1
  Full install of all three components + launch.

.EXAMPLE
  .\scripts\install-all.ps1 -NoLaunch -Force
  Install everything without launching, overwrite existing files.
#>

param(
    [switch] $SkipFrontend,
    [switch] $SkipDesktop,
    [switch] $SkipTerminal,
    [switch] $NoLaunch,
    [switch] $Force
)

$ErrorActionPreference = "Stop"
$script:Root = Split-Path -Parent $PSScriptRoot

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
    Write-Step "0/7  Bumping dev build counter…"
    $meta = Get-BuildMeta
    $meta.build      = [int]$meta.build + 1
    $meta.last_built = (Get-Date -Format "yyyy-MM-dd")
    Set-BuildMeta $meta
    Write-OK "Dev build: $($meta.release)+dev.$($meta.build)  (built $($meta.last_built))"
}

Step-BuildCounter

# ══════════════════════════════════════════════════════════════════════════════
# 1. DETECT & KILL running instances
# ══════════════════════════════════════════════════════════════════════════════
Write-Step "1/7  Detecting running Brainiak processes…"

$procs = @(Get-Process -Name "brainiak", "brainiak-desktop", "brainiak-terminal" -ErrorAction SilentlyContinue)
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
    taskkill /F /IM brainiak.exe /IM brainiak-desktop.exe /IM brainiak-terminal.exe 2>$null | Out-Null
    Start-Sleep 2

    $remaining = @(Get-Process -Name "brainiak", "brainiak-desktop", "brainiak-terminal" -ErrorAction SilentlyContinue)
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
    Write-Step "2/7  Building dashboard frontend…"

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
    Write-Step "2/7  Skipping frontend build (-SkipFrontend)."
}

# ══════════════════════════════════════════════════════════════════════════════
# 3. BUILD Tauri desktop app
# ══════════════════════════════════════════════════════════════════════════════
if (-not $SkipDesktop) {
    Write-Step "3/7  Building Tauri desktop app…"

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
    Write-Step "3/7  Skipping desktop build (-SkipDesktop)."
}

# ══════════════════════════════════════════════════════════════════════════════
# 4. BUILD & INSTALL CLI
# ══════════════════════════════════════════════════════════════════════════════
Write-Step "4/7  Building & installing CLI…"

cargo install --path "$script:Root\apps\cli" --bin brainiak --force 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { throw "cargo install CLI failed" }
Write-OK "CLI installed → $env:USERPROFILE\.cargo\bin\brainiak.exe"

# ══════════════════════════════════════════════════════════════════════════════
# 5. BUILD & INSTALL Terminal
# ══════════════════════════════════════════════════════════════════════════════
if (-not $SkipTerminal) {
    Write-Step "5/7  Building & installing brainiak-terminal…"

    cargo build -p brainiak-terminal --release 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "cargo build brainiak-terminal failed" }

    $termSrc = "$script:Root\target\release\brainiak-terminal.exe"
    $termDestDir = Join-Path $env:USERPROFILE ".brainiak" "bin"
    $termDest = Join-Path $termDestDir "brainiak-terminal.exe"

    if (-not (Test-Path $termDestDir)) {
        New-Item -ItemType Directory -Path $termDestDir -Force | Out-Null
    }

    if ((Test-Path $termDest) -and -not $Force) {
        Write-Warn "brainiak-terminal.exe already exists at $termDest"
        $response = Read-Host "  Overwrite? (y/N)"
        if ($response -ne 'y' -and $response -ne 'Y') {
            Write-Warn "Terminal install skipped by user."
        } else {
            Copy-Item -Path $termSrc -Destination $termDest -Force
            Write-OK "Terminal installed → $termDest"
        }
    } else {
        Copy-Item -Path $termSrc -Destination $termDest -Force
        Write-OK "Terminal installed → $termDest"
    }

    # Update PATH
    $userPath = [Environment]::GetEnvironmentVariable("PATH", "User")
    if ($userPath -notlike "*$termDestDir*") {
        $newPath = "$userPath;$termDestDir"
        [Environment]::SetEnvironmentVariable("PATH", $newPath, "User")
        Write-OK "Added $termDestDir to user PATH"
        Write-Warn "Restart your terminal for PATH changes to take effect."
    } else {
        Write-OK "$termDestDir already in PATH"
    }
} else {
    Write-Step "5/7  Skipping terminal build (-SkipTerminal)."
}

# ══════════════════════════════════════════════════════════════════════════════
# 6. COPY desktop binary
# ══════════════════════════════════════════════════════════════════════════════
Write-Step "6/7  Installing desktop binary…"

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
# 7. VERIFY & LAUNCH
# ══════════════════════════════════════════════════════════════════════════════
Write-Step "7/7  Verification…"

$allOK = $true
$versions = @{}

# CLI
try {
    $cliVersion = & brainiak --version 2>&1
    Write-OK "CLI: $cliVersion"
    $versions.CLI = ($cliVersion -split '\s+')[-1]
} catch {
    Write-Err "CLI verification failed: $_"
    $allOK = $false
}

# Terminal
$termPath = Join-Path $env:USERPROFILE ".brainiak" "bin" "brainiak-terminal.exe"
if (Test-Path $termPath) {
    try {
        $termVersion = & $termPath --version 2>&1
        Write-OK "Terminal: $termVersion"
        $versions.Terminal = ($termVersion -split '\s+')[-1]
    } catch {
        Write-Err "Terminal verification failed: $_"
        $allOK = $false
    }
} else {
    Write-Warn "Terminal binary not found at $termPath"
}

# Desktop
if (Test-Path $desktopDst) {
    Write-OK "Desktop: installed at $desktopDst"
    $versions.Desktop = (Get-Item $desktopDst).VersionInfo.ProductVersion
} else {
    Write-Warn "Desktop binary not found at $desktopDst"
}

# ── Version sync check ───────────────────────────────────────────────────────
if ($versions.Count -ge 2) {
    $uniqueVersions = $versions.Values | Select-Object -Unique
    if ($uniqueVersions.Count -gt 1) {
        Write-Warn "Module versions are NOT synchronized!"
        foreach ($k in $versions.Keys) {
            Write-Host "       $k : $($versions[$k])" -ForegroundColor Yellow
        }
        Write-Warn "For best compatibility, reinstall all modules at the same version."
    } else {
        Write-OK "All modules synchronized at v$($uniqueVersions[0])"
    }
}

if (-not $allOK) {
    Write-Warn "Some components failed verification. Check errors above."
}

# Launch
if (-not $NoLaunch -and (Test-Path $desktopDst)) {
    Write-OK "Launching dashboard…"
    Start-Process brainiak -ArgumentList "dashboard" -WindowStyle Normal

    Start-Sleep 4

    Write-Host ""
    Write-Host "  ┌─────────────────────────────────────────────────────────┐" -ForegroundColor Green
    Write-Host "  │  Brainiak dashboard is running at port 7747              │" -ForegroundColor Green
    Write-Host "  │  A desktop window should have opened automatically.     │" -ForegroundColor Green
    Write-Host "  │                                                         │" -ForegroundColor Green
    Write-Host "  │  Installed components:                                   │" -ForegroundColor Green
    Write-Host "  │    • CLI          → ~/.cargo/bin/brainiak.exe           │" -ForegroundColor Green
    Write-Host "  │    • Terminal     → ~/.brainiak/bin/brainiak-terminal   │" -ForegroundColor Green
    Write-Host "  │    • Desktop      → ~/.cargo/bin/brainiak-desktop.exe   │" -ForegroundColor Green
    Write-Host "  │                                                         │" -ForegroundColor Green
    Write-Host "  │  NOT installed (broken, do not use):                    │" -ForegroundColor Yellow
    Write-Host "  │    • VS Code BYOK Bridge extension                     │" -ForegroundColor Yellow
    Write-Host "  └─────────────────────────────────────────────────────────┘" -ForegroundColor Green
    Write-Host ""
} else {
    Write-OK "Installation complete (launch skipped)."
    Write-Host "  Run 'brainiak dashboard' to start." -ForegroundColor Yellow
}

Pop-Location
