#!/usr/bin/env bash
# Run the local health checks before commit and log one CI-PASS per commit.
set -euo pipefail

root=$(git rev-parse --show-toplevel)
cd "$root"

case "${1:-}" in
  precommit)
    tree=$(git write-tree)
    marker_dir="$root/.ci-logs/pending"
    marker="$marker_dir/$tree.pass"
    mkdir -p "$marker_dir"
    rm -f "$marker"

    if command -v pwsh >/dev/null 2>&1; then
      pwsh -NoLogo -NonInteractive -File scripts/health-check.ps1
    elif command -v powershell.exe >/dev/null 2>&1; then
      powershell.exe -NoLogo -NonInteractive -File scripts/health-check.ps1
    elif [ -f scripts/health-check-bash.sh ]; then
      bash scripts/health-check-bash.sh
    else
      printf 'CI gate failed: no health-check runner is available.\n' >&2
      exit 1
    fi

    : > "$marker"
    printf 'CI gate passed for staged tree %s.\n' "$tree"
    ;;

  postcommit)
    sha=$(git rev-parse HEAD)
    tree=$(git rev-parse 'HEAD^{tree}')
    marker="$root/.ci-logs/pending/$tree.pass"
    if [ ! -f "$marker" ]; then
      printf 'No CI-PASS log for commit %s (pre-commit gate did not pass).\n' "$sha" >&2
      exit 0
    fi

    timestamp=$(date -u +%Y-%m-%dT%H:%M:%SZ)
    mkdir -p "$root/.ci-logs"
    tmp="$root/.ci-logs/$sha.json.tmp"
    printf '{"id":"%s","ci_pass":true,"timestamp":"%s"}\n' \
      "$sha" "$timestamp" > "$tmp"
    mv "$tmp" "$root/.ci-logs/$sha.json"
    rm -f "$marker"
    printf 'CI-PASS logged: .ci-logs/%s.json\n' "$sha"
    ;;

  *)
    printf 'Usage: %s {precommit|postcommit}\n' "$0" >&2
    exit 2
    ;;
esac
