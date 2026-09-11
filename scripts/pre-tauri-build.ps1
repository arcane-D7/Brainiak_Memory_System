#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Pre-build script for Tauri — builds CLI, Terminal, and dashboard frontend
  before the Tauri bundler runs. Stages binaries and version manifest as resources.

.DESCRIPTION
  1. Builds the dashboard frontend (pnpm build)
  2. Builds brainiak-cli in release mode
  3. Builds brainiak-terminal in release mode
  4. Copies binaries to src-tauri/bin/ for Tauri resources bundling
  5. Generates version.json manifest for install-time version sync checks

  This script is called by tauri.conf.json > build > beforeBuildCommand.
  The NSIS installer hooks (nsis-installer-hooks.nsh) use the version manifest
  to check version synchronization and offer module selection during install.
#>

$ErrorActionPreference = "Stop"
$script:Root = Split-Path -Parent $PSScriptRoot

# Ensure cargo is on PATH when invoked by Tauri's beforeBuildCommand
# (Tauri spawns pwsh without inheriting the parent shell's PATH additions).
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path $cargoBin) -and -not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:PATH = "$cargoBin;$env:PATH"
}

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
Write-Host "[4/5] Staging binaries for Tauri resources..." -ForegroundColor Yellow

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

# ── 5. Generate version manifest ─────────────────────────────────────────────
Write-Host "[5/5] Generating version manifest..." -ForegroundColor Yellow

$meta = Get-Content (Join-Path $script:Root "build-meta.json") -Raw | ConvertFrom-Json
$version = $meta.release
$build = $meta.build
$builtAt = $meta.last_built

$manifest = @{
    desktop  = $version
    cli      = $version
    terminal = $version
    build    = $build
    built_at = $builtAt
} | ConvertTo-Json -Depth 2

$manifestPath = Join-Path $binDir "version.json"
Set-Content -Path $manifestPath -Value $manifest -Encoding UTF8
Write-Host "  ✓ Version manifest: $manifestPath" -ForegroundColor Green
Write-Host "    Version: $version+build.$build ($builtAt)" -ForegroundColor Gray

Write-Host ""
Write-Host "=== Pre-build complete ===" -ForegroundColor Cyan
