# Brainiak — VS Code BYOK Bridge extension installer
# Usage: .\scripts\install-vscode-extension.ps1 [-Insiders]
# Builds, packages and installs the BYOK Bridge extension into VS Code.
# The extension uses proposed APIs, so it cannot be published to the public
# Marketplace; it ships with Brainiak and is sideloaded as a .vsix.

param(
    [switch]$Insiders
)

$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ExtDir = Join-Path $ProjectRoot "vscode-byok-bridge"
$ExtId = "brainiak.byok-copilot-bridge"

# Pick the right VS Code CLI.
$CodeCmd = if ($Insiders) { "code-insiders" } else { "code" }
if (-not (Get-Command $CodeCmd -ErrorAction SilentlyContinue)) {
    $alt = if ($Insiders) { "code" } else { "code-insiders" }
    if (Get-Command $alt -ErrorAction SilentlyContinue) {
        Write-Host "==> '$CodeCmd' not found, falling back to '$alt'." -ForegroundColor Yellow
        $CodeCmd = $alt
    } else {
        throw "Neither 'code' nor 'code-insiders' is on PATH. Install VS Code or add its CLI to PATH."
    }
}

Push-Location $ExtDir
try {
    Write-Host "==> Installing extension dependencies..." -ForegroundColor Cyan
    npm install 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "npm install failed" }

    Write-Host "==> Building extension bundle..." -ForegroundColor Cyan
    npm run build 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Extension build failed" }

    Write-Host "==> Packaging .vsix..." -ForegroundColor Cyan
    npx --yes @vscode/vsce package --out byok-copilot-bridge.vsix 2>&1
    if ($LASTEXITCODE -ne 0) { throw "vsce package failed" }

    $vsix = Join-Path $ExtDir "byok-copilot-bridge.vsix"
    Write-Host "==> Installing into $CodeCmd..." -ForegroundColor Cyan
    & $CodeCmd --install-extension $vsix --force
    if ($LASTEXITCODE -ne 0) { throw "Extension install failed" }
}
finally {
    Pop-Location
}

Write-Host ""
Write-Host "BYOK Bridge installed." -ForegroundColor Green
Write-Host "  Reload VS Code, open the 'BYOK Bridge' view in the Activity Bar," -ForegroundColor Gray
Write-Host "  then click 'Enable & Restart' to turn on the proposed APIs (writes argv.json)." -ForegroundColor Gray
