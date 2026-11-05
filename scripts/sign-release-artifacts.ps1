#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Sign release artifacts and SHA256SUMS with minisign (S105-003).

.DESCRIPTION
  Signs every file in an artifact directory using the Brainiak release key.
  Produces .minisig sidecars for each artifact and for SHA256SUMS.
  The private key is read from MINISIGN_SECRET_KEY env var or from
  ~/.brainiak/ci/signing/brainiak-release.key (local dev).

.PARAMETER ArtifactDirectory
  Directory containing artifacts + SHA256SUMS to sign.

.PARAMETER PublicKeyPath
  Path to the public key used for verification after signing.
  Defaults to keys/release/brainiak-release.pub in the repo root.

.EXAMPLE
  pwsh -File scripts/sign-release-artifacts.ps1 -ArtifactDirectory artifacts/profile-builds
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$ArtifactDirectory,

    [string]$PublicKeyPath = ""
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot

if (-not (Test-Path -LiteralPath $ArtifactDirectory)) {
    throw "Artifact directory not found: $ArtifactDirectory"
}

# Resolve private key: env var (CI) > local file (dev)
$secretKey = $env:MINISIGN_SECRET_KEY
$secretKeyFile = Join-Path $env:USERPROFILE ".brainiak\ci\signing\brainiak-release.key"
if ([string]::IsNullOrWhiteSpace($secretKey)) {
    if (Test-Path -LiteralPath $secretKeyFile) {
        $secretKey = Get-Content -LiteralPath $secretKeyFile -Raw
    } else {
        throw "No signing key found. Set MINISIGN_SECRET_KEY env var or place key at $secretKeyFile"
    }
}

# Write secret key to temp file for minisign (it reads files, not stdin)
$tempKeyFile = Join-Path $env:TEMP "brainiak-sign-key-$(Get-Random).key"
[System.IO.File]::WriteAllText($tempKeyFile, $secretKey, [System.Text.UTF8Encoding]::new($false))

try {
    # Resolve public key
    if ([string]::IsNullOrWhiteSpace($PublicKeyPath)) {
        $PublicKeyPath = Join-Path $repoRoot "keys\release\brainiak-release.pub"
    }
    if (-not (Test-Path -LiteralPath $PublicKeyPath)) {
        throw "Public key not found: $PublicKeyPath"
    }

    # Ensure minisign is available
    $minisign = Get-Command minisign -ErrorAction SilentlyContinue
    if (-not $minisign) {
        throw "minisign not found in PATH. Install with: scoop install minisign"
    }

    # Sign SHA256SUMS first if present
    $sha256sums = Join-Path $ArtifactDirectory "SHA256SUMS"
    if (Test-Path -LiteralPath $sha256sums) {
        & minisign -S -s $tempKeyFile -m $sha256sums -x "$sha256sums.minisig" 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Failed to sign SHA256SUMS" }
        Write-Host "  SIGNED  SHA256SUMS" -ForegroundColor Green
    }

    # Sign all artifact files (exclude .json metadata, .minisig sigs, SHA256SUMS*)
    $artifacts = Get-ChildItem -LiteralPath $ArtifactDirectory -File |
        Where-Object {
            $_.Extension -notin '.json', '.minisig' -and
            $_.Name -notlike 'SHA256SUMS*'
        }

    foreach ($artifact in $artifacts) {
        $sigFile = "$($artifact.FullName).minisig"
        & minisign -S -s $tempKeyFile -m $artifact.FullName -x $sigFile 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Failed to sign $($artifact.Name)" }
        Write-Host "  SIGNED  $($artifact.Name)" -ForegroundColor Green
    }

    # Verify all signatures
    Write-Host "`n  Verifying signatures..." -ForegroundColor Cyan
    $sigFiles = Get-ChildItem -LiteralPath $ArtifactDirectory -Filter "*.minisig" -File
    foreach ($sig in $sigFiles) {
        $targetFile = $sig.FullName -replace '\.minisig$', ''
        if (-not (Test-Path -LiteralPath $targetFile)) {
            throw "Signature target missing: $targetFile"
        }
        & minisign -V -P (Get-Content -LiteralPath $PublicKeyPath -Raw).Trim().Split("`n")[-1].Trim() -m $targetFile -x $sig.FullName 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Verification FAILED for $($sig.Name)" }
        Write-Host "  VERIFIED  $($sig.Name)" -ForegroundColor Green
    }

    Write-Host "`n  All artifacts signed and verified successfully." -ForegroundColor Green
} finally {
    # Clean up temp key file
    if (Test-Path -LiteralPath $tempKeyFile) {
        Remove-Item -LiteralPath $tempKeyFile -Force
    }
}