#!/usr/bin/env bash
set -euo pipefail

# S90-004 — Empty-shell proof: host SHA-256 frozen across a full module upgrade cycle.
# Usage: bash scripts/empty-shell-proof.sh [output-dir]
# Output: structured JSON evidence in <output-dir>/empty-shell-proof.json

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PLUGINS_REPO="${BRAINIAK_PLUGINS_REPO:-/mnt/c/Users/mafsc/Documents/Projects/brainiak-official-plugins}"
OUTPUT_DIR="${1:-$REPO_ROOT/clean-install-output}"
EVIDENCE_FILE="$OUTPUT_DIR/empty-shell-proof.json"
BRAINIAK_HOME="$HOME/.brainiak"
PROFILE="${BRAINIAK_BUILD_PROFILE:-core}"

mkdir -p "$OUTPUT_DIR"

log() { echo "[empty-shell-proof] $*"; }

cleanup() {
  rm -rf "$BRAINIAK_HOME" 2>/dev/null || true
  if command -v brainiak >/dev/null 2>&1; then
    rm -f "$(command -v brainiak)" 2>/dev/null || true
  fi
}

# ── Stage 0: Clean state ─────────────────────────────────────────────────────
log "Cleaning previous state..."
cleanup
if [ -d "$BRAINIAK_HOME" ]; then
  log "ERROR: residual $BRAINIAK_HOME after cleanup"
  exit 1
fi

# ── Stage 1: Build host and record hash ──────────────────────────────────────
log "Building brainiak-cli (profile=$PROFILE)..."
cd "$REPO_ROOT"
# Override project .cargo/config.toml linker (points to /opt/data/home/.local/ldtools/gcc-lld
# which exists only in the original CI VM). Use system gcc for local/WSL builds.
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/gcc
cargo build -p brainiak-cli --no-default-features --features "$PROFILE" --release 2>&1 | tee "$OUTPUT_DIR/empty-shell-build.log"
HOST_BIN="$REPO_ROOT/target/release/brainiak"
if [ ! -x "$HOST_BIN" ]; then
  log "ERROR: host binary not found at $HOST_BIN"
  exit 1
fi
HASH_BEFORE=$(sha256sum "$HOST_BIN" | cut -d' ' -f1)
SIZE_BEFORE=$(stat -c%s "$HOST_BIN" 2>/dev/null || stat -f%z "$HOST_BIN")
log "Host hash BEFORE: $HASH_BEFORE ($SIZE_BEFORE bytes)"

# ── Stage 2: Install host in clean environment ───────────────────────────────
INSTALL_BIN="$BRAINIAK_HOME/bin/brainiak"
mkdir -p "$BRAINIAK_HOME/bin"
cp "$HOST_BIN" "$INSTALL_BIN"
chmod +x "$INSTALL_BIN"
export PATH="$BRAINIAK_HOME/bin:$PATH"

# ── Stage 3: Install modules from registry (initial) ─────────────────────────
REGISTRY_PATH="$PLUGINS_REPO/registry-out/index.json"
if [ ! -f "$REGISTRY_PATH" ]; then
  log "ERROR: registry index not found at $REGISTRY_PATH"
  exit 1
fi
log "Installing modules from registry (initial)..."
"$INSTALL_BIN" modules install --registry "$REGISTRY_PATH" 2>&1 | tee "$OUTPUT_DIR/modules-install-initial.log"

MODULES_INITIAL=$("$INSTALL_BIN" modules list --json 2>/dev/null || echo "[]")

# ── Stage 4: Bump util-common version and rebuild registry ───────────────────
log "Bumping util-common version in plugins repo..."
UTIL_COMMON_TOML="$PLUGINS_REPO/util-common/Cargo.toml"
if [ ! -f "$UTIL_COMMON_TOML" ]; then
  log "ERROR: util-common Cargo.toml not found at $UTIL_COMMON_TOML"
  exit 1
fi

# Read current version and bump patch (tr -d '\r': the plugins repo lives on
# the Windows filesystem via /mnt/c and its TOMLs may carry CRLF)
OLD_VER=$(grep '^version = ' "$UTIL_COMMON_TOML" | head -1 | sed 's/version = "\(.*\)"/\1/' | tr -d '\r')
IFS='.' read -r MAJOR MINOR PATCH <<< "$OLD_VER"
NEW_VER="$MAJOR.$MINOR.$((PATCH + 1))"
sed -i "s/^version = \"$OLD_VER\"/version = \"$NEW_VER\"/" "$UTIL_COMMON_TOML"
log "util-common version bumped: $OLD_VER -> $NEW_VER"

# Rebuild registry
log "Rebuilding registry with bumped util-common..."
bash "$PLUGINS_REPO/scripts/publish-registry.sh" "$PLUGINS_REPO/registry-out" 2>&1 | tee "$OUTPUT_DIR/registry-rebuild.log"

# ── Stage 5: Update modules ──────────────────────────────────────────────────
log "Updating modules from rebuilt registry..."
"$INSTALL_BIN" modules install --registry "$REGISTRY_PATH" 2>&1 | tee "$OUTPUT_DIR/modules-update.log"

MODULES_AFTER=$("$INSTALL_BIN" modules list --json 2>/dev/null || echo "[]")

# ── Stage 6: Verify host hash unchanged ──────────────────────────────────────
HASH_AFTER=$(sha256sum "$INSTALL_BIN" | cut -d' ' -f1)
SIZE_AFTER=$(stat -c%s "$INSTALL_BIN" 2>/dev/null || stat -f%z "$INSTALL_BIN")
log "Host hash AFTER: $HASH_AFTER ($SIZE_AFTER bytes)"

if [ "$HASH_BEFORE" = "$HASH_AFTER" ]; then
  PASSED=true
  log "✅ PROOF PASSED: host hash identical before and after module upgrade"
else
  PASSED=false
  log "❌ PROOF FAILED: host hash changed!"
  log "  Before: $HASH_BEFORE"
  log "  After:  $HASH_AFTER"
fi

# ── Stage 7: Write structured evidence ───────────────────────────────────────
cat > "$EVIDENCE_FILE" <<EOF
{
  "timestamp": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "proof_passed": $PASSED,
  "host_hash_before": "$HASH_BEFORE",
  "host_hash_after": "$HASH_AFTER",
  "host_size_before": $SIZE_BEFORE,
  "host_size_after": $SIZE_AFTER,
  "profile": "$PROFILE",
  "modules_upgraded": ["util-common"],
  "util_common_version_before": "$OLD_VER",
  "util_common_version_after": "$NEW_VER",
  "modules_initial": $MODULES_INITIAL,
  "modules_after": $MODULES_AFTER
}
EOF

log "Evidence written to $EVIDENCE_FILE"

# Restore original version in plugins repo (no commit)
sed -i "s/^version = \"$NEW_VER\"/version = \"$OLD_VER\"/" "$UTIL_COMMON_TOML"
log "Restored util-common version to $OLD_VER (no commit)"

exit 0