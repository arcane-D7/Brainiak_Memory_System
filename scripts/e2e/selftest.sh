#!/usr/bin/env bash
# Selftest for scripts/e2e/run-standalone-e2e.sh.
#
# Uses a bash stub binary to prove, without the real product binary and
# without writing inside the repo, that the harness:
#   1. reports failed=0 and exits 0 when every step succeeds;
#   2. reports failed>0 and exits 1 when a command fails;
#   3. reports failed>0 and exits 1 when workspace isolation is violated;
#   4. refuses an output directory inside the repository.
#
# Exit 0 only if every case behaved as expected.

set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$HERE/../.." && pwd)"
HARNESS="$HERE/run-standalone-e2e.sh"

PY=""
if command -v python3 >/dev/null 2>&1; then
    PY=python3
elif command -v python >/dev/null 2>&1; then
    PY=python
else
    echo "selftest_error: python3/python required" >&2
    exit 2
fi

# Native Python cannot open MSYS /tmp paths; convert before handing over.
nat() {
    if command -v cygpath >/dev/null 2>&1; then
        cygpath -w -- "$1"
    else
        printf '%s\n' "$1"
    fi
}

if ! bash -n "$HARNESS"; then
    echo "selftest_error: syntax error in $HARNESS" >&2
    exit 2
fi
if ! bash -n "${BASH_SOURCE[0]}"; then
    echo "selftest_error: syntax error in selftest.sh" >&2
    exit 2
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/brainiak-e2e-selftest.XXXXXX")" || exit 2
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT

FAILURES=0
pass() { printf 'PASS  %s\n' "$1"; }
fail() { printf 'FAIL  %s\n' "$1"; FAILURES=$((FAILURES + 1)); }

check_eq() { # label got want
    if [ "$2" = "$3" ]; then pass "$1 ($2)"; else fail "$1: got '$2' want '$3'"; fi
}

# ---------------------------------------------------------------- stub ----
STUB_DIR="$WORK/bin"
mkdir -p "$STUB_DIR"
cat >"$STUB_DIR/stub-memory" <<'STUB'
#!/usr/bin/env bash
# Minimal stand-in for brainiak-memory. STUB_MODE selects behaviour.
set -uo pipefail
MODE="${STUB_MODE:-ok}"
sub=""
ws=""
want_ws=0
for arg in "$@"; do
    if [ "$want_ws" -eq 1 ]; then
        ws="$arg"
        want_ws=0
        continue
    fi
    case "$arg" in
        init|add-fact|add-episode|search|stats|dedup|retention) sub="$arg" ;;
        --workspace) want_ws=1 ;;
        --help|-h) sub="help" ;;
    esac
done

if [ "$MODE" = "fail" ] && [ "$sub" = "stats" ]; then
    echo "stub: stats unavailable" >&2
    exit 2
fi

# Exit 0 with no output: the harness must still fail closed.
if [ "$MODE" = "empty" ] && [ "$sub" = "dedup" ]; then
    exit 0
fi

case "$sub" in
    init)
        echo 'memory_initialized:C:\stub\memory.db'
        echo 'memory_token:mem_stub_token'
        ;;
    add-fact) echo 'fact_created:fact_stub' ;;
    add-episode) echo 'episode_created:ep_stub' ;;
    search)
        if [ "$ws" = "ws-alpha" ]; then
            printf '[\n  {\n    "title": "Morning standup",\n    "summary": "Daily sync at 9am"\n  }\n]\n'
        elif [ "$MODE" = "leak" ] && [ "$ws" = "ws-beta" ]; then
            printf '[\n  {\n    "title": "Morning standup",\n    "summary": "Daily sync at 9am"\n  }\n]\n'
        else
            printf '[]\n'
        fi
        ;;
    stats)
        if [ "$ws" = "ws-alpha" ]; then
            printf '{"schema_version": 1, "workspace": "ws-alpha", "events": 0, "episodes": 1, "facts": 1}\n'
        elif [ "$ws" = "ws-beta" ]; then
            printf '{"schema_version": 1, "workspace": "ws-beta", "events": 0, "episodes": 1, "facts": 1}\n'
        else
            printf '{"schema_version": 1, "workspace": null, "events": 0, "episodes": 0, "facts": 0}\n'
        fi
        ;;
    dedup)
        printf '{"workspace": "ws-alpha", "groups_found": 1, "facts_removed": 1, "semantic": false, "dry_run": false}\n'
        ;;
    retention)
        printf '{"workspace": "ws-alpha", "days": 1, "episodes_retired": 0, "dry_run": false}\n'
        ;;
    help)
        printf 'Usage: brainiak-memory [OPTIONS] <COMMAND>\n\nCommands:\n  init\n  add-fact\n  add-episode\n  search\n  stats\n  dedup\n  retention\n'
        ;;
    *)
        echo 'stub: unknown subcommand' >&2
        exit 2
        ;;
esac
STUB
chmod +x "$STUB_DIR/stub-memory"

json_field() { # file field
    "$PY" - "$1" "$2" <<'PY'
import json
import sys
with open(sys.argv[1], encoding="utf-8") as fh:
    doc = json.load(fh)
value = doc.get(sys.argv[2])
print(json.dumps(value) if isinstance(value, (dict, list, bool)) else value)
PY
}

run_case() { # name mode out_dir
    local name="$1" mode="$2" out="$3"
    STUB_MODE="$mode" BRAINIAK_BIN="$STUB_DIR/stub-memory" \
        bash "$HARNESS" "$out" >"$WORK/$name.log" 2>&1
    echo "$?"
}

# ------------------------------------------------------ case 1: success ----
OUT_OK="$WORK/out-ok"
RC="$(run_case ok ok "$OUT_OK")"
check_eq "success: exit code" "$RC" "0"
if [ -f "$OUT_OK/e2e-result.json" ]; then
    pass "success: result json written"
    check_eq "success: failed count" "$(json_field "$(nat "$OUT_OK/e2e-result.json")" failed)" "0"
    check_eq "success: token_present" "$(json_field "$(nat "$OUT_OK/e2e-result.json")" token_present)" "true"
    BAD_STEPS="$("$PY" - "$(nat "$OUT_OK/e2e-result.json")" <<'PY'
import json
import sys
with open(sys.argv[1], encoding="utf-8") as fh:
    doc = json.load(fh)
print(sum(1 for s in doc["steps"] if s["exit"] != 0))
PY
)"
    check_eq "success: all steps exit 0" "$BAD_STEPS" "0"
    MISSING_KEYS="$("$PY" - "$(nat "$OUT_OK/e2e-result.json")" <<'PY'
import json
import sys
required = [
    "timestamp", "init_output", "token_present", "fact_alpha", "episode_alpha",
    "fact_beta", "search_alpha", "search_beta", "stats_alpha", "stats_beta",
    "governance_cli_probe", "failed", "steps",
]
with open(sys.argv[1], encoding="utf-8") as fh:
    doc = json.load(fh)
print(",".join(k for k in required if k not in doc))
PY
)"
    check_eq "success: required fields present" "$MISSING_KEYS" ""
    case "$OUT_OK" in
        "$WORK"/*) pass "success: evidence outside repo" ;;
        *) fail "success: evidence written outside repo" ;;
    esac
else
    fail "success: result json written"
    sed -n '1,40p' "$WORK/ok.log" >&2
fi

# --------------------------------------------------- case 2: step fails ----
OUT_FAIL="$WORK/out-fail"
RC="$(run_case fail fail "$OUT_FAIL")"
check_eq "command failure: exit code" "$RC" "1"
if [ -f "$OUT_FAIL/e2e-result.json" ]; then
    FAILED="$(json_field "$(nat "$OUT_FAIL/e2e-result.json")" failed)"
    if [ "$FAILED" -gt 0 ] 2>/dev/null; then
        pass "command failure: failed > 0 ($FAILED)"
    else
        fail "command failure: failed > 0 (got $FAILED)"
    fi
    NONDATA_BAD="$("$PY" - "$(nat "$OUT_FAIL/e2e-result.json")" <<'PY'
import json
import sys
with open(sys.argv[1], encoding="utf-8") as fh:
    doc = json.load(fh)
print(sum(1 for s in doc["steps"] if s["exit"] != 0 and s["name"] == "stats_alpha"))
PY
)"
    check_eq "command failure: stats_alpha step non-zero" "$NONDATA_BAD" "1"
else
    fail "command failure: result json written"
fi

# ------------------------------------------------ case 3: isolation leak ----
OUT_LEAK="$WORK/out-leak"
RC="$(run_case leak leak "$OUT_LEAK")"
check_eq "isolation leak: exit code" "$RC" "1"
if [ -f "$OUT_LEAK/e2e-result.json" ]; then
    ASSERTS="$("$PY" - "$(nat "$OUT_LEAK/e2e-result.json")" <<'PY'
import json
import sys
with open(sys.argv[1], encoding="utf-8") as fh:
    doc = json.load(fh)
hits = [a["exit"] for a in doc["assertions"]
        if a["name"] == "isolation_search_beta_no_alpha_title"]
print(hits[0] if hits else "missing")
PY
)"
    check_eq "isolation leak: assertion fired" "$ASSERTS" "1"
    FAILED="$(json_field "$(nat "$OUT_LEAK/e2e-result.json")" failed)"
    if [ "$FAILED" -gt 0 ] 2>/dev/null; then
        pass "isolation leak: failed > 0 ($FAILED)"
    else
        fail "isolation leak: failed > 0 (got $FAILED)"
    fi
else
    fail "isolation leak: result json written"
fi

# ------------------------------------------- case 4: empty output fails ----
OUT_EMPTY="$WORK/out-empty"
RC="$(run_case empty empty "$OUT_EMPTY")"
check_eq "empty output: exit code" "$RC" "1"
if [ -f "$OUT_EMPTY/e2e-result.json" ]; then
    EMPTY_ASSERT="$("$PY" - "$(nat "$OUT_EMPTY/e2e-result.json")" <<'PY'
import json
import sys
with open(sys.argv[1], encoding="utf-8") as fh:
    doc = json.load(fh)
hits = [a["exit"] for a in doc["assertions"]
        if a["name"] == "nonempty_dedup_alpha"]
print(hits[0] if hits else "missing")
PY
)"
    check_eq "empty output: non-empty assertion fired" "$EMPTY_ASSERT" "1"
else
    fail "empty output: result json written"
fi

# ---------------------------------------------- case 5: repo output guard ----
REFUSED="$REPO_ROOT/scripts/e2e/.selftest-refused-$$"
STUB_MODE=ok BRAINIAK_BIN="$STUB_DIR/stub-memory" \
    bash "$HARNESS" "$REFUSED" >"$WORK/refused.log" 2>&1
RC=$?
check_eq "repo guard: exit code" "$RC" "2"
if [ -e "$REFUSED" ]; then
    fail "repo guard: output dir not created"
    rm -rf "$REFUSED"
else
    pass "repo guard: output dir not created"
fi

# ------------------------------------------------------------- summary ----
echo "---"
if [ "$FAILURES" -eq 0 ]; then
    echo "SELFTEST_PASS cases=5 failures=0"
    exit 0
fi
echo "SELFTEST_FAIL failures=$FAILURES"
exit 1