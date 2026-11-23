#!/usr/bin/env bash
set -euo pipefail

# S90-004 - Empty-shell proof: host SHA-256 frozen across a full module upgrade cycle.
# Usage: bash scripts/empty-shell-proof.sh [output-dir]
# Output: structured JSON evidence in <output-dir>/empty-shell-proof.json
#
# This script mutates the plugins repo: it bumps util-common's version,
# publish-registry.sh runs cargo build in every module (rewriting each module
# Cargo.lock) and empties + reassembles the registry directory. Every file that
# can be rewritten is snapshotted before the first write and restored from an
# EXIT/INT/TERM trap, so a failure or an interrupt cannot leave the plugins repo
# modified. Files under <module>/target are cargo build artifacts: they are not
# snapshotted and are only regenerated.
#
# Test hooks (used by scripts/proof-harness-selftest.sh, irrelevant otherwise):
#   BRAINIAK_PROOF_HOST_BIN    prebuilt host binary, skips the cargo build stage
#   BRAINIAK_PROOF_HOME        install root (default: $HOME/.brainiak)
#   BRAINIAK_PROOF_REGISTRY_OUT  registry dir (default: $PLUGINS_REPO/registry-out)
#
# Exit codes: 0 proof passed, 1 proof failed or setup error.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PLUGINS_REPO="${BRAINIAK_PLUGINS_REPO:-C:/Projects/brainiak-official-plugins}"
OUTPUT_DIR="${1:-$REPO_ROOT/clean-install-output}"
EVIDENCE_FILE="$OUTPUT_DIR/empty-shell-proof.json"
BRAINIAK_HOME="${BRAINIAK_PROOF_HOME:-$HOME/.brainiak}"
REGISTRY_OUT="${BRAINIAK_PROOF_REGISTRY_OUT:-$PLUGINS_REPO/registry-out}"
REGISTRY_PATH="$REGISTRY_OUT/index.json"
PROFILE="${BRAINIAK_BUILD_PROFILE:-core}"

log() { echo "[empty-shell-proof] $*"; }

# -- Precondition ------------------------------------------------------------
# Validated before the snapshot and before any write, so a wrong path fails
# loudly instead of silently producing an empty snapshot.
if [ ! -d "$PLUGINS_REPO" ]; then
  log "ERROR: plugins repo not found at $PLUGINS_REPO"
  log "       set BRAINIAK_PLUGINS_REPO to the plugins checkout (default C:/Projects/brainiak-official-plugins)"
  exit 1
fi
if [ ! -f "$PLUGINS_REPO/util-common/Cargo.toml" ]; then
  log "ERROR: $PLUGINS_REPO does not look like the plugins repo (util-common/Cargo.toml missing)"
  exit 1
fi

# -- Plugins repo protection -------------------------------------------------
# Manifest of every path this script can touch, plus a byte copy of each one
# under $SNAPSHOT_ROOT/files<abs-path>.

SNAPSHOT_ROOT=""
SNAPSHOT_MANIFEST=""
SNAPSHOT_COUNT=0
RESTORE_DONE=0
RESTORE_FAILED=0

snapshot_file() {
  local path="$1"
  local mirror="$SNAPSHOT_ROOT/files$path"
  printf '%s\n' "$path" >> "$SNAPSHOT_MANIFEST"
  if [ -f "$path" ]; then
    mkdir -p "$(dirname "$mirror")"
    cp -p "$path" "$mirror"
    SNAPSHOT_COUNT=$((SNAPSHOT_COUNT + 1))
  fi
}

snapshot_plugins_repo() {
  local f
  SNAPSHOT_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/brainiak-shell-proof-snapshot.XXXXXX")"
  SNAPSHOT_MANIFEST="$SNAPSHOT_ROOT/manifest.txt"
  : > "$SNAPSHOT_MANIFEST"
  # Module manifests and lockfiles: util-common/Cargo.toml is edited below and
  # publish-registry.sh rewrites every module Cargo.lock through cargo build.
  for f in "$PLUGINS_REPO"/Cargo.toml "$PLUGINS_REPO"/Cargo.lock \
           "$PLUGINS_REPO"/*/Cargo.toml "$PLUGINS_REPO"/*/Cargo.lock; do
    if [ -f "$f" ]; then snapshot_file "$f"; fi
  done
  # The registry directory is emptied and reassembled in place by
  # publish-registry.sh, so its whole file list is protected too.
  if [ -d "$REGISTRY_OUT" ]; then
    while IFS= read -r f; do
      snapshot_file "$f"
    done < <(find "$REGISTRY_OUT" -type f | LC_ALL=C sort)
  fi
  log "Snapshot: $SNAPSHOT_COUNT plugins-repo file(s) protected"
}

restore_plugins_repo() {
  if [ "$RESTORE_DONE" = "1" ]; then return 0; fi
  RESTORE_DONE=1
  if [ -z "$SNAPSHOT_MANIFEST" ] || [ ! -f "$SNAPSHOT_MANIFEST" ]; then return 0; fi
  local path mirror restored=0
  while IFS= read -r path; do
    mirror="$SNAPSHOT_ROOT/files$path"
    if [ -f "$mirror" ]; then
      mkdir -p "$(dirname "$path")"
      if cp -p "$mirror" "$path"; then
        restored=$((restored + 1))
      else
        log "ERROR: could not restore $path"
        RESTORE_FAILED=1
      fi
    else
      # Path did not exist before the run: it must not exist after it either.
      if ! rm -f "$path"; then
        log "ERROR: could not remove $path"
        RESTORE_FAILED=1
      fi
    fi
  done < "$SNAPSHOT_MANIFEST"
  # Registry files created by the rebuild that were not in the snapshot.
  if [ -d "$REGISTRY_OUT" ]; then
    while IFS= read -r path; do
      if ! grep -qxF -- "$path" "$SNAPSHOT_MANIFEST"; then
        if ! rm -f "$path"; then
          log "ERROR: could not remove rebuilt file $path"
          RESTORE_FAILED=1
        fi
      fi
    done < <(find "$REGISTRY_OUT" -type f)
    find "$REGISTRY_OUT" -mindepth 1 -type d -empty -delete >/dev/null 2>&1 || true
  fi
  log "Plugins repo restored: $restored file(s) byte-restored from snapshot"
  rm -rf "$SNAPSHOT_ROOT"
}

on_exit() {
  local rc=$?
  restore_plugins_repo
  if [ "$RESTORE_FAILED" = "1" ] && [ "$rc" -eq 0 ]; then
    log "ERROR: plugins repo restore incomplete, failing the run"
    rc=1
  fi
  trap - EXIT INT TERM
  exit "$rc"
}

trap on_exit EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

cleanup() {
  local home_real="" found_real=""
  home_real="$(cd "$BRAINIAK_HOME" 2>/dev/null && pwd || true)"
  found_real="$(command -v brainiak 2>/dev/null || true)"
  if [ -n "$found_real" ]; then
    found_real="$(cd "$(dirname "$found_real")" 2>/dev/null && pwd || echo /nonexistent)/$(basename "$found_real")"
  fi
  rm -rf "$BRAINIAK_HOME" 2>/dev/null || true
  # Only remove a brainiak binary that lives under the install root: a binary
  # installed elsewhere (scoop, cargo, system) must never be touched.
  if [ -n "$home_real" ] && [ -n "$found_real" ]; then
    case "$found_real" in
      "$home_real"/*) rm -f "$found_real" 2>/dev/null || true ;;
    esac
  fi
}

# -- Stage 0: Snapshot then clean state --------------------------------------
snapshot_plugins_repo
log "Cleaning previous state..."
cleanup
if [ -d "$BRAINIAK_HOME" ]; then
  log "ERROR: residual $BRAINIAK_HOME after cleanup"
  exit 1
fi

mkdir -p "$OUTPUT_DIR"

# -- Stage 1: Build host and record hash -------------------------------------
HOST_BIN="${BRAINIAK_PROOF_HOST_BIN:-$REPO_ROOT/target/release/brainiak}"
if [ -n "${BRAINIAK_PROOF_HOST_BIN:-}" ]; then
  log "Using prebuilt host binary from BRAINIAK_PROOF_HOST_BIN (cargo build skipped)"
else
  log "Building brainiak-cli (profile=$PROFILE)..."
  cd "$REPO_ROOT"
  # Override project .cargo/config.toml linker (points to /opt/data/home/.local/ldtools/gcc-lld
  # which exists only in the original CI VM). Use system gcc for local/WSL builds.
  export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/gcc
  cargo build -p brainiak-cli --no-default-features --features "$PROFILE" --release 2>&1 | tee "$OUTPUT_DIR/empty-shell-build.log"
fi
if [ ! -x "$HOST_BIN" ]; then
  log "ERROR: host binary not found at $HOST_BIN"
  exit 1
fi
HASH_BEFORE=$(sha256sum "$HOST_BIN" | cut -d' ' -f1)
SIZE_BEFORE=$(stat -c%s "$HOST_BIN" 2>/dev/null || stat -f%z "$HOST_BIN")
log "Host hash BEFORE: $HASH_BEFORE ($SIZE_BEFORE bytes)"

# -- Stage 2: Install host in clean environment ------------------------------
INSTALL_BIN="$BRAINIAK_HOME/bin/brainiak"
mkdir -p "$BRAINIAK_HOME/bin"
cp "$HOST_BIN" "$INSTALL_BIN"
chmod +x "$INSTALL_BIN"
export PATH="$BRAINIAK_HOME/bin:$PATH"

# -- Stage 3: Install modules from registry (initial) -----------------------
if [ ! -f "$REGISTRY_PATH" ]; then
  log "ERROR: registry index not found at $REGISTRY_PATH"
  exit 1
fi
log "Installing modules from registry (initial)..."
"$INSTALL_BIN" modules install --registry "$REGISTRY_PATH" 2>&1 | tee "$OUTPUT_DIR/modules-install-initial.log"

MODULES_INITIAL=$("$INSTALL_BIN" modules list --json 2>/dev/null || echo "[]")

# -- Stage 4: Bump util-common version and rebuild registry ------------------
log "Bumping util-common version in plugins repo..."
UTIL_COMMON_TOML="$PLUGINS_REPO/util-common/Cargo.toml"
if [ ! -f "$UTIL_COMMON_TOML" ]; then
  log "ERROR: util-common Cargo.toml not found at $UTIL_COMMON_TOML"
  exit 1
fi

# Read current version and bump patch (tr -d '\r': the plugins repo may live on
# the Windows filesystem and its TOMLs may carry CRLF)
OLD_VER=$(grep '^version = ' "$UTIL_COMMON_TOML" | head -1 | sed 's/version = "\(.*\)"/\1/' | tr -d '\r')
IFS='.' read -r MAJOR MINOR PATCH <<< "$OLD_VER"
NEW_VER="$MAJOR.$MINOR.$((PATCH + 1))"
sed -i "s/^version = \"$OLD_VER\"/version = \"$NEW_VER\"/" "$UTIL_COMMON_TOML"
log "util-common version bumped: $OLD_VER -> $NEW_VER"

# Rebuild registry
log "Rebuilding registry with bumped util-common..."
bash "$PLUGINS_REPO/scripts/publish-registry.sh" "$REGISTRY_OUT" 2>&1 | tee "$OUTPUT_DIR/registry-rebuild.log"

# -- Stage 5: Update modules -------------------------------------------------
log "Updating modules from rebuilt registry..."
"$INSTALL_BIN" modules install --registry "$REGISTRY_PATH" 2>&1 | tee "$OUTPUT_DIR/modules-update.log"

MODULES_AFTER=$("$INSTALL_BIN" modules list --json 2>/dev/null || echo "[]")

# -- Stage 6: Verify host hash unchanged -------------------------------------
HASH_AFTER=$(sha256sum "$INSTALL_BIN" | cut -d' ' -f1)
SIZE_AFTER=$(stat -c%s "$INSTALL_BIN" 2>/dev/null || stat -f%z "$INSTALL_BIN")
log "Host hash AFTER: $HASH_AFTER ($SIZE_AFTER bytes)"

if [ "$HASH_BEFORE" = "$HASH_AFTER" ]; then
  PASSED=true
  log "PROOF PASSED: host hash identical before and after module upgrade"
else
  PASSED=false
  log "PROOF FAILED: host hash changed!"
  log "  Before: $HASH_BEFORE"
  log "  After:  $HASH_AFTER"
fi

# -- Stage 7: Write structured evidence --------------------------------------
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

# Restore the plugins repo now; the exit trap stays as the backstop for any
# failure or interrupt before this point.
restore_plugins_repo
log "Plugins repo back to its pre-run state (no commit)"

if [ "$PASSED" = "true" ]; then
  exit 0
fi
exit 1