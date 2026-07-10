<#
.SYNOPSIS
    Clean Rust build artifacts to prevent disk bloat.
.DESCRIPTION
    Removes target/ directories and optionally prunes old build artifacts.
    Run before builds to ensure clean state and prevent accumulation.
.PARAMETER Full
    Full clean: removes entire target/ directory.
    Without -Full: removes only debug/ (keeps release/ for faster rebuilds).
#>
param(
    [switch]$Full
)

$ErrorActionPreference = "SilentlyContinue"
$projectRoot = Split-Path -Parent $PSScriptRoot
$targetDir = Join-Path $projectRoot "target"

if (-not (Test-Path $targetDir)) {
    Write-Host "✅ No target/ directory found. Nothing to clean."
    exit 0
}

function Get-DirSize($path) {
    return (Get-ChildItem -Path $path -Recurse -File -Force -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
}

if ($Full) {
    $sizeBefore = Get-DirSize $targetDir
    $sizeGB = [math]::Round($sizeBefore / 1GB, 2)
    Write-Host "🧹 Full clean: removing target/ ($sizeGB GB)..."
    Remove-Item -Path $targetDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "✅ target/ removed ($sizeGB GB freed)"
} else {
    # Smart clean: remove debug/ but keep release/
    $debugDir = Join-Path $targetDir "debug"
    if (Test-Path $debugDir) {
        $sizeBefore = Get-DirSize $debugDir
        $sizeGB = [math]::Round($sizeBefore / 1GB, 2)
        Write-Host "🧹 Smart clean: removing target/debug/ ($sizeGB GB)..."
        Remove-Item -Path $debugDir -Recurse -Force -ErrorAction SilentlyContinue
        Write-Host "✅ target/debug/ removed ($sizeGB GB freed)"
    } else {
        Write-Host "✅ No target/debug/ to clean."
    }

    # Also clean incremental compilation cache
    $incrementalDir = Join-Path $targetDir "debug" "incremental"
    if (Test-Path $incrementalDir) {
        Remove-Item -Path $incrementalDir -Recurse -Force -ErrorAction SilentlyContinue
        Write-Host "  Incremental cache cleaned."
    }
}
