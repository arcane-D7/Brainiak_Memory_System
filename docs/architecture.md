# Brainiak Memory System — Architecture

*Last updated: 2026-06-19*

This document describes the high-level architecture, data flows, and key design decisions of the Brainiak Memory System.

---

## 1. High-Level System Context

Brainiak is a local-first, memory-augmented coding companion. It exposes capabilities to AI agents through the Model Context Protocol (MCP) and to human developers through a CLI, REST API, and web dashboard.

```mermaid
flowchart TB
    subgraph Human["Human Developer"]
        CLI["CLI<br/><code>brainiak</code>"]
        Dashboard["Dashboard<br/>http://localhost:3000"]
        Desktop["Desktop App"]
    end

    subgraph Brainiak["Brainiak Core"]
        MCP["MCP Server<br/>stdio / sse"]
        REST["REST API<br/>Axum"]
        Gateway["Local AI Gateway<br/>OpenAI-compatible proxy"]
        Core["Application Core<br/>tools / policies / tasks"]
        Store["Storage Layer<br/>SQLite + WAL"]
    end

    subgraph External["External"]
        IDE["IDE Agent<br/>Copilot / Cursor / Claude"]
        LLM["LLM Provider<br/>OpenAI / Anthropic / Ollama"]
        VCS["Version Control<br/>Git"]
    end

    IDE -->|MCP stdio| MCP
    IDE -->|OpenAI-compatible| Gateway
    CLI -->|gRPC / REST| REST
    Dashboard -->|HTTP| REST
    Desktop -->|HTTP| REST
    MCP --> Core
    REST --> Core
    Gateway --> Core
    Gateway -->|proxy| LLM
    Core --> Store
    Core -->|embeddings| LLM
    Core -->|index source| VCS
```

---

## 2. Crate Dependency Graph

The Rust workspace is organised into 5 logical layers containing 26 crates.

```mermaid
flowchart TB
    subgraph L4["L4 Presentation"]
        cli["brainiak-cli"]
        dashboard["brainiak-dashboard"]
        desktop["brainiak-desktop"]
        mcp_server["brainiak-mcp-server"]
        rest_api["brainiak-rest-api"]
        gateway["brainiak-gateway"]
    end

    subgraph L3["L3 Application"]
        app_core["brainiak-app-core"]
        task_engine["brainiak-task-engine"]
        context_packs["brainiak-context-packs"]
        backup_service["brainiak-backup-service"]
    end

    subgraph L2["L2 Domain"]
        domain["brainiak-domain"]
        index_domain["brainiak-index-domain"]
        memory_domain["brainiak-memory-domain"]
        policy_domain["brainiak-policy-domain"]
        model_domain["brainiak-model-domain"]
        bitnet["brainiak-bitnet"]
        conversations["brainiak-conversations"]
        techstack["brainiak-techstack"]
    end

    subgraph L1["L1 Infrastructure"]
        storage["brainiak-storage"]
        search["brainiak-search"]
        embeddings["brainiak-embeddings"]
        git_adapter["brainiak-git-adapter"]
        crypto["brainiak-crypto"]
        llm_client["brainiak-llm-client"]
        ast["brainiak-ast"]
        sandbox["brainiak-sandbox"]
    end

    subgraph L0["L0 Foundation"]
        common["brainiak-common"]
        macros["brainiak-macros"]
        config["brainiak-config"]
        logging["brainiak-logging"]
        telemetry["brainiak-telemetry"]
    end

    L4 --> L3
    L3 --> L2
    L2 --> L1
    L1 --> L0
    L3 --> L1
```

### Layer responsibilities

| Layer | Responsibility |
|-------|---------------|
| **L0 Foundation** | Shared types, configuration schemas, procedural macros, logging, telemetry |
| **L1 Infrastructure** | SQLite access, BM25/vector search, embedding generation, Git parsing, crypto, LLM HTTP clients, AST parsing, sandbox execution |
| **L2 Domain** | Business entities and rules: workspace, memory, policy, index, model, BitNet, conversations, tech stack |
| **L3 Application** | Orchestration: task engine, context pack builder, backup scheduler |
| **L4 Presentation** | User-facing surfaces: CLI, MCP server, REST API, web dashboard, desktop app, local AI gateway |

---

## 3. MCP Tool Execution Flow

When an AI agent requests a tool, the request traverses the following pipeline:

```mermaid
sequenceDiagram
    participant IDE as IDE Agent
    participant MCP as MCP Server
    participant Reg as Tool Registry
    participant Pol as Policy Engine
    participant Store as Storage
    participant Ret as Retrieval Engine

    IDE->>MCP: stdio JSON-RPC: tools/call
    MCP->>Reg: resolve tool_id
    Reg-->>MCP: ToolSpec + handler ref
    MCP->>Pol: evaluate policy (scope, rate, sensitivity)
    Pol-->>MCP: ALLOW / DENY
    alt ALLOW
        MCP->>Store: read / write data
        Store-->>MCP: raw records
        MCP->>Ret: rank / filter / deduplicate
        Ret-->>MCP: ranked results
        MCP-->>IDE: JSON-RPC response
    else DENY
        MCP-->>IDE: error: policy_violation
    end
```

Key checks performed by the Policy Engine:
- **Scope**: does the active workspace permit this tool?
- **Rate**: is the caller within the request budget?
- **Sensitivity**: does the query touch encrypted or excluded paths?

---

## 4. Data Flow: Context Pack Generation

Context packs are the primary value of Brainiak: they give an AI agent the *right* code for the current task without exceeding token budgets.

```mermaid
flowchart LR
    Task["1. Task Query<br/>natural language"]
    Parse["2. Parse & Tokenize"]
    BM25["3. BM25 Keyword Search"]
    Cosine["4. Cosine Similarity<br/>semantic vectors"]
    RRF["5. RRF Fusion<br/>rank reciprocal fusion"]
    Budget["6. Budget Trimmer<br/>token limit"]
    Sensitivity["7. Sensitivity Filter<br/>exclude secrets"]
    Memory["8. Memory Enrichment<br/>add past events"]
    Policy["9. Policy Check<br/>workspace rules"]
    Output["10. Output Pack<br/>JSON with file spans"]

    Task --> Parse --> BM25 --> RRF
    Parse --> Cosine --> RRF
    RRF --> Budget --> Sensitivity --> Memory --> Policy --> Output
```

### Retrieval pipeline details

| Stage | Description |
|-------|-------------|
| **Task Query** | The agent passes a description of the current coding task. |
| **Parse & Tokenize** | Query is normalised, stemmed, and split into n-grams. |
| **BM25** | Full-text search over the code index (file names, symbols, comments). |
| **Cosine Similarity** | Vector search using embeddings of both query and source chunks. |
| **RRF Fusion** | Combines BM25 and cosine rankings with reciprocal rank fusion (`k=60`). |
| **Budget Trimmer** | Greedy selection of top-scoring chunks until the token budget is exhausted. |
| **Sensitivity Filter** | Drops files matching encrypted or excluded glob patterns. |
| **Memory Enrichment** | Injects relevant past decisions, errors, and learnings from the memory store. |
| **Policy Check** | Validates the final pack against workspace policies (e.g., max file count). |
| **Output Pack** | JSON with `files[]` → `{path, start_line, end_line, relevance_score, snippet}`. |

---

## 5. Storage Schema

Brainiak uses a single SQLite database per workspace. WAL mode is enabled for concurrent readers.

### Key tables

| Table | Purpose |
|-------|---------|
| `workspaces` | Workspace metadata, created_at, policy_id |
| `files` | Indexed file paths, checksums, last_indexed |
| `symbols` | Functions, structs, traits, modules with line ranges |
| `chunks` | Text chunks for embedding and BM25 (content, language, embedding_blob) |
| `memory_events` | Persistent agent / human learnings (type, title, content, tags, timestamp) |
| `policies` | JSON rules governing tool access and data sensitivity |
| `backups` | Backup manifest (provider, path, encryption_key_id, status) |
| `model_configs` | LLM provider endpoints, API keys (encrypted), priority |

### Indexes

- `idx_chunks_embedding`: IVFFlat index on `chunks.embedding_blob` (via `sqlite-vec`)
- `idx_symbols_name`: FTS5 on `symbols.name` + `symbols.doc_comment`
- `idx_memory_tags`: GIN-like tags array for fast filtering

---

## 6. Key Design Decisions

| Decision | Rationale |
|----------|-----------|
| **SQLite + WAL** | Single-file, zero-config, reliable; WAL gives read concurrency without locking writers. |
| **MCP stdio** | Universal transport supported by every major IDE; no network stack required. |
| **BM25 + cosine + RRF** | BM25 captures exact keyword matches; cosine captures semantic similarity; RRF fuses without requiring score calibration. |
| **Local-first** | All data stays on the user's machine by default; no external dependency for core functionality. |
| **Workspace isolation** | Each project gets its own DB + index; prevents cross-contamination and simplifies backup. |
| **Encrypted backups** | AES-256-GCM with PBKDF2 key derivation; master password never stored. |
| **Modular crate graph** | 25 small crates (incl. bitnet, conversations, techstack, ast, sandbox) compile in parallel and allow consumers to depend only on what they need. |
| **Rust everywhere** | Type safety, performance, and single-binary deployment. |

---

## 7. Runtime Modes

Brainiak can operate in three security postures:

| Mode | Network | LLM | Storage | Use case |
|------|---------|-----|---------|----------|
| **Online** | Full | Cloud providers | Local + cloud backup | Default; maximum capability |
| **Offline** | None | Ollama (local) | Local only | Air-gapped dev networks |
| **Airgap** | None | None (static packs only) | Local, no sync | High-security environments |

Switching modes:

```bash
brainiak config set runtime.mode offline
brainiak config set runtime.mode airgap
```

In **airgap** mode, the dashboard and MCP server still function, but all LLM-dependent features (embedding generation, model chat) are disabled. Context packs rely solely on pre-built indexes.
