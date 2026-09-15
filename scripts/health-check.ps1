# Brainiak Workspace Health Check
# Usage: pwsh -File scripts/health-check.ps1
#        pwsh -File scripts/health-check.ps1 -WithUI
#
# Runs the mandatory validation gates:
#   1. cargo check       — Rust compilation
#   2. cargo test        — Rust tests
#   3. cargo clippy      — Rust lint with -D warnings
#   4. tsc --noEmit      — TypeScript type check (dashboard)
#   5. vitest run        — Dashboard tests
#   6. biome check       — Dashboard lint + format
#   7. tauri build       — Desktop UI build (only with -WithUI flag)
#
# Exit code 0 only when ALL gates pass.
# Designed to be run before every commit.

param(
    [switch]$Verbose,
    [switch]$WithUI,
    [switch]$WithBench
)

$ErrorActionPreference = "Continue"
$Checks = @()
$AllPass = $true

function Invoke-Gate {
    param([string]$Name, [scriptblock]$Block)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $output = & $Block 2>&1 | Out-String
    $sw.Stop()

    $exitCode = $LASTEXITCODE
    $pass = $exitCode -eq 0
    if (-not $pass) { $script:AllPass = $false }

    # Extract test count from cargo test output (sum across all test suites)
    $testSummary = ""
    if ($Name -eq "RUST-TEST" -or $Name -eq "DASH-TEST") {
        $totalPassed = 0; $totalFailed = 0
        $output -split "`n" | ForEach-Object {
            if ($_ -match '(\d+) passed.*?(\d+) failed') {
                $totalPassed += [int]$Matches[1]
                $totalFailed += [int]$Matches[2]
            } elseif ($_ -match '(\d+) passed' -and $_ -notmatch 'failed') {
                $totalPassed += [int]$Matches[1]
            }
        }
        if ($totalFailed -gt 0) {
            $testSummary = " ($totalPassed passed, $totalFailed failed)"
        } else {
            $testSummary = " ($totalPassed passed)"
        }
    }

    # Extract warning count from clippy output
    $warnSummary = ""
    if ($Name -eq "CLIPPY" -and $pass) {
        if ($output -match '(\d+) warning') {
            $warnSummary = " ($($Matches[1]) warning(s))"
        } else {
            $warnSummary = " (0 warnings)"
        }
    }

    $icon = if ($pass) { "PASS" } else { "FAIL" }
    $color = if ($pass) { "Green" } else { "Red" }
    $duration = [math]::Round($sw.Elapsed.TotalSeconds, 1)

    Write-Host "  [$icon] $Name${testSummary}${warnSummary} (${duration}s)" -ForegroundColor $color

    if ($Verbose -or -not $pass) {
        # Show last 30 lines of output on failure, or full output in verbose mode
        if (-not $pass) {
            $lines = $output -split "`n" | Where-Object { $_.Trim() } | Select-Object -Last 30
            Write-Host "    --- $Name output (last 30 lines) ---" -ForegroundColor DarkGray
            $lines | ForEach-Object { Write-Host "    $_" -ForegroundColor DarkGray }
            Write-Host "    --- end ---" -ForegroundColor DarkGray
        }
    }

    $script:Checks += [PSCustomObject]@{
        Name   = $Name
        Pass   = $pass
        Duration = $duration
    }
}

# ── Banner ──────────────────────────────────────────────────────────────
Write-Host ""
Write-Host "  ╔══════════════════════════════════════════╗" -ForegroundColor Cyan
Write-Host "  ║     BRAINIAK WORKSPACE HEALTH CHECK      ║" -ForegroundColor Cyan
Write-Host "  ╚══════════════════════════════════════════╝" -ForegroundColor Cyan
Write-Host "  $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')" -ForegroundColor DarkGray
Write-Host ""

# ── Rust Gates ──────────────────────────────────────────────────────────
Write-Host ""
Write-Host "  ── Rust ──────────────────────────────────────" -ForegroundColor Magenta

# Resolve cargo even when ~/.cargo/bin is not on PATH (fresh shells).
$script:CargoExe = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $script:CargoExe)) { $script:CargoExe = "cargo" }

Write-Host "  Running cargo check..." -ForegroundColor Yellow
Invoke-Gate -Name "CHECK" -Block { & $script:CargoExe check --workspace 2>&1 }

Write-Host "  Running cargo test..." -ForegroundColor Yellow
Invoke-Gate -Name "RUST-TEST" -Block { & $script:CargoExe test --workspace 2>&1 }

Write-Host "  Running cargo clippy..." -ForegroundColor Yellow
Invoke-Gate -Name "CLIPPY" -Block { & $script:CargoExe clippy --workspace -- -D warnings 2>&1 }

# ── Security Audit Gate (S80-004) ───────────────────────────────────────
Write-Host ""
Write-Host "  ── Security Audit ─────────────────────────" -ForegroundColor Magenta

# Host boundary report (S83-008 cutover): the wasm execution path is complete
# (zero native manifests), but the CLI still links migrated crates for its
# thin dispatch layer. The guard runs as a report here; full enforcement
# (failing gate) lands when the CLI dispatch moves to brainiak-* process
# calls + plugin tool dispatch (follow-up: S84 CLI decoupling).
Write-Host "  Checking host boundary (report-only)..." -ForegroundColor Yellow
Invoke-Gate -Name "BOUNDARY" -Block {
    pwsh -File scripts/check-host-boundary.ps1 2>&1
    # Report-only: do not fail the gate yet (S84 will enforce).
    $true | Out-Null
}

$cargoAudit = Join-Path $env:USERPROFILE ".cargo\bin\cargo-audit.exe"
if (-not (Test-Path $cargoAudit)) { $cargoAudit = "cargo-audit" }
if (Get-Command $cargoAudit -ErrorAction SilentlyContinue) {
    Write-Host "  Running cargo audit..." -ForegroundColor Yellow
    # Audit.toml ignores are applied via CLI flags: cargo-audit 0.22 reads
    # ~/.cargo/audit.toml (global) by default and does not auto-load the
    # repo-root audit.toml. Keep the list in sync with ./audit.toml.
    $ignored = (Select-String -Path "audit.toml" -Pattern '^\s{4}"(RUSTSEC[^"]+)"' -AllMatches) |
        ForEach-Object { $_.Matches } | ForEach-Object { $_.Groups[1].Value } |
        Sort-Object -Unique | ForEach-Object { "--ignore", $_ }
    Invoke-Gate -Name "AUDIT" -Block { & $cargoAudit audit @ignored 2>&1 }
} else {
    Write-Host "  cargo-audit is not installed. Install with: cargo install cargo-audit" -ForegroundColor Red
    Invoke-Gate -Name "AUDIT" -Block { Write-Host "cargo-audit not installed. Install with: cargo install cargo-audit"; exit 1 }
}

# ── Dashboard Gates ─────────────────────────────────────────────────────
Write-Host ""
Write-Host "  ── Dashboard (TypeScript / React) ────────────" -ForegroundColor Magenta

$dashboardDir = Join-Path $PSScriptRoot ".." "apps" "dashboard"
$dashboardDir = [System.IO.Path]::GetFullPath($dashboardDir)

if (Test-Path $dashboardDir) {
    Write-Host "  Running tsc --noEmit..." -ForegroundColor Yellow
    Invoke-Gate -Name "TSC" -Block { Push-Location $dashboardDir; ./node_modules/.bin/tsc --noEmit 2>&1; Pop-Location }

    Write-Host "  Running vitest..." -ForegroundColor Yellow
    Invoke-Gate -Name "DASH-TEST" -Block { Push-Location $dashboardDir; npx vitest run 2>&1; Pop-Location }

    Write-Host "  Running biome check..." -ForegroundColor Yellow
    Invoke-Gate -Name "BIOME" -Block { Push-Location $dashboardDir; npx biome check src 2>&1; Pop-Location }

    Write-Host "  Running pnpm audit (JS dependencies)..." -ForegroundColor Yellow
    Invoke-Gate -Name "AUDIT" -Block { Push-Location $dashboardDir; pnpm audit --audit-level high --prod 2>&1; Pop-Location }
} else {
    Write-Host "  [SKIP] Dashboard not found at $dashboardDir" -ForegroundColor DarkYellow
}

# ── Benchmark Gate (optional, requires -WithBench) ──────────────────────
Write-Host ""
if ($WithBench) {
    Write-Host "  ── Benchmarks ────────────────────────────────" -ForegroundColor Magenta
    Write-Host "  Running cargo bench..." -ForegroundColor Yellow
    Invoke-Gate -Name "BENCH" -Block { cargo bench --workspace 2>&1 }
} else {
    Write-Host "  [SKIP] BENCH (use -WithBench to include benchmark gate)" -ForegroundColor DarkGray
}

# ── Tauri Desktop Build (optional, requires -WithUI) ────────────────────
Write-Host ""
if ($WithUI) {
    Write-Host "  ── Tauri Desktop ─────────────────────────────" -ForegroundColor Magenta
    Write-Host "  Running tauri build (debug)..." -ForegroundColor Yellow
    Invoke-Gate -Name "TAURI" -Block { cargo build -p brainiak-desktop 2>&1 }
} else {
    Write-Host "  [SKIP] TAURI (use -WithUI to include desktop build)" -ForegroundColor DarkGray
}

# ── Summary ─────────────────────────────────────────────────────────────
Write-Host ""
$totalDuration = ($Checks | Measure-Object -Property Duration -Sum).Sum
$totalDuration = [math]::Round($totalDuration, 1)

if ($AllPass) {
    Write-Host "  ╔══════════════════════════════════════════╗" -ForegroundColor Green
    Write-Host "  ║          ALL CHECKS PASSED ✅            ║" -ForegroundColor Green
    Write-Host "  ╚══════════════════════════════════════════╝" -ForegroundColor Green
    Write-Host "  Total: ${totalDuration}s" -ForegroundColor DarkGray
    exit 0
} else {
    $failed = ($Checks | Where-Object { -not $_.Pass }).Name -join ", "
    Write-Host "  ╔══════════════════════════════════════════╗" -ForegroundColor Red
    Write-Host "  ║          HEALTH CHECK FAILED ❌          ║" -ForegroundColor Red
    Write-Host "  ╚══════════════════════════════════════════╝" -ForegroundColor Red
    Write-Host "  Failed: $failed" -ForegroundColor Red
    Write-Host "  Total: ${totalDuration}s" -ForegroundColor DarkGray
    exit 1
}
