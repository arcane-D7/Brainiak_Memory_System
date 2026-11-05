#!/usr/bin/env bash
set -euo pipefail

# Brainiak S75-004 — Linux (WSL2 / native) clean-install harness.
# Stages: build minimal artifact -> install -> health smoke -> uninstall -> verify removal.
# Writes structured JSONL logs to OUTPUT_DIR.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUTPUT_DIR="${1:-$REPO_ROOT/clean-install-output}"
LOG_FILE="$OUTPUT_DIR/clean-install-linux.log.jsonl"
SUMMARY_FILE="$OUTPUT_DIR/clean-install-linux-summary.json"
BRAINIAK_HOME="$HOME/.brainiak"
PROFILE="${BRAINIAK_BUILD_PROFILE:-memory}" # memory includes brainiak-storage; core alone is incomplete (S75-004 note)

mkdir -p "$OUTPUT_DIR"

log() {
  local level="$1" stage="$2" msg="$3" extra="${4:-{}}"
  printf '{"timestamp":"%s","level":"%s","stage":"%s","message":"%s","extra":%s}\n' \
    "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$level" "$stage" "$msg" "$extra" >> "$LOG_FILE"
  echo "[$level] [$stage] $msg"
}

write_summary() {
  local result="$1" reason="${2:-}"
  cat > "$SUMMARY_FILE" <<EOF
{"timestamp":"$(date -u +%Y-%m-%dT%H:%M:%SZ)","result":"$result","reason":"$reason"}
EOF
}

cleanup_previous() {
  rm -rf "$BRAINIAK_HOME" 2>/dev/null || true
  if command -v brainiak >/dev/null 2>&1; then
    local stale_bin
    stale_bin="$(command -v brainiak)"
    log WARN preflight "Removing stale brainiak binary from PATH: $stale_bin"
    rm -f "$stale_bin" 2>/dev/null || true
  fi
}

log INFO start "S75-004 Linux clean-install started" "{\"profile\":\"$PROFILE\",\"repo\":\"$REPO_ROOT\"}"

# ── Stage 0: PREFLIGHT CLEANUP ───────────────────────────────────────────────
cleanup_previous
if [ -d "$BRAINIAK_HOME" ]; then
  log ERROR preflight "BRAINIAK_HOME still exists after cleanup: $BRAINIAK_HOME"
  write_summary FAILED "preflight: residual $BRAINIAK_HOME"
  exit 1
fi
log INFO preflight "Clean state confirmed: no $BRAINIAK_HOME"

# ── Stage 1: BUILD MINIMAL ARTIFACT ──────────────────────────────────────────
cd "$REPO_ROOT"
log INFO build "Building brainiak-cli with profile=$PROFILE"
if ! cargo build -p brainiak-cli --no-default-features --features "$PROFILE" --release 2>&1 | tee "$OUTPUT_DIR/build.log"; then
  log ERROR build "cargo build failed for profile=$PROFILE"
  write_summary FAILED "build: cargo build exited non-zero"
  exit 1
fi
ARTIFACT="$REPO_ROOT/target/release/brainiak"
if [ ! -x "$ARTIFACT" ]; then
  log ERROR build "Artifact not found or not executable: $ARTIFACT"
  write_summary FAILED "build: missing artifact"
  exit 1
fi
ARTIFACT_SIZE=$(stat -c%s "$ARTIFACT" 2>/dev/null || stat -f%z "$ARTIFACT" 2>/dev/null || echo unknown)
log INFO build "Artifact ready" "{\"path\":\"$ARTIFACT\",\"size_bytes\":$ARTIFACT_SIZE,\"profile\":\"$PROFILE\"}"

# ── Stage 2: INSTALL ─────────────────────────────────────────────────────────
INSTALL_BIN="$BRAINIAK_HOME/bin/brainiak"
mkdir -p "$BRAINIAK_HOME/bin"
cp "$ARTIFACT" "$INSTALL_BIN"
chmod +x "$INSTALL_BIN"
if [ ! -x "$INSTALL_BIN" ]; then
  log ERROR install "Failed to place binary at $INSTALL_BIN"
  write_summary FAILED "install: binary not placed"
  exit 1
fi
log INFO install "Binary installed" "{\"dest\":\"$INSTALL_BIN\"}"

# ── Stage 3: VERIFY STATE ───────────────────────────────────────────────────
if [ ! -x "$INSTALL_BIN" ]; then
  log ERROR verify "Binary missing at $INSTALL_BIN"
  write_summary FAILED "verify: binary missing"
  exit 1
fi
log INFO verify "State verification passed" "{\"binary\":\"$INSTALL_BIN\"}"

# ── Stage 4: SMOKE ──────────────────────────────────────────────────────────
VERSION_OUT=$("$INSTALL_BIN" --version 2>&1) || {
  log ERROR smoke "brainiak --version failed: $VERSION_OUT"
  write_summary FAILED "smoke: --version non-zero"
  exit 1
}
HELP_OUT=$("$INSTALL_BIN" --help 2>&1) || {
  log ERROR smoke "brainiak --help failed"
  write_summary FAILED "smoke: --help non-zero"
  exit 1
}
log INFO smoke "Smoke passed" "{\"version\":\"$VERSION_OUT\"}"

# ── Stage 5: UNINSTALL ──────────────────────────────────────────────────────
rm -rf "$BRAINIAK_HOME"
log INFO uninstall "Removed $BRAINIAK_HOME"

# ── Stage 6: VERIFY REMOVAL ─────────────────────────────────────────────────
RESIDUAL=""
[ -e "$BRAINIAK_HOME" ] && RESIDUAL="$BRAINIAK_HOME"
[ -e "$HOME/.config/brainiak" ] && RESIDUAL="${RESIDUAL:+$RESIDUAL, }$HOME/.config/brainiak"
[ -e "$HOME/.local/share/brainiak" ] && RESIDUAL="${RESIDUAL:+$RESIDUAL, }$HOME/.local/share/brainiak"

if [ -z "$RESIDUAL" ]; then
  cat > "$SUMMARY_FILE" <<EOF
{"timestamp":"$(date -u +%Y-%m-%dT%H:%M:%SZ)","result":"PASS","stages":{"preflight":"OK","build":"OK","install":"OK","verify":"OK","smoke":"OK","uninstall":"OK","verify_removal":"OK"},"residual":[],"profile":"$PROFILE","artifact_size_bytes":$ARTIFACT_SIZE}
EOF
  log INFO verify_removal "No residual artifacts — PASS"
else
  log ERROR verify_removal "Residual artifacts remain: $RESIDUAL"
  write_summary FAILED "verify_removal: $RESIDUAL"
  exit 1
fi

exit 0