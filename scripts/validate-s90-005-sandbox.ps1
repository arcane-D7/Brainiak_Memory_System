[CmdletBinding()]
param(
    [string]$BundleDirectory = "artifacts/s90-005-official-module-pack",
    [string]$PublicKeyPath = "keys/release/brainiak-release.pub"
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
$bundleDir = Join-Path $repoRoot $BundleDirectory
$pubKey = Join-Path $repoRoot $PublicKeyPath

Write-Host "=== S90-005 Sandbox Validation ===" -ForegroundColor Cyan
Write-Host "Bundle: $bundleDir"
Write-Host "PubKey: $pubKey"

if (-not (Test-Path -LiteralPath $bundleDir)) { throw "Bundle directory not found: $bundleDir" }
if (-not (Test-Path -LiteralPath $pubKey)) { throw "Public key not found: $pubKey" }

# 1. Verify minisign signatures
Write-Host "`n[1/4] Verifying minisign signatures..." -ForegroundColor Yellow
$minisign = Get-Command minisign -ErrorAction SilentlyContinue
if (-not $minisign) { throw "minisign not found in PATH" }

$pubKeyLine = (Get-Content -LiteralPath $pubKey -Raw).Trim().Split("`n")[-1].Trim()

foreach ($target in @("SHA256SUMS", "index.json")) {
    $sigFile = Join-Path $bundleDir "$target.minisig"
    $targetFile = Join-Path $bundleDir $target
    if (-not (Test-Path -LiteralPath $sigFile)) { throw "Missing signature: $sigFile" }
    & minisign -V -P $pubKeyLine -m $targetFile -x $sigFile 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Signature verification FAILED for $target" }
    Write-Host "  VERIFIED  $target" -ForegroundColor Green
}

# 2. Verify SHA256 hashes of all WASM artifacts
Write-Host "`n[2/4] Verifying SHA256 hashes against SHA256SUMS..." -ForegroundColor Yellow
$sha256sums = Get-Content -LiteralPath (Join-Path $bundleDir "SHA256SUMS")
$failed = 0
foreach ($line in $sha256sums) {
    if ([string]::IsNullOrWhiteSpace($line)) { continue }
    $parts = $line.Trim() -split '\s+', 2
    $expectedHash = $parts[0]
    $relPath = $parts[1] -replace '^\./', ''
    $fullPath = Join-Path $bundleDir $relPath
    if (-not (Test-Path -LiteralPath $fullPath)) {
        Write-Host "  MISSING   $relPath" -ForegroundColor Red
        $failed++
        continue
    }
    $actualHash = (Get-FileHash -LiteralPath $fullPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualHash -ne $expectedHash) {
        Write-Host "  MISMATCH  $relPath (expected=$expectedHash actual=$actualHash)" -ForegroundColor Red
        $failed++
    } else {
        Write-Host "  OK        $relPath" -ForegroundColor Gray
    }
}
if ($failed -gt 0) { throw "$failed hash verification(s) failed" }
Write-Host "  All hashes verified." -ForegroundColor Green

# 3. Validate index.json structure
Write-Host "`n[3/4] Validating index.json structure..." -ForegroundColor Yellow
$index = Get-Content -LiteralPath (Join-Path $bundleDir "index.json") -Raw | ConvertFrom-Json
if ($index.Count -lt 14) { throw "index.json has fewer than 14 entries ($($index.Count))" }
Write-Host "  $($index.Count) modules indexed." -ForegroundColor Green

# 4. Windows Sandbox check (requires reboot)
Write-Host "`n[4/4] Checking Windows Sandbox availability..." -ForegroundColor Yellow
$sandboxExe = Join-Path $env:SystemRoot "System32\WindowsSandbox.exe"
if (Test-Path -LiteralPath $sandboxExe) {
    Write-Host "  Windows Sandbox AVAILABLE — MSIX/upgrade tests can proceed." -ForegroundColor Green
} else {
    Write-Host "  Windows Sandbox NOT FOUND — reboot required to activate." -ForegroundColor Red
    Write-Host "  After reboot, re-run this script to validate MSIX installer + upgrade path." -ForegroundColor Yellow
}

Write-Host "`n=== S90-005 Validation Complete ===" -ForegroundColor Green