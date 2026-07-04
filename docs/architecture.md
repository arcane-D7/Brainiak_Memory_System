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

The Rust workspace is organised into 5 logical layers containing 29 crates.

```mermaid
flowchart TB
    subgraph L4["L4 Presentation"]
        cli["brainiak-cli"]
        mcp_server["brainiak-mcp"]
        rest_api["brainiak-api"]
        gateway["brainiak-gateway"]
        desktop["brainiak-desktop"]
    end

    subgraph L3["L3 Application"]
        backup_service["brainiak-backup"]
        sync_service["brainiak-sync"]
        subagents["brainiak-subagents"]
        agents["brainiak-agents"]
        terminal["brainiak-terminal"]
    end

    subgraph L2["L2 Domain"]
        domain["brainiak-core"]
        index_domain["brainiak-indexer"]
        memory_domain["brainiak-memory"]
        policy_domain["brainiak-policy"]
        model_domain["brainiak-models"]
        auth["brainiak-auth"]
        graph["brainiak-graph"]
        audit["brainiak-audit"]
        retrieval["brainiak-retrieval"]
        bitnet["brainiak-bitnet"]
        conversations["brainiak-conversations"]
        techstack["brainiak-techstack"]
    end

    subgraph L1["L1 Infrastructure"]
        storage["brainiak-storage"]
        search["brainiak-search"]
        git_adapter["brainiak-git"]
        ast["brainiak-ast"]
        sandbox["brainiak-sandbox"]
    end

    subgraph L0["L0 Foundation"]
        core["brainiak-core"]
        telemetry["brainiak-telemetry"]
        bench["brainiak-bench"]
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
| **L0 Foundation** | Shared types, core utilities, telemetry, benchmarks |
| **L1 Infrastructure** | SQLite access, BM25/vector search, Git parsing, AST parsing, sandbox execution |
| **L2 Domain** | Business entities and rules: workspace, memory, policy, index, model, auth, graph, audit, retrieval, BitNet, conversations, tech stack |
| **L3 Application** | Orchestration: backup, sync, subagents, agents, terminal execution |
| **L4 Presentation** | User-facing surfaces: CLI, MCP server, REST API, desktop app, local AI gateway |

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
| `workspaces` | Workspace metadata, roots, storage/runtime modes |
| `workspace_policies` | Per-workspace policy JSON |
| `model_providers` | LLM provider endpoints, API keys (encrypted), priority |
| `subagent_profiles` | Subagent configurations |
| `audit_events` | Security and policy decision audit trail |
| `memory_raw_events` | Raw agent / human learnings |
| `memory_episodes` | Consolidated thematic episodes |
| `memory_facts` | Structured facts with confidence and evidence |
| `graph_nodes` / `graph_edges` | Knowledge graph nodes and relationships |
| `backup_manifests` | Backup provider, path, encryption metadata |
| `projects` | Project metadata within workspaces |
| `conversations` / `conversation_messages` | Imported conversation history |
| `event_memory` | Event memory linking events to entities |
| `workflow_skills` | Automatically extracted workflow patterns |
| `policies` | Fine-grained tool access policies |
| `workspace_api_keys` | Per-workspace API key hashes |
| `policy_audit_log` | Secret firewall redaction/rehydration events |
| `conversation_nodes` / `conversation_edges` | Conversation graph nodes and edges |
| `gateway_telemetry` | Gateway observability metrics |
| `requests` / `responses` | Raw request and sanitized response logs |
| `provider_metrics` | Per-provider latency and error metrics |
| `model_benchmarks` | Per-model benchmark scores |
| `tool_events` | Tool call history |

### Indexes

Key indexes across storage tables for query performance:
- `idx_audit_events_workspace` on `audit_events(workspace_id)`
- `idx_graph_nodes_workspace_kind` on `graph_nodes(workspace_id, kind)`
- `idx_memory_episodes_ts` on `memory_episodes(workspace_id, created_at DESC)`
- `idx_memory_facts_confidence` on `memory_facts(workspace_id, confidence DESC)`
- `idx_conversations_workspace` on `conversations(workspace_id)`
- `idx_gateway_telemetry_timestamp` on `gateway_telemetry(timestamp)`
- `idx_tool_events_timestamp` on `tool_events(timestamp DESC)`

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
| **Modular crate graph** | 29 crates (incl. auth, graph, audit, retrieval, subagents, agents, terminal, bench) compile in parallel and allow consumers to depend only on what they need. |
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
