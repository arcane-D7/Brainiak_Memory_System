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

# Optional: install the VS Code BYOK Bridge extension if a VS Code CLI is present.
$codeCli = Get-Command code-insiders -ErrorAction SilentlyContinue
if (-not $codeCli) { $codeCli = Get-Command code -ErrorAction SilentlyContinue }
if ($codeCli) {
    Write-Host "==> Installing VS Code BYOK Bridge extension..." -ForegroundColor Cyan
    try {
        & "$ProjectRoot\scripts\install-vscode-extension.ps1"
    } catch {
        Write-Host "    (skipped: $($_.Exception.Message))" -ForegroundColor Yellow
    }
} else {
    Write-Host "==> Skipping VS Code extension (no 'code'/'code-insiders' on PATH)." -ForegroundColor DarkGray
}

Write-Host ""
Write-Host "Installation complete!" -ForegroundColor Green
Write-Host "  brainiak:          $(where.exe brainiak)"
Write-Host "  brainiak-desktop:   $(where.exe brainiak-desktop)"
Write-Host ""
Write-Host "Run 'brainiak dashboard' to start the desktop app."