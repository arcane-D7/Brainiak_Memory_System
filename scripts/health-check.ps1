# Brainiak Workspace Health Check
# Usage: pwsh -File scripts/health-check.ps1
#
# Runs the three mandatory validation gates:
#   1. cargo check  — compilation
#   2. cargo test   — all tests
#   3. cargo clippy — lint with -D warnings
#
# Exit code 0 only when ALL gates pass.
# Designed to be run before every commit.

param(
    [switch]$Verbose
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
    if ($Name -eq "TEST") {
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

# ── Gate 1: Compilation ─────────────────────────────────────────────────
Write-Host "  Running cargo check..." -ForegroundColor Yellow
Invoke-Gate -Name "CHECK" -Block { cargo check --workspace 2>&1 }

# ── Gate 2: Tests ───────────────────────────────────────────────────────
Write-Host "  Running cargo test..." -ForegroundColor Yellow
Invoke-Gate -Name "TEST" -Block { cargo test --workspace 2>&1 }

# ── Gate 3: Lint ────────────────────────────────────────────────────────
Write-Host "  Running cargo clippy..." -ForegroundColor Yellow
Invoke-Gate -Name "CLIPPY" -Block { cargo clippy --workspace -- -D warnings 2>&1 }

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
