# Brainiak Memory System — Project State

## Sprints 45-50 Complete (as of latest session)

All 6 sprints executed successfully via sprint-execution methodology:

| Sprint | Title | Tickets | Tests Added |
|--------|-------|---------|------------|
| 45 | Tool Audit Remediation | UX-4501 to UX-4508 (8) | 1017 total |
| 46 | Test Fixes | UX-4601 to UX-4607 (7) | 1023 total |
| 47 | Gateway Hardening | UX-4701 to UX-4707 (7) | 1049 total |
| 48 | MCP File Tools | UX-4801 to UX-4808 (8) | 1109 total |
| 49 | Gateway Tools Expansion | UX-4901 to UX-4908 (8) | 1121 total |
| 50 | Brainiak Terminal Shell | UX-5001 to UX-5009 (9) | 1178 total |

**Final test count: 1178** (1147 Rust + 31 Dashboard)

## Key Architecture (post-Sprint 50)

### brainiak-terminal crate (NEW in Sprint 50)
- Standalone Rust binary wrapping native shell (pwsh/bash/zsh)
- 5 subcommands: run, output, list, stop, shell
- Mirror logs in `%TEMP%/brainiak-terminals/{id}.log`
- 25 unit tests
- Modules: main, cli, native, log, runner, output, manager, shell

### brainiak-mcp crate
- 27 public tools (was 23, +4 terminal tools in UX-5006)
- 4 terminal tools delegate to brainiak-terminal binary
- run_task/list_allowed_tasks marked deprecated
- 110 tests (104 unit + 6 integration)

### brainiak-gateway crate
- 16 tools in production_registry
- exec_run_command delegates to brainiak-terminal (UX-5007)
- Allowlist still enforced (security)
- 587 tests (3 ignored — require brainiak-terminal in PATH)

### brainiak-core crate
- ToolError with 8 unified variants (UX-4902)
- code() and hint() methods

### brainiak-indexer crate
- IndexOutput with symbol_index HashMap (UX-4808)

## Health Check
- `pwsh -File scripts/health-check.ps1` — 7 gates, exit 0
- All gates pass: CHECK, RUST-TEST, CLIPPY, TSC, DASH-TEST, BIOME
- TAURI gate optional with -WithUI flag

## Install Scripts (UX-5008)
- `scripts/install-terminal.ps1` (Windows)
- `scripts/install-terminal.sh` (Linux/macOS)
- Both build release, copy to ~/.brainiak/bin/, update PATH

## BYOK Bridge
- Marked BLOCKED in `vscode-byok-bridge/README.md` (UX-5009)
- Use MCP server or gateway instead
