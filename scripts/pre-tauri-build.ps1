#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Pre-build script for Tauri — builds CLI, Terminal, and dashboard frontend
  before the Tauri bundler runs. Stages binaries as resources.

.DESCRIPTION
  1. Builds the dashboard frontend (pnpm build)
  2. Builds brainiak-cli in release mode
  3. Builds brainiak-terminal in release mode
  4. Copies binaries to src-tauri/bin/ for Tauri resources bundling

  This script is called by tauri.conf.json > build > beforeBuildCommand.
  The NSIS installer hooks (nsis-installer-hooks.nsh) then copy these
  binaries to ~/.cargo/bin and ~/.brainiak/bin during installation.
#>

$ErrorActionPreference = "Stop"
$script:Root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

Write-Host "=== Brainiak Tauri Pre-Build ===" -ForegroundColor Cyan

# ── 1. Build dashboard frontend ──────────────────────────────────────────────
Write-Host "[1/4] Building dashboard frontend..." -ForegroundColor Yellow
Push-Location "$script:Root\apps\dashboard"
try {
    pnpm install 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "pnpm install failed" }
    pnpm build 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "pnpm build failed" }
    Write-Host "  ✓ Dashboard built" -ForegroundColor Green
} finally {
    Pop-Location
}

# ── 2. Build CLI ─────────────────────────────────────────────────────────────
Write-Host "[2/4] Building brainiak CLI (release)..." -ForegroundColor Yellow
cargo build -p brainiak-cli --release 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { throw "cargo build brainiak-cli failed" }
Write-Host "  ✓ CLI built" -ForegroundColor Green

# ── 3. Build Terminal ────────────────────────────────────────────────────────
Write-Host "[3/4] Building brainiak-terminal (release)..." -ForegroundColor Yellow
cargo build -p brainiak-terminal --release 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { throw "cargo build brainiak-terminal failed" }
Write-Host "  ✓ Terminal built" -ForegroundColor Green

# ── 4. Stage binaries as Tauri resources ─────────────────────────────────────
Write-Host "[4/4] Staging binaries for Tauri resources..." -ForegroundColor Yellow

$binDir = Join-Path $script:Root "apps\desktop\src-tauri\bin"
if (-not (Test-Path $binDir)) {
    New-Item -ItemType Directory -Path $binDir -Force | Out-Null
}

# Copy CLI binary
$cliSrc = Join-Path $script:Root "target\release\brainiak.exe"
$cliDst = Join-Path $binDir "brainiak.exe"
Copy-Item -Path $cliSrc -Destination $cliDst -Force
Write-Host "  ✓ CLI staged: $cliDst" -ForegroundColor Green

# Copy Terminal binary
$termSrc = Join-Path $script:Root "target\release\brainiak-terminal.exe"
$termDst = Join-Path $binDir "brainiak-terminal.exe"
Copy-Item -Path $termSrc -Destination $termDst -Force
Write-Host "  ✓ Terminal staged: $termDst" -ForegroundColor Green

Write-Host ""
Write-Host "=== Pre-build complete ===" -ForegroundColor Cyan
