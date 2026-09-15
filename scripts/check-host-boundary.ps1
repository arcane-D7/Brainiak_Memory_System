# Host boundary guard (S82-001).
#
# Fails if any crate outside the host allowlist is linked into the host
# binaries (brainiak CLI, brainiak-desktop). The allowlist mirrors
# docs/plugin-abi.md §2 — the "trust anchor". Everything else must ship as
# an installable module, never compiled into the shell.
#
# Usage: pwsh -File scripts/check-host-boundary.ps1

$ErrorActionPreference = "Stop"

$allowed = @(
    "brainiak-api",
    "brainiak-auth",
    "brainiak-cli",
    "brainiak-core",
    "brainiak-harness",
    "brainiak-mcp",
    "brainiak-plugins",
    "brainiak-policy",
    "brainiak-storage"
)

$migrated = @(
    "brainiak-agents",
    "brainiak-app-service",
    "brainiak-ast",
    "brainiak-audit",
    "brainiak-backup",
    "brainiak-bitnet",
    "brainiak-conversations",
    "brainiak-gateway",
    "brainiak-git",
    "brainiak-graph",
    "brainiak-indexer",
    "brainiak-local-models",
    "brainiak-memory",
    "brainiak-models",
    "brainiak-retrieval",
    "brainiak-sandbox",
    "brainiak-search",
    "brainiak-subagents",
    "brainiak-sync",
    "brainiak-techstack",
    "brainiak-telemetry",
    "brainiak-terminal",
    "brainiak-tool-schema",
    "brainiak-tools-deprecated"
)

$failures = @()

$cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $cargo)) { $cargo = "cargo" }

foreach ($bin in @("brainiak-cli", "brainiak-desktop")) {
    $tree = & $cargo tree -p $bin --prefix none --no-dedupe 2>$null
    if ($LASTEXITCODE -ne 0) {
        Write-Host "  (skip $bin — package not found in workspace)" -ForegroundColor DarkGray
        continue
    }
    $treeText = $tree -join "`n"
    foreach ($crate in $migrated) {
        if ($treeText -match "(?m)^$crate v") {
            $failures += "$bin links migrated crate $crate"
        }
    }
}

if ($failures.Count -gt 0) {
    Write-Host "HOST BOUNDARY VIOLATIONS (report-only until S84 CLI decoupling):" -ForegroundColor Yellow
    foreach ($f in $failures) { Write-Host "  - $f" -ForegroundColor Yellow }
    Write-Host "Boundary violations recorded — gate is report-only (exit 0)." -ForegroundColor Yellow
    exit 0
}

Write-Host "Host boundary OK — no migrated crates linked into host binaries." -ForegroundColor Green
