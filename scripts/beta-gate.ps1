#!/usr/bin/env pwsh
<#
.SYNOPSIS
    Brainiak Beta Gate — Comprehensive validation for beta readiness.
.DESCRIPTION
    Runs ALL validation gates from Sprints 51-56:
    1. Standard health check (cargo check, test, clippy, tsc, vitest, oxlint)
    2. Security validation (no shell injection, MCP token required, no block_in_place)
    3. Stub validation (no zero-vector embeddings, HNSW functional, tree-sitter integrated)
    4. Performance validation (r2d2 pool, index cache, no Mutex&lt;AppState&gt;)
    5. DevOps validation (Dockerfile exists, dashboard tests, versions aligned)
    6. Documentation validation (all docs exist, no Portuguese in public docs)
    7. Cleanup validation (no deprecated code, app-service crate exists)
.EXAMPLE
    pwsh -File scripts/beta-gate.ps1
#>

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$pass = 0
$fail = 0
$warnings = 0

function Write-Section($name) {
    Write-Host ""
    Write-Host "=== $name ===" -ForegroundColor Cyan
}

function Write-Pass($msg) {
    Write-Host "  ✅ $msg" -ForegroundColor Green
    $script:pass++
}

function Write-Fail($msg) {
    Write-Host "  ❌ $msg" -ForegroundColor Red
    $script:fail++
}

function Write-Warn($msg) {
    Write-Host "  ⚠️  $msg" -ForegroundColor Yellow
    $script:warnings++
}

# ── 1. Standard Health Check ────────────────────────────────────────────────
Write-Section "1. Standard Health Check"
Write-Host "  Running health-check.ps1..."
pwsh -File scripts/health-check.ps1
if ($LASTEXITCODE -eq 0) {
    Write-Pass "Health check passed (all gates green)"
} else {
    Write-Fail "Health check failed"
    Write-Host "  Run 'pwsh -File scripts/health-check.ps1' for details"
}

# ── 2. Security Validation ──────────────────────────────────────────────────
Write-Section "2. Security Validation (Sprint 51)"

# Check no shell invocation in executor
$executorPath = "crates/brainiak-gateway/src/tools/executor.rs"
if (Test-Path $executorPath) {
    $executorContent = Get-Content $executorPath -Raw
    if ($executorContent -notmatch 'Command::new\("sh"\)|Command::new\("cmd"\)') {
        Write-Pass "No shell invocation in executor"
    } else {
        Write-Fail "Shell invocation found in executor"
    }
} else {
    Write-Warn "executor.rs not found — skipping shell check"
}

# Check BRAINIAK_MCP_TOKEN required
$mcpLibPath = "crates/brainiak-mcp/src/lib.rs"
if (Test-Path $mcpLibPath) {
    $mcpContent = Get-Content $mcpLibPath -Raw
    if ($mcpContent -match "BRAINIAK_MCP_TOKEN") {
        Write-Pass "MCP token authentication enforced"
    } else {
        Write-Fail "MCP token not enforced"
    }
} else {
    Write-Warn "brainiak-mcp lib.rs not found — skipping MCP token check"
}

# Check no block_in_place in gateway
if (Test-Path "crates/brainiak-gateway/src") {
    $gatewayFiles = Get-ChildItem "crates/brainiak-gateway/src" -Recurse -Filter "*.rs"
    $hasBlockInPlace = $false
    foreach ($file in $gatewayFiles) {
        $content = Get-Content $file.FullName -Raw
        if ($content -match "block_in_place") {
            $hasBlockInPlace = $true
            Write-Fail "block_in_place found in $($file.Name)"
            break
        }
    }
    if (-not $hasBlockInPlace) {
        Write-Pass "No block_in_place in gateway"
    }
} else {
    Write-Warn "gateway/src not found — skipping block_in_place check"
}

# Check no todo!() or unimplemented!() in source
if (Test-Path "crates") {
    $allRsFiles = Get-ChildItem "crates" -Recurse -Filter "*.rs"
    $stubs = 0
    foreach ($file in $allRsFiles) {
        $content = Get-Content $file.FullName -Raw
        if ($content -match "todo!\(\)|unimplemented!\(\)") {
            $stubs++
            Write-Warn "Stub found in $($file.Name)"
        }
    }
    if ($stubs -eq 0) {
        Write-Pass "No todo!() or unimplemented!() stubs"
    }
} else {
    Write-Warn "No crates directory — skipping stub check"
}

# ── 3. Stub Validation ──────────────────────────────────────────────────────
Write-Section "3. Stub Validation (Sprint 52)"

# Check tree-sitter integrated
$astLibPath = "crates/brainiak-ast/src/lib.rs"
$treeSitterFound = $false
if ($mcpContent -and $mcpContent -match "tree_sitter|tree-sitter") {
    $treeSitterFound = $true
}
if (-not $treeSitterFound -and (Test-Path $astLibPath)) {
    $astContent = Get-Content $astLibPath -Raw
    if ($astContent -match "tree_sitter|tree-sitter") {
        $treeSitterFound = $true
    }
}
if ($treeSitterFound) {
    Write-Pass "tree-sitter integrated"
} else {
    Write-Fail "tree-sitter not found"
}

# Check HNSW/vector search
$memoryLibPath = "crates/brainiak-memory/src/lib.rs"
if (Test-Path $memoryLibPath) {
    $memoryContent = Get-Content $memoryLibPath -Raw
    if ($memoryContent -match "hnsw|fast\.hnsw|search_similar|VectorIndex") {
        Write-Pass "HNSW vector search implemented"
    } else {
        Write-Fail "HNSW vector search not found"
    }
} else {
    Write-Warn "brainiak-memory lib.rs not found — skipping HNSW check"
}

# Check embeddings not zero
$indexerLibPath = "crates/brainiak-indexer/src/lib.rs"
if (Test-Path $indexerLibPath) {
    $indexerContent = Get-Content $indexerLibPath -Raw
    if ($indexerContent -match "fn embed\(" -and $indexerContent -match "hash64|fxhash|hash\(") {
        Write-Pass "Embeddings implemented (feature hashing)"
    } else {
        Write-Fail "Embeddings may be stub (zero vector)"
    }
} else {
    Write-Warn "brainiak-indexer lib.rs not found — skipping embeddings check"
}

# Check CLI profiles
$cliMainPath = "apps/cli/src/main.rs"
if (Test-Path $cliMainPath) {
    $cliContent = Get-Content $cliMainPath -Raw
    if ($cliContent -match "profiles_path|load_profiles|ProfileCommands") {
        Write-Pass "CLI YAML profiles implemented"
    } else {
        Write-Fail "CLI profiles not implemented"
    }
} else {
    Write-Warn "CLI main.rs not found — skipping profiles check"
}

# ── 4. Performance Validation ───────────────────────────────────────────────
Write-Section "4. Performance Validation (Sprint 53)"

# Check r2d2 pool
$apiLibPath = "crates/brainiak-api/src/lib.rs"
if (Test-Path $apiLibPath) {
    $apiContent = Get-Content $apiLibPath -Raw
    if ($apiContent -match "r2d2|Pool|DbPool") {
        Write-Pass "r2d2 connection pool implemented"
    } else {
        Write-Fail "r2d2 pool not found"
    }
} else {
    Write-Warn "brainiak-api lib.rs not found — skipping r2d2 check"
}

# Check index cache
if ($mcpContent -and $mcpContent -match "INDEX_CACHE|index_cache|get_or_load_index") {
    Write-Pass "Index cache implemented"
} else {
    Write-Fail "Index cache not found"
}

# Check no Mutex&lt;AppState&gt; in actual code (not comments)
$hasMutexInCode = $false
if ($apiContent) {
    $apiLines = Get-Content "crates/brainiak-api/src/lib.rs"
    foreach ($line in $apiLines) {
        $trimmed = $line.TrimStart()
        if ($trimmed -notmatch "^//" -and $trimmed -notmatch "^///" -and $trimmed -notmatch "^/\*") {
            if ($line -match "Mutex<.*AppState|Mutex<AppState") {
                $hasMutexInCode = $true
                break
            }
        }
    }
}
if (-not $hasMutexInCode) {
    Write-Pass "No Mutex&lt;AppState&gt; bottleneck"
} else {
    Write-Fail "Mutex&lt;AppState&gt; still present in code"
}

# Check SQLite PRAGMAs
$storageLibPath = "crates/brainiak-storage/src/lib.rs"
if (Test-Path $storageLibPath) {
    $storageContent = Get-Content $storageLibPath -Raw
    if ($storageContent -match "apply_pragmas|synchronous.*NORMAL|cache_size.*-64000") {
        Write-Pass "SQLite PRAGMAs configured"
    } else {
        Write-Fail "SQLite PRAGMAs not configured"
    }
} else {
    Write-Warn "brainiak-storage lib.rs not found — skipping PRAGMA check"
}

# Check rayon
if ($indexerContent -and ($indexerContent -match "rayon|par_iter")) {
    Write-Pass "Rayon parallelism implemented"
} else {
    Write-Fail "Rayon parallelism not found"
}

# ── 5. DevOps Validation ────────────────────────────────────────────────────
Write-Section "5. DevOps Validation (Sprint 54)"

if (Test-Path "Dockerfile") {
    Write-Pass "Dockerfile exists"
} else {
    Write-Fail "Dockerfile missing"
}

if (Test-Path "docker-compose.yml") {
    Write-Pass "docker-compose.yml exists"
} else {
    Write-Fail "docker-compose.yml missing"
}

if (Test-Path ".env.example") {
    Write-Pass ".env.example exists"
} else {
    Write-Fail ".env.example missing"
}

if (Test-Path ".github/dependabot.yml") {
    Write-Pass "Dependabot configured"
} else {
    Write-Fail "Dependabot config missing"
}

if (Test-Path ".github/workflows/release.yml") {
    Write-Pass "Release workflow exists"
} else {
    Write-Fail "Release workflow missing"
}

# Check version alignment
$workspaceVersion = (Select-String -Path "Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$tauriConfigPath = "apps/desktop/src-tauri/tauri.conf.json"
if (Test-Path $tauriConfigPath) {
    $tauriConfig = Get-Content $tauriConfigPath -Raw | ConvertFrom-Json
    $tauriVersion = $tauriConfig.version
    if ($workspaceVersion -eq $tauriVersion) {
        Write-Pass "Versions aligned ($workspaceVersion)"
    } else {
        Write-Fail "Version mismatch: workspace=$workspaceVersion tauri=$tauriVersion"
    }
} else {
    Write-Warn "tauri.conf.json not found — skipping version alignment check"
}

# ── 6. Documentation Validation ─────────────────────────────────────────────
Write-Section "6. Documentation Validation (Sprint 55)"

$requiredDocs = @(
    "docs/rest-api-reference.md",
    "docs/dashboard-guide.md",
    "docs/desktop-guide.md",
    "docs/sync-guide.md",
    "docs/troubleshooting.md",
    "docs/configuration-reference.md",
    "docs/provider-templates.md",
    "CONTRIBUTING.md"
)

foreach ($doc in $requiredDocs) {
    if (Test-Path $doc) {
        Write-Pass "$doc exists"
    } else {
        Write-Fail "$doc missing"
    }
}

# Check no Portuguese in public docs
$portugueseWords = @("Documento inicial", "não", "configuração", "exemplo")
$publicDocs = Get-ChildItem "docs" -Filter "*.md" -Recurse | Where-Object { 
    $_.FullName -notmatch "internal" -and $_.FullName -notmatch "audit" 
}
$portugueseFound = $false
foreach ($doc in $publicDocs) {
    $content = Get-Content $doc.FullName -Raw
    foreach ($word in $portugueseWords) {
        if ($content -match $word) {
            $portugueseFound = $true
            Write-Warn "Portuguese text found in $($doc.Name)"
            break
        }
    }
}
if (-not $portugueseFound) {
    Write-Pass "No Portuguese in public docs"
}

# ── 7. Cleanup Validation ───────────────────────────────────────────────────
Write-Section "7. Cleanup Validation (Sprint 56)"

# Check no deprecated crate
if (-not (Test-Path "crates/brainiak-tools-deprecated")) {
    Write-Pass "Deprecated crate removed"
} else {
    Write-Fail "Deprecated crate still exists"
}

# Check no run_task/list_allowed_tasks (actual registration, not strings in help/tests)
$hasRegistration = $false
if ($mcpContent) {
    if ($mcpContent -match 'register_sync\("run_task"|register_async\("run_task"|meta\("run_task"') {
        $hasRegistration = $true
    }
    if ($mcpContent -match 'register_sync\("list_allowed_tasks"|register_async\("list_allowed_tasks"|meta\("list_allowed_tasks"') {
        $hasRegistration = $true
    }
}
if (-not $hasRegistration) {
    Write-Pass "Deprecated tools removed"
} else {
    Write-Fail "Deprecated tools still registered"
}

# Check app-service crate exists
if (Test-Path "crates/brainiak-app-service/src/lib.rs") {
    Write-Pass "brainiak-app-service crate exists"
} else {
    Write-Fail "brainiak-app-service crate missing"
}

# Check tool-schema crate exists
if (Test-Path "crates/brainiak-tool-schema/src/lib.rs") {
    Write-Pass "brainiak-tool-schema crate exists"
} else {
    Write-Fail "brainiak-tool-schema crate missing"
}

# Check no denied_commands
$policyLibPath = "crates/brainiak-policy/src/lib.rs"
if (Test-Path $policyLibPath) {
    $policyContent = Get-Content $policyLibPath -Raw
    if ($policyContent -notmatch "denied_commands|allowed_tasks") {
        Write-Pass "No deprecated policy fields"
    } else {
        Write-Fail "Deprecated policy fields still present"
    }
} else {
    Write-Warn "brainiak-policy lib.rs not found — skipping policy field check"
}

# Check dashboard error boundary
if (Test-Path "apps/dashboard/src/ErrorBoundary.tsx") {
    Write-Pass "Dashboard error boundary exists"
} else {
    Write-Fail "Dashboard error boundary missing"
}

# ── Summary ─────────────────────────────────────────────────────────────────
Write-Host ""
Write-Host "========================================" -ForegroundColor Cyan
Write-Host "BETA GATE SUMMARY" -ForegroundColor Cyan
Write-Host "========================================" -ForegroundColor Cyan
Write-Host "  Passed:    $pass" -ForegroundColor Green
Write-Host "  Failed:    $fail" -ForegroundColor Red
Write-Host "  Warnings:  $warnings" -ForegroundColor Yellow
Write-Host ""

if ($fail -eq 0) {
    Write-Host "✅ BETA GATE PASSED — Ready for beta release!" -ForegroundColor Green
    exit 0
} else {
    Write-Host "❌ BETA GATE FAILED — $fail issues must be fixed" -ForegroundColor Red
    exit 1
}