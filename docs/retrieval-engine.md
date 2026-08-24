# Retrieval Engine

Retrieval prepares context packs for coding tasks. The main entry point is the MCP tool `prepare_context_pack`; the REST equivalent is `POST /api/v1/context/prepare`.

## Inputs

```bash
brainiak context prepare --workspace my-project --task "trace the auth middleware"
```

The tool uses the workspace index, task text, memory, project context, related tests, graph data, and policy state. The `ContextBudget` default is 12,000 tokens, up to 8 files and 80 lines per snippet, with a 500-token policy reserve.

## Ranking signals

The retrieval crate provides BM25 ranking over paths and symbols, symbol proximity, Git recency, cosine similarity for embeddings, and Reciprocal Rank Fusion helpers. Exact pipeline composition belongs to the context tool implementation and can change as the project evolves.

## Safety and limits

Before content is returned, policy and file-boundary checks can exclude protected paths or require a preview. The indexer respects Git ignore rules and `.brainiakignore`; files larger than 1 MiB skip symbol parsing while remaining in the metadata index.

## Related operations

```bash
brainiak search --workspace my-project --query "authentication" --limit 10
brainiak index rebuild --workspace my-project
brainiak index status --workspace my-project
```

Use [MCP tools](mcp-tools.md) for the public retrieval tool schemas and [memory-engine.md](memory-engine.md) for memory storage.
