# Host boundary guard (S82-001).
#
# Fails if any crate outside the host allowlist is linked into the host
# binaries (brainiak CLI, brainiak-desktop). The allowlist mirrors
# docs/plugin-abi.md §2 - the "trust anchor". Everything else must ship as
# an installable module, never compiled into the shell.
#
# Usage: pwsh -File scripts/check-host-boundary.ps1

$ErrorActionPreference = "Continue"

# S84-006: two enforcement levels.
#   - DIRECT dependency violations (apps/cli/Cargo.toml, desktop Cargo.toml)
#     FAIL the check. The S84 decoupling removed backup/sync/gateway/graph/
#     search from the CLI direct deps; a re-added dep is a regress.
#   - TRANSITIVE violations (via brainiak-api handlers) are reported but do
#     not fail - they close with S85-001..003 (storage bridge, driver ABI).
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

# CLI direct deps intentionally allowed during the transition (S84-004
# documented exceptions until S85): agents (runner surface), conversations,
# git (branch probe), indexer (index command pending process binary),
# memory (bootstrap fallback), models (harness run path until driver ABI),
# subagents (setup surface), telemetry (bootstrap), app-service.
$cli_direct_exceptions = @(
    "brainiak-agents",
    "brainiak-conversations",
    "brainiak-git",
    "brainiak-indexer",
    "brainiak-memory",
    "brainiak-models",
    "brainiak-subagents",
    "brainiak-telemetry",
    "brainiak-app-service"
)

$failures = @()
$transitive = @()

$cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $cargo)) { $cargo = "cargo" }

foreach ($bin in @("brainiak-cli", "brainiak-desktop")) {
    # Level 1: direct dependencies (failing).
    $direct = & $cargo tree -p $bin --prefix none --depth 1 -e normal 2>$null
    if ($LASTEXITCODE -ne 0) {
        Write-Host "  (skip $bin - package not found in workspace)" -ForegroundColor DarkGray
        continue
    }
    foreach ($crate in $migrated) {
        if (($direct -join "`n") -match "(?m)^$crate v") {
            if ($bin -eq "brainiak-cli" -and $cli_direct_exceptions -contains $crate) {
                continue
            }
            $failures += "$bin DIRECTLY links migrated crate $crate"
        }
    }
    # Level 2: transitive (report).
    $full = & $cargo tree -p $bin --prefix none --no-dedupe 2>$null
    foreach ($crate in $migrated) {
        if (($full -join "`n") -match "(?m)^$crate v") {
            $transitive += "$bin links migrated crate $crate (transitive via api/harness)"
        }
    }
}

if ($transitive.Count -gt 0) {
    Write-Host "TRANSITIVE boundary violations (S85 closes these):" -ForegroundColor DarkYellow
    foreach ($t in $transitive) { Write-Host "  - $t" -ForegroundColor DarkYellow }
}

if ($failures.Count -gt 0) {
    Write-Host "HOST BOUNDARY DIRECT VIOLATIONS:" -ForegroundColor Red
    foreach ($f in $failures) { Write-Host "  - $f" -ForegroundColor Red }
    exit 1
}

Write-Host "Host boundary OK - no failing-level violations (transitive items close in S85)." -ForegroundColor Green
