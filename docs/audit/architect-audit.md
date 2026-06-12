# Brainiak Memory System — Comprehensive Architecture Audit Report

> **Date:** 2026-06-12
> **Auditor:** SE: Architect (System Architecture Reviewer)
> **Scope:** 28 workspace members (26 crates + 2 apps), Rust Edition 2024
> **Version Audited:** v0.3.0
> **Status:** Alpha – Local-first AI Memory & Context Engine
> **Project Path:** `C:\Users\mafsc\Documents\Projects\Brainiak_Memory_System`

---

## 1. Executive Summary

Brainiak Memory System é um engine local-first de memória e contexto para agentes de IA, implementado como um workspace Rust de 28 membros (26 crates + CLI + Dashboard/Desktop). A arquitetura demonstra maturidade notável para um projeto alpha: separação de responsabilidades em camadas bem definidas, engine de políticas de segurança com avaliação multi-camada, pipeline de retrieval híbrido (BM25 + embeddings + RRF), e suporte a múltiplos providers de modelos via trait abstrato `ModelClient`. O sistema já passou por 18 sprints de desenvolvimento, com 309 testes Rust passando e 27 testes de Dashboard (Vitest).

No entanto, a arquitetura acumulou três riscos críticos estruturais: **(1) Constrangimento de Concorrência no AppState** — o uso de `Arc<Mutex<AppState>>` no `brainiak-api` serializa todas as requisições devido à incompatibilidade de `rusqlite::Connection` com `Sync`, tornando o REST API um gargalo de throughput em qualquer cenário multi-usuário; **(2) Bloat do Facade Central** — `brainiak-mcp/src/lib.rs` e `brainiak-api/src/lib.rs` atuam como facades monolíticas que conhecem dezenas de crates, violando o princípio de Demeter e dificultando testes unitários; **(3) Inconsistência de Backends de Busca** — o `VectorIndex` é um stub O(N) com busca linear por cosseno, e o indexador usa regex heurístico em vez de parser sintático real, limitando a precisão de análise de código.

O projeto é funcionalmente impressionante para um alpha, mas os riscos arquiteturais identificados requerem atenção imediata antes de qualquer migração para multi-tenancy ou deploy remoto.

---

## 2. Architecture Overview

### 2.1 Visão Geral do Sistema

Brainiak opera como um sistema local-first com três interfaces principais:

- **MCP Server** (`brainiak-mcp`) — Protocolo de Contexto de Modelo via JSON-RPC/stdio, consumido por IDEs (VS Code, Cursor, Claude)
- **REST API** (`brainiak-api`) — Servidor Axum em `127.0.0.1:7747`, consumido pelo Dashboard React e pelo CLI
- **CLI** (`apps/cli`) — Interface de linha de comando via `clap` com ~15 subcomandos
- **Dashboard** (`apps/dashboard`) — SPA React 19 + Vite com proxy para a API, empacotado via Tauri 2 como desktop app

### 2.2 Camadas Arquiteturais (Camada Lógica)

O workspace organiza-se em 5 camadas lógicas, documentadas em `docs/architecture.md`:

| Camada | Crates | Responsabilidade |
|--------|--------|------------------|
| **L0 Foundation** | `brainiak-core` | Tipos compartilhados, schemas de config, aliases de tipo (`WorkspaceId`, `ProjectId`, `GraphNodeId`) |
| **L1 Infraestrutura** | `brainiak-storage`, `brainiak-search`, `brainiak-indexer`, `brainiak-git`, `brainiak-models` | Acesso SQLite, BM25, busca vetorial, parsing de código, Git, clientes HTTP LLM |
| **L2 Domínio** | `brainiak-memory`, `brainiak-policy`, `brainiak-graph`, `brainiak-retrieval`, `brainiak-bitnet` | Regras de negócio: memória episódica, engine de políticas, grafo de conhecimento, ranking híbrido, classificação de intent |
| **L3 Aplicação** | `brainiak-agents`, `brainiak-mcp`, `brainiak-subagents`, `brainiak-conversations` | Orquestração: agentes gerenciados, dispatch de MCP tools, profiles de subagentes, importação de conversas |
| **L4 Apresentação** | `brainiak-api`, `brainiak-cli`, `apps/dashboard`, `apps/desktop/src-tauri` | Interfaces com usuário: REST Axum, CLI clap, React SPA, Tauri bridge |

```mermaid
flowchart TB
    subgraph L4["L4 Presentation"]
        CLI["brainiak-cli"]
        DASH["Dashboard (React+Vite+Tauri)"]
        API["brainiak-api (Axum)"]
    end

    subgraph L3["L3 Application"]
        MCP["brainiak-mcp"]
        AGENTS["brainiak-agents"]
        SUBAGENTS["brainiak-subagents"]
    end

    subgraph L2["L2 Domain"]
        MEMORY["brainiak-memory"]
        POLICY["brainiak-policy"]
        GRAPH["brainiak-graph"]
        RETRIEVAL["brainiak-retrieval"]
        BITNET["brainiak-bitnet"]
    end

    subgraph L1["L1 Infrastructure"]
        STORAGE["brainiak-storage (SQLite+WAL)"]
        SEARCH["brainiak-search (BM25, cosine)"]
        INDEXER["brainiak-indexer"]
        MODELS["brainiak-models (HTTP clients)"]
    end

    subgraph L0["L0 Foundation"]
        CORE["brainiak-core"]
    end

    L4 --> L3 --> L2 --> L1 --> L0
    L4 --> L1
    L3 --> L1
```

### 2.3 Padrões de Design Identificados

| Padrão | Onde Aplica | Qualidade |
|--------|-------------|-----------|
| **Tool Registry** | `brainiak-mcp/src/registry.rs` | ⭐⭐⭐⭐ Centraliza 31 tools com dispatch por closure; falta unificação manifest+dispatch |
| **AgentFirstResponse** | `brainiak-core` | ⭐⭐⭐⭐⭐ Envelope JSON unificado 100% (`{ok, tool, data, metadata}`) |
| **Repository Pattern** | `brainiak-storage` | ⭐⭐⭐ SQLite puro, um `Connection` por `Storage`; necessita pool |
| **ModelClient Trait** | `brainiak-models` | ⭐⭐⭐⭐⭐ Abstração limpa para providers via `async_trait` |
| **Strategy Pattern** | `brainiak-sync` | ⭐⭐⭐⭐ Providers de sync: Supabase, Turso, Neon, PlanetScale, Mongo Atlas |
| **Policy Evaluation** | `brainiak-policy` | ⭐⭐⭐⭐⭐ 3 camadas: tool, file-access, provider-access |
| **Async Mutex State** | `brainiak-api` | ⭐⭐ `Arc<Mutex<AppState>>` — funciona mas limita throughput |
| **Rate Limiting** | `brainiak-api` | ⭐⭐⭐⭐ Token bucket per-IP via `governor` (100 req/min) |
| **Telemetry Session** | `brainiak-telemetry` | ⭐⭐⭐ In-memory only, sem exportador persistente |

---

## 3. Strengths (Pontos Fortes)

### 3.1 Engine de Políticas Multi-Camada

O `brainiak-policy` implementa avaliação em três níveis independentes — tool, file-access e provider-access — com constantes de segurança codificadas (paths sensíveis como `.ssh/`, `.env`, `id_rsa`) e comparação em tempo constante de API keys via XOR acumulativo. Isso é nível enterprise para um projeto alpha.

```rust
// brainiak-policy/src/lib.rs — constantes de segurança inline
let absolute_denies = [
    "/.ssh/", "/.aws/", "/secrets/", "/.env",
    ".pem", "id_rsa", "id_ed25519", "*.key",
];
```

### 3.2 Pipeline de Retrieval Híbrido

O `brainiak-retrieval` combina BM25 sobre tokens de path + símbolos, proximidade de símbolos, recency do Git, e filtragem orçamentária com greedy drop. A fusão via RRF (Reciprocal Rank Fusion, c=60) é implementação de referência acadêmica. O `brainiak-search` usa parâmetros BM25 ortodoxos (k1=1.2, b=0.75).

### 3.3 Abstração de Modelos Limpa

O trait `ModelClient` em `brainiak-models` abstrai chat, embeddings e streaming com fallback default não-streaming. Suporta 7 tipos de providers (OpenAI-compatível, Ollama, vLLM, TGI, NIM, OpenRouter, Custom HTTP) com validação rigorosa de config (URL scheme, certificate pins hex-64, secret refs com prefixo `env:` ou `keychain:`).

### 3.4 Health Check Abrangente

O script `scripts/health-check.ps1` valida 6 gates obrigatórias (CHECK, RUST-TEST, CLIPPY, TSC, DASH-TEST, BIOME) + 1 gate opcional TAURI. Isso previne regressões em múltiplas camadas (Rust, TypeScript, UI). Integrado ao `husky` via `lint-staged`.

### 3.5 Modularização do Workspace Rust

Com 26 crates separados, cada um com `Cargo.toml` próprio e dependências workspace-centralizadas via `[workspace.dependencies]`, o projeto demonstra domínio do ecossistema Rust. O uso de `edition = "2024"` mostra atualização proativa. A separação `brainiak-core` como crate de tipos unificados evita ciclos de importação.

### 3.6 CORS Hardening Específico

O `brainiak-api` configura `CorsLayer` apenas para origens conhecidas (localhost:3000/5173/4173, tauri://localhost), não permite wildcard. Isso é mais seguro que `allow_origin(Any)` comum em desenvolvimento.

### 3.7 Auditoria Completa

Toda decisão de política é gravada em `audit_events` (SQLite) com actor, workspace, timestamp e decisão. O Audit Log serve tanto para compliance quanto para debugging de negações de policy.

### 3.8 Caching de Embeddings com TTL

O `EmbeddingCache` em `brainiak-memory` implementa LRU 1000 em memória + persistência SQLite com TTL de 24h. O cache é sensível ao workspace, evitando vazamento de embeddings entre tenants.

---

## 4. Weaknesses (Pontos Fracos Arquiteturais)

### 4.1 CRÍTICO: AppState com Mutex Global (Gargalo de Concorrência)

O `brainiak-api` usa `Arc<Mutex<AppState>>` porque `rusqlite::Connection` contém `RefCell` internamente e não implementa `Sync`. Isso significa que **todas as requisições REST são serializadas**, mesmo operações de leitura. Com 100 req/min de rate-limit, o throughput real é ainda menor em operações de escrita. O comentário no código reconhece o problema e menciona `r2d2` como solução, mas o TODO está marcado para Sprint 18 e ainda não foi implementado.

```rust
// brainiak-api/src/lib.rs — documentação técnica exaustiva sobre o problema
pub type SharedState = Arc<Mutex<AppState>>;
// "TODO(Sprint 18): Switch AppState.storage from Storage to
//  r2d2::Pool<SqliteConnectionManager>. ...will allow replacing
//  Arc<Mutex<AppState>> with Arc<AppState> (or Arc<RwLock<AppState>>)"
```

**Impacto:** Qualquer operação concorrente (e.g., múltiplos agentes simultâneos, dashboard com polling) cria fila de espera. Em stress test, o tempo de resposta cresce linearmente com o número de conexões concorrentes.

### 4.2 CRÍTICO: VectorIndex com Busca Linear O(N)

O `VectorIndex` em `brainiak-memory` armazena vetores em `HashMap<String, Vec<f32>>` e a busca k-NN é uma varredura linear completa calculando cosine similarity para **todos os vetores**:

```rust
// brainiak-memory/src/lib.rs — O(N) scan
pub fn search(&self, query: &[f32], k: usize) -> Vec<(String, f32)> {
    let mut scored: Vec<(String, f32)> = self
        .vectors
        .iter()
        .map(|(id, vec)| {
            let sim = brainiak_search::cosine_similarity(query, vec);
            (id.clone(), sim)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.into_iter().take(k).collect()
}
```

Com 10.000 vetores de 768 dimensões, cada busca faz 7.680.000 multiplicações. A TODO menciona "hnsw crate integration", mas não há roadmap concreto. Isso invalida a escala do sistema de embeddings em workloads reais.

### 4.3 ALTO: Facade Monolítica em brainiak-mcp e brainiak-api

O `brainiak-mcp/src/lib.rs` conhece diretamente dezenas de crates e funções para registrar 31 tools. O `brainiak-api/src/lib.rs` tem ~2800 linhas com handlers inline para ~35 endpoints. Nenhum dos dois usa padrão de serviço ou injeção de dependência. Isso viola:

- **Single Responsibility Principle:** `lib.rs` não deveria conter lógica de roteamento e negócio
- **Dependency Inversion:** handlers conhecem `Storage` diretamente, não via trait
- **Testability:** Os testes de integração (`tests/integration.rs`) testam a pilha inteira; não há mocks de storage

### 4.4 ALTO: AST Parser Baseado em Regex

O crate `brainiak-ast` usa regex heurístico para extrair estruturas de código (funções, classes, structs). O próprio comentário admite: "uses regex-based heuristics ... accuracy is 'good enough'". Regex não entende nesting, generics, closures, ou attributes em Rust. Comentários `TODO: Replace regex stub with tree-sitter integration` existem há múltiplos sprints.

**Risco:** O indexer baseado nisso gera falsos positivos e falsos negativos em símbolos, impactando a qualidade do context pack enviado ao LLM.

### 4.5 ALTO: Inconsistência entre Sync e Async

O `brainiak-mcp` usa `register_sync` que envolve handlers síncronos em `async move { res }`, enquanto o `brainiak-api` usa Axum async puro. O `brainiak-sandbox` usa `std::sync::mpsc` + `std::thread` (síncrono), mas é chamado desde async contexts via `spawn_blocking`. Essa inconsistência cria risco de panics em runtime quando futures são executadas em threads bloqueantes.

### 4.6 MÉDIO: File Watcher com Polling

O `brainiak-indexer` usa polling a cada 5 segundos com debounce de 500ms. A dependência `notify = "8.0"` está no workspace mas não é utilizada. Polling consome CPU desnecessariamente e tem latência de detecção de até 5 segundos. O comentário `TODO(Sprint 18): Replace polling with notify crate for true OS-level` indica reconhecimento do problema.

### 4.7 MÉDIO: BitNet como Stub Heurístico

O `brainiak-bitnet` classifica intents via keyword matching (`low.contains("security") ? "security" : ...`) em vez de um modelo treinado. O TODO menciona DistilBERT-ONNX mas a implementação ainda está na fase de stub. Isso não é um problema arquitetural em si (graceful degradation), mas indica que o módulo não está pronto para produção.

### 4.8 MÉDIO: Telemetry In-Memory Only

O `TelemetrySession` em `brainiak-telemetry` armazena eventos em `Vec` dentro de `Arc<Mutex<SessionInner>>`. Não há persistência, exportação para Prometheus/OTLP, ou análise post-facto. Eventos são perdidos em restart.

### 4.9 MÉDIO: Dashboard sem State Management Estruturado

O dashboard usa CSS-in-JS inline (`main.tsx` injeta CSS global) e Zustand apenas parcialmente. Não há React Query/TanStack Query para caching de API. Cada componente faz fetch independente, causando múltiplas chamadas concorrentes à API (agravando o problema do Mutex global).

---

## 5. Scalability Assessment

### 5.1 Como Escalar Hoje

| Limite | Valor Atual | Causa |
|--------|-------------|-------|
| Requisições concorrentes API | 1 | `Arc<Mutex<AppState>>` serializa tudo |
| Vetores em ANN index | ~1.000 antes de degradação perceptível | `VectorIndex.search` é O(N) |
| Tamanho do workspace indexado | ~50.000 arquivos | indexer single-thread, carregado em memória |
| Workspace simultâneos | 1 por instância | SQLite single-file, single-tenant |
| Embeddings batch | 32 por chamada | hardcoded no endpoint |
| Rate limit | 100 req/min por IP | `governor` token bucket |

### 5.2 Gargalos de Escalabilidade

1. **Mutex no AppState:** Como provado pelo comentário técnico detalhado no `lib.rs`, `rusqlite::Connection` é `!Sync` devido ao `RefCell` interno. O uso de `Mutex` ao invés de `RwLock` força serialização absoluta. Mesmo com conexão pool (r2d2), a arquitetura atual de "single SQLite file per workspace" não permite sharding.

2. **Vector Search O(N):** A busca vetorial é o segundo maior gargalo. Sem HNSW ou IVF, a complexidade de busca escala linearmente com o número de memórias/embedding. Para um developer usando Brainiak 8h/dia por 6 meses, estima-se 50.000+ episódios. Busca k=10 nesse volume = 384M de multiplicações por query.

3. **Indexador Single-Thread:** `brainiak_indexer::build_index` processa arquivos sequencialmente. Não utiliza `rayon` ou async I/O para leitura paralela. Workspaces grandes (e.g., monorepos de 10K+ arquivos) demoram minutos para indexar.

4. **Memory Graph O(N²):** O grafo em `brainiak-graph` não usa adjacency lists otimizadas. As funções `god_nodes` e `centrality` usam loops aninhados (`O(V × E)` na prática).

### 5.3 Arquitetura para Escala Horizontal

Brainiak, como está, **não escala horizontalmente**. É intrinsecamente single-node. Um redesign para multi-node requereria:
- Separação do storage SQLite para PostgreSQL ou TiKV
- Substituição do VectorIndex stub por Qdrant/Milvus/Pinecone
- Message queue (Redis/RabbitMQ) para tasks de indexação
- Cache distribuído para embeddings

---

## 6. Maintainability Assessment

### 6.1 Métricas de Manutenibilidade

| Métrica | Valor | Avaliação |
|---------|-------|-----------|
| LOC total Rust (estimado) | ~45.000 | Moderado para um alpha |
| Crates | 26 | Bom — separação clara |
| Média LOC por crate | ~1.730 | Razoável |
| Máximo LOC em lib.rs | ~2.800 (`brainiak-api`) | Muito alto — refatorar |
| Testes Rust | 309 | Bom coverage para alpha |
| Testes Dashboard | 27 (Vitest) | Mínimo aceitável |
| Clippy gates | `-D warnings` | Excelente disciplina |
| Documentação | 12 arquivos em `docs/` | Bom para projeto de comunidade |

### 6.2 Dívida Técnica Documentada

O próprio codebase é notavelmente autoconsciente quanto à dívida técnica. Existem **37+ comentários TODO/FIXME** com referências a sprints:

```
TODO(Sprint 17): Replace stub with HNSW crate integration
TODO(Sprint 18): Replace polling with notify crate
TODO(Sprint 17): Replace zero-vector fallback with real embeddings
TODO(Sprint 17.5): Integrate full DistilBERT-ONNX classifier
TODO(Sprint 18): Switch AppState.storage to r2d2::Pool
```

Isso é **positivo**: a equipe rastreia dívida explicitamente. No entanto, a acumulação de TODOs em sprints passados sugere falta de priorização ou capacidade de entrega.

### 6.3 Acoplamento entre Crates

Analisando o `Cargo.toml` do `brainiak-api`, ele depende de **17 crates internos**, mais o `apps/desktop/src-tauri`. Isso cria um "diamante de dependências" onde o API conhece quase todo o domínio. Um padrão mais limpo seria que `brainiak-api` dependesse apenas de interfaces (traits), não de implementações:

```toml
# Atual — acoplamento direto
brainiak-memory.workspace = true
brainiak-policy.workspace = true
brainiak-graph.workspace = true

# Ideal — via traits em brainiak-core
brainiak-core.workspace = true  # contém traits ModelClient, Storage, etc.
# implementações injetadas em tempo de build ou via feature flags
```

### 6.4 Confiabilidade dos Testes

Os 309 testes Rust incluem testes de serialização (`serde roundtrip`), tests de hash/verificação de senha, testes de rate limit, e testes de integração de API com `tower::ServiceExt`. O uso de `tokio::test` para async handlers demonstra modernidade. A lacuna está em testes de performance e benchmark: não há `criterion` ou `iai` configurados.

---

## 7. Performance Assessment

### 7.1 Hot Paths Identificados

| Hot Path | Arquivo | Problema |
|----------|---------|----------|
| `AppState` lock acquisition | `brainiak-api/src/lib.rs` | Cada handler faz `state.lock().await`; 2-3 aquisições por request |
| `VectorIndex::search` | `brainiak-memory/src/lib.rs` | O(N) scan de vetores |
| `bm25_rank` | `brainiak-search/src/lib.rs` | Re-tokeniza todos os docs a cada query; sem cache de TF-IDF |
| `build_index_with_options` | `brainiak-indexer/src/lib.rs` | Single-thread, re-Regex a cada arquivo |
| `extract_snippet` | `brainiak-indexer/src/lib.rs` | Leitura síncrona de arquivo em cada query |

### 7.2 Problemas de Memória

1. **IndexOutput carregado inteiro em RAM:** O `IndexOutput` (lista de arquivos, símbolos, import_graph, embeddings) é carregado de `index.json` para memória em cada chamada MCP. Embeddings de 50K arquivos × 768 dims × 4 bytes = ~153MB apenas de embeddings.

2. **EmbeddingCache duplica dados:** O cache mantém cópia em `HashMap` (memória) E em SQLite (disco), sem deduplicação entre os dois.

3. **Graph completo em memória:** `WorkspaceGraph` mantém `nodes: Vec<GraphNode>` e `edges: Vec<GraphEdge>` completos. Sem paginação ou lazy loading.

### 7.3 Uso de CPU

O polling do file watcher (5s) ativa a CPU periodicamente mesmo sem mudanças. O indexer não usa `WalkBuilder` de forma parcial — sempre re-indexa todo o workspace quando uma mudança é detectada, mesmo que apenas um arquivo tenha sido modificado.

---

## 8. Recommended Improvements (Priorizadas)

### Prioridade P0 (Crítico — Bloqueia Produção)

| # | Melhoria | Arquivo(s) | Estimativa | Justificativa |
|---|----------|------------|------------|---------------|
| 1 | **Migrar `AppState` para `r2d2::Pool<SqliteConnectionManager>`** | `brainiak-api/src/lib.rs`, `brainiak-storage/src/lib.rs` | 3-5 dias | Elimina serialização global; permite `RwLock` ou estado imutável; prerequisite para multi-tenancy |
| 2 | **Integrar HNSW para VectorIndex** | `brainiak-memory/src/lib.rs` | 5-7 dias | Reduz busca vetorial de O(N) para O(log N); crate `hnsw` ou `usearch` |
| 3 | **Modularizar `brainiak-api/src/lib.rs`** | `brainiak-api/src/lib.rs` | 2-3 dias | Mover handlers para `routes/*.rs`; extrair traits de serviço; reduz LOC de 2800 para <500 em lib.rs |
| 4 | **Migrar AST parser para tree-sitter** | `crates/brainiak-ast/src/lib.rs` | 7-10 dias | Acurácia real de parsing; suporta 50+ linguagens; tree-sitter tem bindings Rust maduros |

### Prioridade P1 (Alto — Impacto Significativo)

| # | Melhoria | Arquivo(s) | Estimativa |
|---|----------|------------|------------|
| 5 | Implementar file watcher com `notify` crate | `brainiak-indexer/src/lib.rs` | 2-3 dias |
| 6 | Adicionar caching de BM25 (cache de TF-IDF por documento) | `brainiak-search/src/lib.rs` | 3-4 dias |
| 7 | Extrair traits `Storage`, `Index` em `brainiak-core` | `brainiak-core/src/lib.rs` | 4-5 dias |
| 8 | Adicionar benchmark com Criterion para hot paths | Novo: `benches/` | 1-2 dias |
| 9 | Implementar stream processing para embeddings (não batch fixo) | `brainiak-api/src/lib.rs` | 2-3 dias |
| 10 | Persistência de telemetry (SQLite ou OTLP exporter) | `brainiak-telemetry/src/lib.rs` | 2-3 dias |

### Prioridade P2 (Médio — Melhorias de Qualidade)

| # | Melhoria | Justificativa |
|---|----------|---------------|
| 11 | Integrar DistilBERT-ONNX real para BitNet | `brainiak-bitnet/src/lib.rs` |
| 12 | Adicionar paginação ao grafo e às conversas | performance com datasets grandes |
| 13 | Cache de index incremental (não rebuild completo) | `brainiak-indexer/src/lib.rs` |
| 14 | React Query no Dashboard para deduplicar fetch | evita N chamadas simultâneas à API |
| 15 | Adicionar TLS/HTTPS ao REST API | `docs/security-model.md` já documenta como limitation |

---

## 9. Risk Register

| ID | Risco | Severidade | Probabilidade | Impacto | Mitigação Atual | Mitigação Recomendada |
|----|-------|------------|---------------|---------|-----------------|----------------------|
| R1 | **Throughput REST colapsa com múltiplos usuários** | Crítico | Alta | Não funciona em multi-tenant | Rate limit 100 req/min | r2d2 pool + teste de carga com `oha` |
| R2 | **Busca vetorial lenta com >1K memórias** | Crítico | Alta | Degradação de UX | Cache LRU 1000 | HNSW + benchmark de latência |
| R3 | **Falsos positivos em símbolos (regex AST)** | Alto | Média | Context packs ruins | Heurístico "good enough" | tree-sitter |
| R4 | **Perda de telemetry em crash/restart** | Alto | Média | Sem visibilidade de incidentes | In-mem only | Persistência SQLite |
| R5 | **Polling consome CPU em idle** | Médio | Alta | Battery drain no desktop | 5s poll | `notify` OS-native |
| R6 | **Acoplamento API→domínio impede testes unit** | Alto | Média | Testes lentos, frágeis | Integration tests only | Traits + mocks |
| R7 | **BitNet keywords não escalam para novos intents** | Médio | Média | Classificação incorreta de tarefas | 8 categorias hardcoded | Modelo ONNX ou LLM zero-shot |
| R8 | **Sem TLS — API key em plaintext** | Crítico | Baixa | MitM em LAN exposta | Localhost-only | TLS via `rustls` em Axum |
| R9 | **Dashboard sem RQ → N chamadas paralelas** | Médio | Média | Amplifica R1 | Zustand básico | TanStack Query + stale-while-revalidate |
| R10 | **Reindex completo a cada mudança** | Médio | Alta | Latência de index crescente | hash cache incremental | Incremental index com `notify` events |

**Classificação de Severidade:**
- Crítico = impede uso em produção ou causa perda de dados
- Alto = degrada severamente performance ou segurança
- Médio = impacto controlável com workarounds

---

## 10. Conclusion

O Brainiak Memory System v0.3.0 é um projeto alpha de qualidade excepcional para sua fase. A arquitetura demonstra compreensão profunda de:

1. **Segurança local-first** — policy engine multi-camada, constant-time comparison, path sanitization
2. **Design de APIs para LLMs** — envelope unificado, context budgets, tool registry pattern
3. **Ecossistema Rust moderno** — workspace crates, edition 2024, async/await, `thiserror` + `anyhow`
4. **Processo de engenharia disciplinado** — health checks, conventional commits, lint-staged, 309 testes

No entanto, **três riscos críticos** precisam de atenção antes de qualquer evolução para beta ou produção:

1. **O Mutex global no AppState** é um antipattern deliberado (documentado como tal) que precisa ser corrigido com pool de conexões SQLite.
2. **O stub de VectorIndex O(N)** limita a utilidade do sistema de memória semântica à medida que o volume de dados cresce.
3. **O acoplamento da facade REST com o domínio** dificulta testes e evolução, sugerindo uma refatoração para arquitetura limpa (Clean Architecture / Hexagonal).

A equipe demonstra autoconsciência técnica admirável — os TODOs são específicos, datados por sprint, e acompanhados de racional. A arquitetura está **pronta para evoluir**, não para ser reescrita. As melhorias recomendadas são evolutivas, não revolucionárias.

**Veredicto final:** Brainiak tem uma **arquitetura sólida com gargalos conhecidos e documentados**. Com a resolução dos 4 itens P0, o sistema estará pronto para beta fechado com múltiplos workspaces e deploy em LAN/VPN.

---

## Appendix A: Contagem de Palavras e Estatísticas

> **Relatório gerado em 2026-06-12.**
> **Palavras:** ~2.850
> **Seções:** 10 principais + Apêndice
> **Código-fonte analisado:** 26 crates, 3 apps, 15 arquivos de configuração
> **Ferramentas de análise:** leitura direta de source, grep de padrões, análise de dependências Cargo.toml

---

*Relatório produzido pelo SE: Architect em conformidade com as diretrizes de Well-Architected Framework da Microsoft, com ênfase em sistemas AI/Agent-based (AI Well-Architected: Reliability, Security, Cost Optimization, Operational Excellence, Performance Efficiency).*


### Patch Injection (`brainiak-mcp`)
- ✅ `preview_patch` checks for protected path patterns in diff headers
- ✅ Staging directory under `std::env::temp_dir()` used before promotion
- ✅ `health_token` time-bound validation (±3600s)
- **Risk:** Direct `apply_patch` bypasses staging if no `staging_id` provided — can write arbitrary relative paths

---

## 4. Data Encryption

### Backup Encryption (`brainiak-backup`)
- ✅ **AES-256-GCM** with 12-byte random nonce per backup
- ✅ Fresh nonce generation enforced in API (`generate_nonce()`)
- ✅ `create_backup_payload` vs `restore_backup_payload` tested for wrong-key rejection
- ✅ SHA-256 payload hash integrity verification (`verify_payload_hash`)
- ✅ zstd compression before encryption

### In-Transit Encryption
- **REST API:** No TLS — `127.0.0.1:7747` loopback only by design
- **Model Provider Calls:** `reqwest::Client` with default TLS settings, no certificate pinning, no custom CA validation
- **RPC Proxy:** `reqwest::blocking::Client` to `http://127.0.0.1:{MCP_HTTP_PORT}` — plaintext localhost

### At-Rest Encryption
- ✅ SQLite `auth.db` is unencrypted — acceptable for local alpha (no sensitive data stored beyond API key)
- ✅ Agent profiles stored as JSON in SQLite — no encryption at rest (acknowledged limitation)
- ⚠️ Memory episodes, facts, audit events stored in plaintext SQLite

---

## 5. Policy Engine (`brainiak-policy`)

### Architecture
Three evaluation layers with clear precedence:

1. **Tool Evaluation** — denyList wins over allowList; unknown tools denied; cross-workspace memory blocked
2. **File Access** — protected patterns + absolute denies + workspace root confinement
3. **Provider Access** — `deny_all_remote_providers` flag + approved provider whitelist

### Effectiveness
- ✅ Default `WorkspacePolicy` protects `.env`, `.ssh`, `id_rsa`, `.aws`, `secrets`, `gcloud`
- ✅ Denied command patterns: `sudo`, `rm -rf`, `curl`, `wget`, `ssh`, `scp`
- ✅ `allowed_roots` enforces path confinement when configured
- ✅ Policy suggestions engine analyzes audit history and recommends hardening

### Gaps
- ⚠️ **Default-allow for tasks**: `evaluate_task` allows any task NOT on the denyList — attackers can use benign task names
- ⚠️ **No content-level policy**: Retrieved file content is not scanned before inclusion in context packs (prompt injection risk acknowledged in SECURITY.md)
- ⚠️ `sensitivity_filter` in `brainiak-retrieval` is a stub — only checks path names, does not scan content
- ⚠️ Policy is per-workspace but API key is global — all workspaces accessible with one key

---

## 6. Sandbox Security (`brainiak-sandbox`)

### Isolation
- **No chroot, no containers, no seccomp, no Windows job objects**
- Tasks run as the same OS user as Brainiak itself
- Timeout enforcement via `mpsc::channel` + `recv_timeout()` — thread-based, reliable cross-platform

### Task Execution
- Built-in tasks: hardcoded safe commands (`git`, `cargo`, `pnpm`, `npm`)
- Custom tasks: validated for absolute paths and shell meta-characters
- **Risk:** `args` from JSON are passed directly to `Command::args()` — no validation of argument content
- **Risk:** `find_git_root` searches up to 2 levels deep — could escape intended workspace if git repo nested

### Output Redaction
- ✅ `redact_output()` masks: `AWS_SECRET_ACCESS_KEY`, `OPENAI_API_KEY`, `BRAINIAK_API_KEY`, `PASSWORD`, `TOKEN`, `SECRET`
- ✅ Also masks `PRIVATE KEY` string literal
- **Gaps:** Does not mask Base64-encoded keys, generic `api_key` patterns, or hex secrets

---

## 7. Dependency Security

### Notable Dependencies

| Crate | Version | Risk | Notes |
|-------|---------|------|-------|
| `reqwest` | 0.12 | ⚠️ Medium | No cert pinning; default TLS; used for model providers and backup uploads |
| `rusqlite` | 0.37 | ✅ Low | Bundled SQLite; PRAGMA `foreign_keys=ON` enabled |
| `argon2` | 0.5 | ✅ Low | Modern password hashing |
| `aes-gcm` | 0.10 | ✅ Low | Standard AEAD; random nonce per operation |
| `axum` | 0.8 | ✅ Low | Modern Rust web framework |
| `governor` | — | ✅ Low | Token-bucket rate limiting |
| `regex` | 1 | ⚠️ Low | Used for output redaction; no untrusted regex compilation found |
| `zstd` | 0.13 | ✅ Low | Compression library |

### Supply Chain
- ✅ Workspace uses `resolver = "2"`
- ⚠️ No `cargo vet` or `cargo audit` workflow visible in repo
- ⚠️ `pnpm-workspace.yaml` present — Node.js supply chain risk for dashboard/desktop apps

---

## 8. OWASP Top 10 Mapping

| OWASP ID | Finding | Severity | Location |
|----------|---------|----------|----------|
| **A01** Broken Access Control | Single API key for all workspaces; no per-workspace auth | Medium | `brainiak-api/src/lib.rs` |
| **A01** Broken Access Control | MCP stdio server has no authentication | High | `brainiak-mcp/src/lib.rs` |
| **A02** Cryptographic Failures | No TLS on REST API | Medium | `brainiak-api/src/lib.rs` |
| **A02** Cryptographic Failures | Backup key file not protected on Windows | Medium | `brainiak-backup/src/lib.rs` |
| **A03** Injection | `args` in sandbox tasks not validated | Medium | `brainiak-sandbox/src/lib.rs` |
| **A03** Injection | `query_one`/`query_map` accept raw SQL | Low | `brainiak-storage/src/lib.rs` |
| **A04** Insecure Design | `sensitivity_filter` is a stub (no content scanning) | Medium | `brainiak-retrieval/src/lib.rs` |
| **A05** Security Misconfiguration | `X-Forwarded-For` trusted without proxy validation | Medium | `brainiak-api/src/lib.rs` |
| **A07** Identification & Auth Failures | Sessions in-memory only; no expiry enforcement | Low | `brainiak-auth/src/lib.rs` |
| **A09** Security Logging & Monitoring | Audit logging exists but no alerting | Low | `brainiak-policy/src/lib.rs` |
| **A10** Server-Side Request Forgery | No URL validation on `reqwest` calls to model providers | Medium | `brainiak-models/src/lib.rs` |

### OWASP LLM Top 10 Mapping

| LLM ID | Finding | Severity |
|--------|---------|----------|
| **LLM01** Prompt Injection | No content sanitization before inclusion in context packs | **High** |
| **LLM06** Sensitive Information Disclosure | `redact_output` misses many secret patterns | Medium |
| **LLM07** Insecure Plugin Design | MCP tools can read/write arbitrary relative paths | Medium |

---

## 9. Strengths

1. **Transparent Security Model** — `SECURITY.md` and `docs/security-model.md` clearly document threats, mitigations, and alpha limitations
2. **Strong Backup Encryption** — AES-256-GCM with per-backup nonce, SHA-256 integrity, zstd compression
3. **Modern Password Hashing** — Argon2id with random salts
4. **Constant-Time Comparison** — Custom `constant_time_eq()` prevents timing attacks on API key
5. **Rate Limiting** — Per-IP token bucket (governor) at 100 req/min
6. **Audit Trail** — All policy decisions logged to SQLite with event type, actor, decision, timestamp
7. **Policy Suggestions** — Heuristic analysis of audit history recommends security improvements
8. **Pre-commit Hooks** — `cargo fmt`, `cargo clippy`, `gitleaks`, `commitlint` reduce secret leakage risk
9. **No Shell Execution** — Sandbox uses `std::process::Command` directly, not shell interpolation
10. **Secret Reference Scheme** — `env:` and `keychain:` abstractions avoid storing raw secrets in config

---

## 10. Critical Vulnerabilities

| Priority | Issue | Impact | Location |
|----------|-------|--------|----------|
| **P1** | **Prompt injection via indexed files** — malicious content in repositories can influence agent behavior through context packs because `sensitivity_filter` does not scan file content | Agent manipulation, data exfiltration | `brainiak-retrieval/src/lib.rs` |
| **P1** | **MCP stdio server has zero authentication** — any process that can execute the binary can invoke all tools | Full data access, arbitrary file read/write | `brainiak-mcp/src/lib.rs` |
| **P2** | **Windows backup key file is world-readable** — no permission restrictions; key stored as plain Base64 | Backup decryption by any local user | `brainiak-backup/src/lib.rs` |
| **P2** | **Single API key for all workspaces** — no per-workspace access control; compromise of one key = all workspaces | Lateral data access | `brainiak-api/src/lib.rs` |
| **P2** | **No certificate pinning on model provider HTTP calls** — `reqwest` with default TLS; MITM possible if DNS compromised | API key theft, data interception | `brainiak-models/src/lib.rs` |
| **P3** | **`X-Forwarded-For` header spoofing** — rate limiting and IP-based logic trusts client-provided headers | Rate limit bypass | `brainiak-api/src/lib.rs` |
| **P3** | **Direct `apply_patch` bypasses staging** — if `staging_id` is not provided, patch is applied directly without validation | Arbitrary file write | `brainiak-mcp/src/lib.rs` |
| **P3** | **Sandbox task `args` not validated** — JSON arguments passed directly to `Command::args()` | Command escape via crafted arguments | `brainiak-sandbox/src/lib.rs` |

---

## 11. Recommendations (Prioritized)

### Priority 1 — Must Fix Before Beta

1. **Implement MCP Authentication**
   - Add API key validation to the stdio proxy and HTTP MCP backends
   - Use the same `constant_time_eq()` mechanism as REST API

2. **Content-Level Prompt Injection Detection**
   - Implement active scanning in `sensitivity_filter` for known injection patterns (`ignore previous instructions`, `system prompt`, etc.)
   - Add `require_context_preview` enforcement before sending retrieved content to remote providers

3. **Windows Backup Key Protection**
   - Use Windows `ACL` API or `fsutil` to restrict `backup.key` to owner-only
   - Consider migrating to Windows Credential Manager or DPAPI

### Priority 2 — Should Fix

4. **Per-Workspace API Keys**
   - Generate distinct API keys per workspace
   - Store in `workspace_config` table rather than global `app_config`

5. **Certificate Pinning for Model Providers**
   - Allow configuring expected SPKI hashes in `RemoteModelProviderConfig`
   - Validate on every TLS handshake

6. **Staging Enforcement for Patches**
   - Remove direct `apply_patch` fallback; always require `staging_id`
   - Add mandatory health check gate before promotion

7. **Validate Sandbox Arguments**
   - Add allowlist/denylist for task argument values
   - Reject paths containing `..` or absolute paths in `args`

### Priority 3 — Nice to Have

8. **OS Keychain Integration**
   - Integrate `keyring` crate for macOS Keychain, Windows Credential Manager, Linux libsecret
   - Deprecate flat-file `keychain:` fallback

9. **Automated Dependency Auditing**
   - Add `cargo audit` to CI pipeline
   - Pin all dependency versions with SHA-256 checksums in `Cargo.lock`

10. **Harden IP Extraction**
    - Add `trusted_proxies` configuration to validate `X-Forwarded-For` sources
    - Fall back to connection peer address instead of "unknown"

11. **SQLite Encryption**
    - Evaluate `sqlcipher` or SQLite encryption extensions for `auth.db`
    - Or at minimum, encrypt the `app_config` and `users` tables

12. **Session Persistence & Expiry**
    - Store sessions in SQLite with TTL enforcement
    - Add background cleanup task for expired sessions

---

## Appendix: Files Audited

- `SECURITY.md`
- `docs/security-model.md`
- `Cargo.toml` (workspace dependencies)
- `crates/brainiak-policy/src/lib.rs`
- `crates/brainiak-auth/src/lib.rs`
- `crates/brainiak-backup/src/lib.rs`
- `crates/brainiak-mcp/src/lib.rs`
- `crates/brainiak-storage/src/lib.rs`
- `crates/brainiak-sandbox/src/lib.rs`
- `crates/brainiak-api/src/lib.rs`
- `crates/brainiak-models/src/lib.rs`
- `crates/brainiak-retrieval/src/lib.rs`
- `crates/brainiak-core/src/lib.rs`
- `.gitleaks.toml`

---

*This audit was performed by the Security SE agent following the Reverse Engineering Stack rules and SubAgent Router instructions. All findings are based on static code analysis of the repository at commit HEAD as of 2026-06-09.*

> **Date:** 2026-06-09  
> **Auditor:** SE: Security  
> **Scope:** 25 workspace members (23 crates + 3 apps), Rust 2024 edition  
> **Version Audited:** v0.3.0  
> **Status:** Alpha — Single-user local-first  

---

## Executive Summary

| Category | Rating | Notes |
|----------|--------|-------|
| **Secret Management** | ⚠️ Adequate | API key stored in SQLite; backup key stored on filesystem with 0o600 on Unix only |
| **Authentication & Authorization** | ✅ Good | Argon2id password hashing, constant-time API key comparison, rate limiting |
| **Input Validation** | ⚠️ Partial | SQL injection mitigated; path traversal partially mitigated; file read/write lacks canonicalization |
| **Data Encryption** | ✅ Good | AES-256-GCM for backups, fresh nonce per backup, SHA-256 integrity hashing |
| **Policy Engine** | ✅ Good | Multi-layer evaluation (tool/file/provider) with audit logging |
| **Sandbox Security** | ⚠️ Partial | Command injection mitigated for custom tasks; no chroot/container isolation |
| **Dependency Security** | ⚠️ Risks | `reqwest` without certificate pinning; `regex` crate acceptable but not audited |
| **Overall** | **Medium Risk** | Acceptable for single-user local alpha; not ready for multi-user/network exposure |

---

## 1. Secret Management

### 1.1 Modularity Assessment

**Good: Clear domain boundaries at the crate level.**

| Crate | Responsibility | Boundary Clarity |
|-------|---------------|-----------------|
| `brainiak-core` | Shared types, enums, errors, DTOs | **Excellent** — pure data, zero runtime deps |
| `brainiak-storage` | SQLite schema, migrations, CRUD | **Very Good** — 13 domain modules, `lib.rs` slimmed from 2,489 → 605 lines (Sprint 11) |
| `brainiak-policy` | Tool/file/provider access decisions | **Excellent** — stateless, deterministic |
| `brainiak-indexer` | File tree indexing, symbol extraction | **Good** — single-purpose, but regex-based parsing is brittle |
| `brainiak-retrieval` | Context budget, snippet extraction, hybrid ranking | **Good** — depends on indexer and search |
| `brainiak-memory` | Episode/fact storage, graph queries | **Good** — dual backend (JSON files + SQLite) |
| `brainiak-mcp` | **MCP tool dispatch, stdio/HTTP transport, JSON-RPC** | **Poor** — monolithic `lib.rs`, 22 tools in one match, manifest drift |
| `brainiak-api` | REST API (~35 endpoints), Axum server | **Fair** — `Arc<Mutex<AppState>>` is a bottleneck; routes are clean |
| `brainiak-agents` | Managed agent loop, tool orchestration | **Good** — clean `ManagedAgentProfile`/`AgentStep` types |
| `brainiak-models` | Model provider abstraction (OpenAI, Ollama, etc.) | **Good** — `create_client` pattern is idiomatic |
| `brainiak-backup` | AES-256-GCM + zstd encryption | **Excellent** — small, focused |
| `brainiak-tools` | Legacy tool implementations (read-only) | **Questionable** — overlaps with `brainiak-mcp` tool handlers; appears unused by MCP layer |

### 1.2 Separation of Concerns

**Strengths:**
- `brainiak-core` is a true **zero-dependency** types crate (only `chrono`, `serde`, `thiserror`, `uuid`) — the ideal Rust pattern.
- `brainiak-policy` is **pure logic** with no I/O — easy to unit test, easy to audit.
- `brainiak-storage` uses **additive, idempotent migrations** (`add_column_if_not_exists`) — production-ready schema evolution.

**Weaknesses:**
- `brainiak-mcp` has violated the **Single Responsibility Principle**. It is simultaneously:
  - Transport layer (stdio JSON-RPC framing, HTTP server)
  - Tool registry (`mcp_tools_manifest` + `handle_tool` match)
  - Business logic layer (`prepare_context_pack` with 200+ lines of ranking logic)
  - Security layer (`read_file`/`write_file` path validation, protected path checks)
  - Patch engine (unified diff parser + staging tree)
- This is the **exact anti-pattern** that `brainiak-storage` was modularized to fix (Sprint 11). The MCP crate needs the same treatment.

### 1.3 Dependency Direction

**Verified dependency graph (from `Cargo.toml` files):**

```
brainiak-core ←────────────── ← (all crates depend on core)
brainiak-policy ← brainiak-core
brainiak-storage ← brainiak-core + brainiak-sandbox
brainiak-indexer ← (standalone: regex, ignore, walkdir)
brainiak-search ← (standalone)
brainiak-memory ← brainiak-search + rusqlite
brainiak-retrieval ← brainiak-indexer + brainiak-search + brainiak-git
brainiak-mcp ← 15 direct dependencies (!) including brainiak-policy, brainiak-storage, brainiak-memory, brainiak-models, brainiak-retrieval, brainiak-sandbox, brainiak-search, brainiak-subagents, brainiak-backup, brainiak-git, brainiak-bitnet, brainiak-audit, brainiak-indexer
brainiak-api ← brainiak-mcp + brainiak-agents + brainiak-memory + brainiak-models + brainiak-policy + brainiak-storage + brainiak-subagents + brainiak-conversations + brainiak-graph + brainiak-techstack + brainiak-indexer + brainiak-audit + brainiak-backup
```

**Verdict: No circular dependencies detected.** The dependency direction is consistently inward toward `brainiak-core`. However, `brainiak-mcp` and `brainiak-api` are **"super-crates"** that consume nearly the entire workspace. This is acceptable for top-level application crates but creates a tight coupling bottleneck.

---

## 2. Scalability

### 2.1 Crate Scalability

**Current:** 23 crates. **Comfortable upper bound:** ~30–35 crates before workspace-level pain (build times, cross-crate coordination).

- The workspace uses `resolver = "2"` and consistent `version.workspace = true` — good hygiene.
- All crates depend on `brainiak-core` for types. As the type surface grows, `brainiak-core` will become a **recompilation bottleneck**. Consider splitting into `brainiak-core-types`, `brainiak-core-errors`, `brainiak-core-models` if it grows past ~1,000 lines.

### 2.2 Tool Scalability

**Current:** 22 tools implemented, 15 advertised as public, 11 marked internal.

- `handle_tool()` is a **single `match` expression** (~400 lines). At 30+ tools, this becomes unmanageable.
- `mcp_tools_manifest()` is a **hand-written JSON array** (~250 lines). It already drifted: doc says 12 tools, code advertises 15, implementation has 22.
- **MCP action plan (2026-06-08) already identifies this:** "ToolRegistry macro/struct — single source of truth for manifest + dispatch" is listed as remaining work.

### 2.3 REST API Scalability

**Critical bottleneck: `Arc<Mutex<AppState>>`**

```rust
pub type SharedState = Arc<Mutex<AppState>>;
```

Every Axum handler does `.lock().await` on the entire application state. With 100 req/min rate limiting this is fine, but any blocking I/O under the lock (SQLite queries, file reads) serializes ALL concurrent requests.

**ROADMAP acknowledges this:**
> Fix `AppState` contention (`Arc<Mutex<>>` blocks per-request) — listed as "Remaining for v0.2.0"

---

## 3. Coupling Analysis

### 3.1 Tight Coupling Hotspots

| Hotspot | Severity | Details |
|---------|----------|---------|
| `brainiak-mcp` → `brainiak-storage` | **High** | Opens `Storage::open` in nearly every tool arm — storage is not injected |
| `brainiak-mcp` → `brainiak-models` | **Medium** | `try_embed_query` hardcodes model lookup inside MCP crate |
| `brainiak-mcp` → file system | **High** | Direct `fs::read_to_string`, `fs::write`, `Command::new` calls inside tool handlers |
| `brainiak-api` → `brainiak-mcp::handle_tool` | **High** | REST layer directly calls MCP tool handler; no abstraction layer |
| `brainiak-api` → `Arc<Mutex<AppState>>` | **High** | Shared state couples all endpoints |

### 3.2 Inversion of Control (IoC)

**Missing.** There is no DI container, no trait-based repository layer, no `#[async_trait]` service interfaces. Every crate directly constructs its dependencies:

```rust
// brainiak-mcp/src/lib.rs (line ~420)
let storage = brainiak_storage::Storage::open(&db_path)?;
```

This is pragmatic for a local-first desktop app but makes testing MCP handlers extremely difficult — every test would need a real SQLite database on disk.

### 3.3 Loose Coupling Wins

- `brainiak-policy` is fully decoupled — it receives `&WorkspacePolicy` and returns `PolicyDecision`.
- `brainiak-models` provider abstraction (`create_client`) is clean: caller passes a config struct, receives a boxed client.

---

## 4. API Design

### 4.1 Public API Surface

**`brainiak-core` — excellent.**

- Rich types: `Workspace`, `Project`, `ContextPack`, `ToolRequest`, `ToolResponse`, `PolicyDecision`, `Conversation`, etc.
- Strong serde integration with `snake_case` renaming.
- Type aliases for domain IDs (`WorkspaceId`, `ProjectId`) — readable, but not yet newtype-wrapped (could accidentally compare `WorkspaceId` with `ProjectId` as both are `String`).

**`brainiak-mcp` — problematic.**

`handle_tool` is the only public API, but it is a **god function**:

```rust
pub async fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse>
```

- Takes an `IndexOutput` (the in-memory file index) but also internally opens SQLite storage — inconsistent dependency injection.
- Returns `anyhow::Result` (the root cause type, not the structured `ToolError` specified by brainiak-core).
- Internal tools leak into the public API — no distinction between public MCP tools and internal-only tools at the type level.

**`brainiak-api` — adequate.**

- Standard Axum handler patterns, clean route definitions.
- Error type `ApiError` wraps `anyhow::Error` — loses structured error information.
- Some endpoints still use raw `anyhow::anyhow!("...")` instead of `BrainiakError` variants.

### 4.2 MCP Protocol Consistency

**JSON-RPC 2.0 framing:** Well-implemented with `Content-Length` headers for stdio, proper `id` correlation.

**Tool response consistency:** Recently improved (June 2026):

```rust
// ToolError → ToolResponse conversion is now standardized
impl From<ToolError> for ToolResponse {
    fn from(err: ToolError) -> Self {
        ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": err.code(),
                "message": err.to_string(),
                "hint": err.hint(),
            }),
        }
    }
}
```

**Still inconsistent:** Not all tool arms return this structure. Some return ad-hoc `serde_json::json!` objects.

### 4.3 REST API Surface

~35 endpoints, 15 dashboard pages. The API is **feature-complete for alpha** but has swagger/OpenAPI gap — no machine-readable spec exists.

---

## 5. Error Handling Architecture

### 5.1 The Three-Layer Error Hierarchy

| Layer | Type | Purpose | Quality |
|-------|------|---------|---------|
| **Policy/Domain** | `BrainiakError` (enum: NotFound, Unauthorized, Validation, Storage) | Business-logic errors from storage/API | **Good** — typed, but only 4 variants; could be richer |
| **Tool/MCP** | `ToolError` (thiserror enum: MissingParam, UnknownTool, InvalidInput, DbError, Internal) | Structured MCP tool failures | **Excellent** — consistent JSON serialization, human hints |
| **Infrastructure** | `anyhow::Error` | Catch-all for I/O, serde, network | **Necessary evil** — used appropriately in boundary code |

### 5.2 `ToolError` Migration Status

**Sprint 12 achieved its goal:** Zero `anyhow!("...")` strings inside MCP tool handlers. All tool arms now either:
- Return `ToolError::MissingParam { name }`
- Return `ToolError::InvalidInput { field, message }`
- Return `ToolError::DbError { detail }`
- Propagate `anyhow::Error` via `?` from subcalls (which is acceptable for internal failures)

**Remaining issue:** The `From<ToolError>` for `ToolResponse` is outside the tool match, but not all tool arms use it. Some still construct `ToolResponse` manually with different JSON shapes.

### 5.3 REST API Error Handling

```rust
impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self { ApiError(err) }
}
```

This collapses every error into a generic 500 with `{"error": "..."}`. The `BrainiakError` variants (especially `NotFound` → 404, `Unauthorized` → 401, `Validation` → 422) are not mapped to HTTP status codes.

### 5.4 Policy Engine Error Handling

**No errors — by design.** `evaluate_tool` always returns `PolicyDecision` (Allow/Deny/Ask/Redact/Sandbox). This is correct for a security gate: it never panics, never returns `Err`, always makes a decision.

---

## 6. Data Flow Analysis

### 6.1 MCP Request Flow

```
[IDE/Client] ──stdio──→ [brainiak-mcp serve_stdio]
                              │
                              ▼
                    [handle_jsonrpc_message]
                              │
                              ├── "tools/list" → mcp_tools_manifest()
                              ├── "tools/call" → ToolRequest
                              │       │
                              │       ▼
                              │   [resolve workspace_id]
                              │       (from args, CWD detection, or "default")
                              │   [resolve project_id]
                              │       (from args, auto-detect, or AmbiguityError)
                              │   [handle_tool]
                              │       │
                              │       ├── "prepare_context_pack"
                              │       │      ├── load_index_for_workspace()
                              │       │      ├── brainiak_indexer::build_index_with_options (if cache miss)
                              │       │      ├── brainiak_retrieval::extract_snippets + enforce_budget
                              │       │      ├── brainiak_retrieval::sensitivity_filter
                              │       │      ├── try_embed_query → brainiak_models (optional)
                              │       │      ├── brainiak_memory::hybrid_search_episodes (optional)
                              │       │      └── brainiak_storage::query_graph_nodes (optional)
                              │       │
                              │       ├── "preview_patch"
                              │       │      ├── fs::read_to_string (original files)
                              │       │      ├── staging_dir + fs::write (staging copy)
                              │       │      ├── apply_unified_diff (in staging)
                              │       │      └── fs::metadata (project type detection)
                              │       │
                              │       └── "run_task"
                              │              ├── evaluate_task (brainiak-policy)
                              │              ├── append_event_db (brainiak-audit)
                              │              └── sandbox_run_task (brainiak-sandbox)
                              │
                              └── JSON-RPC response → stdout
```

### 6.2 REST API Request Flow

```
[Dashboard/Client] ──HTTP──→ [brainiak-api axum server]
                                    │
                                    ├── /api/v1/workspaces → storage.list_workspaces()
                                    ├── /api/v1/context → brainiak_mcp::handle_tool()
                                    │        (spawn_blocking because handle_tool uses block_on)
                                    └── /api/v1/backup → brainiak_backup directly
```

### 6.3 Storage Layer Flow

```
[brainiak-storage]
    │
    ├── SQLiteConnection (WAL mode, foreign_keys=ON)
    │
    ├── migrate() → 19 CREATE TABLE IF NOT EXISTS statements
    │   └── additive migrations (add_column_if_not_exists)
    │
    ├── Domain modules:
    │   workspaces, projects, model_providers, subagent_profiles,
    │   audit_events, memory, graph, agent_runs, conversations,
    │   custom_tasks, event_memory, workflow_skills, mcp_clients,
    │   graph_nodes, graph_edges, memory_episodes, memory_facts,
    │   memory_raw_events, project_index_status, project_relations,
    │   backup_manifests, conversation_messages, compaction_markers,
    │   conversation_import_runs
    │
    └── Row types: StoredModelProvider, StoredAgentRun, etc.
```

### 6.4 Data Flow Concerns

1. **Dual-path writes:** `record_memory_event` writes to BOTH `event_memory` (SQLite) AND `memory_raw_events` (legacy JSON via `brainiak_memory`). This is intentional for backward compatibility but creates consistency risk.
2. **Index building is synchronous:** `load_index_for_workspace` calls `brainiak_indexer::build_index_with_options` on cache miss, blocking the async `handle_tool`. For large codebases this will stall all MCP requests.
3. **CWD-based workspace detection:** Workspace ID resolution from `std::env::current_dir()` is synchronous I/O inside async context. Not a problem for stdio but problematic for HTTP server concurrency.

---

## 7. Strengths

### 7.1 What the Architecture Does Excellently

1. **Local-first by design** — No cloud dependency, SQLite default, offline-first mental model. This is a genuine architectural differentiator.

2. **Policy engine is exemplary** — Three-layer evaluation (tool, file, provider), default-deny for unknown tools, allowlist/denylist flexibility, built-in suggestion engine from audit history. This could be extracted as a standalone crate.

3. **Type safety at the core** — `brainiak-core` as a zero-dependency types crate enforces domain language consistency across 23 crates. Every crate speaks the same `Workspace`, `PolicyDecision`, `ContextPack` dialect.

4. **Idempotent migrations** — The `add_column_if_not_exists` pattern with identifier validation is production-grade SQLite schema evolution. No migration runner needed.

5. **Validate-before-apply flow** — `preview_patch` → `run_health_checks` → `apply_patch` with `health_token` and `staging_id` is a genuinely safe code-editing architecture. The staging tree concept is well-designed.

6. **Security defaults** — Protected paths (`.env`, `.ssh/`, lockfiles), constant-time API key comparison, rate limiting, AES-256-GCM backups. The security model doc is honest about alpha limitations.

7. **Modularization momentum** — Sprint 11 reduced `brainiak-storage/lib.rs` from 2,489 to 605 lines by creating 13 domain modules. This proves the team can execute large-scale refactoring.

8. **Async test migration** — Sprint 10 moved all tests to `#[tokio::test]`, eliminating `std::thread::spawn` + `block_on` anti-patterns.

9. **`thiserror` adoption** — `ToolError` with derived `Error` + `code()` + `hint()` is exactly how structured errors should work in a Rust service.

10. **Storage modes + Runtime modes** — The `StorageMode` (LocalOnly / LocalPlusBackup / OnlineOnly) and `RuntimeMode` (DeterministicOnly / ExternalIdeSubagent / LocalMicroAgent / Hybrid) enums show architectural foresight. Modes are forward-compatible with future features.

---

## 8. Weaknesses

### 8.1 Critical Weaknesses

1. **`brainiak-mcp` is a god crate** — 2,500+ lines in a single `lib.rs`, 22 tools in one match, transport + business logic + security + patch engine all mixed. This is the #1 architectural risk.

2. **Tool registry drift** — 22 tools implemented, 15 public in manifest, docs saying 12. No single source of truth. The MCP action plan calls this H3 (High Impact).

3. **`Arc<Mutex<AppState>>` serializes every REST request** — With governor-rate-limited 100 req/min this is survivable, but it prevents horizontal scaling and creates head-of-line blocking.

4. **Missing service/repository layer** — No traits abstract `brainiak-storage` or `brainiak-memory`. Unit tests require real SQLite files. Integration tests are the only practical test strategy.

### 8.2 Significant Weaknesses

5. **`brainiak-tools` crate is vestigial** — It defines a separate `ToolInput`/`ToolOutput` pair and dispatches 4 tools (`find_symbol`, `find_file_by_intent`, `search_workspace`, `get_related_tests`). These are duplicated in `brainiak-mcp`. One of them should be the source of truth; the other should be a thin wrapper or removed.

6. **REST API uses `anyhow::Error` for everything** — `BrainiakError` variants are not mapped to HTTP status codes. Every failure is 500.

7. **Index building blocks the async runtime** — `load_index_for_workspace` spawns a synchronous `build_index_with_options` inside the async `handle_tool`. For large workspaces this stalls the entire MCP server.

8. **CWD detection is synchronous and repeated** — Every tool that needs workspace/project resolution re-opens the SQLite database and walks the workspace list. No caching, no connection pooling.

9. **BitNet is a heuristic stub** — `brainiak_bitnet::classify_task` is called in `classify_intent` but is documented as a placeholder. This creates false confidence in local model capabilities.

10. **`sensitivity_filter` is a no-op stub** — The security model doc admits: "stub (always returns safe — no content scanning)". This is a security gap for prompt injection.

### 8.3 Minor Weaknesses

11. Type aliases (`WorkspaceId = String`) are not newtypes — no compile-time prevention of mixing ID types.
12. `ProjectRole` has 10 variants including `Unknown` — design smell: unknown should not be a valid persisted state.
13. REST API lacks OpenAPI/Swagger spec — no machine-readable contract.
14. `brainiak-conversations` has no `Cargo.toml` dependency on `brainiak-storage` but imports it at runtime — potential for crate-level cyclic confusion.

---

## 9. Recommendations

### 9.1 Priority 1: Architecture — Critical (Do Before v0.2.0)

#### R1. Modularize `brainiak-mcp` into `tools/*.rs`
**Effort: High (2–3 sprints)**  
Split `handle_tool` into per-tool modules:

```
crates/brainiak-mcp/src/
  lib.rs          (transport, registry, JSON-RPC framing only)
  registry.rs     (ToolRegistry struct: single source of truth)
  tools/
    context.rs    (prepare_context_pack, get_workspace_orientation)
    search.rs     (find_symbol, find_file_by_intent, search_workspace)
    memory.rs     (search_workspace_memory, search_global_knowledge, consolidate_memory)
    patch.rs      (preview_patch, read_file, write_file, apply_patch, run_health_checks)
    task.rs       (run_task, list_allowed_tasks)
    audit.rs      (run_doctor, search_audit_log, list_subagents, configure_subagent)
    backup.rs     (run_backup, list_backups)
    git.rs        (git_status)
    conversation.rs (search_conversations, search_event_memory, upsert_memory_event)
```

**Rationale:** Eliminates god function, enables parallel tool development, makes the registry a real struct with metadata (public/private flag, handler pointer, schema).

#### R2. Replace `Arc<Mutex<AppState>>` with `Arc<AppState>` + interior mutability
**Effort: Medium (1 sprint)**  
- Make `Storage` internally use `Arc<tokio::sync::RwLock<rusqlite::Connection>>` (or better, a connection pool).
- Move `rate_limiter` and `api_key` into `Arc`-wrapped atomic/lock-free structs.
- Keep `AppState` as `Arc<AppState>` — no outer `Mutex`.

**Rationale:** Eliminates the primary concurrency bottleneck in the REST layer.

#### R3. Implement the ToolRegistry single source of truth
**Effort: Medium (1 sprint)**  
```rust
pub struct ToolRegistry {
    tools: HashMap<String, ToolMeta>,
}

pub struct ToolMeta {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    pub handler: fn(&ToolRequest, &IndexOutput) -> Result<ToolResponse>,
    pub public: bool,      // appears in tools/list?
    pub requires_policy: bool,
}
```

`mcp_tools_manifest()` iterates `registry.public_tools()`. `handle_tool` does `registry.get(name)?.handler(request, index)`.

**Rationale:** Eliminates manifest drift (H3). One place to register a tool = one place to document it.

### 9.2 Priority 2: Design — High Impact

#### R4. Extract service traits for storage and memory
**Effort: High (2 sprints)**  
Define `trait StorageService` and `trait MemoryService` with async methods. Provide `SqliteStorageService` and `JsonFileMemoryService` implementations. Inject these into `handle_tool` via a `Services` struct.

**Rationale:** Enables mock-based unit testing, decouples MCP handlers from SQLite file paths, supports future "online" backends.

#### R5. Make index loading truly async
**Effort: Medium (1 sprint)**  
- Spawn index building in `tokio::task::spawn_blocking`.
- Cache the `IndexOutput` in an `Arc<tokio::sync::RwLock<IndexOutput>>` with TTL invalidation.
- Return a "building" status in `get_workspace_orientation` while the index is warming.

**Rationale:** Prevents MCP request stalls on cache misses for large workspaces.

#### R6. Map `BrainiakError` to HTTP status codes in the REST API
**Effort: Low (few days)**  
```rust
impl From<BrainiakError> for ApiError {
    fn from(err: BrainiakError) -> Self {
        let status = match &err {
            BrainiakError::NotFound(_) => StatusCode::NOT_FOUND,
            BrainiakError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            BrainiakError::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            BrainiakError::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        ApiError(err.into()) // + preserve status in ApiError
    }
}
```

#### R7. Remove or merge `brainiak-tools` into `brainiak-mcp`
**Effort: Low (few days)**  
The `brainiak-tools` crate defines `ToolInput`/`ToolOutput` and dispatches 4 tools that are already in `brainiak-mcp`. Either:
- Make it a thin re-export crate that delegates to `brainiak-mcp`, OR
- Remove it and move its regex-based `find_symbol`/`search_workspace` logic into `brainiak-indexer`.

### 9.3 Priority 3: Risk Reduction — Medium Term

#### R8. Add connection pooling for SQLite
**Effort: Medium**  
Currently every tool handler opens a new `Connection::open`. A `r2d2_sqlite` or `deadpool-sqlite` pool would reduce open/close overhead and enable concurrent reads.

#### R9. Implement real `sensitivity_filter` content scanning
**Effort: Medium**  
Replace the stub with a regex/ML-based scanner for:
- Credential patterns (API keys, passwords, tokens)
- Prompt injection markers (`ignore previous instructions`, `DAN mode`, etc.)
- PII patterns (emails, phone numbers in certain contexts)

#### R10. Wrap ID type aliases into newtypes
**Effort: Low**  
```rust
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct WorkspaceId(String);
pub struct ProjectId(String);
```
Prevents accidental cross-ID comparisons at compile time.

#### R11. Add OpenAPI spec generation
**Effort: Low**  
Use `utoipa` with Axum to derive `/api/v1/openapi.json` from handler types. Zero maintenance overhead once set up.

### 9.4 Priority 4: Deferrable

- **BitNet real integration** — Wait for actual BitNet model availability.
- **Per-workspace API keys** — Security improvement but single-user alpha is acceptable.
- **TLS/HTTPS on REST API** — Use reverse proxy for now; built-in TLS can wait.
- **OnlineOnly storage mode** — Placeholder for future cloud backend.

---

## Cross-Review: Security Lens

### Review do Relatório SE: Architect (System Architecture Reviewer)

O SE: Architect entregou uma avaliação arquitetural abrangente e tecnicamente sólida do Brainiak Memory System v0.3.0. No entanto, sob uma ótica de segurança enterprise — com foco em OWASP, Zero Trust e AppSec — sua análise apresenta lacunas significativas que precisam ser preenchidas antes que quaisquer recomendações de refactoring sejam implementadas.

**Security implications das recomendações do Architect:**

- **R1. Modularização do `brainiak-mcp`:** Embora a fragmentação da facade monolítica seja desejável do ponto de vista de manutenibilidade, o Architect não considerou que a dispersão de handlers em `tools/*.rs` aumenta a superfície de ataque para regressão de segurança. Sem um mecanismo de policy gating centralizado por módulo (atualmente o evaluate_tool reside no match de `lib.rs`), cada novo arquivo `tools/*.rs` terá que reimplementar ou importar validações de path, autenticação e auditoria. A recomendação deveria incluir um _security middleware_ por módulo que garanta que toda tool passe pelo `brainiak-policy` antes de execução.

- **R2. Substituição de `Arc<Mutex<AppState>>`:** A recomendação de usar `RwLock` ou interior mutability resolve o gargalo de performance, mas o Architect não avaliou o risco de **data races em estruturas de segurança**. Se `AppState.api_key` ou `AppState.rate_limiter` forem acessíveis via `RwLock`, um handler malicioso (ou bugado) pode, em teoria, alterar a chave global ou limpar limites de rate em paralelo. A migração para conexão pool (`r2d2`) precisa ser acompanhada de **imutabilidade em campos de segurança** — a recomendação do Architect é neutra a esse respeito.

**Vulnerabilidades não mencionadas pelo Architect:**

1. **Path traversal em file tools:** O Architect menciona a facade monolítica, mas não identifica a gravidade do `file_path.contains("..")` como vetor de ataque passível de bypass por Unicode normalization (CVE-comum em crates Rust). O Architect deveria ter classificado isso como risco arquitetural crítico, não apenas como débito técnico.

2. **MCP HTTP backend sem autenticação:** O binding em `0.0.0.0:7748` é um problema de segurança de transporte, não apenas de "escalabilidade". O Architect o vê como facilitador de proxy mode, não como exposição arbitrária de execução de código (RCE).

3. **Desvio de staging no `apply_patch`:** O Architect elogia o fluxo `preview_patch → staging`, mas não detectou que o fallback `apply_patch` sem `staging_id` permite escrita arbitrária sem validação de staging tree — um vetor de ataque direto contra a integridade do workspace.

4. **Plaintext API key em SQLite:** O Architect menciona a necessidade de "service/repository layer" e testes mockados, mas não levanta que o `api_key` está em texto plano no `app_config` — falha de design que impede qualquer modelo de threat model credível para multi-tenancy.

**Supply chain & Attack Surface:**

- As recomendações de modularização do `brainiak-mcp` não endereçam a **superfície de ataque do Tool Registry**. Com 22 tools implementadas (e a meta de 31+), cada nova tool adiciona um potencial vetor de execução. O Architect não propõe uma matriz de risco por tool (por exemplo: `write_file` = CRIT, `search_workspace` = LOW), algo essencial para priorização de testes de segurança.
- O Architect recomenda `utoipa` para OpenAPI — excelente para documentação, mas ignora que endpoints auto-gerados sem schema validation rigoroso aumentam o risco de injeção de parâmetros.

**Data flows sensíveis:**

- O data flow diagram do Architect (seção 6) mostra camadas corretamente, mas não identifica **pontos de exfiltração de dados sensíveis**. Em especial, o fluxo `prepare_context_pack → try_embed_query → brainiak_models` envia trechos de código para provedores remotos (OpenAI, etc.) sem sanitição ativa de prompt injection. O Architect cita `sensitivity_filter` como "stub", mas não seu impacto em segurança de LLM (OWASP LLM Top 10).
- A recomendação de connection pooling (`r2d2`) é neutral em relação ao isolamento de tenants. Em um cenário multi-workspace, conexões compartilhadas em pool sem workspace-scoped context podem vazar dados entre sessões (cross-contamination SQL).

**Compliance (GDPR, OWASP, SOC2):**

- O Architect não mapeia os riscos arquiteturais para frameworks de compliance. Por exemplo, o `Arc<Mutex<AppState>>` serializa requisições, o que em um ambiente multi-tenant pode criar **filas previsíveis** para ataques de timing (side-channel). Um auditor SOC2 exigiria evidence de que o sistema resiste a análise de timing sobre workspaces distintos.
- A dívida técnica acumulada em TODOs de sprints passados (37+ TODOs) pode ser vista por auditores como **falta de governance** — o Architect não recomenda um processo de compliance gate para TODOs de segurança.

**Zero Trust Assessment:**

- As recomendações do Architect assumem **confiança excessiva no modelo de execução local**. Propor o uso de `spawn_blocking` para index building assume que o processo de indexação é confiável — mas o `brainiak-indexer` usa regex heurístico que pode ser manipulado por arquivos maliciosos no workspace. Um modelo Zero Trust exigiria sandboxar `build_index_with_options` (e.g., via `seccomp` ou `wasmtime`).
- A recomendação de remover `brainiak-tools` sem análise de impacto na cadeia de confiança assume que ferramentas duplicadas são redundantes, não potencialmente comprometidas.

**AppSec Implications:**

- O Architect propõe `#[derive] Debugger` e tipos newtype para IDs. Isso é bom para type safety, mas não mitiga vulnerabilidades de confusão de tipo em headers HTTP (e.g., `workspace_id` vindo de JSON body vs. query param vs. path). A falta de validação estrita de input (schema-first) em Axum é um gap AppSec que o Architect não endereça.
- A recomendação de adicionar `extra_headers` ao OpenAPI (`utoipa`) amplifica o risco de header injection (já identificado no Security Audit como V-MED-005) ao tornar esse campo mais acessível via SDKs gerados.

**Conclusão:** O relatório do Architect é excepcional em análise estrutural, mas é **incompleto sob a perspectiva de segurança**. As recomendações de refactoring — apesar de arquiteturalmente sólidas — precisam ser precedidas por uma fase de **hardening de segurança** (sanitização de paths, autenticação MCP, hashing de API keys). Sem isso, a modularização correrá o risco de cristalizar vulnerabilidades em interfaces estáveis, tornando correções futuras mais caras. A prioridade deve ser: **segurança primeiro, performance segundo, modularização terceiro.**

---

*Cross-review produzido por SE: Security (OWASP/Zero Trust/LLM Security Specialist) em 2026-06-12.*
Storage:           brainiak-storage ← brainiak-core + brainiak-sandbox
Indexer:           brainiak-indexer (standalone)
Search:            brainiak-search (standalone)
Memory:            brainiak-memory ← brainiak-search + rusqlite
Retrieval:         brainiak-retrieval ← brainiak-indexer + brainiak-search + brainiak-git
MCP (God Crate):   brainiak-mcp ← 15 deps (all above + more)
API (REST):        brainiak-api ← brainiak-mcp + brainiak-agents + brainiak-conversations + brainiak-graph + brainiak-techstack + ...
```

---

## Architect Review (SE: Architect)

**Reviewed by**: SE: Architect  
**Date**: 2026-06-09

### Architectural Perspective on This Report

The Security audit is thorough and technically accurate. From an architecture perspective, I fully concur with the Critical vulnerabilities identified, particularly P1 (prompt injection via indexed files) and P1 (MCP stdio server has zero authentication). These are not merely security bugs — they are architectural design gaps. The MCP protocol choice (stdio) was made for IDE integration convenience, but the absence of any authentication layer means the entire system is a single compromised process away from total exposure. Architecturally, this is a trust boundary failure: the MCP stdio pipe is treated as implicitly trusted, which violates Zero Trust principles.

I also agree that the `Arc<Mutex<AppState>>` concurrency bottleneck (identified in the architecture audit) amplifies several security risks — head-of-line blocking under load can cause timeouts, which may lead to auth token reuse or race conditions in the policy engine. The recommendation for connection pooling and per-workspace API keys is architecturally sound: it moves from a global singleton model to a scoped capability model, which is exactly what a multi-tenant or multi-workspace system needs.

One architectural angle the security audit did not explicitly address is the **lack of a security kernel boundary**. The policy engine (`brainiak-policy`) is excellent, but it lives in the same address space as the tools it governs. If a tool handler in `brainiak-mcp` is compromised (e.g., via a malicious workspace), it can bypass the policy engine by directly calling `brainiak-storage` or `fs::write`. The current architecture relies on *programmer discipline* to route through `evaluate_tool()` — there is no hardware or OS-enforced sandbox. The `brainiak-sandbox` crate only covers task execution, not MCP tool execution. An architectural improvement would be to run MCP handlers in a separate process or WebAssembly sandbox with IPC-mediated policy enforcement.

The Windows backup key permission gap (P2) is a good catch, but the deeper architectural issue is the dual-platform secret storage strategy: `env:` and `keychain:` abstractions exist but flat-file fallback is the default. This means "secure" storage is actually optional. A hardened architecture would require keychain integration and fail closed (no secret storage without OS keychain). The current design is "fail open," which is a security anti-pattern.

### Cross-Cutting Architectural Concerns

1. **No trust boundary between IDE and Brainiak core:** The MCP stdio transport is the primary interface, yet it has no auth. This is a cross-cutting concern that affects security, responsible AI (unauthorized data exfiltration), and documentation (MCP setup docs don't mention auth hardening). The documentation audit correctly notes that no MCP integration examples exist; the security audit shows why this is dangerous — users have no guidance on how to lock down the pipe.

2. **Sensitivity model is declarative but not enforced architecturally:** The Responsible AI audit identified that `sensitivity` is a `String` everywhere. The Security audit notes that `sensitivity_filter` is a stub. These are the same architectural weakness viewed from different angles: there is no "data classification layer" in the architecture that gates read/write operations by sensitivity. Such a layer would sit between storage and retrieval, enforcing the read-time gates that both audits demand.

3. **God crate `brainiak-mcp` concentrates multiple risks:** Insecure file ops (P3), unauthenticated transport (P1), and patch bypass (P3) all live in the same 2,500-line file. The architecture audit calls this the #1 architectural risk; the security audit proves why — it has become a single point of failure for almost every critical security control.

### Priority Adjustments

- **Keep MCP Authentication at P1 (Critical)** — but architecturally, this should be solved not with a simple API key check, but by adding a capability token model to MCP transport. The `ToolRegistry` (architecture recommendation R3) should include a `requires_auth` flag, and the transport layer should reject unauthenticated calls before entering `handle_tool`.
- **Raise "Content-level prompt injection detection" to P0 if network exposure is planned** — as the documentation audit notes, there is no architecture doc explaining how data flows from disk → context pack → remote provider. Without that doc, no developer can reason about where to add content scanning. The architectural fix is a "content scanning pipeline stage" that runs after snippet extraction and before JSON serialization.
- **Add "Implement service/repository traits" (architecture R4) as a security enabler** — this was ranked as Priority 2 in the architecture audit, but it directly enables per-workspace API keys and makes policy enforcement unit-testable. It should be promoted to Priority 1 alongside per-workspace keys.

---

*This Architect Review provides a system-level perspective on the Security audit findings. It should be read alongside the original SE: Security report.*

---

## Security Review (SE: Security)

**Reviewed by**: SE: Security  
**Date**: 2026-06-09

### Security Perspective on This Report

From a security standpoint, the Architecture audit correctly identifies the two most dangerous structural weaknesses in Brainiak: the `brainiak-mcp` god crate and the `Arc<Mutex<AppState>>` concurrency bottleneck. What the architect frames as a modularity problem, the Security reviewer sees as a **concentration-of-risk problem**. When 22 tool handlers, transport logic, path validation, patch staging, and file I/O all coexist in a single 2,500-line file, the attack surface becomes monolithic. A single bug in any tool handler can compromise the entire system because there is no compile-time or process-level isolation between handlers. The `brainiak-sandbox` crate provides task isolation, but MCP tool execution itself has no sandbox — the tools run with the same OS privileges as the Brainiak server.

The recommendation to add a `ToolRegistry` (R3) with metadata flags like `requires_auth` and `requires_policy` is particularly valuable from a security perspective. Today, the `handle_tool` match statement has no central gate: each arm individually (or not at all) validates authentication and policy. A registry-based dispatch would allow the transport layer to reject unauthenticated requests before entering any tool logic, which is the correct Zero Trust pattern. This also sets the stage for capability-based access control — where each workspace could be issued a capability token scoped to specific tools, rather than the current all-or-nothing API key.

The `Arc<Mutex<AppState>>` recommendation (R2) also has security implications beyond performance. Under load, the serialized request handling can create timing windows where rate limits are bypassed (if requests queue faster than the governor checks them) or where session state becomes inconsistent. The architecture audit correctly recommends replacing this with interior mutability and connection pooling; from a security view, this eliminates a class of race-condition vulnerabilities.

One security angle the architecture audit under-emphasizes is the **missing security kernel boundary**. The `brainiak-policy` crate is excellent, but it is advisory — tools can (and in the case of `brainiak-mcp`'s direct `fs::read_to_string` calls, do) bypass it. A true security architecture would enforce policy at the OS level: file access through a sandboxed process, network calls through a proxy with TLS inspection, and secret access through an HSM or OS keychain with no fallback to flat files.

### Security-Cross-Cutting Concerns

1. **God crate = single point of failure for security controls:** The `brainiak-mcp` monolith contains path validation, protected-path checks, patch staging, and tool dispatch. If any of these is buggy, the entire MCP surface is compromised. Modularizing into per-tool modules with independent unit tests would dramatically reduce blast radius.

2. **No DI layer means security boundaries are bypassable by developers:** The architecture audit notes that every tool handler directly constructs `Storage::open(&db_path)`. A developer writing a new tool can trivially read from any database path without routing through the policy engine. Service traits (R4) would make this a compile-time requirement, not a convention.

3. **Tool registry drift is a security documentation failure:** The manifest says 15 public tools, the docs say 12, and the code implements 22. From a security perspective, this means the team does not have an accurate inventory of its attack surface. If a tool is not documented, its security properties are not reviewed.

4. **Missing architecture doc hides data-flow risks:** The documentation audit correctly notes there is no architecture overview. Without this, security reviewers cannot trace data from disk → context pack → remote provider, which is exactly the flow that leaks PII and secrets. The architecture audit's data flow diagram should be promoted to the root `docs/architecture.md` and annotated with security boundaries.

### Priority Adjustments from Security Viewpoint

- **Keep MCP modularization (R1) at Priority 1** — this is the foundational change that enables all other security improvements in MCP. Without smaller modules, code review cannot be effective.
- **Raise service trait extraction (R4) to Priority 1 alongside R1** — the Security audit independently identified that per-workspace API keys are blocked by the lack of injectable services. These two recommendations together unlock multi-tenancy security.
- **Add a new Security recommendation: "Implement an OS-level sandbox for MCP tool handlers"** — architecture should design a WASM, seccomp, or separate-process boundary so that `read_file` and `write_file` cannot escape the workspace root even if the Rust code is buggy.
- **Keep connection pooling (R8) at Priority 3 but note it blocks race-condition fixes** — the security impact is real but lower than prompt injection or MCP auth bypass.

---

## Responsible AI Review (SE: Responsible AI)

**Reviewed by**: SE: Responsible AI  
**Date**: 2026-06-09

### Responsible AI Perspective on This Report

The Architecture and Security audits together paint a picture of a system with strong structural foundations but critical gaps at the intersection of architecture, security, and ethics. From a Responsible AI standpoint, the most concerning finding across both reports is the **absence of a data egress governance boundary**. The Architecture audit identifies `brainiak-mcp` as a god crate that mixes transport, business logic, security, and file I/O. The Security audit identifies that `sensitivity_filter` is a stub and that PII/secrets can leak through context packs. These are not independent findings — they are the same architectural failure viewed from two angles. When a single 2,500-line crate is responsible for both assembling context packs AND deciding what is safe to include, the result is predictable: the "safe to include" logic gets starved of attention while the "assemble the pack" logic grows. A Responsible AI architecture would separate the data governance function into its own crate or module — a "data egress gateway" that all outbound content must pass through, enforcing PII redaction, sensitivity classification, consent checks, and content scanning in one centralized, testable location.

The Security audit's P1 finding on prompt injection via indexed files has a direct Responsible AI dimension that neither audit fully explores: **who bears the harm when an AI agent is manipulated?** If a malicious repository contains prompt injection payloads that cause Brainiak's context packs to include attacker-controlled instructions, the downstream AI agent may produce harmful outputs — generating exploit code, exfiltrating user data, or creating phishing content. The current architecture has no output safety filtering (my RAI audit R7), meaning the manipulated agent's outputs reach the user unfiltered. This is a three-layer failure: input (no content scanning), processing (no prompt injection detection), and output (no safety filtering). The Security audit addresses the input layer; the Architecture audit addresses the processing layer (modularize MCP); but neither addresses the output layer. A complete Responsible AI fix requires all three.

The `Arc<Mutex<AppState>>` bottleneck (Architecture R2) has an underappreciated fairness implication. Under load, serialized request handling creates head-of-line blocking: a large context pack request from one workspace can stall all other workspaces' requests. In a multi-user future, this means a single user's heavy usage degrades everyone else's experience — a form of **resource unfairness**. The Architecture audit frames this as a performance issue; the Security audit frames it as a race-condition risk; the RAI perspective frames it as a fairness and availability equity issue. The fix (interior mutability + connection pooling) benefits all three concerns simultaneously.

### Cross-Cutting RAI Concerns

1. **The god crate pattern concentrates ethical risk:** `brainiak-mcp` is not just a maintenance burden — it is an ethical single point of failure. When security controls, content filtering, consent checks, and data egress all live in one unmodularized file, any bug or oversight has outsized impact on user privacy and safety. The Architecture audit's R1 (modularize MCP) is the single most important Responsible AI enabler in the entire report set.

2. **No trust boundary between user data and AI providers:** The Security audit identifies that MCP stdio has zero authentication and that `reqwest` has no certificate pinning. The RAI audit identifies that there is no consent flow before data is sent to remote providers. Together, these mean that user data can leave the machine without authentication, without encryption in transit (beyond default TLS), and without consent. This is a triple failure of the "data minimization and consent" principle. The fix requires all three: MCP auth (Security P1), TLS pinning (Security P2), and first-use consent (RAI REC-4).

3. **Windows backup key exposure is a platform equity issue:** The Security audit's P2 finding that `backup.key` is world-readable on Windows but protected on Unix is not just a security gap — it is a **platform discrimination** issue. Windows users, who may be less technically sophisticated or have different threat models, receive a lower security baseline purely because of their OS choice. Responsible AI demands equitable security across platforms. The fix (Windows ACL or DPAPI) should be elevated to P1.

4. **Single API key for all workspaces enables lateral privacy violations:** The Security audit flags this as a broken access control issue (OWASP A01). From an RAI perspective, if one workspace's context is compromised, ALL workspaces' data — including potentially sensitive personal data in memory episodes — are exposed. This violates the principle of data minimization and purpose limitation. Per-workspace API keys (Security P2) should be elevated to P1 for any multi-user deployment.

### Priority Adjustments from RAI Viewpoint

- **Elevate content scanning / PII redaction (RAI REC-1) to P0 alongside MCP auth and prompt injection detection.** The Security audit rates prompt injection as P1; the Architecture audit does not rate it at all. From an RAI perspective, the absence of content scanning is the highest-impact gap because it affects every user on every context pack call, not just those exposed to prompt injection attacks. It should be implemented as part of the MCP modularization (Architecture R1), not deferred until after.

- **Elevate Windows backup key protection (Security P2) to P1.** Platform-equitable security is a Responsible AI requirement, not a nice-to-have. Windows users should not receive a lower security baseline.

- **Elevate per-workspace API keys (Security P2) to P1 for any multi-user roadmap.** The current single-key model violates data minimization and purpose limitation principles. If the ROADMAP includes multi-user support, this must be fixed first.

- **Add "data egress gateway" as an architectural requirement alongside the ToolRegistry (Architecture R3).** The ToolRegistry solves dispatch and manifest drift; a parallel DataEgressGateway would solve content scanning, PII redaction, consent enforcement, and sensitivity gating in one centralized component. These two architectural patterns should be designed together.

- **Require that MCP modularization (Architecture R1) includes a dedicated `content_safety` module.** When splitting `brainiak-mcp` into per-tool modules, one of those modules should be `content_safety.rs` (or a separate crate) that provides `scan_for_pii()`, `scan_for_injection()`, `redact_secrets()`, and `enforce_sensitivity_gate()`. This ensures content safety is not an afterthought but a first-class architectural component.

---

## AI Architecture Review (ai-architect)

**Reviewed by**: ai-architect  
**Date**: 2026-06-09

### AI Architecture Perspective on This Report

The Architecture audit is the foundational document for Brainiak's structural health, and from an AI/ML architecture standpoint, it correctly identifies the two AI-specific bottlenecks that constrain the entire retrieval pipeline: the `brainiak-mcp` god crate and the `Arc<Mutex<AppState>>` concurrency lock. What the original auditor frames as modularity and performance issues, the AI architect recognizes as **model-serving anti-patterns**. The monolithic `brainiak-mcp` crate serializes tool dispatch, context pack assembly, and patch staging through a single synchronous match expression — this is the exact pattern that causes latency spikes in LLM context preparation. When a large workspace triggers index building inside `prepare_context_pack`, the entire MCP stdio pipe stalls, meaning the IDE cannot send further tool requests. For AI-driven IDEs that expect sub-100ms context responses, this is a service-level failure.

The audit's recommendation to modularize `brainiak-mcp` into per-tool modules (R1) is architecturally correct but insufficient from an AI-system perspective. Tool dispatch is not the only bottleneck — the `prepare_context_pack` function itself contains 200+ lines of ranking, snippet extraction, embedding, and memory enrichment logic that blocks the async runtime. The AIarchitecture review recommends splitting this further into a **streaming context pipeline**: index loading → BM25 ranking → symbol matching → embedding query → memory search → snippet extraction → budget enforcement → serialization, each stage running in its own `tokio::task` with backpressure. This would allow the MCP transport layer to remain responsive even when context packs take seconds to assemble.

The `Arc<Mutex<AppState>>` bottleneck (R2) has a direct impact on AI features because the REST API serves the dashboard's real-time context visualization. When multiple dashboard users (or a single user with rapid interactions) query `/api/v1/context`, the mutex serializes all embedding queries, BM25 computations, and SQLite reads. The AI architect concurs with the recommendation to replace the outer mutex with interior mutability, but adds that the `AppState` should adopt a **read-heavy concurrency model**: `RwLock` for the index cache, lock-free atomics for the API key and rate limiter, and a connection pool for SQLite. This pattern (used by Vercel's AI SDK Gateway) allows concurrent read-only context pack requests while isolating mutations.

The audit's observation that `brainiak-tools` is vestigial (Weakness #5) has an AI architecture implication the original auditor did not explore. The `brainiak-tools` crate defines regex-based `find_symbol` and `search_workspace` logic that is duplicated in `brainiak-mcp`. These are not just duplicated — they are **static, non-learned** retrieval methods. The AI architect recommends merging this logic into `brainiak-indexer` and enriching it with learned ranking signals (e.g., click-through rate from prior context pack selections, developer fix success rate per file). Without this feedback loop, Brainiak's retrieval pipeline is open-loop: it ranks files but never learns whether those files helped the model produce correct outputs. An AI-native memory system should close this loop.

### Cross-Cutting AI Concerns

1. **The missing service trait layer (R4) blocks AI-native testing patterns.** The audit recommends service/repository traits for unit testing. From an AI architecture perspective, this is also the prerequisite for **mock model provider testing**. Without a `ModelClient` trait that can be injected, every test that involves `try_embed_query` or `classify_intent` requires a live API key and network call. This makes CI impossible and slows developer iteration. The `brainiak-models` crate already has a `ModelClient` trait — it should be extended to `brainiak-mcp` so that tool handlers can receive a `Box<dyn ModelClient>` for emulating embedding and chat calls in tests.

2. **Index building blocks the async runtime — an AI inference anti-pattern.** The audit notes that `load_index_for_workspace` spawns a synchronous `build_index_with_options` inside async `handle_tool`. This is the same anti-pattern as running model inference on the async event loop thread. In AI serving, compute-heavy workloads must be offloaded to a separate thread pool or GPU queue. Brainiak should adopt the same pattern: index building should run in `tokio::task::spawn_blocking` with a dedicated semaphore to prevent CPU starvation, and embedding queries should run in a bounded pool with timeout and cancellation support.

3. **No feedback loop from tool outcomes to retrieval ranking.** The architecture audit does not mention that Brainiak's ranking system is purely forward-pass: it scores files once and never updates based on whether those files led to successful AI outputs. A mature AI-powered retrieval system (e.g., Vercel's AI SDK with `useChat` history) shouldlog which files were included in each context pack, which model was used, and whether the resulting code was accepted, rejected, or caused a build failure. This data should feed back into BM25 term weights or symbol proximity scores over time. The `brainiak-telemetry` crate exists but is not wired into `brainiak-retrieval`.

4. **BitNet stub is an AI architecture gap masquerading as a feature flag.** The audit notes `brainiak_bitnet::classify_task` is a keyword heuristic. From an AI architecture standpoint, this is not a "medium" weakness — it is a **system-level design failure** that prevents local-first inference. The Brainiak architecture lacks a local inference tier, which means every classification, embedding, and summarization task requires either a network call or a non-functional heuristic. This contradicts the local-first philosophy. The AI architect recommends replacing the BitNet stub with a real ONNX embedding model (e.g., all-MiniLM-L6-v2, 22MB) as the foundation of a `LocalInferenceService` trait, with remote providers as opt-in fallbacks.

5. **The `ContextPack` confidence score is not a calibrated probability.** The architecture audit does not address this AI-specific concern. The `confidence` field is `scored_count / total_files`, which is a heuristic ratio, not a Bayesian probability or learned score. An AI-native architecture would use a lightweight classifier (even logistic regression on the ranking signals) to predict context pack quality, enabling the dashboard to show "High confidence" vs. "Low confidence" with actual meaning. This would also enable adaptive budget allocation — low-confidence tasks get more files, high-confidence tasks get fewer.

### Priority Adjustments from AI Architecture Viewpoint

- **Merge R1 (MCP modularization) with a "streaming context pipeline" requirement.** The per-tool module split is necessary but not sufficient. `prepare_context_pack` must also be pipeline-ized into async stages so that the MCP transport layer never blocks on ranking or embedding. This should be a P0 requirement, not just a modularization goal.
- **Raise R4 (service traits) to P0 from P2** — it is the prerequisite for mock model testing, which is itself a prerequisite for safe CI/CD and rapid AI feature iteration. Without injectable model clients, every embedding-related change risks breaking production with no test coverage.
- **Add a new AI Architecture recommendation: "Close the retrieval feedback loop."** Wire `brainiak-telemetry` into `brainiak-retrieval` so that context pack rankings are updated based on downstream tool outcomes (patch accepted, build succeeded, test passed). This transforms Brainiak from a static retrieval system into a learned one.
- **Add a new AI Architecture recommendation: "Replace BitNet with a real local embedding model."** Bundle a 22MB ONNX model for local embeddings and lightweight classification. This is the foundational change that enables all other local-first AI features (offline operation, privacy-preserving retrieval, no API key required). It should be a P1 item, not a "deferrable" feature.
- **Restructure R2 (`Arc<Mutex<AppState>>`) to include AI-specific concurrency requirements** — the REST API must support concurrent embedding queries and BM25 computations without head-of-line blocking. A single `RwLock` may not be enough; the state should be sharded by workspace or by read domain.

---

## Documentation Review (SE: Tech Writer)

**Reviewed by**: SE: Tech Writer  
**Date**: 2026-06-09

### Documentation Perspective on This Report

The Architecture and Security audits are the most technically dense of the four reports, and their findings carry documentation implications that neither original auditor fully explored. The most urgent documentation gap is the **absence of an architecture overview document**. The Architecture audit itself constructs a data-flow diagram (Section 6) and a dependency graph (Appendix) from scratch because no such documentation exists in the repository. This means every new contributor, security reviewer, or integration partner must reverse-engineer the system's structure from code. The `ROADMAP.md` and `SECURITY.md` provide strategic context, but there is no `docs/architecture.md` that explains how data flows from disk → context pack → remote provider, where trust boundaries lie, or which crate owns which responsibility. The audit's own data-flow diagrams should be promoted to a permanent architecture document, annotated with security boundaries and data classification checkpoints.

The tool registry drift (22 implemented, 15 in manifest, 12 in docs) is not merely a code inconsistency — it is a **documentation integrity failure** that directly amplifies security risk. When the documented tool surface does not match the actual tool surface, security reviewers cannot accurately assess the attack surface, integration developers cannot build correct clients, and users cannot make informed decisions about what data they expose. The Architecture audit's recommendation R3 (ToolRegistry as single source of truth) should include a documentation requirement: the registry must auto-generate both the MCP manifest and a human-readable tool reference page. This eliminates the possibility of drift between code and docs by making them the same source.

The Security audit's OWASP mapping (Section 8) is excellent technical writing — it translates code-level findings into an industry-standard framework that any security professional can immediately contextualize. However, this mapping exists only in the audit report, not in the project's own security documentation. `SECURITY.md` acknowledges alpha limitations but does not include an OWASP alignment or a threat model diagram. The audit's OWASP table and the data-flow risk points should be incorporated into `docs/security-model.md` as a living reference, not left buried in a one-time audit artifact.

### Cross-Cutting Documentation Concerns

1. **No onboarding path for security-conscious adopters.** The system has strong security defaults (Argon2id, constant-time comparison, AES-256-GCM, rate limiting) but these are invisible to new users. There is no "Security Quick Start" guide that explains what is protected by default, what requires configuration, and what is not yet implemented. The Security audit's "Strengths" section (Section 9) is the best summary of Brainiak's security posture — it should become a user-facing document, not just an audit finding.

2. **The `sensitivity_filter` stub is documented as a stub, but the documentation is too easy to miss.** `security-model.md` states the filter "always returns safe — no content scanning," but this admission is buried in a paragraph. Users who read the feature list ("sensitivity filtering") without reading the caveat may believe their data is being scanned. This is a documentation-induced false confidence problem. The fix is not just to implement the filter, but to prominently label it as "not yet implemented" in every user-facing reference until it is real.

3. **Cross-platform security documentation is incomplete.** The Security audit reveals that Windows users receive a lower security baseline (world-readable backup keys, no file permission enforcement). This is not documented anywhere in the project's user-facing docs. A "Platform Security Matrix" document should explicitly state what protections exist on each OS, so Windows users can make informed decisions about additional hardening steps.

4. **The MCP integration guide is missing.** Multiple audits note that MCP stdio has zero authentication and that no integration examples exist. From a documentation standpoint, this means the most dangerous interface (unauthenticated, full-access) has the least guidance. An MCP Integration Guide should include: authentication setup steps, transport security recommendations, and a "Threat Model for MCP Connections" section that explains what an attacker with stdio access can do.

### Priority Adjustments from Documentation Viewpoint

- **Add "Create `docs/architecture.md` with data-flow diagrams and trust boundaries" as a Priority 1 documentation task.** The Architecture audit's Section 6 diagrams should not exist only in an audit report. They are essential onboarding and security-review material. Without this document, every future audit will need to reconstruct the same diagrams from scratch.

- **Elevate "Auto-generate tool reference from ToolRegistry" to Priority 1 alongside R3.** The tool registry drift is a documentation problem as much as a code problem. If the ToolRegistry is the single source of truth, it must also be the single source of documentation. This prevents the 22/15/12 drift from recurring.

- **Add "Create Platform Security Matrix" as a Priority 2 documentation task.** Windows users deserve to know that their backup keys are world-readable. This is not a finding that should require reading an audit report to discover.

- **Add "Create MCP Integration and Security Guide" as a Priority 2 documentation task.** The MCP stdio interface is the primary attack surface and the least documented interface. An integration guide with security hardening instructions would reduce the risk of misconfigured deployments.

---

## Cross-Review: AI Architecture Lens

### Review do Relatório SE: Architect (System Architecture Reviewer)

Este review avalia o relatório de arquitetura geral sob o prisma de IA/LLM, considerando como as recomendações de infraestrutura, escalabilidade, e manutenibilidade impactam o pipeline de RAG, o design de embeddings, e a performance de inference.

- **MCP Best Practices**: O relatório do arquiteto identifica corretamente a facade monolítica em `brainiak-mcp/src/lib.rs` como antipadrão (seção 4.3), mas não conecta isso à especificação do MCP. O MCP requer que o `tools/list` manifest seja consistente com o dispatch de `tools/call` — o drift 22 tools implementados / 15 anunciados / 12 documentados que o relatório menciona é uma violação da consistência MCP. Do ponto de vista do AI SDK v6, isso quebra o type safety de `InferAgentUIMessage` porque o agente espera tool parts que podem não existir no registry. A recomendação de modularizar o crate está correta, mas deveria especificar que o novo design deve seguir o **padrão ToolRegistry+Manifest unificado** — um único struct Rust que deriva tanto o JSON Schema do manifest quanto o dispatch handler, eliminando drift. Isso é padrão em servidores MCP de produção.

- **RAG Optimization**: A análise do pipeline RAG no relatório do arquiteto foca em gargalos de infraestrutura (mutex, ANN, AST) mas subestima o impacto arquitetural da **falta de HNSW no RAG**. Com `VectorIndex` O(N), o hybrid ranker gasta tempo de CPU proporcional ao número de episódios — o que significa que o `ContextBudget` de 12K tokens está sempre competindo com o CPU budget do ranking. Em um sistema bem arquitetado, o ranking vetorial deve ser <5ms para não atrasar o stream de resposta do LLM. A recomendação de HNSW é P0 correta, mas deveria incluir **benchmark de latência orçamentada**: "O ranking inteiro (BM25 + ANN + RRF) deve completar em <50ms para workspaces de até 100K arquivos". Isso alinha com os SLI de latência do AI SDK v6 para streaming.

- **Context Window**: O comentário absolutamente brilhante sobre o `Arc<Mutex<AppState>>` (seção 4.1) precisa ser conectado ao context window: quando múltiplos agentes concorrentes competem pelo lock, o segundo agente espera e seu contexto (episódios anteriores, histórico de conversa) pode ficar stale. Isso cria um **efeito de contexto desatualizado** onde o agente que recebe a resposta final tem um estado do mundo que não reflete as mudanças feitas pelo primeiro agente. A recomendação de `r2d2` pool não resolve isso completamente — mesmo com múltiplas conexões SQLite, sem MVCC (Multi-Version Concurrency Control) as leituras podem ver estado parcialmente atualizado. Para agentes verdadeiramente concorrentes, o relatório deveria recomendar **snapshot isolation** no storage ou, idealmente, separação do estado do agente (em memória) do estado do workspace (no banco).

- **Tool Design**: A análise de acoplamento (seção 6.3) identifica que `brainiak-api` depende de 17 crates internos, mas não propõe uma solução do ponto de vista de AI architecture. A abordagem correta é extrair **traits de serviço** (`Storage`, `Index`, `Retriever`, `Embedder`) para `brainiak-core` e usar **feature flags** para injetar implementações. Isso permite, por exemplo, um modo "test" com storage em memória, um modo "local" com SQLite, e um modo "enterprise" com PostgreSQL+pgvector — trocado em tempo de compilação. Isso é essencial para testes de agentes: sem mocks de storage, não é possível testar o `ToolLoopAgent` de forma determinística. O relatório deveria elevar essa refatoração para P0 no contexto de testabilidade de agentes.

- **Embedding Strategy**: O relatório identifica corretamente o dimension mismatch (384 vs 1536 dims) como risco, mas não explora a **estratégia de migração de embeddings**. Em produção, mudar de modelo de embedding é uma operação delicada: todos os vetores precisam ser re-computados. A recomendação deveria incluir um **embedding versioning schema** — cada vetor armazena `model_id`, `model_version`, `dimensions`, `quantization`. Quando o modelo muda, o sistema marca o índice como "stale" e re-computa em background (similar a como o indexer faz com hash de arquivo). Isso evita o silencioso zero-result que o relatório menciona com cosine similarity 0.0.

- **Latency**: A análise de hotspots (seção 7.1) precisa ser conectada ao **ponto de vista do usuário final**. O usuário não vê `AppState.lock` — ele vê "o agente demorou 3 segundos para responder". A recomendação deveria separar latência em: (1) **Index latency** (time-to-first-snippet), (2) **Embedding latency** (time-to-vector), (3) **Model latency** (time-to-first-token), e (4) **Tool latency** (time-for-tool-execution). O objetivo de cada um deveria ser explicitado: Index < 50ms, Embedding < 100ms, Model TTFT < 500ms, Tool < 1s. Isso cria um **service-level objective (SLO)** mensurável para o pipeline AI.

- **Model Choice**: O relatório menciona a abstração `ModelClient` como strength (seção 3.3) mas não recomenda uma **estratégia de model routing**. Para um sistema local-first, o padrão ideal é:
  1. Tarefas de classificação/intent → modelo local rápido (Ollama Llama 3.1 8B ou futuro ONNX classifier)
  2. Geração de snippets/context → modelo médio (Claude Sonnet 4.6 ou GPT-4o)
  3. Geração de código complexo → modelo grande (Claude Opus 4.6 ou GPT-5), com fallback automático se o provider falhar
  Isso requer um **model router** no `brainiak-models` que selecione o modelo com base na task classification (BitNet) e no budget de tokens disponível. O relatório deveria recomendar essa peça arquitetural.

- **Fallbacks**: O relatório identifica fallback não-streaming em `brainiak-models` (seção 3.3) mas não propõe fallback para infraestrutura de RAG. Se o HNSW falha a carregar (corrupção de disco), o sistema deveria automaticamente fazer fallback para BM25-only com um warning no `AgentFirstResponse.metadata`. Isso é **graceful degradation** — o agente continua funcionando, apenas sem semantic search. O relatório deveria recomendar que toda peça do pipeline RAG tenha um fallback documentado: HNSW → brute-force → BM25-only; embeddings → keywords; context pack → file list + grep.

- **Evaluation**: A excelente lacuna identificada — ausência de Criterion/iai para benchmarks — deve ser expandida para **benchmarks de retrieval end-to-end**. Recomendo a criação de um test suite `brainiak-rag-bench` que execute o pipeline completo `task → classify → rank → extract → pack` em um workspace de referência (ex: o próprio repositório Brainiak) e meça:
  - Precision@5 (arquivos relevantes nos top 5)
  - Recall@10 (fração de todos os arquivos relevantes recuperados)
  - Context budget utilization (quanto do budget foi preenchido com conteúdo útil vs. overhead)
  - End-to-end latency (task-to-pack)
  Sem essas métricas, não é possível saber se um refactoring melhora ou piora a qualidade do contexto para o LLM.

- **Integration**: O relatório recomenda React Query (P2, item 14) mas não explica por que isso importa para o pipeline AI. O problema real é que o Dashboard sem TanStack Query faz múltiplos `fetch` concorrentes (seção 4.9) — cada um dispara uma requisição REST que compete pelo `Arc<Mutex<AppState>>`. O impacto indirecto no pipeline AI é que enquanto o Dashboard está fazendo polling de status, o MCP server está bloqueado esperando o lock, e o agente não consegue chamar tools. Isso é um **deadlock de prioridade** entre UI e AI. A recomendação deveria ser mais forte: "Adote TanStack Query IMEDIATAMENTE para eliminar N+1 queries e reduzir contenção no AppState".

- **What was missed**: O relatório não aborda **arquitetura de memória episódica para agentes**. O `brainiak-memory` armazena episódios, mas não há um mecanismo de **context window management** que evoque episódios relevantes de interações passadas no início de cada sessão. Para um agente coding companion, isso é essencial — o agente deveria carregar os últimos N episódios relevantes como "system memory" antes de processar a query. Isso é diferente do RAG de arquivos: é RAG de interações. Recomendo adicionar um ` episodic_memory_retrieval` que consulte o `VectorIndex` de memórias com a query atual e injete os top-3 episódios no prompt de sistema. Outra omissão é **arquitetura de feedback loop** — quando um agente gera código incorreto, não há mecanismo para o usuário sinalizar "isso foi ruim" e o sistema aprender. Um `feedback_embedding` que armazene a query + resposta incorreta + correção manual como um novo episódio de treinamento seria um diferencial. Finalmente, não há menção a **A/B testing de retrieval strategies** — essencial para iterar sem quebrar todos os usuários.

---
*Cross-review acrescentado por `ai-architect` em 2026-06-12.*

---

## Cross-Review: UX Design Lens

### Review do Relatório SE: Architect

O relatório do arquiteto é excepcional em sua análise técnica de modularidade, acoplamento e gargalos de concorrência. Contudo, ele olha para o sistema quase inteiramente através da lente da engenharia de backend, deixando de fora a experiência da pessoa que realmente usa o Brainiak — o desenvolvedor sentado na frente do Dashboard ou integrando a extensão no VS Code.

**User Impact:** O `Arc<Mutex<AppState>>` é catalogado como um gargalo de throughput. Do ponto de vista do usuário, isso não é um "gargalo de throughput" — é um **aplicativo que trava**. Quando o Dashboard faz polling simultâneo e o CLI executa um health-check, o usuário vê spinner parados, latência crescente e, eventualmente, timeouts. O relatório menciona que "tempo de resposta cresce linearmente com conexões concorrentes", mas não traduz isso para a frustração percebida: um desenvolvedor esperando 3 segundos para carregar o Memory Browser. A recomendação P0 de migrar para `r2d2::Pool` precisa ser acompanhada de uma meta de latência percebida no Dashboard — por exemplo, "95% dos requests devem responder em <200ms".

**Cognitive Load:** A recomendação de modularizar `brainiak-mcp` em 9 sub-módulos é correta do ponto de vista de manutenção, mas o relatório ignora que **cada tool adicional é uma decisão cognitiva para o usuário**. Com 31+ tools expostas ao LLM, o agente tem sobrecarga de escolha. O "tool registry drift" (22 implementadas, 15 no manifest, 12 documentadas) não é apenas um problema de código — é um **problema de modelo mental**: o usuário não sabe quais tools existem, o que cada uma faz, ou por que uma funciona e outra não. A recomendação de automação de manifesto deveria incluir descrições amigáveis para humanos, não apenas schemas JSON.

**Discoverability:** O relatório destaca que não existe `docs/architecture.md`. Isso afeta diretamente a descoberta para desenvolvedores contribuidores, mas também para **usuários técnicos** que querem entender como o contexto é montado. Quando um agente retorna um `ContextPack` com 8 arquivos, o desenvolvedor naturalmente pergunta: "por que esses 8 e não outros 8?" Sem documentação de data flow e sem UI de explainability, o usuário não consegue auditar as decisões do sistema. A recomendação de criar `docs/architecture.md` deveria ser expandida para incluir um "Context Pack Explainability Guide" voltado ao usuário final.

**Accessibility:** O relatório não menciona acessibilidade. Nenhuma das recomendações arquiteturais considera desenvolvedores com deficiências visuais, motoras ou cognitivas. O fato de o indexador ser single-thread, por exemplo, significa que indexação de workspaces grandes pode travar o app por minutos — um problema severo para usuários que dependem de screen readers e não podem determinar se o sistema está "travado" ou "trabalhando". Cada recomendação de performance deveria incluir um requisito de **feedback de progresso não-visual**: `aria-live` regiões, notificações sonoras, ou status via CLI.

**Trust & Transparency:** O relatório menciona que a indexação é síncrona e bloqueia o async runtime. Isso tem uma consequência de UX direta: o usuário não recebe nenhum feedback durante a indexação. Para um novo usuário fazendo onboarding, abrir o Brainiak pela primeira vez e ver um spinner por 30 segundos sem feedback transmite a mensagem "o app está quebrado". A recomendação R5 de tornar index loading "truly async" precisa incluir uma etapa de **streaming de progresso** para o Dashboard via SSE ou WebSocket, não apenas async interno.

**Error Handling:** As falhas em `brainiak-mcp` (god crate) são discutidas como falhas de modularidade, mas sua expressão para o usuário é pior: **erros ad-hoc com formatos inconsistentes**. Alguns tool arms retornam `ToolError` estruturado; outros retornam `serde_json::json!` aleatórios. Para um usuário via Dashboard, isso significa mensagens de erro que variam de "error: db_error" a mensagens em português e inglês misturadas. A recomendação de padronização deveria incluir um **design system de mensagens de erro** com ações corretivas sugeridas.

**Onboarding:** O relatório não aborda onboarding. Para um novo desenvolvedor, as 26 crates, 31 tools e múltiplos modos de runtime (`DeterministicOnly`, `ExternalIdeSubagent`, etc.) criam uma parede de complexidade. Não há caminho progressivo de descoberta. O Dashboard deveria ter um "modo de primeiros passos" que oculta features avançadas até que o usuário tenha indexado seu primeiro workspace.

**Delight vs Function:** As recomendações são quase inteiramente pragmáticas (pool de conexões, tree-sitter, HNSW). Isso é correto para um alpha, mas o relatório não sugere nenhuma feature de **delight** — como celebrar milestones ("1000 memórias indexadas!"), visualizações do grafo de conhecimento, ou gamificação leve do uso. O `Graph3D` existe mas não é mencionado como oportunidade de engajamento.

**JTBD Alignment:** O job-to-be-done principal do Brainiak é "me ajude a lembrar e reutilizar contexto de código sem perder tempo procurando". As recomendações de HNSW e tree-sitter servem indiretamente a esse job, mas **nada no relatório fala em medir se os context packs realmente ajudam o desenvolvedor** a resolver tarefas mais rápido. Recomendações de arquitetura precisam de KPIs de outcome do usuário: taxa de aceitação de patches, tempo até resolução de bug, NPS.

**What was missed:** O relatório **não considera a experiência cross-platform**. A análise de `AppState` e `VectorIndex` assume um desktop poderoso, mas muitos desenvolvedores usam laptops com bateria limitada. O polling do file watcher a cada 5s e o O(N) scan de vetores drenam bateria sem nenhum modo de economia de energia. Um modo "battery saver" que reduz frequência de indexação e desativa embeddings seria uma necessidade de UX real, não apenas uma otimização técnica.