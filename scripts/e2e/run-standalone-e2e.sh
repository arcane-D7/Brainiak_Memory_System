#!/usr/bin/env bash
# Standalone Brainiak memory E2E harness.
#
# Exercises the real `brainiak-memory` CLI surface (init/token, facts,
# episodes, search, dedup, retention, stats) across two workspaces and
# proves workspace isolation. Writes a machine-checkable JSON result.
#
# Usage:
#   BRAINIAK_BIN=/path/to/brainiak-memory scripts/e2e/run-standalone-e2e.sh [OUT_DIR]
#
# Defaults:
#   BRAINIAK_BIN = <repo>/target/debug/brainiak-memory
#   OUT_DIR      = mktemp -d under TMPDIR (never the repo)
#
# Exit codes:
#   0 = every step exited 0, every output was non-empty, every assertion passed
#   1 = at least one step/assertion failed (see "failed" in e2e-result.json)
#   2 = harness configuration error (missing binary, bad output dir, no python)
#
# Fail closed: a non-zero command, empty output or failed assertion always
# produces failed > 0 and exit 1.

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

usage() {
    cat <<'USAGE'
Usage: run-standalone-e2e.sh [OUT_DIR]

Environment:
  BRAINIAK_BIN   path to the standalone brainiak-memory binary
                 (default: <repo>/target/debug/brainiak-memory)

OUT_DIR defaults to a fresh mktemp -d directory outside the repo.
The result JSON is written to <OUT_DIR>/e2e-result.json.
USAGE
}

case "${1:-}" in
    -h|--help) usage; exit 0 ;;
esac
if [ "$#" -gt 1 ]; then
    usage >&2
    exit 2
fi

# ---------------------------------------------------------------- paths ----
# Normalise a path to the MSYS form used by bash, so prefix comparisons
# against the repo root work for both /c/... and C:/... inputs.
abs_path() {
    local p="$1"
    case "$p" in
        /*|[A-Za-z]:[\\/]*) : ;;
        *) p="$PWD/$p" ;;
    esac
    if command -v cygpath >/dev/null 2>&1; then
        p="$(cygpath -u -- "$p" 2>/dev/null || printf '%s' "$p")"
    fi
    realpath -m -- "$p" 2>/dev/null || printf '%s\n' "$p"
}

# Convert a bash path to a native Windows path when handing it to the
# binary; the binary is a native executable and cannot read /c/... paths.
native_path() {
    if command -v cygpath >/dev/null 2>&1; then
        cygpath -w -- "$1"
    else
        printf '%s\n' "$1"
    fi
}

REPO_ROOT_ABS="$(abs_path "$REPO_ROOT")"

OUT_ARG="${1:-}"
if [ -z "$OUT_ARG" ]; then
    OUT_ARG="$(mktemp -d "${TMPDIR:-/tmp}/brainiak-e2e.XXXXXX")" || {
        echo "harness_error: cannot create temp output dir" >&2
        exit 2
    }
fi
OUT_ABS="$(abs_path "$OUT_ARG")"
REPO_LOWER="$(printf '%s' "$REPO_ROOT_ABS" | tr '[:upper:]' '[:lower:]')"
OUT_LOWER="$(printf '%s' "$OUT_ABS" | tr '[:upper:]' '[:lower:]')"

# Never write evidence inside the repository: a run must not dirty the tree.
case "$OUT_LOWER" in
    "$REPO_LOWER"|"$REPO_LOWER"/*)
        echo "harness_error: refusing output dir inside repo: $OUT_ABS" >&2
        exit 2
        ;;
esac

mkdir -p "$OUT_ABS" || { echo "harness_error: cannot create $OUT_ABS" >&2; exit 2; }
OUT="$(cd "$OUT_ABS" && pwd)"
# Native Python is a Windows build: hand it a Windows path, not /c/...
OUT_NATIVE="$(native_path "$OUT")"

BIN="${BRAINIAK_BIN:-$REPO_ROOT/target/debug/brainiak-memory}"
case "$BIN" in
    /*|[A-Za-z]:[\\/]*) : ;;
    *) BIN="$REPO_ROOT/$BIN" ;;
esac
if [ ! -e "$BIN" ]; then
    echo "harness_error: binary not found: $BIN" >&2
    exit 2
fi
if [ ! -x "$BIN" ]; then
    echo "harness_error: binary not executable: $BIN" >&2
    exit 2
fi

PY=""
if command -v python3 >/dev/null 2>&1; then
    PY=python3
elif command -v python >/dev/null 2>&1; then
    PY=python
else
    echo "harness_error: python3/python required to build the result JSON" >&2
    exit 2
fi

# Deterministic, offline run: no embedding provider, no inherited token.
unset BRAINIAK_EMBEDDING_BASE_URL BRAINIAK_EMBEDDING_MODEL \
      BRAINIAK_EMBEDDING_API_KEY_ENV BRAINIAK_EMBEDDING_DIMENSION \
      BRAINIAK_EMBEDDING_API_KEY BRAINIAK_MEMORY_TOKEN BRAiNIAK_MEMORY_TOKEN 2>/dev/null || true

RAW="$OUT/raw"
rm -rf "$RAW"
mkdir -p "$RAW"
STEPS_TSV="$OUT/steps.tsv"
ASSERTS_TSV="$OUT/asserts.tsv"
: >"$STEPS_TSV"
: >"$ASSERTS_TSV"

DB_MSYS="$OUT/memory.db"
DB_NATIVE="$(native_path "$DB_MSYS")"
export BRAINIAK_MEMORY_DB="$DB_NATIVE"

# ------------------------------------------------------------- helpers ----
declare -a STEP_NAMES=()

record_assert() { # name code detail
    printf '%s\t%s\t%s\n' "$1" "$2" "${3:-}" >>"$ASSERTS_TSV"
}

run_step() { # name cmd...
    local name="$1"
    shift
    local out="$RAW/$name.out"
    local code=0
    "$@" >"$out" 2>&1 || code=$?
    printf '%s\t%s\n' "$name" "$code" >>"$STEPS_TSV"
    STEP_NAMES+=("$name")
    if [ -s "$out" ]; then
        record_assert "nonempty_$name" 0 ""
    else
        record_assert "nonempty_$name" 1 "empty output"
    fi
}

assert_contains() { # name needle file
    if grep -qF -- "$2" "$3" 2>/dev/null; then
        record_assert "$1" 0 ""
    else
        record_assert "$1" 1 "missing: $2"
    fi
}

assert_not_contains() { # name needle file
    if grep -qF -- "$2" "$3" 2>/dev/null; then
        record_assert "$1" 1 "unexpected: $2"
    else
        record_assert "$1" 0 ""
    fi
}

# ---------------------------------------------------------------- flow ----
run_step init "$BIN" --db "$DB_NATIVE" init

TOKEN="$(sed -n 's/^memory_token://p' "$RAW/init.out" | head -n 1)"
if [ -n "$TOKEN" ]; then
    record_assert init_token_present 0 ""
else
    record_assert init_token_present 1 "no memory_token: line in init output"
fi
assert_contains init_initialized "memory_initialized:" "$RAW/init.out"

api() { # subcommand args... (global flags inserted)
    "$BIN" --db "$DB_NATIVE" --token "$TOKEN" "$@"
}

# Workspace alpha: one fact, one duplicate of it (for dedup), one episode.
run_step fact_alpha api add-fact --workspace ws-alpha \
    --fact "Alpha prefers morning meetings" --themes work,schedule \
    --category preference
run_step episode_alpha api add-episode --workspace ws-alpha \
    --title "Morning standup" --summary "Daily sync at 9am" --themes work,meeting
run_step fact_alpha_dup api add-fact --workspace ws-alpha \
    --fact "Alpha prefers morning meetings" --themes work,schedule \
    --category preference

# Governance: dedup (exact-text fallback, local_only) must collapse the dup.
run_step dedup_alpha api dedup --workspace ws-alpha

# Retention: nothing is older than a day, so it must be a no-op.
run_step retention_alpha api retention --workspace ws-alpha --days 1

# Workspace beta: distinct content, must stay isolated from alpha.
run_step fact_beta api add-fact --workspace ws-beta \
    --fact "Beta prefers evening reviews" --themes work,schedule \
    --category preference
run_step episode_beta api add-episode --workspace ws-beta \
    --title "Evening review" --summary "Quarterly outlook at 6pm" --themes work,review

run_step search_alpha api search --workspace ws-alpha --query "morning meeting" --limit 5
run_step search_beta api search --workspace ws-beta --query "morning meeting" --limit 5

run_step stats_alpha api stats --workspace ws-alpha
run_step stats_beta api stats --workspace ws-beta

# Governance surface probe: what the CLI advertises.
run_step governance_cli_probe "$BIN" --help

# ------------------------------------------------- content assertions ----
assert_contains fact_alpha_created "fact_created:" "$RAW/fact_alpha.out"
assert_contains episode_alpha_created "episode_created:" "$RAW/episode_alpha.out"
assert_contains fact_alpha_dup_created "fact_created:" "$RAW/fact_alpha_dup.out"
assert_contains fact_beta_created "fact_created:" "$RAW/fact_beta.out"
assert_contains episode_beta_created "episode_created:" "$RAW/episode_beta.out"

assert_contains search_alpha_hit "Morning standup" "$RAW/search_alpha.out"
assert_not_contains isolation_search_beta_no_alpha_title "Morning standup" "$RAW/search_beta.out"
assert_not_contains isolation_search_beta_no_alpha_summary "Daily sync at 9am" "$RAW/search_beta.out"
assert_not_contains isolation_search_beta_no_alpha_fact "Alpha prefers morning meetings" "$RAW/search_beta.out"

assert_contains stats_alpha_workspace "ws-alpha" "$RAW/stats_alpha.out"
assert_contains stats_beta_workspace "ws-beta" "$RAW/stats_beta.out"
assert_not_contains isolation_stats_alpha_no_beta "ws-beta" "$RAW/stats_alpha.out"
assert_not_contains isolation_stats_beta_no_alpha "ws-alpha" "$RAW/stats_beta.out"

assert_contains governance_help_usage "Usage" "$RAW/governance_cli_probe.out"

# ------------------------------------------------------ result JSON ----
if ! "$PY" - "$OUT_NATIVE" <<'PY'
import datetime
import json
import os
import re
import sys

out = sys.argv[1]
raw_dir = os.path.join(out, "raw")


def read(name):
    path = os.path.join(raw_dir, name + ".out")
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as fh:
            return fh.read()
    except OSError:
        return ""


def read_tsv(path):
    rows = []
    if not os.path.exists(path):
        return rows
    with open(path, "r", encoding="utf-8", errors="replace") as fh:
        for line in fh:
            line = line.rstrip("\n")
            if not line:
                continue
            parts = line.split("\t")
            try:
                code = int(parts[1])
            except (IndexError, ValueError):
                code = 1
            rows.append({
                "name": parts[0],
                "exit": code,
                "detail": parts[2] if len(parts) > 2 else "",
            })
    return rows


steps = read_tsv(os.path.join(out, "steps.tsv"))
asserts = read_tsv(os.path.join(out, "asserts.tsv"))


def check(name, ok, detail=""):
    asserts.append({"name": name, "exit": 0 if ok else 1, "detail": detail})


def parse(name):
    text = read(name)
    try:
        return json.loads(text), True, text
    except Exception as exc:  # noqa: BLE001 - report any parse failure
        check(name + "_json", False, "parse error: %s" % exc)
        return None, False, text


parsed = {}


def parse_once(name):
    if name not in parsed:
        parsed[name] = parse(name)
    return parsed[name]


# Search outputs must be JSON arrays and must parse.
search_alpha, ok_alpha_search, raw_search_alpha = parse_once("search_alpha")
if ok_alpha_search:
    check("search_alpha_is_list", isinstance(search_alpha, list),
          "type=%s" % type(search_alpha).__name__)
search_beta, ok_beta_search, raw_search_beta = parse_once("search_beta")
if ok_beta_search:
    check("search_beta_is_list", isinstance(search_beta, list),
          "type=%s" % type(search_beta).__name__)
    check("isolation_search_beta_empty_or_foreign_safe",
          not any(isinstance(item, dict) and
                  "Morning standup" in json.dumps(item, ensure_ascii=False)
                  for item in search_beta),
          "beta search returned alpha content")


def check_stats(name, workspace, facts):
    data, ok, _ = parse_once(name)
    if not ok:
        return
    check(name + "_is_object", isinstance(data, dict), "type=%s" % type(data).__name__)
    if not isinstance(data, dict):
        return
    check(name + "_workspace", data.get("workspace") == workspace,
          "got %r" % (data.get("workspace"),))
    check(name + "_episodes", data.get("episodes") == 1,
          "got %r" % (data.get("episodes"),))
    if facts is not None:
        check(name + "_facts", data.get("facts") == facts,
              "got %r" % (data.get("facts"),))


# After dedup alpha keeps exactly one fact; beta was never touched.
check_stats("stats_alpha", "ws-alpha", 1)
check_stats("stats_beta", "ws-beta", 1)

dedup, ok_dedup, _ = parse_once("dedup_alpha")
if ok_dedup and isinstance(dedup, dict):
    check("dedup_workspace", dedup.get("workspace") == "ws-alpha",
          "got %r" % (dedup.get("workspace"),))
    check("dedup_found_group", isinstance(dedup.get("groups_found"), int)
          and dedup.get("groups_found") >= 1,
          "got %r" % (dedup.get("groups_found"),))
    check("dedup_removed_duplicate", isinstance(dedup.get("facts_removed"), int)
          and dedup.get("facts_removed") >= 1,
          "got %r" % (dedup.get("facts_removed"),))
    check("dedup_local_only", dedup.get("semantic") is False,
          "got %r" % (dedup.get("semantic"),))

retention, ok_retention, _ = parse_once("retention_alpha")
if ok_retention and isinstance(retention, dict):
    check("retention_workspace", retention.get("workspace") == "ws-alpha",
          "got %r" % (retention.get("workspace"),))
    check("retention_no_fresh_episodes_retired",
          retention.get("episodes_retired") == 0,
          "got %r" % (retention.get("episodes_retired"),))

init_output = read("init")
token_match = re.search(r"^memory_token:(.+)$", init_output, re.MULTILINE)
token_present = bool(token_match and token_match.group(1).strip())

failed = sum(1 for s in steps if s["exit"] != 0)
failed += sum(1 for a in asserts if a["exit"] != 0)

doc = {
    "timestamp": datetime.datetime.now(datetime.timezone.utc)
    .strftime("%Y-%m-%dT%H:%M:%SZ"),
    "init_output": init_output,
    "token_present": token_present,
    "fact_alpha": read("fact_alpha"),
    "episode_alpha": read("episode_alpha"),
    "fact_beta": read("fact_beta"),
    "search_alpha": {"parsed": search_alpha, "raw": raw_search_alpha},
    "search_beta": {"parsed": search_beta, "raw": raw_search_beta},
    "stats_alpha": {
        "parsed": parsed.get("stats_alpha", (None, False, ""))[0],
        "raw": read("stats_alpha"),
    },
    "stats_beta": {
        "parsed": parsed.get("stats_beta", (None, False, ""))[0],
        "raw": read("stats_beta"),
    },
    "governance_cli_probe": read("governance_cli_probe"),
    "failed": failed,
    "steps": steps,
    "assertions": asserts,
}

target = os.path.join(out, "e2e-result.json")
tmp = target + ".tmp"
with open(tmp, "w", encoding="utf-8") as fh:
    json.dump(doc, fh, indent=2, ensure_ascii=False)
    fh.write("\n")
os.replace(tmp, target)
with open(os.path.join(out, ".failed"), "w", encoding="utf-8") as fh:
    fh.write(str(failed))
print("E2E_JSON:%s steps:%d assertions:%d failed:%d"
      % (target, len(steps), len(asserts), failed))
PY
then
    echo "harness_error: failed to build result JSON" >&2
    exit 2
fi

FAILED="$(cat "$OUT/.failed" 2>/dev/null || echo 1)"
echo "E2E_RESULT:$OUT/e2e-result.json steps:${#STEP_NAMES[@]} failed:$FAILED"

if [ "$FAILED" -ne 0 ]; then
    exit 1
fi
exit 0