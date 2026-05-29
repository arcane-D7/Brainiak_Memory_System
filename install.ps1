# Brainiak — Complete installer
# Usage: .\install.ps1
# Builds the dashboard frontend, then installs both binaries:
#   1. brainiak.exe         — CLI + API server
#   2. brainiak-desktop.exe — Tauri desktop app (native WebView dashboard)
# One installer, complete package.

$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $MyInvocation.MyCommand.Path

Write-Host "==> Building dashboard frontend..." -ForegroundColor Cyan
Push-Location "$ProjectRoot\apps\dashboard"
pnpm run build 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { throw "Dashboard build failed" }
Pop-Location

Write-Host "==> Installing brainiak (CLI + API server)..." -ForegroundColor Cyan
cargo install --path "$ProjectRoot\apps\cli" --force 2>&1
if ($LASTEXITCODE -ne 0) { throw "brainiak CLI install failed" }

Write-Host "==> Installing brainiak-desktop (Tauri desktop app)..." -ForegroundColor Cyan
cargo install --path "$ProjectRoot\apps\desktop\src-tauri" --bin brainiak-desktop --force 2>&1
if ($LASTEXITCODE -ne 0) { throw "brainiak-desktop install failed" }

Write-Host ""
Write-Host "Installation complete!" -ForegroundColor Green
Write-Host "  brainiak:          $(where.exe brainiak)"
Write-Host "  brainiak-desktop:   $(where.exe brainiak-desktop)"
Write-Host ""
Write-Host "Run 'brainiak dashboard' to start the desktop app."