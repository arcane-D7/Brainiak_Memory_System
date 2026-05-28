# Brainiak Multi-Project Workspace Intelligence & Conversation Memory Implementation Plan

## 0. Executive Summary

This document defines the implementation plan for evolving Brainiak from a local-first MCP context gateway into a multi-project workspace intelligence system.

The target architecture supports:

- Workspaces containing multiple independent or related repositories/projects.
- Project-scoped search and context generation by default.
- Explicit cross-project reasoning only when requested or when project links are known.
- Relative-path-only file references in all user-facing outputs.
- File-level and project-level relationship graphs.
- Explainable retrieval with ranking breakdowns and relationship classification.
- Conversation/Event Memory imported from external coding assistant chats, including VS Code/GitHub Copilot chat history.
- Compaction markers to preserve context lost during LLM/harness summarization.
- Conversation references inside context packs.
- Workflow skill extraction from user chat history and coding patterns.
- Safer `run_task` execution bound to project roots.
- Better MCP tool design for IDE agents and local/remote LLM agents.

The core product shift is:

```txt
From:
  Workspace indexer + MCP tools

To:
  Multi-project workspace intelligence graph + event memory + explainable context packs
```

---

## 1. Core Concepts

### 1.1 Workspace

A `Workspace` is the user's logical working environment.

It may contain one or more projects/repositories, which may or may not be related.

Examples:

```txt
workspace: household-os
  projects:
    web-app
    mobile-app
    api
    shared-ui
    shared-types
    e2e
    infra
```

A workspace should no longer be treated as a single repository.

### 1.2 Project / Repository

A `Project` is a concrete codebase or repository root inside a workspace.

A project may be:

- A Git repository.
- A monorepo package.
- A subdirectory.
- A documentation project.
- An infra/deployment folder.
- A shared package used by other projects.

Every normal query should be project-scoped.

### 1.3 File

A `File` always belongs to a project.

Internally, Brainiak may store the absolute path, but externally it must expose only:

```txt
project_id + relative_path
```

Example display paths:

```txt
web-app:src/app/login/page.tsx
api:src/routes/auth.ts
shared-ui:src/components/Button.tsx
```

### 1.4 Relationship

A relationship is an edge between:

- file → file
- project → project
- conversation → file
- conversation → project
- memory event → file
- skill → conversation
- context pack → conversation marker

Each relationship must include:

```txt
relation_type
source
confidence
evidence
created_at
updated_at
```

### 1.5 Conversation/Event Memory

Conversation/Event Memory stores imported or generated operational history:

- IDE chats.
- GitHub Copilot chats.
- VS Code chat history.
- MCP tool calls.
- Context pack generations.
- User decisions.
- Agent decisions.
- Compacting/summarization events.
- File/project relationship discoveries.
- Workflow skill candidates.

This memory should be queryable and available to context packs.

---

## 2. Guiding Principles

### 2.1 Project-Scoped by Default

Every normal query should require:

```txt
workspace_id
project_id
```

If a workspace has multiple projects and no `project_id` is provided, Brainiak should return a structured ambiguity error.

Cross-project search should require explicit scope:

```txt
scope = "workspace"
scope = "linked_projects"
```

### 2.2 No Absolute Paths in Agent-Facing Output

Absolute paths should never be returned by default to IDE agents or remote providers.

Use:

```json
{
  "project_id": "web-app",
  "relative_path": "src/app/login/page.tsx",
  "display_path": "web-app:src/app/login/page.tsx"
}
```

### 2.3 Explain Every Result

Every returned file/symbol/conversation/memory result should include:

```txt
score
confidence
relation_types
why
score_breakdown
evidence
```

### 2.4 Separate Declared and Inferred Knowledge

Relationships must distinguish between:

```txt
user_declared
code_inferred
git_inferred
memory_inferred
conversation_inferred
llm_inferred
```

User-declared relations should have high confidence and priority.

LLM-inferred relations must remain lower-confidence until validated.

### 2.5 Local-First and Privacy-Preserving

Conversation history may contain sensitive data.

Default behavior:

```txt
local-only
read-only import
no remote processing unless explicitly allowed
redaction before context pack inclusion
remote_provider_can_use_conversations = false
```

---

## 3. Target Data Model

### 3.1 `projects`

Stores all projects/repositories inside a workspace.

Fields:

```txt
id
workspace_id
name
root_path
relative_label
repo_url
git_remote
git_branch
git_commit
role
language_stack_json
frameworks_json
package_manager
created_at
updated_at
```

Notes:

- `root_path` is internal-only.
- `relative_label` or `name` is used for display.
- `role` can be inferred or user-declared.

Example roles:

```txt
frontend
backend
mobile
shared_library
design_system
database
infra
docs
e2e_tests
unknown
```

### 3.2 `project_index_status`

Tracks indexing state per project.

Fields:

```txt
workspace_id
project_id
last_indexed_at
file_count
symbol_count
dependency_count
git_branch
git_commit
dirty_state
index_version
index_hash
```

### 3.3 `indexed_files`

Stores file metadata.

Fields:

```txt
id
workspace_id
project_id
relative_path
absolute_path
language
content_hash
size_bytes
line_count
symbol_count
sensitivity
last_indexed_at
```

External outputs must not include `absolute_path`.

### 3.4 `indexed_symbols`

Stores extracted symbols.

Fields:

```txt
id
workspace_id
project_id
file_id
relative_path
name
kind
line
column
signature
visibility
exported
```

### 3.5 `file_relations`

Stores relationships between files.

Fields:

```txt
id
workspace_id
from_project_id
from_file_id
from_relative_path
to_project_id
to_file_id
to_relative_path
relation_type
source
confidence
evidence_json
created_at
updated_at
```

Recommended relation types:

```txt
imports
imported_by
exports
test_of
tested_by
same_feature_cluster
same_directory
same_package
recently_changed_together
git_cochange
semantic_similarity
memory_link
conversation_link
graph_link
cross_project_dependency
api_counterpart
shared_type
config_related
documentation_related
```

### 3.6 `project_relations`

Stores relationships between projects.

Fields:

```txt
id
workspace_id
from_project_id
to_project_id
relation_type
reason
source
confidence
evidence_json
created_at
updated_at
```

Recommended relation types:

```txt
depends_on
imports_from
api_client_of
shares_types_with
shares_ui_with
tested_by
deploys_with
documented_by
same_domain
same_feature_area
```

### 3.7 `conversation_sources`

Stores external chat source metadata.

Fields:

```txt
id
kind
name
storage_path
detected_at
last_imported_at
status
metadata_json
```

Example `kind` values:

```txt
vscode
github_copilot
cursor
claude_code
manual
unknown
```

### 3.8 `conversations`

Stores imported chat sessions.

Fields:

```txt
id
workspace_id
project_id nullable
source_id
external_id
title
created_at
updated_at
last_imported_at
message_count
summary
content_hash
metadata_json
```

### 3.9 `conversation_messages`

Stores normalized chat messages.

Fields:

```txt
id
conversation_id
workspace_id
project_id nullable
external_message_id
role
content
timestamp
message_index
token_estimate
sensitivity
content_hash
embedding nullable
metadata_json
```

Roles:

```txt
user
assistant
system
tool
unknown
```

### 3.10 `conversation_markers`

Stores special markers in conversations.

Fields:

```txt
id
conversation_id
workspace_id
project_id nullable
marker_type
label
message_index
timestamp
summary_before
summary_after
generated_by
confidence
metadata_json
```

Marker types:

```txt
conversation_start
compaction
manual_checkpoint
tool_call
decision
context_pack_generated
agent_handoff
```

### 3.11 `conversation_links`

Links conversations/messages/markers to projects, files, symbols, memories, or context packs.

Fields:

```txt
id
workspace_id
conversation_id
message_id nullable
marker_id nullable
target_type
target_id
project_id nullable
relative_path nullable
symbol nullable
relation_type
source
confidence
evidence_json
created_at
```

Relation types:

```txt
conversation_mentions_project
conversation_mentions_file
conversation_mentions_symbol
conversation_decision_about_file
conversation_created_skill
conversation_changed_workflow
conversation_explains_relation
```

### 3.12 `event_memory`

Unified operational event memory.

Fields:

```txt
event_id
workspace_id
project_id nullable
source
event_type
actor
content
summary
linked_files_json
linked_projects_json
linked_symbols_json
conversation_id nullable
marker_id nullable
sensitivity
created_at
embedding nullable
metadata_json
```

Event sources:

```txt
mcp
cli
api
dashboard
conversation_import
user_declared
agent
system
```

Event types:

```txt
mcp_tool_call
context_pack_generated
run_task_executed
run_task_denied
memory_event_recorded
chat_imported
chat_compaction_detected
project_relation_declared
file_relation_inferred
workflow_skill_generated
user_decision
agent_decision
```

### 3.13 `workflow_skills`

Stores inferred or user-approved workflow skills.

Fields:

```txt
id
workspace_id
project_id nullable
name
description
trigger_conditions_json
recommended_tools_json
instructions
source_conversations_json
source_events_json
confidence
status
created_at
updated_at
```

Statuses:

```txt
candidate
approved
installed
disabled
archived
```

---

## 4. CLI Implementation Plan

### 4.1 Project Management Commands

Add:

```bash
brainiak project add --workspace <workspace_id> --id <project_id> --path <path>
brainiak project list --workspace <workspace_id>
brainiak project show --workspace <workspace_id> --id <project_id>
brainiak project remove --workspace <workspace_id> --id <project_id>
brainiak project update --workspace <workspace_id> --id <project_id> ...
```

Optional metadata:

```bash
--name
--role
--repo-url
--package-manager
--framework
```

### 4.2 Project Indexing Commands

Add project-scoped indexing:

```bash
brainiak index rebuild --workspace <workspace_id> --project <project_id>
brainiak index rebuild --workspace <workspace_id> --all-projects
brainiak index status --workspace <workspace_id> --project <project_id>
brainiak index status --workspace <workspace_id> --all-projects
```

### 4.3 Project Relation Commands

Add:

```bash
brainiak relation project add \
  --workspace <workspace_id> \
  --from <project_id> \
  --to <project_id> \
  --type <relation_type> \
  --reason "<reason>"

brainiak relation project list --workspace <workspace_id>
brainiak relation project explain --workspace <workspace_id> --project <project_id>
```

### 4.4 Conversation Import Commands

Add:

```bash
brainiak conversations detect
brainiak conversations list --source vscode
brainiak conversations import --workspace <workspace_id> --project <project_id> --source vscode --chat-id <id>
brainiak conversations import-all --workspace <workspace_id> --source vscode
brainiak conversations watch --workspace <workspace_id> --source vscode
```

Options:

```txt
--project
--scope workspace|project
--since
--include-compactions
--redact-sensitive
--dry-run
```

### 4.5 Conversation Marker Commands

Add:

```bash
brainiak conversations mark-compaction \
  --conversation <conversation_id> \
  --message-index <index> \
  --label "<label>"

brainiak conversations mark-checkpoint \
  --conversation <conversation_id> \
  --message-index <index> \
  --label "<label>"
```

### 4.6 Conversation Search Commands

Add:

```bash
brainiak conversations search \
  --workspace <workspace_id> \
  --project <project_id> \
  --query "<query>"

brainiak conversations summary --conversation <conversation_id>
```

### 4.7 Workflow Skill Commands

Add:

```bash
brainiak skills generate --workspace <workspace_id> --project <project_id>
brainiak skills list --workspace <workspace_id>
brainiak skills show --id <skill_id>
brainiak skills approve --id <skill_id>
brainiak skills install --id <skill_id> --provider copilot
```

---

## 5. MCP Tool Evolution

### 5.1 Existing Tools to Update

Current tools should remain, but evolve to support project-aware behavior.

#### `prepare_context_pack`

Add:

```txt
project_id
scope
include_linked_projects
include_conversation_history
include_project_memory
include_file_relations
include_score_breakdown
max_conversation_items
include_compaction_markers
```

Default:

```txt
scope = "project"
```

#### `get_workspace_orientation`

Evolve to return multi-project orientation:

```txt
workspace summary
projects
project roles
project dependencies
known links
entrypoints by project
package managers by project
frameworks by project
shared packages
```

#### `find_symbol`

Add:

```txt
project_id optional
scope: project|linked_projects|workspace
```

If `project_id` is missing in a multi-project workspace and scope is `project`, return an ambiguity error.

#### `find_file_by_intent`

Add:

```txt
project_id
scope
include_linked_projects
```

Return relation explanations and confidence.

#### `search_workspace`

Redefine as cross-project search.

For single-project search, introduce `search_project`.

#### `get_related_tests`

Add project-aware results:

```txt
same_project_tests
linked_project_tests
e2e_tests
contract_tests
```

#### `search_workspace_memory`

Add:

```txt
project_id optional
scope
include_conversation_memory
```

#### `record_memory_event`

Evolve into structured Event Memory ingestion.

Add:

```txt
linked_projects
linked_files
linked_symbols
conversation_id
marker_id
event_type
sensitivity
```

#### `run_task`

Make `project_id` required.

Remove free `cwd` behavior for normal usage.

Resolve execution directory from `project.root_path`.

Reject any command that attempts to execute outside the project root.

### 5.2 New MCP Tools

Add gradually.

#### `list_projects`

Input:

```txt
workspace_id
```

Output:

```txt
project_id
name
role
root_label
file_count
symbol_count
last_indexed_at
links_count
```

#### `get_project_orientation`

Input:

```txt
workspace_id
project_id
```

Output:

```txt
project role
framework
package manager
entrypoints
important files
test commands
build commands
dependencies
linked projects
recent changes
known decisions
```

#### `search_project`

Input:

```txt
workspace_id
project_id
query
limit
include_symbols
include_files
include_memory
```

Output:

```txt
results
score_breakdown
relations
warnings
next_suggested_tools
```

#### `explain_file_relations`

Input:

```txt
workspace_id
project_id
file
depth
include_cross_project
```

Output:

```txt
imports
imported_by
tests
cochanged_files
semantic_neighbors
memory_links
conversation_links
project_links
```

#### `explain_project_relations`

Input:

```txt
workspace_id
project_id
```

Output:

```txt
depends_on
depended_by
api_links
shared_packages
test_links
deployment_links
confidence
evidence
```

#### `record_project_relation`

Input:

```txt
workspace_id
from_project_id
to_project_id
relation_type
reason
confidence
```

Output:

```txt
relation_id
status
```

#### `search_conversation_history`

Input:

```txt
workspace_id
project_id optional
query
scope
include_compactions
limit
```

Output:

```txt
messages
summaries
markers
decisions
linked_files
score_breakdown
```

#### `list_conversations`

Input:

```txt
workspace_id
project_id optional
source optional
```

Output:

```txt
conversation_id
title
source
project_links
message_count
last_imported_at
markers_count
summary
```

#### `get_conversation_summary`

Input:

```txt
conversation_id
include_markers
include_decisions
include_linked_files
```

Output:

```txt
summary
decisions
markers
linked_projects
linked_files
important_messages
```

#### `record_conversation_marker`

Input:

```txt
conversation_id
marker_type
message_index
label
summary_before optional
summary_after optional
```

Output:

```txt
marker_id
status
```

#### `generate_workflow_skills`

Input:

```txt
workspace_id
project_id optional
conversation_ids optional
scope
```

Output:

```txt
skills
evidence
confidence
suggested_install_targets
```

#### `get_event_timeline`

Input:

```txt
workspace_id
project_id optional
scope
limit
```

Output:

```txt
events
conversation_markers
decisions
context_pack_events
task_events
```

---

## 6. Context Pack v2

### 6.1 Input

Target schema:

```txt
workspace_id
project_id
task
scope
include_linked_projects
include_conversation_history
include_project_memory
include_file_relations
include_score_breakdown
max_files
max_snippets
max_conversation_items
include_compaction_markers
```

### 6.2 Output

Target shape:

```txt
id
workspace_id
primary_project_id
scope
task
intent
confidence
estimated_tokens

files_by_project
snippets_by_project
symbols_by_project
tests_by_project

file_relations
project_relations
conversation_references
prior_decisions
workflow_patterns
risks
excluded
policy_notes
provider_constraints
score_explanations
next_suggested_tools
```

### 6.3 Conversation References

Each conversation reference should include:

```txt
conversation_id
chat_name
source
marker_id optional
message_range optional
relevance
reason
summary
linked_files
linked_projects
confidence
```

### 6.4 Compaction References

When relevant, include:

```txt
compaction_marker_id
conversation_id
label
summary_before
summary_after
message_index
relevance_reason
```

Purpose:

- Recover decisions that happened before context compression.
- Preserve important long-running task history.
- Improve continuity in multi-turn agent workflows.

### 6.5 Score Explanations

Each file result should include:

```txt
score
confidence
relation_types
why
matched_terms
matched_symbols
matched_memory
matched_conversation
score_breakdown
```

Recommended score components:

```txt
bm25
symbol
path
graph
semantic
memory
conversation
recency
git_cochange
policy_penalty
```

---

## 7. Ranking and Retrieval Architecture

### 7.1 Retrieval Sources

Use multiple retrieval sources:

```txt
BM25 lexical search
exact path search
exact symbol search
filename search
directory search
dependency graph
file relations
project relations
embeddings
memory episodes
conversation history
git recency
git co-change
```

### 7.2 Ranking Fusion

Use RRF or weighted scoring.

Recommended RRF sources:

```txt
bm25_rank
symbol_rank
graph_rank
embedding_rank
memory_rank
conversation_rank
git_rank
```

### 7.3 Explainable Output

Every result should include both final score and source-specific evidence.

Example conceptual output:

```txt
web-app:src/lib/auth/client.ts

score: 0.89
confidence: high

relation_types:
  - symbol_match
  - imports_api_client
  - conversation_link

why:
  Auth client appears in previous conversation and imports API session endpoint.

score_breakdown:
  lexical: 0.22
  symbol: 0.18
  graph: 0.21
  memory: 0.14
  conversation: 0.11
  recency: 0.03
```

---

## 8. Conversation Import Architecture

### 8.1 Importer Module

Create:

```txt
crates/brainiak-conversations
```

Responsibilities:

```txt
detect_vscode_chat_storage
list_available_chats
import_chat
import_chat_incremental
watch_chat_updates
extract_compaction_markers
link_chat_to_project
redact_sensitive_content
normalize_messages
```

### 8.2 VS Code / GitHub Copilot Import

The importer should:

- Detect VS Code storage locations.
- Open storage read-only.
- Never mutate the original database/files.
- Normalize chat sessions into Brainiak tables.
- Deduplicate using external IDs and content hashes.
- Store source metadata.
- Link conversations to workspace/project/files where possible.

### 8.3 Read-Only Principle

The importer must not write to VS Code or Copilot storage.

Implementation rule:

```txt
external chat storage = read-only source
Brainiak database = normalized copy/index
```

### 8.4 Incremental Import

Store import runs:

```txt
conversation_import_runs
```

Fields:

```txt
id
source_id
workspace_id
project_id nullable
started_at
finished_at
status
messages_imported
messages_skipped
errors_json
```

Use `last_imported_at` and content hashes to avoid duplicate imports.

---

## 9. Compaction Marker Detection

### 9.1 Why This Matters

Long chats often undergo compaction/summarization by the harness or LLM host.

This can cause:

- Lost details.
- Less precise memory.
- Missing decisions.
- Incorrect reconstruction of prior context.

Brainiak should preserve these transition points.

### 9.2 Detection Sources

Possible signals:

```txt
explicit summary messages
"previous context"
"conversation summarized"
"compressed"
"continuation"
sudden long assistant summary
metadata markers from host if available
large discontinuity in topic density
tool/system transition markers
```

### 9.3 Marker Types

```txt
compaction
manual_checkpoint
agent_handoff
context_pack_generated
decision
```

### 9.4 Manual Marker Support

Add CLI:

```bash
brainiak conversations mark-compaction \
  --conversation <conversation_id> \
  --message-index <message_index> \
  --label "<label>"
```

Add MCP:

```txt
record_conversation_marker
```

### 9.5 Context Pack Usage

When a task is related to pre-compaction content, context pack should include:

```txt
Relevant prior conversation before compaction cmp_03:
- decision X
- file Y
- unresolved issue Z
```

---

## 10. Event Memory Integration

### 10.1 Unified Event Memory

All meaningful operational actions should become events:

```txt
MCP tool call
context pack generated
run_task executed
run_task denied
memory event recorded
chat imported
chat compaction detected
project relation declared
file relation inferred
workflow skill generated
user decision
agent decision
```

### 10.2 Event Links

Events should link to:

```txt
workspace
project
file
symbol
conversation
marker
context pack
tool call
```

### 10.3 Search

Event Memory should be searchable by:

```txt
workspace
project
file
symbol
conversation
event_type
query
date range
```

### 10.4 Context Pack Inclusion

Context packs should include event memory when relevant:

```txt
prior_decisions
recent_events
conversation_references
workflow_patterns
```

---

## 11. Workflow Skill Extraction

### 11.1 Purpose

Use conversation history and event memory to identify recurring user workflows.

Examples:

```txt
Hypothesis Ensemble Debugging
Copilot autonomous agent prompting
Release-readiness checklist generation
Pixel-perfect Figma implementation workflow
Multi-model code review flow
Driver/debug investigation workflow
```

### 11.2 Extraction Signals

From conversations:

```txt
repeated instructions
debugging patterns
preferred tool sequences
naming conventions
architecture preferences
testing expectations
prompt templates
model routing choices
```

From events:

```txt
frequent MCP tool sequences
common project scopes
recurring commands
approval/rejection patterns
```

### 11.3 Skill Candidate Generation

Create `workflow_skills` in `candidate` status.

A skill should include:

```txt
name
description
trigger_conditions
recommended_tools
instructions
source_conversations
source_events
confidence
```

### 11.4 Skill Installation

Approved skills can be installed into:

```txt
AGENTS.md
.github/copilot-instructions.md
CLAUDE.md
.cursor/rules
.clinerules
.opencode/AGENTS.md
```

---

## 12. Security and Privacy

### 12.1 Conversation Import Security

Default policies:

```txt
conversation_history_allowed = true
remote_provider_can_use_conversations = false
require_preview_for_conversation_context = true
```

### 12.2 Redaction Pipeline

Before indexing or including chat content in a context pack, run:

```txt
secret pattern detection
path sensitivity detection
API key detection
private key detection
.env detection
token-like string detection
user-configurable redaction rules
```

### 12.3 Sensitive Conversation Data

Each message should have:

```txt
sensitivity: public|internal|sensitive
```

Context pack should exclude sensitive conversation entries unless explicitly allowed.

### 12.4 Source Traceability

Every imported chat result must preserve:

```txt
source
conversation_id
message_id
marker_id
import_run_id
```

### 12.5 Deletion

Add:

```bash
brainiak conversations delete --conversation <id>
brainiak conversations redact --conversation <id>
brainiak conversations export --conversation <id>
```

---

## 13. Dashboard Implementation

### 13.1 Project Explorer

Add:

```txt
Workspace
  Projects
    Files
    Symbols
    Memory
    Graph
    Relations
```

### 13.2 Project Detail Page

Show:

```txt
project metadata
index status
file count
symbol count
linked projects
recent events
known decisions
test/build commands
```

### 13.3 Project Graph Page

Visualize:

```txt
project_relations
file_relations
confidence
evidence
source
```

### 13.4 Conversation Browser

Show:

```txt
conversation title
source
linked workspace/project
messages
summaries
markers
decisions extracted
linked files
linked projects
```

### 13.5 Event Timeline

Show:

```txt
context pack generated
tool calls
run_task events
chat imports
compaction markers
project relation declarations
workflow skill generation
```

### 13.6 Context Pack Inspector

Show:

```txt
files by project
score breakdown
why each file was selected
conversation references
compaction markers
excluded files
policy notes
provider constraints
```

### 13.7 Workflow Skills Manager

Show:

```txt
candidate skills
approved skills
installed skills
source evidence
confidence
install targets
```

---

## 14. Migration Plan

### Phase 0 — Pre-Migration Safety ✅ DONE

- [x] Backup existing SQLite DB.
- [x] Add schema versioning.
- [x] Add migration tests.
- [x] Add dry-run migration command.
- **Commit**: `feat: add schema versioning and migration system for multi-project support`

### Phase 1 — Project Entity ✅ DONE

- [x] Create `projects`.
- [x] Create `project_index_status`.
- [x] For existing workspaces, create one project per existing root.
- [x] Default `project_id` to folder name or sanitized root label.
- **Commit**: `feat: add Project entity, storage tables, CLI commands for multi-workspace projects`

### Phase 2 — Index Project IDs ✅ DONE

- [x] Update indexer to emit `project_id`.
- [x] Update file paths to store both absolute and relative path.
- [x] Ensure external outputs use relative paths only.
- **Commit**: `feat: add project-scoped indexing with --project flag in CLI and indexer`

### Phase 3 — MCP Project Awareness ✅ DONE

- [x] Add `project_id` to ToolRequest struct.
- [x] Add `project_id` and `display_paths` to ContextPack.
- [x] Add `resolve_project_id()` with ambiguity error for multi-project workspaces.
- [x] Add `project_root_prefix()` and `make_display_paths()` helpers.
- [x] Update all MCP tools (prepare_context_pack, find_symbol, find_file_by_intent, search_workspace, get_related_tests, record_memory_event) to filter by project scope.
- [x] Keep backward compatibility — single-project workspaces auto-resolve project_id.
- [x] Update all ToolRequest constructors across CLI, API, and MCP crates.
- **Commit**: `feat: add MCP project awareness — project_id scope, display paths, ambiguity resolution`

### Phase 4 — Relations ✅ DONE

- [x] Add `file_relations`.
- [x] Add `project_relations`.
- [x] Add inferred relation pipeline.
- [x] Add user-declared relation API/MCP/CLI.
- **Commit**: `feat: add project relations, run_task project-root binding, CLI relation commands`

### Phase 5 — Conversation Import ✅ DONE

- [x] Add conversation types to core: Conversation, ConversationMessage, CompactionMarker, ConversationImportRun, ConversationSource.
- [x] Add storage tables: conversations, conversation_messages, compaction_markers, conversation_import_runs.
- [x] Add CRUD methods to storage: save_conversation, list_conversations, save_conversation_message, search_conversation_messages, save_compaction_marker, save_import_run.
- [x] Create brainiak-conversations crate with detect_sources(), import_jsonl_transcript(), import_all_sources().
- [x] Implement compaction marker auto-detection (compaction, checkpoint, handoff, context_pack, decision).
- [x] Add CLI: conversations detect, import, import-all, list, search, mark-compaction.
- [x] Add MCP tool: search_conversations.
- **Commit**: `feat: conversation import with VS Code/Copilot detection and auto compaction markers`

### Phase 6 — Event Memory ✅ DONE

- [x] Add `EventMemory` type to core with links to project, file, conversation, symbol, context_pack.
- [x] Add `event_memory` table to storage with rich entity linking.
- [x] Add `save_event_memory()` and `search_event_memory()` with filter by project, event_type, and query.
- [x] Add MCP tool: `search_event_memory`.
- **Commit**: `feat: event memory with entity linking and search`

### Phase 7 — Workflow Skills ✅ DONE

- [x] Add `WorkflowSkill` and `SkillStatus` types to core.
- [x] Add `workflow_skills` table to storage.
- [x] Add `save_workflow_skill()`, `list_workflow_skills()`, `get_workflow_skill()`.
- [x] Add CLI: skills create, list, approve, reject.
- **Commit**: `feat: workflow skills with extraction, approval/rejection flow`

### Phase 8 — Dashboard ✅ DONE

- [x] Add Projects page to dashboard with workspace filtering.
- [x] Add Conversations page with import list and message search.
- [x] Add REST API: `/api/v1/projects`, `/api/v1/conversations`, `/api/v1/conversations/search`, `/api/v1/skills/{workspace_id}`.
- **Commit**: `feat: dashboard — projects, conversations pages + REST API endpoints`

---

## 15. Testing Strategy

### 15.1 Unit Tests

Add tests for:

```txt
project creation
project migration
relative path normalization
ambiguous scope errors
project-scoped search
workspace-scoped search
project relation creation
file relation creation
conversation import normalization
compaction marker detection
event memory creation
context pack v2 shape
```

### 15.2 Integration Tests

Scenarios:

```txt
single-project workspace backward compatibility
multi-project workspace with unrelated projects
multi-project workspace with linked frontend/backend projects
conversation import into project
context pack includes conversation reference
run_task executes only in project root
search does not leak absolute paths
```

### 15.3 MCP Protocol Tests

Add JSON-RPC tests for:

```txt
tools/list includes new tools
tools/call requires project_id where needed
ambiguous_project_scope error
prepare_context_pack project scope
prepare_context_pack linked_projects scope
search_conversation_history
record_project_relation
```

### 15.4 Security Tests

Add tests for:

```txt
absolute path not returned
conversation redaction
sensitive files excluded
run_task rejects cwd outside project root
remote provider blocked from conversation history by default
```

### 15.5 Golden Fixtures

Create fixture workspace:

```txt
fixtures/multi-project-workspace/
  web-app/
  api/
  shared-ui/
  shared-types/
  e2e/
```

Create fixture conversations:

```txt
fixtures/conversations/vscode-chat-auth-refactor.json
fixtures/conversations/copilot-long-chat-with-compaction.json
```

---

## 16. Acceptance Criteria

### 16.1 Multi-Project Foundation

Done when:

- A workspace can contain multiple projects.
- Each project has its own root, index status, files, and symbols.
- All user-facing file results include project ID and relative path only.
- Queries require `project_id` by default.
- Ambiguous multi-project queries return structured errors.

### 16.2 Project-Aware Context Pack

Done when:

- `prepare_context_pack` works project-scoped by default.
- It supports `linked_projects` and `workspace` scopes.
- It returns files grouped by project.
- It includes relation explanations and score breakdowns.

### 16.3 Relation Graph

Done when:

- File relations are stored and queryable.
- Project relations are stored and queryable.
- User-declared project links are supported.
- Inferred relations include source, evidence, and confidence.

### 16.4 Conversation Memory

Done when:

- VS Code/Copilot chats can be imported read-only.
- Imported conversations are linked to workspace/project.
- Compaction markers can be detected or manually created.
- Conversation history can be searched.
- Context packs can include relevant conversation references.

### 16.5 Event Memory

Done when:

- MCP tool calls and context pack generations create events.
- Events can link to project/file/conversation/marker.
- Event timeline can be queried.
- Prior decisions can be retrieved through event memory.

### 16.6 Workflow Skills

Done when:

- Candidate skills can be generated from conversations/events.
- Skills include evidence and confidence.
- Approved skills can be installed into provider-specific instruction files.

### 16.7 Security

Done when:

- Absolute paths are not leaked in MCP/API outputs.
- Conversation history is local-only by default.
- Conversation content is redacted before remote context use.
- `run_task` is bound to project root.
- Remote providers cannot use conversation history unless policy allows it.

---

## 17. Recommended Implementation Order

### P0 — Structural Foundation

1. Add `Project` entity.
2. Add project CLI commands.
3. Add project-aware indexer.
4. Normalize paths to `project_id + relative_path`.
5. Make queries project-scoped by default.
6. Add ambiguity errors.
7. Bind `run_task` to project root.

### P1 — MCP and Context Pack

8. Update current MCP tools with `project_id`.
9. Add `list_projects`.
10. Add `get_project_orientation`.
11. Add `search_project`.
12. Update `prepare_context_pack` to Context Pack v2.
13. Add score explanations.

### P2 — Relations

14. Add file relation graph.
15. Add project relation graph.
16. Add `record_project_relation`.
17. Add `explain_file_relations`.
18. Add `explain_project_relations`.
19. Add inferred relation pipeline.

### P3 — Conversation/Event Memory

20. Add conversation tables.
21. Add read-only VS Code/Copilot importer.
22. Add compaction marker support.
23. Add `search_conversation_history`.
24. Add `list_conversations`.
25. Add `get_conversation_summary`.
26. Add Event Memory layer.
27. Include conversation references in context packs.

### P4 — Workflow Skills

28. Add workflow skill tables.
29. Add `generate_workflow_skills`.
30. Add skill approval/install flow.
31. Generate provider-specific instruction files.

### P5 — Dashboard

32. Add Projects UI.
33. Add Project Graph UI.
34. Add Conversation Browser.
35. Add Event Timeline.
36. Add Context Pack Inspector.
37. Add Workflow Skills Manager.

---

## 18. Risks and Mitigations

### Risk: Workspace Becomes Too Broad

Mitigation:

- Project-scoped by default.
- Structured ambiguity errors.
- Cross-project only when explicit.

### Risk: Absolute Path Leakage

Mitigation:

- External serializers must strip absolute paths.
- Add tests asserting no absolute paths in MCP responses.

### Risk: Conversation Import Leaks Sensitive Data

Mitigation:

- Read-only import.
- Sensitivity classifier.
- Redaction pipeline.
- Local-only default.
- Remote-provider policy gate.

### Risk: LLM-Inferred Relations Are Wrong

Mitigation:

- Store source and confidence.
- Separate `llm_inferred` from `user_declared`.
- Require evidence.
- Prefer deterministic/code/git evidence.

### Risk: `run_task` Executes in Wrong Directory

Mitigation:

- Require `project_id`.
- Resolve cwd from project root.
- Reject user-provided cwd outside root.
- Audit all executions.

### Risk: Context Pack Becomes Too Large

Mitigation:

- Budget per section.
- Limit conversation references.
- Use summaries and markers.
- Add token accounting.

---

## 19. Final Target Product Definition

After this implementation, Brainiak should be:

```txt
A local-first operational intelligence layer for coding agents,
capable of mapping multi-repository workspaces, understanding project and file relationships,
preserving long-running assistant conversation history, detecting context compacting events,
extracting workflow skills, and producing safe, explainable, budgeted context packs for IDE agents and LLMs.
```

In practical terms:

```txt
Brainiak should not merely find files.

It should understand:
  - which project the user is working on
  - how files relate to each other
  - how repositories depend on each other
  - what was decided in previous chats
  - what was lost or compressed during conversation compaction
  - what workflow patterns the user repeats
  - which context is safe and useful right now
```

---

## 20. Definition of Done for the Full Initiative

The initiative is complete when:

- Workspaces support multiple projects.
- Project-scoped queries are the default.
- Cross-project queries are explicit.
- All file results use project-relative paths only.
- File and project relationships are stored with evidence.
- Search results include relation classifications and score breakdowns.
- Context packs include project grouping, file relations, project relations, prior decisions, and conversation references.
- VS Code/Copilot conversations can be imported read-only.
- Compaction markers can be detected or manually created.
- Conversation history is searchable.
- Conversation references are available to context packs.
- Event Memory unifies MCP, CLI, chat, graph, and context-pack events.
- Workflow skills can be generated from conversations/events.
- `run_task` is bound to project root.
- Security policies protect imported conversation content.
- Dashboard exposes projects, relations, conversations, event timeline, and context pack explanations.
