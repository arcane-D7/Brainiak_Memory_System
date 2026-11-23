#!/usr/bin/env bash
set -euo pipefail

# S106-005 - Extended empty-shell proof: host hash frozen AND tool execution
# through an updated module verified from a structured payload.
#
# Usage: bash scripts/empty-shell-proof-ext.sh [output-dir]
#
# Fail-closed contract:
#   module_execution_verified is true only when the probe exits 0, its output is
#   a JSON document, that document names the module through an explicit
#   provenance field (module / module_name / wasm_module, or source / origin /
#   executed_by / execution with a wasm or module value) and it carries no error
#   marker. An error line, usage text, unparseable or empty output, or any
#   non-zero exit sets it to false. A CLI usage error listing subcommands can
#   therefore never be read as proof of module execution.
#
# Test hooks (used by scripts/proof-harness-selftest.sh):
#   BRAINIAK_PROOF_SKIP_BASE=1  reuse the base evidence already on disk
#   BRAINIAK_PROOF_HOME         install root (default: $HOME/.brainiak)
#   BRAINIAK_PROOF_HOST_BIN     binary to probe (default: <home>/bin/brainiak)
#
# Exit codes: 0 extended proof passed, 1 extended proof failed.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUTPUT_DIR="${1:-$REPO_ROOT/clean-install-output}"
BASE_EVIDENCE="$OUTPUT_DIR/empty-shell-proof.json"
EXT_EVIDENCE="$OUTPUT_DIR/empty-shell-proof-ext.json"
BRAINIAK_HOME="${BRAINIAK_PROOF_HOME:-$HOME/.brainiak}"
BRAINIAK_BIN="${BRAINIAK_PROOF_HOST_BIN:-$BRAINIAK_HOME/bin/brainiak}"

# Real supported path: `brainiak memory search` dispatches the
# search_workspace_memory tool through the installed core-search WASM module.
PROBE_MODULE="core-search"
PROBE_TOOL="search_workspace_memory"
PROBE_ARGV=("$BRAINIAK_BIN" memory search --workspace default --query brainiak-ext-proof --limit 1 --json)

log() { echo "[empty-shell-proof-ext] $*"; }

# Native python (Windows build under git-bash/MSYS) cannot open MSYS-style
# paths, so every path handed to python is converted first. cygpath is absent on
# Linux/WSL, where paths are already native.
to_native() {
  if command -v cygpath >/dev/null 2>&1; then
    cygpath -w -- "$1" 2>/dev/null || printf '%s\n' "$1"
  else
    printf '%s\n' "$1"
  fi
}

mkdir -p "$OUTPUT_DIR"

PY_BIN=""
for cand in python3 python; do
  if command -v "$cand" >/dev/null 2>&1; then
    if "$cand" -c 'import json' >/dev/null 2>&1; then PY_BIN="$cand"; break; fi
  fi
done

TMP_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/brainiak-ext-proof.XXXXXX")"
OUT_FILE="$TMP_ROOT/probe-output.txt"
: > "$OUT_FILE"

cleanup_tmp() {
  rm -rf "$TMP_ROOT" 2>/dev/null || true
}
trap cleanup_tmp EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

BASE_OK=false

# Evidence is always written, on every path, so a failed run cannot leave a
# stale "passed" artifact behind.
write_failed_evidence() {
  local reason="$1"
  if [ -n "$PY_BIN" ]; then
    EXT_EVIDENCE_FILE="$(to_native "$EXT_EVIDENCE")" \
    EXT_TIMESTAMP="$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
    EXT_BASE_OK="$BASE_OK" \
    EXT_REASON="$reason" \
    EXT_BIN="$BRAINIAK_BIN" \
    "$PY_BIN" - <<'PY'
import json, os
evidence = {
    "timestamp": os.environ["EXT_TIMESTAMP"],
    "extended_proof_passed": False,
    "base_proof_passed": os.environ.get("EXT_BASE_OK") == "true",
    "module_execution_verified": False,
    "verification_reason": os.environ.get("EXT_REASON", ""),
    "host_binary": os.environ.get("EXT_BIN", ""),
}
with open(os.environ["EXT_EVIDENCE_FILE"], "w", encoding="utf-8") as fh:
    json.dump(evidence, fh, indent=2)
    fh.write("\n")
PY
  else
    cat > "$EXT_EVIDENCE" <<EOF
{
  "timestamp": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "extended_proof_passed": false,
  "base_proof_passed": false,
  "module_execution_verified": false,
  "verification_reason": "unavailable",
  "host_binary": "$BRAINIAK_BIN"
}
EOF
  fi
  log "Extended evidence written to $EXT_EVIDENCE"
}

# -- Step 1: base proof ------------------------------------------------------
BASE_RC=0
if [ "${BRAINIAK_PROOF_SKIP_BASE:-0}" = "1" ]; then
  log "BRAINIAK_PROOF_SKIP_BASE=1: reusing base evidence on disk"
else
  log "Running base empty-shell proof..."
  bash "$REPO_ROOT/scripts/empty-shell-proof.sh" "$OUTPUT_DIR" || BASE_RC=$?
fi

if [ ! -f "$BASE_EVIDENCE" ]; then
  log "ERROR: base evidence not found at $BASE_EVIDENCE"
  BASE_OK=false
  write_failed_evidence "base evidence missing at $BASE_EVIDENCE (base exit code $BASE_RC)"
  exit 1
fi

if [ -n "$PY_BIN" ]; then
  BASE_VALUE=$("$PY_BIN" -c 'import json,sys;print(str(json.load(open(sys.argv[1])).get("proof_passed","false")).lower())' "$(to_native "$BASE_EVIDENCE")" 2>/dev/null || echo "unreadable")
else
  BASE_VALUE="unreadable"
  if grep -q '"proof_passed": *true' "$BASE_EVIDENCE"; then BASE_VALUE=true; fi
fi
if [ "$BASE_VALUE" = "true" ]; then
  BASE_OK=true
fi

if [ "$BASE_OK" != "true" ]; then
  log "Base proof did not pass (value: $BASE_VALUE); writing extended evidence as failed."
  write_failed_evidence "base empty-shell proof did not pass (exit code $BASE_RC)"
  exit 1
fi

# -- Step 2: structured module execution probe ------------------------------
if [ ! -x "$BRAINIAK_BIN" ]; then
  log "ERROR: host binary not executable at $BRAINIAK_BIN"
  write_failed_evidence "host binary missing or not executable: $BRAINIAK_BIN"
  exit 1
fi

if [ -z "$PY_BIN" ]; then
  log "ERROR: no python3/python interpreter; cannot verify a structured payload"
  write_failed_evidence "no python3/python interpreter available for structured verification"
  exit 1
fi

export BRAINIAK_MEMORY_DB="$TMP_ROOT/memory.db"

CMD_STR=""
for arg in "${PROBE_ARGV[@]}"; do
  CMD_STR="$CMD_STR$(printf '%q' "$arg") "
done
ARGV_LINES="$(printf '%s\n' "${PROBE_ARGV[@]}")"

log "Probing module execution: $CMD_STR"
PROBE_RC=0
"${PROBE_ARGV[@]}" >"$OUT_FILE" 2>&1 || PROBE_RC=$?
log "Probe exit code: $PROBE_RC"

export EXT_OUTPUT_FILE="$(to_native "$OUT_FILE")"
export EXT_MODULE="$PROBE_MODULE"
export EXT_TOOL="$PROBE_TOOL"

VERDICT=""
if ! VERDICT=$("$PY_BIN" - <<'PY'
import json, os, re, sys

out_path = os.environ.get("EXT_OUTPUT_FILE", "")
module = os.environ.get("EXT_MODULE", "")
tool = os.environ.get("EXT_TOOL", "")

try:
    with open(out_path, "r", encoding="utf-8", errors="replace") as fh:
        raw = fh.read()
except OSError:
    raw = ""


def verdict(ok, why, field=None, observed=None, doc=None, payload=None):
    print("true" if ok else "false")
    print(why.replace("\n", " ")[:400])
    print(field or "")
    print(observed or "")
    if doc is None:
        doc = {}
    if payload is None:
        payload = {}
    print(json.dumps({"doc": doc, "payload": payload}))
    raise SystemExit(0)


if not raw.strip():
    verdict(False, "probe produced no output")

for line in raw.strip().splitlines():
    low = line.strip().lower()
    if re.match(r"^(error|usage|panic|fatal|thread ')", low) or "requires a subcommand" in low:
        verdict(False, "error or usage text in probe output: " + line.strip()[:160])

try:
    doc = json.loads(raw)
except Exception as exc:
    verdict(False, "probe output is not a JSON document: " + type(exc).__name__)

if not isinstance(doc, dict):
    verdict(False, "probe output JSON is not an object")

for key in ("ok", "success"):
    if key in doc and doc[key] is False:
        verdict(False, "payload reports " + key + "=false")
if doc.get("error"):
    verdict(False, "payload carries an error field")

payload = doc.get("output") if isinstance(doc.get("output"), dict) else {}
candidates = [doc, payload]

field = None
observed = None
for obj in candidates:
    for key in ("module", "module_name", "wasm_module"):
        val = obj.get(key)
        if isinstance(val, str) and val.strip():
            field, observed = key, val.strip()
            break
    if field:
        break
    for key in ("source", "origin", "executed_by", "execution", "execution_mode"):
        val = obj.get(key)
        if isinstance(val, str) and val.strip().lower() in ("wasm", "module", "plugin", "wasm_module"):
            field, observed = key, val.strip()
            break
    if field:
        break

if not field:
    verdict(False, "payload does not name the module (no provenance field)", doc=doc, payload=payload)

if module and observed != module:
    verdict(False, "payload names a different module: " + observed, doc=doc, payload=payload)

for obj in candidates:
    for key in ("tool", "tool_name"):
        val = obj.get(key)
        if isinstance(val, str) and tool and val.strip() != tool:
            verdict(False, "payload names a different tool: " + val.strip(), doc=doc, payload=payload)

verdict(True, "payload names the module via field '%s' = '%s'" % (field, observed), field, observed, doc, payload)
PY
); then
  VERDICT=""
fi

VERIFIED=$(printf '%s\n' "$VERDICT" | sed -n '1p')
REASON=$(printf '%s\n' "$VERDICT" | sed -n '2p')
PROV_FIELD=$(printf '%s\n' "$VERDICT" | sed -n '3p')
OBSERVED=$(printf '%s\n' "$VERDICT" | sed -n '4p')
PAYLOAD_JSON=$(printf '%s\n' "$VERDICT" | sed -n '5,$p')

if [ "$VERIFIED" = "true" ] && [ "$PROBE_RC" -ne 0 ]; then
  VERIFIED=false
  REASON="probe exited with code $PROBE_RC; execution is not proven"
fi
if [ "$VERIFIED" != "true" ]; then
  VERIFIED=false
  if [ -z "$REASON" ]; then REASON="verification returned no reason"; fi
fi

if [ "$VERIFIED" = "true" ]; then
  EXT_PASSED=true
  log "EXTENDED PROOF PASSED: $REASON"
else
  EXT_PASSED=false
  log "EXTENDED PROOF FAILED: $REASON"
  log "Probe output (first 5 lines):"
  head -5 "$OUT_FILE" | while IFS= read -r line; do log "  $line"; done
fi

# -- Step 3: extended evidence ----------------------------------------------
EXT_EVIDENCE_FILE="$(to_native "$EXT_EVIDENCE")" \
EXT_TIMESTAMP="$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
EXT_BASE_OK="$BASE_OK" \
EXT_VERIFIED="$VERIFIED" \
EXT_REASON="$REASON" \
EXT_FIELD="$PROV_FIELD" \
EXT_OBSERVED="$OBSERVED" \
EXT_PAYLOAD="$PAYLOAD_JSON" \
EXT_BIN="$BRAINIAK_BIN" \
EXT_MODULE="$PROBE_MODULE" \
EXT_TOOL="$PROBE_TOOL" \
EXT_CMD="$CMD_STR" \
EXT_ARGV="$ARGV_LINES" \
EXT_RC="$PROBE_RC" \
EXT_OUTPUT_FILE="$(to_native "$OUT_FILE")" \
EXT_VERIFIER="$PY_BIN" \
"$PY_BIN" - <<'PY'
import hashlib, json, os

out_path = os.environ.get("EXT_OUTPUT_FILE", "")
try:
    with open(out_path, "r", encoding="utf-8", errors="replace") as fh:
        raw = fh.read()
except OSError:
    raw = ""

base_ok = os.environ.get("EXT_BASE_OK") == "true"
verified = os.environ.get("EXT_VERIFIED") == "true"

try:
    payload = json.loads(os.environ.get("EXT_PAYLOAD") or "{}")
except Exception:
    payload = {}

limit = 20000
shown = raw if len(raw) <= limit else raw[:limit]
argv = [line for line in os.environ.get("EXT_ARGV", "").splitlines() if line != ""]

evidence = {
    "timestamp": os.environ.get("EXT_TIMESTAMP"),
    "extended_proof_passed": verified and base_ok,
    "base_proof_passed": base_ok,
    "module_execution_verified": verified,
    "verification_reason": os.environ.get("EXT_REASON", ""),
    "provenance_field": os.environ.get("EXT_FIELD", ""),
    "observed_module": os.environ.get("EXT_OBSERVED", ""),
    "module_probe": {
        "module": os.environ.get("EXT_MODULE", ""),
        "tool": os.environ.get("EXT_TOOL", ""),
        "binary": os.environ.get("EXT_BIN", ""),
        "argv": argv,
        "command": os.environ.get("EXT_CMD", "").strip(),
        "exit_code": int(os.environ.get("EXT_RC", "0") or "0"),
        "output_bytes": len(raw),
        "output_sha256": hashlib.sha256(raw.encode("utf-8", "replace")).hexdigest(),
        "output_truncated": len(raw) > limit,
        "output": shown,
    },
    "payload_document": payload.get("doc", {}),
    "verifier": os.environ.get("EXT_VERIFIER", ""),
    "host_binary": os.environ.get("EXT_BIN", ""),
}

with open(os.environ["EXT_EVIDENCE_FILE"], "w", encoding="utf-8") as fh:
    json.dump(evidence, fh, indent=2)
    fh.write("\n")
PY

log "Extended evidence written to $EXT_EVIDENCE"

if [ "$EXT_PASSED" = "true" ]; then
  exit 0
fi
exit 1