<#
.SYNOPSIS
    Install brainiak-terminal binary to ~/.brainiak/bin/ and update PATH.
.DESCRIPTION
    Builds the brainiak-terminal binary in release mode, copies it to
    ~/.brainiak/bin/, and adds that directory to the user's PATH.
.PARAMETER Force
    Overwrite existing installation without prompting.
.EXAMPLE
    pwsh -File scripts/install-terminal.ps1
.EXAMPLE
    pwsh -File scripts/install-terminal.ps1 -Force
#>
param(
    [switch]$Force
)

$ErrorActionPreference = "Stop"

Write-Host "=== Brainiak Terminal Installer ===" -ForegroundColor Cyan

# Step 1: Build the binary in release mode
Write-Host "[1/4] Building brainiak-terminal (release)..." -ForegroundColor Yellow
cargo build -p brainiak-terminal --release
if ($LASTEXITCODE -ne 0) {
    Write-Error "Build failed!"
    exit 1
}

# Step 2: Determine source and destination paths
$source = Join-Path $PSScriptRoot ".." "target" "release" "brainiak-terminal.exe"
$source = (Resolve-Path $source).Path

$destDir = Join-Path $env:USERPROFILE ".brainiak" "bin"
$dest = Join-Path $destDir "brainiak-terminal.exe"

# Step 3: Create destination directory
Write-Host "[2/4] Creating destination directory: $destDir" -ForegroundColor Yellow
if (-not (Test-Path $destDir)) {
    New-Item -ItemType Directory -Path $destDir -Force | Out-Null
}

# Step 4: Copy binary
Write-Host "[3/4] Installing binary..." -ForegroundColor Yellow
if ((Test-Path $dest) -and -not $Force) {
    $response = Read-Host "brainiak-terminal.exe already exists. Overwrite? (y/N)"
    if ($response -ne 'y' -and $response -ne 'Y') {
        Write-Host "Installation cancelled." -ForegroundColor Yellow
        exit 0
    }
}
Copy-Item -Path $source -Destination $dest -Force
Write-Host "  Installed to: $dest" -ForegroundColor Green

# Step 5: Update PATH
Write-Host "[4/4] Updating PATH..." -ForegroundColor Yellow
$userPath = [Environment]::GetEnvironmentVariable("PATH", "User")
if ($userPath -notlike "*$destDir*") {
    $newPath = "$userPath;$destDir"
    [Environment]::SetEnvironmentVariable("PATH", $newPath, "User")
    Write-Host "  Added $destDir to user PATH" -ForegroundColor Green
    Write-Host "  Note: Restart your terminal for PATH changes to take effect." -ForegroundColor Yellow
} else {
    Write-Host "  $destDir is already in PATH" -ForegroundColor Green
}

# Step 6: Verify
Write-Host ""
Write-Host "=== Installation Complete ===" -ForegroundColor Cyan
Write-Host "Verifying installation..."
$env:PATH = "$env:PATH;$destDir"
& $dest --version
if ($LASTEXITCODE -eq 0) {
    Write-Host ""
    Write-Host "✓ brainiak-terminal installed successfully!" -ForegroundColor Green
    Write-Host "  Run 'brainiak-terminal --help' to get started."
} else {
    Write-Warning "Binary installed but --version check failed."
}