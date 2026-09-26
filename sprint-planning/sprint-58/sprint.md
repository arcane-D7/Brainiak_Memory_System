# Sprint 58 — P0 MCP Critical Fixes: AST, Context, and Terminal

## Sprint Metadata

| Field                 | Value                                                                                                                 |
| --------------------- | --------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | MCP Critical Fixes                                                                                                    |
| **Sprint Goal**       | Resolve the seven MCP tool failures in AST parsing, context fallback, terminal execution, and response serialization. |
| **Duration Estimate** | ~3 weeks                                                                                                              |
| **Priority**          | P0                                                                                                                    |
| **Sprint Type**       | Multi-domain                                                                                                          |
| **Primary Owner**     | MCP platform                                                                                                          |
| **Source**            | [sprint-58/plan.md](plan.md), [mcp-tools-test-plan.md](../../audits/deprecated/mcp-tools-test-plan.md)                           |
| **Depends On**        | Sprint 57                                                                                                             |
| **Status**            | ✅ Complete — commit `7af7de5`                                                                                        |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

The MCP test plan reported seven failing tools. The failures covered regex-based AST parsing, missing delegation guidance when no internal provider exists, unavailable terminal tooling, and inconsistent search output.

This sprint introduced the tree-sitter language registry, normalized symbol kinds, context fallback behavior, terminal integration, and serialization fixes. The detailed historical implementation record remains in `plan.md`; this file normalizes the completed sprint into the current planning format.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S58-001 — Migrate AST parsing to tree-sitter

| Field                | Value                                |
| -------------------- | ------------------------------------ |
| **Ticket ID**        | S58-001                              |
| **Title**            | Migrate AST parsing to tree-sitter   |
| **Priority**         | P0                                   |
| **Type**             | Architecture                         |
| **Estimated Effort** | XL                                   |
| **Source Finding**   | MCP-5801; MCP test plan AST failures |
| **Status**           | ✅ Complete                          |

#### Context

The previous parser used regex extraction and missed `impl` blocks, nested nodes, and semantic symbol names. The implementation introduced `LanguageBackend`, `LanguageRegistry`, `SymbolKind`, and tree-sitter-backed language modules in `crates/brainiak-ast`.

#### Acceptance Criteria

- [x] Replace regex-only AST extraction with tree-sitter-backed parsing.
- [x] Add registry-based language detection and normalized symbol kinds.
- [x] Extract names, children, and source ranges for supported languages.
- [x] Pass AST outline and structural-edit regression tests.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S58-002 — Add context delegation fallback

| Field                | Value                                                      |
| -------------------- | ---------------------------------------------------------- |
| **Ticket ID**        | S58-002                                                    |
| **Title**            | Add context delegation fallback                            |
| **Priority**         | P0                                                         |
| **Type**             | Architecture                                               |
| **Estimated Effort** | M                                                          |
| **Source Finding**   | MCP-5802; `prepare_context_pack` without internal provider |
| **Status**           | ✅ Complete                                                |

#### Context

`prepare_context_pack` previously failed silently when no internal model provider was configured. The tool now returns available deterministic context and delegation guidance for the calling agent.

#### Acceptance Criteria

- [x] Return partial context when an internal provider is unavailable.
- [x] Include machine-readable delegation status and next action.
- [x] Preserve BM25 and deterministic retrieval fallback.
- [x] Cover provider-present and provider-absent paths with tests.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S58-003 — Integrate brainiak-terminal

| Field                | Value                                |
| -------------------- | ------------------------------------ |
| **Ticket ID**        | S58-003                              |
| **Title**            | Integrate brainiak-terminal          |
| **Priority**         | P0                                   |
| **Type**             | Architecture                         |
| **Estimated Effort** | L                                    |
| **Source Finding**   | MCP-5803; terminal tools unavailable |
| **Status**           | ✅ Complete                          |

#### Context

The terminal MCP tools could not locate the native terminal binary. The sprint added the terminal package and wired run, output, list, and stop operations through the MCP surface.

#### Acceptance Criteria

- [x] Make terminal run, output, list, and stop executable through MCP.
- [x] Return actionable errors when the binary or shell is unavailable.
- [x] Preserve background process and structured-output behavior.
- [x] Add integration coverage for terminal lifecycle operations.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S58-004 — Normalize search response serialization

| Field                | Value                                        |
| -------------------- | -------------------------------------------- |
| **Ticket ID**        | S58-004                                      |
| **Title**            | Normalize search response serialization      |
| **Priority**         | P1                                           |
| **Type**             | Bug Fix                                      |
| **Estimated Effort** | S                                            |
| **Source Finding**   | MCP-5804; `find_file_by_intent` empty fields |
| **Status**           | ✅ Complete                                  |

#### Context

`find_file_by_intent` returned incomplete path and score fields due to inconsistent response construction. The response was normalized using typed serialization.

#### Acceptance Criteria

- [x] Return non-empty path and score fields for matching files.
- [x] Serialize booleans and numeric scores using their native JSON types.
- [x] Preserve empty-result behavior without malformed fields.
- [x] Add regression tests for serialization shape.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-58): fix critical MCP tools (p0)"
```

