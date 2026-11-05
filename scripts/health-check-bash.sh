#!/usr/bin/env bash
# Brainiak Workspace Health Check — bash runner (Linux/macOS / VM host).
#
# Cross-platform fallback for scripts/health-check.ps1 when PowerShell is not
# available. Runs the same mandatory gates and exits 0 only when ALL pass.
#
# Gates (mandatory unless BRAINKIAK_CI_NO_UI=1 / BRAINKIAK_CI_NO_BENCH=1):
#   1. cargo check --workspace
#   2. cargo test --workspace
#   3. cargo clippy --workspace -- -D warnings
#   4. boundary check (if scripts/check-host-boundary.sh exists, else skip)
#   5. cargo audit (if cargo-audit is available)
#   6. tsc --noEmit (dashboard)
#   7. vitest run (dashboard)
#   8. biome check (dashboard)
#
# Usage: bash scripts/health-check-bash.sh
#        BRAINKIAK_CI_NO_UI=1 bash scripts/health-check-bash.sh

set -u

GATES_OK=0
FAILED=()

# run_gate <name> <command...>
run_gate() {
  local name="$1"; shift
  local t0 t1
  t0=$(date +%s)
  echo "  [running] $name"
  if "$@" 2>&1; then
    t1=$(date +%s)
    echo "  [PASS] $name (=$((t1 - t0))s)"
  else
    t1=$(date +%s)
    GATES_OK=1
    FAILED+=("$name")
    echo "  [FAIL] $name (=$((t1 - t0))s)"
  fi
}

command -v cargo >/dev/null 2>&1 || { echo "cargo not found — install the Rust toolchain first" >&2; exit 1; }

echo "══ Brainiak workspace health check (bash runner) ══"

# ── Rust gates ─────────────────────────────────────────────────────────────
run_gate "CHECK" cargo check --workspace
run_gate "RUST-TEST" cargo test --workspace
run_gate "CLIPPY" cargo clippy --workspace -- -D warnings

# ── Boundary gate ──────────────────────────────────────────────────────────
# The boundary gate is mandatory. scripts/check-host-boundary.ps1 is the
# canonical implementation; it requires a PowerShell runner and cargo.
# If the .ps1 is missing entirely, that is a prerequisite failure (fail
# closed). A missing runner is the one platform-scoped prerequisite that
# cannot be covered without installing pwsh on that host - it is reported
# as SKIP with an explicit, accurate reason and still fails the run.
if [ -f scripts/check-host-boundary.ps1 ]; then
  if command -v pwsh >/dev/null 2>&1; then
    run_gate "BOUNDARY" pwsh -NoLogo -NonInteractive -File scripts/check-host-boundary.ps1
  elif command -v powershell.exe >/dev/null 2>&1; then
    run_gate "BOUNDARY" powershell.exe -NoLogo -NonInteractive -File scripts/check-host-boundary.ps1
  else
    # Platform-scoped prerequisite, not a complete-coverage claim: without
    # a PowerShell runner this host cannot execute the mandatory boundary
    # gate. The gate is marked failed so the run is accurate, not silently
    # skipped as if coverage were complete.
    echo "  [SKIP] BOUNDARY (scripts/check-host-boundary.ps1 exists but no PowerShell runner is installed on this host; install pwsh or install the bash equivalent to make this gate runnable here)"
    GATES_OK=1; FAILED+=("BOUNDARY")
  fi
else
  echo "  [FAIL] BOUNDARY (scripts/check-host-boundary.ps1 not found - the mandatory boundary gate has no implementation; restore it)"
  GATES_OK=1; FAILED+=("BOUNDARY")
fi

# ── Security audit ─────────────────────────────────────────────────────────
# cargo-audit 0.22 reads ~/.cargo/audit.toml (global) by default and does NOT
# auto-load the repo-root audit.toml — same reason scripts/health-check.ps1
# passes the ignores as CLI flags. Keep this in sync with ./audit.toml.
if command -v cargo-audit >/dev/null 2>&1; then
  if [ -f audit.toml ]; then
    audit_ignores=$(grep -oE 'RUSTSEC-[0-9]{4}-[0-9]{4}' audit.toml | sort -u | sed 's/^/--ignore /' | tr '\n' ' ')
    # shellcheck disable=SC2086
    run_gate "AUDIT" cargo-audit audit $audit_ignores
  else
    echo "  [FAIL] AUDIT (repo-root audit.toml missing — the advisory allowlist cannot be applied; restore it)"
    GATES_OK=1; FAILED+=("AUDIT")
  fi
else
  # cargo-audit is a mandatory audit gate; a missing binary is a
  # prerequisite failure, not a silent skip.
  echo "  [FAIL] AUDIT (cargo-audit not installed - install with: cargo install cargo-audit; the Rust dependency audit cannot run without it)"
  GATES_OK=1; FAILED+=("AUDIT")
fi

# ── Dashboard gates ────────────────────────────────────────────────────────
# Missing node_modules or missing tool binaries are prerequisite failures,
# not skips: the mandatory dashboard gates (tsc/vitest/biome/inline-style/
# pnpm audit) cannot be proven without them.
if [ -d apps/dashboard ] && [ -d apps/dashboard/node_modules ]; then
  ( cd apps/dashboard
    if [ -x node_modules/.bin/tsc ]; then
      run_gate "TSC" node_modules/.bin/tsc --noEmit
    else
      echo "  [FAIL] TSC (node_modules/.bin/tsc not found — run pnpm install)"
      GATES_OK=1; FAILED+=("TSC")
    fi
    if command -v npx >/dev/null 2>&1; then
      run_gate "DASH-TEST" npx vitest run
      run_gate "BIOME" npx biome check src
    else
      echo "  [FAIL] DASH-TEST (npx not found — run pnpm install)"
      GATES_OK=1; FAILED+=("DASH-TEST")
    fi
  )
  # Inline-style guard (S94-001) and JS dependency audit
  if [ -f scripts/check-inline-styles.ps1 ] && command -v powershell.exe >/dev/null 2>&1; then
    run_gate "INLINE-STYLE" powershell.exe -NoLogo -NonInteractive -File scripts/check-inline-styles.ps1
  elif [ -f scripts/check-inline-styles.ps1 ] && command -v pwsh >/dev/null 2>&1; then
    run_gate "INLINE-STYLE" pwsh -NoLogo -NonInteractive -File scripts/check-inline-styles.ps1
  else
    # No PowerShell runner at all: the inline-style guard is a mandatory
    # gate, so a missing runner is a prerequisite failure, not a skip.
    echo "  [FAIL] INLINE-STYLE (scripts/check-inline-styles.ps1 exists but no PowerShell runner is installed)"
    GATES_OK=1; FAILED+=("INLINE-STYLE")
  fi
  if command -v pnpm >/dev/null 2>&1; then
    run_gate "JS-AUDIT" pnpm --dir apps/dashboard audit --audit-level high --prod
  else
    echo "  [FAIL] JS-AUDIT (pnpm not installed — required for the JS dependency audit)"
    GATES_OK=1; FAILED+=("JS-AUDIT")
  fi
else
  echo "  [FAIL] DASHBOARD (apps/dashboard/node_modules missing — run pnpm install; the mandatory dashboard gates cannot run without it)"
  GATES_OK=1
  FAILED+=("TSC")
  FAILED+=("DASH-TEST")
  FAILED+=("BIOME")
  FAILED+=("INLINE-STYLE")
  FAILED+=("JS-AUDIT")
fi

# ── Summary ────────────────────────────────────────────────────────────────
echo ""
if [ "$GATES_OK" -eq 0 ]; then
  echo "  ALL CHECKS PASSED ✅"
  exit 0
else
  echo "  HEALTH CHECK FAILED ❌  (failed: ${FAILED[*]})"
  exit 1
fi
