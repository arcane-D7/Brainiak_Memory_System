#!/usr/bin/env pwsh
# S94-001 — app-wide inline-style guard.
#
# Fails if `style={{` appears in any UI source outside the documented
# allowlist (imperative canvas/three rendering + semantic color-map tables).
# Wired into scripts/health-check.ps1 as the INLINE-STYLE gate.

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$dashboard = Join-Path $root "apps/dashboard/src"
$baselineFile = Join-Path $PSScriptRoot "inline-style-baseline.json"

if (-not (Test-Path $dashboard)) {
    Write-Host "[SKIP] INLINE-STYLE (dashboard not found)"
    exit 0
}

# Allowlist: imperative rendering only. Paths are relative to src/.
$allowlist = @(
    "orbit/OrbitCanvas.tsx",          # canvas 2D draw loop
    "pages/Graph3DPage.tsx",          # three.js canvas body
    "pages/DevThemePage.tsx",         # dev swatch page (color-driven samples)
    "atoms/Bdg.tsx",                  # semantic tone color-map table
    "molecules/AuthWarningBanner.tsx" # warn token trio from status payload
)

$violations = @()
$files = Get-ChildItem -Path $dashboard -Recurse -Include *.tsx,*.ts |
    Where-Object { $_.Name -notmatch '\.test\.' }

foreach ($file in $files) {
    $rel = $file.FullName.Substring($dashboard.Length + 1).Replace('\', '/')
    if ($allowlist -contains $rel) { continue }
    $hits = Select-String -Path $file.FullName -Pattern 'style={{' -SimpleMatch
    foreach ($h in $hits) {
        $violations += "{0}:{1}" -f $rel, $h.LineNumber
    }
}

$count = $violations.Count
$baseline = 659
if (Test-Path $baselineFile) {
    $baseline = (Get-Content $baselineFile -Raw | ConvertFrom-Json).baseline
}

if ($count -gt $baseline) {
    Write-Host "[FAIL] INLINE-STYLE (violations exceed the accepted baseline)"
    Write-Host "  Inline styles may only DECREASE. See docs/tailwind-migration.md."
    $violations | Select-Object -First 20 | ForEach-Object { Write-Host "    $_" }
    exit 1
}

if ($count -lt $baseline) {
    Write-Host "[PASS] INLINE-STYLE (below the accepted baseline)"
    Write-Host "  Lower scripts/inline-style-baseline.json to lock the improvement."
    exit 0
}

Write-Host "[PASS] INLINE-STYLE (at the accepted baseline)"
exit 0
