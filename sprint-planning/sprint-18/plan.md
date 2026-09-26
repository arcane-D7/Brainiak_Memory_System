# Sprint 18 — Agentic Control Plane: AST, Skeletonization, LSIF

> **Date:** 2026-06-11
> **Sprint:** 18
> **Theme:** Transform Brainiak MCP into an Agentic Control Plane with AST parsing, skeletonization, and semantic navigation via SCIP/LSIF
> **Audit Reference:** `docs/deprecated/audit/external-audit/Relatorio_Arquitetura_Agentic_Brainiak_MCP.md` §1–4, Roadmap Priorizado FASE 1 (1.1–1.6)
> **Duration:** 1 week
> **Dependencies:** Sprint 17
> **Status:** Planning

---

## Meta
- **Data**: 2026-06-10
- **Commit**: TBD
- **Status**: Planning
- **Audit Sources**: External Architect Audit R1 (Relatório de Arquitetura Agentic), Roadmap Priorizado FASE 1 (1.1–1.6), AI Architect Audit P0 (manifest drift), Sprint 6 modularization baseline

## Objetivo
Transformar o Brainiak MCP de um automatizador de I/O textual para um **Agentic Control Plane** com Árvore de Sintaxe Abstrata (AST), Skeletonization, e navegação semântica via SCIP/LSIF — eliminando a "Barreira de Fricção Cognitiva" dos LLMs com texto puro e unified diffs.

## Problema
O agente Brainiak atualmente interage com código via texto bruto e unified diffs (ll. 420-460 de `brainiak-mcp/src/lib.rs`), busca vetorial com falsos positivos (`brainiak-search` BM25/RRF), e regex primitivo para extração de símbolos (`brainiak-indexer/src/lib.rs` ll. 90-95). Isso impõe:

- **Falência espacial dos LLMs**: tokens unidimensionais não percebem linhas, whitespace, CRLF vs LF — loops infinitos de `File edit failed: context mismatch`
- **"Lost in the Middle"**: `read_file` força o LLM a ingerir 5000 linhas para entender um módulo, consumindo 80% do token budget
- **Alucinações semânticas**: `semantic_search` agrupa por embedding, mas código é um **Grafo Direcionado Determinístico** — falsos positivos em herança/interfaces
- **Ruído de terminal**: `run_health_checks` devolve streams ANSI não estruturados que sufocam o raciocínio do Troubleshooter

## Estrutura Alvo

```
crates/brainiak-ast/          # NOVO crate — motor de AST tree-sitter
├── Cargo.toml
├── src/
│   ├── lib.rs                (~80 lines: re-exports, public API surface)
│   ├── languages.rs          (~80 lines: language detection → tree-sitter Language)
│   ├── outline.rs            (~200 lines: outline_module — skeletonization)
│   ├── patch.rs              (~250 lines: replace_ast_node, insert_class_method)
│   ├── diagnostics.rs        (~200 lines: structured diagnostics from CLI output)
│   ├── lsif.rs               (~250 lines: SCIP/LSIF indexer, find_references)
│   └── tree.rs               (~150 lines: Tree-Sitter parsing, incremental edits)

crates/brainiak-indexer/src/  # MODIFICADO — adiciona file watcher
├── watcher.rs                (~150 lines: filesystem watcher com notify crate)

crates/brainiak-mcp/src/      # MODIFICADO — novas tools, JSON-first responses
├── lib.rs                    (adiciona handlers para 7 novas tools)
```

## Tarefas

---

### 18.1 — Integração tree-sitter: Crate `brainiak-ast` + Language Bindings

- [ ] Criar `crates/brainiak-ast/Cargo.toml` com dependências:
  ```toml
  [package]
  name = "brainiak-ast"
  version.workspace = true
  edition.workspace = true

  [dependencies]
  brainiak-indexer = { path = "../brainiak-indexer" }
  tree-sitter = "0.24"
  tree-sitter-typescript = "0.23"
  tree-sitter-python = "0.23"
  tree-sitter-rust = "0.23"
  tree-sitter-go = "0.23"
  tree-sitter-java = "0.23"
  tree-sitter-c = "0.23"
  tree-sitter-cpp = "0.23"
  serde = { workspace = true }
  serde_json = { workspace = true }
  anyhow = { workspace = true }
  ```
- [ ] Criar `crates/brainiak-ast/src/languages.rs` — mapeamento de extensão → `tree_sitter::Language`:
  ```rust
  // Reutiliza detect_language() de brainiak-indexer/src/lib.rs ll. 298-313
  // para derivar o Language correto.
  use tree_sitter::Language;

  pub fn language_for_file(path: &str) -> Option<Language> {
      match brainiak_indexer::detect_language(path).as_str() {
          "rust" => Some(tree_sitter_rust::LANGUAGE.into()),
          "typescript" | "javascript" => Some(tree_sitter_typescript::language_typescript()),
          "python" => Some(tree_sitter_python::LANGUAGE.into()),
          "go" => Some(tree_sitter_go::LANGUAGE.into()),
          "java" => Some(tree_sitter_java::LANGUAGE.into()),
          "c" => Some(tree_sitter_c::LANGUAGE.into()),
          "cpp" => Some(tree_sitter_cpp::LANGUAGE.into()),
          _ => None,
      }
  }
  ```
- [ ] Criar `crates/brainiak-ast/src/tree.rs` — parsing e edição incremental
- [ ] Registrar `brainiak-ast` no workspace `Cargo.toml`
- [ ] **Refs**: [tree-sitter docs](https://docs.rs/tree-sitter/latest/tree_sitter/), [incremental parsing](https://tree-sitter.github.io/tree-sitter/using-parsers/4-incremental-parsing), [SWE-Agent paper](https://arxiv.org/abs/2405.15793)
- [ ] **Audit ref**: Relatório de Arquitetura §1, Roadmap Priorizado FASE 1.1

---

### 18.2 — Tool `outline_module`: Skeletonization (Mapa de Repositório)

- [ ] Criar `crates/brainiak-ast/src/outline.rs` com structs `Outline`, `OutlineItem`
- [ ] Implementar `outline_module(path) -> Result<Outline>`: extrai imports, assinaturas, docstrings; omite corpos
- [ ] Expor como tool MCP no `brainiak-mcp/src/lib.rs`
- [ ] **Token savings**: módulo 5000 linhas → ~100 linhas de Outline (98%)
- [ ] **Refs**: [Aider Repo Map](https://aider.chat/docs/repomap.html), [RepoCoder](https://arxiv.org/abs/2306.03015)
- [ ] **Audit ref**: Roadmap Priorizado FASE 1.1

---

### 18.3 — AST-Node Patching Engine: `replace_ast_node`, `insert_class_method`

- [ ] Criar `crates/brainiak-ast/src/patch.rs` com `AstPatchRequest`, `NodeSelector`, `AstPatchResult`
- [ ] Implementar `replace_ast_node(req) -> Result<AstPatchResult>`: splice por byte range, valida re-parse
- [ ] Implementar `insert_class_method(file, class, method_code) -> Result<AstPatchResult>`
- [ ] Substituir `apply_unified_diff` (textual, ll. 420-460 do mcp) por patching estrutural
- [ ] **Refs**: [ast-grep](https://ast-grep.github.io/), [tree-sitter Node API](https://docs.rs/tree-sitter/latest/tree_sitter/struct.Node.html), [GritQL](https://docs.grit.io/)
- [ ] **Audit ref**: Relatório de Arquitetura §1, Roadmap Priorizado FASE 1.2

---

### 18.4 — Self-Healing JSON Parsers: Diagnóstico Estruturado de Compilador

- [ ] Criar `crates/brainiak-ast/src/diagnostics.rs` com `Diagnostic`, `HealthCheckResult`
- [ ] Implementar parsers: `parse_cargo_check_output`, `parse_tsc_output`, `parse_pytest_output`
- [ ] Integrar no handler `run_health_checks` do MCP: substituir stdout ANSI bruto por JSON estruturado
- [ ] **Refs**: [Reflexion](https://arxiv.org/abs/2303.11366), [cargo check --json](https://doc.rust-lang.org/cargo/commands/cargo-check.html)
- [ ] **Audit ref**: Roadmap Priorizado FASE 1.3

---

### 18.5 — File-Watcher Watchdog: Indexação Incremental em Tempo Real

- [ ] Criar `crates/brainiak-indexer/src/watcher.rs` com `notify` crate
- [ ] Implementar `start_watcher(roots) -> mpsc::Receiver<IndexEvent>`
- [ ] Implementar `handle_index_event`: invalida só o nó AST afetado (O(1)), não o workspace inteiro (O(n))
- [ ] Integrar com tree-sitter incremental parsing (18.1)
- [ ] **Refs**: [notify crate](https://docs.rs/notify/latest/notify/)
- [ ] **Audit ref**: Roadmap Priorizado FASE 1.5

---

### 18.6 — Navegação via Compilador: SCIP / LSIF + `find_symbol_references`

- [ ] Criar `crates/brainiak-ast/src/lsif.rs` com `ScipIndex`, `SymbolReference`
- [ ] Implementar `build_from_workspace`: extrai definições, referências, type graph via tree-sitter
- [ ] Implementar `find_symbol_references`, `get_type_definition`, `get_type_hierarchy`
- [ ] Expor como tools MCP determinísticas (substituem string matching fuzzy do `find_symbol` atual)
- [ ] **Refs**: [SCIP](https://github.com/sourcegraph/scip), [LSIF](https://microsoft.github.io/language-server-protocol/specifications/lsif/0.6.0/specification/), [Code Property Graphs](https://arxiv.org/abs/2306.07280)
- [ ] **Audit ref**: Roadmap Priorizado FASE 1.4

---

### 18.7 — Output 100% JSON: Universal Agent-First Responses

- [ ] Definir envelope `AgentFirstResponse { status, data, meta }` em `brainiak-core` ou `brainiak-mcp`
- [ ] Auditar as 22+ tools existentes: classificar status (✅ JSON, ⚠️ parcial, ❌ texto)
- [ ] Converter todas para `AgentFirstResponse` com `wrap_response()` helper
- [ ] **Refs**: [MCP Tool Result spec](https://spec.modelcontextprotocol.io/specification/2024-11-05/server/tools/), [JSON-RPC 2.0](https://www.jsonrpc.org/specification)
- [ ] **Audit ref**: Roadmap Priorizado FASE 1.6

---

## Ordem de Execução

```
18.1 → 18.2 (outline) → 18.5 (watcher, depende de 18.1+18.2)
18.1 → 18.3 (AST patch)
18.1 → 18.4 (diagnostics) → 18.7 (JSON, depende de 18.4)
18.1 → 18.6 (SCIP/LSIF, depende de 18.1)
```

**Dia 1-2**: 18.1 + 18.2 | **Dia 3-4**: 18.3 + 18.4 | **Dia 5**: 18.5 + 18.6 | **Dia 6**: 18.7 | **Dia 7**: Buffer

## Health Checks

- [ ] `cargo check --workspace --all-features` passa (com novo crate `brainiak-ast`)
- [ ] `cargo test --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa
- [ ] `cargo fmt --all -- --check` passa
- [ ] `outline_module` em `brainiak-mcp/src/lib.rs` (2.500+ linhas) retorna esqueleto ≤ 200 linhas
- [ ] `replace_ast_node` patching validado por re-parse (AST deve continuar válido)
- [ ] File watcher reage < 10ms
- [ ] `find_symbol_references` retorna 100% precisão, zero falsos positivos
- [ ] 100% tool responses conformam ao envelope `AgentFirstResponse`

## Métricas de Sucesso

| Métrica | Baseline (Sprint 12) | Alvo (Sprint 18) |
|---|---|---|
| Token budget por `read_file` | 5000 linhas | ~100 linhas (98% savings) |
| Falhas de patch | ~30% (context mismatch) | ~0% (AST deterministico) |
| Ruído health checks | ANSI bruto | JSON `Diagnostic[]` |
| Precisão find_symbol | Fuzzy (falsos positivos) | SCIP/LSIF (100%) |
| Tempo re-indexação | O(n) full scan | O(1) incremental |
| Responses não-JSON | ~40% | 0% |

## Referências Cruzadas

- **Sprint 18 modularization**: `ToolRegistry` em paralelo — novas tools registradas via registry
- **Sprint 14**: Content Egress Gateway deve scanear snippets de `outline_module`
- **Sprint 16**: SCIP index armazenado no schema branch-aware SQLite

---

## Auditoria Final

Derivado de:
1. **Relatório de Arquitetura** (`docs/deprecated/audit/external-audit/Relatorio_Arquitetura_Agentic_Brainiak_MCP.md`) — §1-4
2. **Roadmap Priorizado** (`docs/deprecated/audit/external-audit/Brainiak_MCP_Roadmap_Priorizado.md`) — FASE 1 (1.1-1.6)
3. **Código atual**: `brainiak-indexer/src/lib.rs` (regex ll. 90-95), `brainiak-mcp/src/lib.rs` (diff engine ll. 420-460), `brainiak-search/src/lib.rs` (BM25/RRF)
4. **Papers**: SWE-Agent (Princeton 2024), RepoCoder (Microsoft Research), Reflexion (Shinn et al.)

