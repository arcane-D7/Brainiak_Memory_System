#!/usr/bin/env bash
set -uo pipefail

# proof-harness-selftest.sh - executable test for the two empty-shell proofs.
#
# Usage: bash scripts/proof-harness-selftest.sh [--keep]
# Exit:  0 all cases passed, 1 at least one case failed, 2 harness precondition.
#
# Cases:
#   a    stub host prints the CLI "requires a subcommand" error -> the ext proof
#        must record module_execution_verified=false (the historical false positive)
#   b    stub host prints a JSON payload naming the module -> verified=true
#   s1   stub host exits 0 but prints the usage error -> false
#   s2   stub host exits 0 with module-less JSON -> false
#   c1   fake publish step mutates Cargo.toml + Cargo.lock then fails -> the base
#        script's trap restores every fixture file byte-identically
#   c2   same, but the publish step sends SIGTERM to the base script (interrupt)
#   d    plugins repo path that does not exist -> base exits 1 before any write
#
# Every fixture lives in a fresh mktemp directory; the real plugins repo is never
# read or written. A base-script run is refused unless its plugins path is inside
# the fixture root, and the harness verifies that a brainiak binary found on PATH
# survives untouched.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BASE_SCRIPT="$REPO_ROOT/scripts/empty-shell-proof.sh"
EXT_SCRIPT="$REPO_ROOT/scripts/empty-shell-proof-ext.sh"
KEEP=0
if [ "${1:-}" = "--keep" ]; then KEEP=1; fi

PASS=0
FAIL=0

say() { printf '%s\n' "$*"; }
ok() { PASS=$((PASS + 1)); say "PASS  $*"; }
bad() { FAIL=$((FAIL + 1)); say "FAIL  $*"; }
fatal() { say "FATAL $*"; trap - EXIT; exit 2; }

PY=""
for cand in python3 python; do
  if command -v "$cand" >/dev/null 2>&1 && "$cand" -c 'import json' >/dev/null 2>&1; then
    PY="$cand"
    break
  fi
done
if [ -z "$PY" ]; then fatal "needs python3 or python for JSON assertions"; fi
if ! command -v git >/dev/null 2>&1; then fatal "needs git for the versioned fixture"; fi
for script in "$BASE_SCRIPT" "$EXT_SCRIPT"; do
  if [ ! -f "$script" ]; then fatal "missing $script"; fi
done

PATH_BRAINIAK="$(command -v brainiak 2>/dev/null || true)"
PATH_BRAINIAK_HASH=""
if [ -n "$PATH_BRAINIAK" ] && [ -f "$PATH_BRAINIAK" ]; then
  PATH_BRAINIAK_HASH="$(sha256sum "$PATH_BRAINIAK" | cut -d' ' -f1)"
fi

WORK_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/brainiak-proof-selftest.XXXXXX")" || fatal "mktemp failed"
WORK_ABS="$(cd "$WORK_ROOT" && pwd)"
REPO_ABS="$(cd "$REPO_ROOT" && pwd)"
case "$WORK_ABS/" in
  "$REPO_ABS"/*) fatal "fixture root $WORK_ABS is inside the repo $REPO_ABS" ;;
esac

cleanup() {
  if [ "$KEEP" = "1" ]; then
    say "Fixtures kept at $WORK_ABS"
  else
    rm -rf "$WORK_ABS" 2>/dev/null || true
  fi
}
trap cleanup EXIT

# Native python cannot open MSYS-style paths.
to_native() {
  if command -v cygpath >/dev/null 2>&1; then
    cygpath -w -- "$1" 2>/dev/null || printf '%s\n' "$1"
  else
    printf '%s\n' "$1"
  fi
}

jget() { # jget <json file> <dotted path>
  "$PY" - "$(to_native "$1")" "$2" <<'PY'
import json, sys
with open(sys.argv[1], "r", encoding="utf-8") as fh:
    cur = json.load(fh)
for part in sys.argv[2].split("."):
    if isinstance(cur, dict) and part in cur:
        cur = cur[part]
    else:
        cur = None
        break
if isinstance(cur, bool):
    print("true" if cur else "false")
elif cur is None:
    print("")
else:
    print(cur)
PY
}

tree_hash() { # tree_hash <dir> : sha256 of every fixture file, path labelled
  ( cd "$1" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum ) 2>/dev/null
}

# -- ext proof runner ---------------------------------------------------------
run_ext_case() { # run_ext_case <name> <dir> ; expects <dir>/out base evidence + <dir>/brainiak
  local name="$1" d="$2"
  mkdir -p "$d/out"
  printf '{"proof_passed": true}\n' > "$d/out/empty-shell-proof.json"
  local rc=0
  BRAINIAK_PROOF_SKIP_BASE=1 \
  BRAINIAK_PROOF_HOME="$d/home" \
  BRAINIAK_PROOF_HOST_BIN="$d/brainiak" \
    bash "$EXT_SCRIPT" "$d/out" > "$d/ext.log" 2>&1 || rc=$?
  printf '%s' "$rc" > "$d/rc"
  say "  (case $name: ext exit $rc)"
}

expect_verified() { # expect_verified <name> <dir> <true|false>
  local name="$1" d="$2" want="$3"
  local ev="$d/out/empty-shell-proof-ext.json"
  local rc
  rc="$(cat "$d/rc" 2>/dev/null || echo missing)"
  if [ ! -f "$ev" ]; then
    bad "$name: evidence file missing"
    return
  fi
  local got
  got="$(jget "$ev" module_execution_verified)"
  if [ "$got" = "$want" ]; then
    ok "$name: module_execution_verified=$want (ext exit $rc)"
  else
    bad "$name: module_execution_verified=$got, expected $want (ext exit $rc)"
  fi
  if [ "$want" = "false" ]; then
    if [ "$rc" != "0" ]; then ok "$name: ext exits non-zero"
    else bad "$name: ext exited 0 on a failed proof"; fi
  else
    if [ "$rc" = "0" ]; then ok "$name: ext exits 0"
    else bad "$name: ext exited $rc on a passing proof"; fi
  fi
}

# -- Case a: CLI usage error must never verify module execution ---------------
case_a() {
  local d="$WORK_ABS/a"
  mkdir -p "$d"
  cat > "$d/brainiak" <<'STUB'
#!/usr/bin/env bash
printf "error: 'brainiak' requires a subcommand but one was not provided\n  [subcommands: init, login, workspace, index, mcp, context, security, subagent, backup, model, agent, memory, graph, policy, audit, project, profiles, conversations, skills, search, api, gateway, dashboard, api-key, sync, doctor, smoke-test, release-check, telemetry, update, db, run, sessions, plugins, prompts, modules, service, help]\n\nUsage: brainiak <COMMAND>\n\nFor more information, try '--help'.\n" >&2
exit 2
STUB
  chmod +x "$d/brainiak"
  run_ext_case a "$d"
  expect_verified a "$d" false

  local ev="$d/out/empty-shell-proof-ext.json"
  if [ -f "$ev" ]; then
    if [ "$(jget "$ev" module_probe.exit_code)" = "2" ]; then
      ok "a: probe exit code 2 recorded in evidence"
    else
      bad "a: probe exit code recorded as $(jget "$ev" module_probe.exit_code)"
    fi
    if jget "$ev" module_probe.output | grep -q "requires a subcommand"; then
      ok "a: full probe output recorded in evidence"
    else
      bad "a: probe output missing from evidence"
    fi
    if jget "$ev" module_probe.command | grep -q "memory search"; then
      ok "a: exact probe command recorded"
    else
      bad "a: exact probe command not recorded"
    fi
    if jget "$ev" verification_reason | grep -q "requires a subcommand"; then
      ok "a: failure reason names the CLI usage error"
    else
      bad "a: failure reason does not name the usage error"
    fi
  fi
}

# -- Case b: a payload naming the module verifies -----------------------------
case_b() {
  local d="$WORK_ABS/b"
  mkdir -p "$d"
  cat > "$d/brainiak" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' '{"module": "core-search", "tool": "memory.search", "origin": "wasm", "output": {"query": "brainiak-ext-proof", "results": [], "total": 0}}'
exit 0
STUB
  chmod +x "$d/brainiak"
  run_ext_case b "$d"
  expect_verified b "$d" true
  local ev="$d/out/empty-shell-proof-ext.json"
  if [ -f "$ev" ]; then
    if [ "$(jget "$ev" observed_module)" = "core-search" ]; then
      ok "b: observed module recorded"
    else
      bad "b: observed module not recorded"
    fi
    if [ "$(jget "$ev" extended_proof_passed)" = "true" ]; then
      ok "b: extended_proof_passed=true"
    else
      bad "b: extended_proof_passed is not true"
    fi
    if [ "$(jget "$ev" module_probe.output_bytes)" != "0" ]; then
      ok "b: probe payload recorded byte for byte"
    else
      bad "b: probe payload not recorded"
    fi
  fi
}

# -- Cases s1/s2: exit 0 without module provenance stays false ----------------
case_s1() {
  local d="$WORK_ABS/s1"
  mkdir -p "$d"
  cat > "$d/brainiak" <<'STUB'
#!/usr/bin/env bash
printf "error: 'brainiak' requires a subcommand but one was not provided\n  [subcommands: init, login, modules, help]\n" >&2
exit 0
STUB
  chmod +x "$d/brainiak"
  run_ext_case s1 "$d"
  expect_verified s1 "$d" false
}

case_s2() {
  local d="$WORK_ABS/s2"
  mkdir -p "$d"
  cat > "$d/brainiak" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' '{"query": "brainiak-ext-proof", "results": [], "total": 0}'
exit 0
STUB
  chmod +x "$d/brainiak"
  run_ext_case s2 "$d"
  expect_verified s2 "$d" false
}

# -- Fixture plugins repo with versioned files -------------------------------
make_fixture_repo() { # make_fixture_repo <case dir>
  local root="$1"
  local plugins="$root/plugins"
  mkdir -p "$plugins/util-common" "$plugins/core-search" "$plugins/registry-out/core-search" "$plugins/scripts"

  cat > "$plugins/util-common/Cargo.toml" <<'EOF'
[package]
name = "brainiak-util-common"
version = "0.3.1"
edition = "2021"

[dependencies]
brainiak-util-telemetry = { version = "0.3.1", path = "../util-telemetry" }
EOF

  cat > "$plugins/util-common/Cargo.lock" <<'EOF'
# fixture lockfile
version = 4

[[package]]
name = "brainiak-util-common"
version = "0.3.1"
EOF

  cat > "$plugins/core-search/Cargo.toml" <<'EOF'
[package]
name = "brainiak-core-search"
version = "0.3.1"
edition = "2021"
EOF

  cat > "$plugins/core-search/Cargo.lock" <<'EOF'
version = 4

[[package]]
name = "brainiak-core-search"
version = "0.3.1"
EOF

  printf '[{"name": "core-search", "version": "0.3.1"}]\n' > "$plugins/registry-out/index.json"
  printf 'fixture-wasm-bytes\n' > "$plugins/registry-out/core-search/core-search.wasm"

  cat > "$plugins/scripts/publish-registry.sh" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
out="$1"
marker="${BRAINIAK_PROOF_TEST_MARKER:?marker env missing}"
mode="${BRAINIAK_PROOF_TEST_MODE:-fail}"

toml_ver=$(grep -m1 '^version = "[0-9]' "$root/util-common/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')
lock_ver=$(grep -m1 '^version = "[0-9]' "$root/util-common/Cargo.lock" | sed 's/.*"\(.*\)".*/\1/')
printf 'observed toml=%s lock=%s\n' "$toml_ver" "$lock_ver" >> "$marker"

# cargo build in each module rewrites its lockfile
sed -i "s/^version = \"$lock_ver\"/version = \"0.3.2\"/" "$root/util-common/Cargo.lock"
sed -i 's/^version = "0.3.1"/version = "0.3.2"/' "$root/core-search/Cargo.lock"
lock_after=$(grep -m1 '^version = "[0-9]' "$root/util-common/Cargo.lock" | sed 's/.*"\(.*\)".*/\1/')
printf 'mutated lock=%s\n' "$lock_after" >> "$marker"

# registry emptied and reassembled in place
rm -rf "${out:?}"/*
mkdir -p "$out/core-search"
printf '[{"name": "core-search", "version": "0.3.2"}]\n' > "$out/index.json"
printf 'rebuilt-wasm-bytes\n' > "$out/core-search/core-search.wasm"

case "$mode" in
  fail)
    printf 'publish failed after mutation\n' >&2
    exit 7
    ;;
  term)
    printf 'sending SIGTERM to %s\n' "$PPID" >&2
    kill -TERM "$PPID" 2>/dev/null || true
    sleep 1
    exit 0
    ;;
esac
FAKE
  chmod +x "$plugins/scripts/publish-registry.sh"

  cat > "$root/brainiak" <<'STUB'
#!/usr/bin/env bash
case "$1" in
  modules)
    printf 'modules_installed: tools=1 domains=1 utils=1 agents=0 drivers=0 views=0 prompt_packs=0 skill_packs=0 view_schemas=0\n'
    ;;
  *)
    printf '[]\n'
    ;;
esac
exit 0
STUB
  chmod +x "$root/brainiak"

  (
    cd "$plugins" || exit 1
    git init -q . >/dev/null 2>&1
    git -c user.email=selftest@local -c user.name=selftest add -A >/dev/null 2>&1
    git -c user.email=selftest@local -c user.name=selftest commit -q -m "fixture" >/dev/null 2>&1
  )
  local tracked
  tracked="$( cd "$plugins" && git ls-files | wc -l | tr -d ' ' )"
  if [ "$tracked" -ge 6 ]; then
    ok "$(basename "$root"): fixture repo has $tracked versioned file(s)"
  else
    bad "$(basename "$root"): fixture repo not versioned ($tracked files)"
  fi
}

run_base_fixture() { # run_base_fixture <case dir> <fail|term>
  local root="$1" mode="$2"
  local plugins="$root/plugins"
  local out="$root/out"
  case "$plugins" in
    "$WORK_ABS"/*) : ;;
    *) fatal "refusing to run the proof against $plugins" ;;
  esac

  local before after rc=0
  before="$(tree_hash "$plugins")"
  printf '%s\n' "$before" > "$root/before.txt"

  BRAINIAK_PLUGINS_REPO="$plugins" \
  BRAINIAK_PROOF_HOME="$root/home" \
  BRAINIAK_PROOF_HOST_BIN="$root/brainiak" \
  BRAINIAK_PROOF_TEST_MARKER="$root/marker.txt" \
  BRAINIAK_PROOF_TEST_MODE="$mode" \
    bash "$BASE_SCRIPT" "$out" > "$root/run.log" 2>&1 || rc=$?

  after="$(tree_hash "$plugins")"
  printf '%s\n' "$after" > "$root/after.txt"

  say "  (case $(basename "$root")/$mode: base exit $rc)"
  if [ "$rc" -ne 0 ]; then
    ok "$(basename "$root")/$mode: base proof failed as injected (exit $rc)"
  else
    bad "$(basename "$root")/$mode: base proof exited 0 despite the injected failure"
  fi

  if [ "$before" = "$after" ]; then
    ok "$(basename "$root")/$mode: every fixture file byte-identical after the run"
  else
    bad "$(basename "$root")/$mode: fixture files differ after the run"
    diff "$root/before.txt" "$root/after.txt" | sed -n '1,12p'
  fi

  if [ -f "$root/marker.txt" ]; then
    if grep -q 'observed toml=0.3.2' "$root/marker.txt"; then
      ok "$(basename "$root")/$mode: Cargo.toml was bumped before the failure"
    else
      bad "$(basename "$root")/$mode: Cargo.toml bump not observed"
    fi
    if grep -q 'mutated lock=0.3.2' "$root/marker.txt"; then
      ok "$(basename "$root")/$mode: Cargo.lock was rewritten before the failure"
    else
      bad "$(basename "$root")/$mode: Cargo.lock rewrite not observed"
    fi
  else
    bad "$(basename "$root")/$mode: publish stub never ran"
  fi

  local dirty
  dirty="$( cd "$plugins" && git status --porcelain 2>/dev/null )"
  if [ -z "$dirty" ]; then
    ok "$(basename "$root")/$mode: git status clean after the run"
  else
    bad "$(basename "$root")/$mode: git status dirty after the run"
    printf '%s\n' "$dirty" | sed -n '1,10p'
  fi

  if grep -q '^version = "0.3.1"' "$plugins/util-common/Cargo.toml" \
     && grep -q '^version = "0.3.1"' "$plugins/util-common/Cargo.lock"; then
    ok "$(basename "$root")/$mode: Cargo.toml and Cargo.lock back at 0.3.1"
  else
    bad "$(basename "$root")/$mode: version not restored"
  fi
}

# -- Case d: bad plugins path fails before any write -------------------------
case_bad_path() {
  local d="$WORK_ABS/badpath"
  mkdir -p "$d"
  local rc=0
  BRAINIAK_PLUGINS_REPO="$d/does-not-exist" \
  BRAINIAK_PROOF_HOME="$d/home" \
    bash "$BASE_SCRIPT" "$d/out" > "$d/run.log" 2>&1 || rc=$?

  if [ "$rc" -eq 1 ]; then
    ok "d: base exits 1 on a missing plugins repo"
  else
    bad "d: base exited $rc instead of 1 on a missing plugins repo"
  fi
  if grep -q "plugins repo not found" "$d/run.log"; then
    ok "d: clear error message printed"
  else
    bad "d: error message missing"
  fi
  if [ ! -e "$d/out" ] && [ ! -e "$d/home" ] && [ ! -e "$d/does-not-exist" ]; then
    ok "d: nothing created (no output dir, no install root, no fixture path)"
  else
    bad "d: base created paths despite the bad plugins repo"
  fi
}

# -- Static check on the default plugins path -------------------------------
case_default_path() {
  if grep -q 'BRAINIAK_PLUGINS_REPO:-C:/Projects/brainiak-official-plugins' "$BASE_SCRIPT"; then
    ok "default: PLUGINS_REPO points at C:/Projects/brainiak-official-plugins"
  else
    bad "default: PLUGINS_REPO default is not the Windows checkout"
  fi
  if grep -q '/mnt/c/' "$BASE_SCRIPT"; then
    bad "default: a stale /mnt/c path is still present"
  else
    ok "default: no stale WSL path in the base proof"
  fi
}

# -- Host toolchain untouched ------------------------------------------------
case_host_untouched() {
  if [ -z "$PATH_BRAINIAK" ]; then
    ok "host: no brainiak on PATH, nothing to protect"
    return
  fi
  if [ ! -f "$PATH_BRAINIAK" ]; then
    bad "host: $PATH_BRAINIAK disappeared during the selftest"
    return
  fi
  local now
  now="$(sha256sum "$PATH_BRAINIAK" | cut -d' ' -f1)"
  if [ "$now" = "$PATH_BRAINIAK_HASH" ]; then
    ok "host: $PATH_BRAINIAK untouched"
  else
    bad "host: $PATH_BRAINIAK changed during the selftest"
  fi
}

say "== proof harness selftest =="
say "repo:         $REPO_ABS"
say "fixture root: $WORK_ABS"
say "parser:       $PY"
say ""

case_default_path
case_a
case_b
case_s1
case_s2

mkdir -p "$WORK_ABS/c1" "$WORK_ABS/c2"
make_fixture_repo "$WORK_ABS/c1"
make_fixture_repo "$WORK_ABS/c2"
run_base_fixture "$WORK_ABS/c1" fail
run_base_fixture "$WORK_ABS/c2" term

case_bad_path
case_host_untouched

say ""
say "passed: $PASS  failed: $FAIL"
if [ "$FAIL" -eq 0 ]; then
  say "SELFTEST OK"
  exit 0
fi
say "SELFTEST FAILED"
exit 1