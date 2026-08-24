# Brainiak Dashboard User Guide

> A comprehensive guide to the Brainiak Memory System React dashboard.

---

## Table of Contents

- [1. Getting Started](#1-getting-started)
- [2. Application Layout](#2-application-layout)
- [3. Navigation](#3-navigation)
- [4. Overview Page](#4-overview-page)
- [5. Workspaces Page](#5-workspaces-page)
- [6. Model Providers Page](#6-model-providers-page)
- [7. Subagents Page](#7-subagents-page)
- [8. Context Pack Page](#8-context-pack-page)
- [9. Memory Browser Page](#9-memory-browser-page)
- [10. Graph Page](#10-graph-page)
- [11. Projects Page](#11-projects-page)
- [12. Conversations Page](#12-conversations-page)
- [13. Skills Page](#13-skills-page)
- [14. Event Memory Page](#14-event-memory-page)
- [15. Knowledge Page](#15-knowledge-page)
- [16. Tech Stack Page](#16-tech-stack-page)
- [17. Approval Queue Page](#17-approval-queue-page)
- [18. Backup Page](#18-backup-page)
- [19. Audit Page](#19-audit-page)
- [20. Security Page](#20-security-page)
- [21. Policy Page](#21-policy-page)
- [22. Gateway Metrics Page](#22-gateway-metrics-page)
- [23. Settings Page](#23-settings-page)
- [24. Terminal Panel](#24-terminal-panel)
- [25. Troubleshooting](#25-troubleshooting)

---

## 1. Getting Started

### Starting the Dashboard

The Brainiak dashboard is a React single-page application served alongside the Brainiak API server. There are two ways to start it:

**Via the Brainiak CLI (recommended):**

```bash
brainiak dashboard
```

This launches both the API server and the dashboard frontend. The dashboard is then available at `http://localhost:1420` (or a custom port if configured).

**Via npm for development:**

```bash
cd apps/dashboard
npm install   # first time only
npm run dev
```

This starts Vite's dev server with hot module replacement at `http://localhost:1420`.

### Prerequisites

- Node.js 20+ (for the Vite dev server)
- A running Brainiak API server (the dashboard connects to it via `http://localhost:3001` by default)
- An API key (configured on the Settings page or via the `BRAINIAK_API_KEY` environment variable)

### First-Time Setup

1. Start the dashboard
2. Navigate to **Settings** and enter your API key (or ensure the `BRAINIAK_API_KEY` env var is set)
3. Go to **Workspaces** and create your first workspace
4. Go to **Model Providers** and add at least one AI provider (e.g., OpenAI-compatible endpoint)
5. You're ready to use the memory system

---

## 2. Application Layout

```
┌─────────────────────────────────────────────────┐
│  [Brainiak]                    [API Key] [⚙️]  │
├──────────┬──────────────────────────────────────┤
│          │                                      │
│ Overview │                                      │
│ Workspace│         Main Content Area            │
│ Providers│                                      │
│ Memory   │                                      │
│ ...      │                                      │
│          │                                      │
├──────────┴──────────────────────────────────────┤
│  > Terminal Panel                                │
└─────────────────────────────────────────────────┘
```

The interface has four main zones:

- **Header bar** — Shows the dashboard title, API key status indicator (green dot = active, red dot = missing), and keyboard shortcut to toggle the terminal panel.
- **Sidebar** — Left navigation with section headings and page links. Also contains the workspace selector dropdown and API key status indicator.
- **Main Content Area** — The active page's full interface. Content is lazy-loaded for performance.
- **Terminal Panel** — A collapsible log viewer at the bottom of the screen, toggled via a floating button in the bottom-right corner.

---

## 3. Navigation

### Sidebar Structure

The sidebar organizes pages into three collapsible groups:

#### Core

| Page | Description |
|------|-------------|
| **Overview** | System status dashboard with health checks and quick actions |
| **Workspaces** | Create, manage, and switch between workspaces |
| **Model Providers** | Configure AI provider connections |
| **Subagents** | Manage Brainiak subagent profiles and IDE agent files |

#### Intelligence

| Page | Description |
|------|-------------|
| **Context Pack** | Build task-specific context packs for agent runs |
| **Memory Browser** | Search and browse episodic memories |
| **Graph** | Interactive knowledge graph with 3D and table views |
| **Projects** | Discover and register projects within a workspace |
| **Conversations** | Import and browse chat conversation history |
| **Skills** | View and manage workflow skills by status |
| **Event Memory** | Browse event memory records with JSON viewer |
| **Knowledge** | Manage facts with themes, categories, and tags |
| **Tech Stack** | Detect and review workspace technology stacks |
| **Approval Queue** | Review and approve/deny pending agent tool requests |

#### Operations

| Page | Description |
|------|-------------|
| **Backup** | Create, restore, and schedule workspace backups |
| **Audit** | Event log viewer with filters, doctor check, and knowledge audit |
| **Security** | Manage API password protection |
| **Policy** | CRUD policy rules for tool access control |
| **Gateway Metrics** | LLM gateway usage statistics, model rankings, request logs |
| **Settings** | API key, startup mode, theme, telemetry, and password |

### Keyboard Navigation

- Use the sidebar buttons to switch pages. The active page is highlighted.
- The workspace selector at the top of the sidebar lets you switch between workspaces — most pages automatically react to workspace changes.
- A floating terminal toggle button (⌨ icon) appears in the bottom-right corner.

---

## 4. Overview Page

**Purpose:** The dashboard's landing page. Shows system health at a glance and provides one-click access to common maintenance operations.

### Key Features

- **API Server Status** — A stat strip showing whether the Brainiak API server is reachable and healthy. A green dot means the API is responding with status `"ok"`.
- **Quick Actions** — Three buttons for workspace maintenance:
  - **Rebuild Index** — Rebuilds the code index for the current workspace. Shows file/symbol counts on completion.
  - **Rebuild Graph** — Rebuilds the knowledge graph for the current workspace. Shows node/edge counts on completion.
  - **Run Doctor** — Runs a system health diagnostic. Displays a check-list of all subsystems with pass/fail indicators.
- **Results Panel** — Each quick action outputs its result inline below the buttons. Results are also pushed to the Terminal Panel for review.

### Common Workflows

1. **Check if the system is healthy:** Look at the API Server status dot. Green = online.
2. **After adding new code to a workspace:** Click *Rebuild Index* to refresh the code symbol index.
3. **To diagnose issues:** Click *Run Doctor* to see a checklist of all system components.
4. **To refresh project relationships:** Click *Rebuild Graph* to rebuild the dependency/knowledge graph.

### Tips

- Quick actions require a workspace to be selected. If none is selected, the buttons show a prompt.
- Results are ephemeral — use the Terminal Panel to keep a persistent log.

---

## 5. Workspaces Page

**Purpose:** Create, configure, and delete workspaces. Workspaces are the top-level organizational unit in Brainiak.

### Key Features

- **Workspace List** — Displays all workspaces with their IDs, names, creation dates, storage mode, and runtime mode badges.
- **Create Workspace Form** — Fields for:
  - **ID** — Unique identifier (used in API calls and file paths)
  - **Name** — Human-readable display name
  - **Root Path** — Filesystem root directory for the workspace
  - **Storage Mode** — `local_only` (default) or other distributed modes
  - **Runtime Mode** — Execution environment for agents (default: `external_ide_subagent`)
- **Delete Workspace** — Confirmation dialog before permanent deletion, with a selector to choose which workspace to remove.

### Common Workflows

1. **Create a new workspace:** Fill in the form and click *Create*. The sidebar workspace dropdown updates automatically.
2. **Switch workspaces:** Use the dropdown in the sidebar or the Overview page — all pages react to the active workspace.
3. **Delete a workspace:** Click the delete icon next to a workspace and confirm in the dialog.

### Tips

- Workspace IDs should be short, lowercase, and hyphenated (e.g., `my-project`).
- The root path should point to the top-level directory of the codebase you want Brainiak to index.

---

## 6. Model Providers Page

**Purpose:** Configure AI provider connections that Brainiak uses for LLM calls.

### Key Features

- **Provider List** — Shows all configured providers with their kind, base URL, default model, and badges for capabilities (tool calls, streaming, JSON mode).
- **Add Provider Form** — Fields for:
  - **ID** — Unique identifier (e.g., `openai`, `anthropic-claude`)
  - **Kind** — Provider type (default: `open_ai_compatible`)
  - **Base URL** — API endpoint URL
  - **API Key Env** — Name of the environment variable holding the API key (e.g., `OPENAI_API_KEY`)
  - **Default Model** — Model identifier used when not specified elsewhere (e.g., `gpt-4o`)
- **Test Connection** — Test each provider by sending a verification request. Results show success/failure inline.
- **Delete Provider** — Remove a provider with confirmation.

### Common Workflows

1. **Add a new provider:** Fill in the form and click *Create*. The provider appears in the list immediately.
2. **Test a connection:** Click the *Test* button next to a provider. A success badge means the endpoint is reachable and authenticates correctly.
3. **Remove a provider:** Click the delete icon and confirm.

### Tips

- API keys are not stored directly in the dashboard — they reference environment variables for security.
- Set `supports_tool_calls` and `supports_streaming` based on the model's capabilities to enable advanced features.

---

## 7. Subagents Page

**Purpose:** Manage Brainiak subagent profiles and IDE agent customization files.

### Key Features

- **Two Tabs:** *Brainiak Agents* and *IDE Agents*
- **Brainiak Agents Tab:**
  - Lists all registered subagent profiles
  - Form to deploy a new agent by profile type, provider, and workspace
  - Install option for workspace-specific setup
- **IDE Agents Tab:**
  - Browse IDE agent files (`.instructions.md`, `.prompt.md`, etc.) loaded from the workspace
  - Filter files by name
  - Select a file to view and edit its content inline
  - Save changes back to the file system

### Common Workflows

1. **Deploy a subagent:** Select a profile (e.g., `context-librarian`), choose a provider and workspace, then click deploy.
2. **Edit an IDE agent file:** Switch to the *IDE Agents* tab, find the file, click to open the editor, make changes, and save.
3. **List available agents:** The table shows each agent's profile, provider, and workspace scope.

### Tips

- Agent profiles define specific capabilities — choose the profile that matches the task.
- IDE agent files are loaded from the workspace's `.brainiak/` configuration directory.

---

## 8. Context Pack Page

**Purpose:** Build structured context packs — snapshots of relevant information — that agents can use for specific tasks.

### Key Features

- **Workspace Selector** — Choose the target workspace
- **Task Input** — Describe the task or goal for which context is needed
- **Prepare Button** — Triggers the context pack assembly
- **Results Display** — Structured view showing:
  - **Episodes** — Relevant episodic memories
  - **Facts** — Relevant knowledge facts
  - **Files** — Relevant source files
  - **Projects** — Related projects
  - **Skills** — Related workflow skills

### Common Workflows

1. **Prepare a context pack:** Select a workspace, enter a task description (e.g., "Implement user authentication"), and click *Prepare*.
2. **Review the results:** Each section shows relevant items that Brainiak has gathered. Expand sections to see details.
3. **Use the pack:** The context pack can be injected into agent prompts or exported for external use.

### Tips

- Be specific in the task description — more specific queries yield more relevant context.
- Context packs reflect the current state of the workspace's index. Rebuild the index first if you've made recent changes.

---

## 9. Memory Browser Page

**Purpose:** Search and browse episodic memories stored in Brainiak. Also allows recording new memories manually.

### Key Features

- **Workspace Selector** — Choose which workspace's memories to browse
- **Search Bar** — Full-text search across all episodic memories
- **Episode List** — Results show ID, title, summary, kind, sensitivity, tags, and creation date
- **Expand/Collapse** — Click an episode to view its full content
- **Record New Memory** — Form to manually record an episodic memory with content body and type selector
- **Delete Memory** — Remove individual episodes with confirmation

### Common Workflows

1. **Search memories:** Enter a query and press Enter. Results appear as a list of episodes.
2. **View episode details:** Click an episode to expand and see its full content.
3. **Record a new memory:** Fill in the content, select the type (e.g., `manual.entry`), and click *Record*.
4. **Delete a memory:** Click the delete icon on an episode and confirm.

### Tips

- The search is fuzzy — partial matches and related terms return results.
- Memory types help categorize episodes. Use consistent type names for better organization.
- Recorded memories are immediately searchable.

---

## 10. Graph Page

**Purpose:** Visualize the knowledge graph — a network of files, functions, classes, modules, and their relationships.

### Key Features

- **Workspace Selector** — Choose which workspace's graph to explore
- **Two View Tabs:** *3D* and *Table*
- **3D View:**
  - Interactive Three.js-based visualization
  - Nodes represent code symbols (files, functions, classes, modules, types)
  - Edges represent relationships (imports, calls, inheritance)
  - Color-coded by kind (blue = file, green = function, purple = class, amber = module, red = type)
  - Mouse drag to rotate, scroll to zoom
- **Table View:**
  - Flat table of all nodes with kind, name, and file path
  - Filter by node name
- **Auto-Load** — The graph loads automatically when a workspace is selected

### Common Workflows

1. **Explore code relationships:** Switch to *3D* view and explore the graph structure visually.
2. **Find a specific symbol:** Switch to *Table* view, use the filter to narrow down nodes.
3. **Understand module dependencies:** Look at edge density and connection patterns in the 3D view.
4. **Refresh the graph:** Use the *Rebuild Graph* action on the Overview page if the code has changed.

### Tips

- The 3D view is best for high-level architecture exploration.
- The table view is better for finding specific symbols.
- Large graphs may take a moment to render in 3D mode.

---

## 11. Projects Page

**Purpose:** Discover and register projects within a workspace. Projects are sub-units of a workspace with their own root paths.

### Key Features

- **Projects List** — Shows all registered projects with name, root path, and ID
- **Discover Candidates** — Scans workspace roots for unregistered project directories
- **Candidate Modal** — When candidates are found, a modal shows them with checkboxes for batch registration
- **Add/Confirm Projects** — Select candidates and confirm to register them

### Common Workflows

1. **Discover new projects:** Click *Discover* — Brainiak scans the workspace's root directories.
2. **Register projects:** Review the candidates in the modal, select the ones you want, and confirm.
3. **View registered projects:** The list shows all active projects with their metadata.

### Tips

- Run discovery after adding new code directories to the workspace.
- Projects are used by the Tech Stack and Graph features for scoped analysis.

---

## 12. Conversations Page

**Purpose:** Import and browse chat conversation history. Supports search within conversations.

### Key Features

- **Workspace Selector** — Choose which workspace's conversations to browse
- **Conversation List** — Shows imported conversations with message count and date
- **Search Within Conversations** — Full-text search across all conversation messages
- **Message Viewer** — Click a conversation to expand and see individual messages with role labels and content
- **Sync from Disk** — Import conversations from disk (supports syncing from source directories)
- **Delete Conversation** — Remove conversations with confirmation

### Common Workflows

1. **Browse conversations:** Select a workspace and view the conversation list.
2. **Read a conversation:** Click to expand — messages appear in chronological order with clear role labels (user, assistant, system).
3. **Search messages:** Enter a query in the search bar to find specific messages across all conversations.
4. **Import conversations:** Click *Sync from Disk* to load new conversation files.

### Tips

- Conversations are imported from structured files (JSON, Markdown) in the workspace's conversation directory.
- Search is useful for finding past discussions about specific topics.
- Each message shows its role and content — expand long messages to read the full text.

---

## 13. Skills Page

**Purpose:** View and manage workflow skills — reusable, composable workflow definitions that agents can execute.

### Key Features

- **Workspace Awareness** — Automatically uses the currently selected workspace
- **Skills List** — Shows all registered workflow skills with name, description, and status badge
- **Status Filter** — Filter skills by status: `candidate`, `approved`, `installed`, `rejected`
- **Expand/Collapse** — Click a skill to see its full YAML/JSON definition
- **Auto-Refresh** — The list refreshes after filter changes

### Common Workflows

1. **Browse skills:** The list shows all skills with their current status.
2. **Filter by status:** Use the dropdown to show only skills at a specific lifecycle stage.
3. **View skill details:** Expand a skill to inspect its full definition (steps, triggers, conditions).

### Tips

- Skills progress through a lifecycle: candidate → approved → installed → (optionally) rejected.
- Use the status filter to focus on skills that need review or are ready for use.
- Skills are defined in YAML/JSON and can include conditional logic and sub-steps.

---

## 14. Event Memory Page

**Purpose:** Browse event memory records — structured JSON events stored by the system for auditing and analysis.

### Key Features

- **Workspace Selector** — Choose which workspace's events to view
- **Event List** — Shows events with timestamps and summaries
- **Syntax-Highlighted JSON Viewer** — Expand an event to see its full JSON payload with color-coded keys, strings, numbers, and booleans
- **Copy Support** — JSON content is formatted for easy reading and manual copy

### Common Workflows

1. **Browse events:** Select a workspace and view the chronological event list.
2. **Inspect an event:** Click to expand — the JSON viewer shows the full payload with syntax highlighting.
3. **Analyze patterns:** Review events to understand system behavior and agent actions.

### Tips

- The JSON viewer is read-only — use the Audit page for more detailed event analysis and filtering.
- Event memory captures structured data from agent runs, tool calls, and system operations.

---

## 15. Knowledge Page

**Purpose:** Manage knowledge facts — structured pieces of information with themes, categories, and tags.

### Key Features

- **Workspace and Project Context** — Facts are organized by workspace and optional project
- **Fact List** — Shows each fact with its text, category badge, themes, confidence score, sensitivity level, and tags
- **Category Filter** — Filter by category: All, Documentation, Snippets, Architecture, Dependencies, and others
- **Grouped View** — Facts are grouped by category for easier browsing
- **Expand/Collapse** — Click a fact to see its full details including source URL and creation date

### Common Workflows

1. **Browse knowledge:** Facts are displayed grouped by category in collapsible sections.
2. **Filter facts:** Use the category tabs to focus on specific types of knowledge.
3. **Review fact details:** Expand a fact to see confidence score, sensitivity, source, and tags.
4. **Audit knowledge:** Use the Audit page's knowledge audit feature to find facts missing themes or duplicates.

### Tips

- Confidence scores range from 0 to 1 — higher values indicate more reliable facts.
- Sensitivity levels control which facts are shared with which agents.
- Tags are user-defined — use consistent tags for better organization.

---

## 16. Tech Stack Page

**Purpose:** Auto-detect and review the technology stack used by projects in a workspace.

### Key Features

- **Workspace Awareness** — Uses the currently selected workspace
- **Auto-Detect** — Scans workspace projects and detects languages, frameworks, and tools
- **Stack Display** — Shows detected technologies grouped by:
  - **Languages** — Programming languages found (e.g., Rust, TypeScript, Python)
  - **Frameworks** — Web frameworks, testing frameworks, build tools
  - **Tools** — Linters, formatters, package managers, CI tools
- **Per-Project Breakdown** — Expand individual projects to see their specific tech stack
- **Refresh** — Re-run detection to pick up new dependencies

### Common Workflows

1. **Detect stack:** Click *Detect* to scan the current workspace's projects.
2. **Review results:** The page shows languages, frameworks, and tools found across all projects.
3. **Drill into a project:** Expand a project card to see its specific dependencies.
4. **Re-detect:** Run detection again after installing new dependencies.

### Tips

- Detection reads configuration files (package.json, Cargo.toml, pyproject.toml, etc.) — these must be present for accurate results.
- The Tech Stack information feeds into the Context Pack feature for better context assembly.

---

## 17. Approval Queue Page

**Purpose:** Review pending agent tool execution requests. Acts as a human-in-the-loop gate for sensitive operations.

### Key Features

- **Auto-Refresh** — Polls for new pending requests every 2 seconds
- **Request Cards** — Each pending request shows:
  - Agent ID that made the request
  - Tool name and arguments
  - Reason for the approval request
  - Workspace and creation timestamp
  - Current status badge (Pending, Approved, Denied, Expired)
- **Approve / Deny Buttons** — One-click decision for each request
- **Empty State** — Clean display when no approvals are pending

### Common Workflows

1. **Review pending requests:** Open the page — pending requests appear automatically.
2. **Approve a request:** Click *Approve* — the agent can proceed with the tool call.
3. **Deny a request:** Click *Deny* — the tool call is blocked.
4. **Wait for new requests:** The page polls every 2 seconds, so new requests appear without manual refresh.

### Tips

- Expired requests are automatically cleaned up by the backend.
- The reason field explains why the agent thinks human approval is needed — read it before deciding.

---

## 18. Backup Page

**Purpose:** Create, restore, and schedule backups of workspace data.

### Key Features

- **Workspace Selector** — Choose which workspace to back up or restore
- **Create Backup** — One-click backup of the selected workspace
- **Restore Backup** — Select a backup from the list and restore it
- **Backup List** — Shows all available backups with IDs and timestamps
- **Schedule Configuration** — Set automatic backup frequency:
  - Options: `none`, `daily`, `weekly`, `monthly`
  - Save button with confirmation feedback

### Common Workflows

1. **Create a manual backup:** Select a workspace and click *Backup Now*.
2. **Schedule automatic backups:** Choose a schedule frequency and save.
3. **Restore from backup:** Select a backup from the list and click *Restore*.
4. **Verify backup status:** The backup list shows all completed backups with timestamps.

### Tips

- Schedule automatic backups for production workspaces.
- Backups include episodic memories, knowledge facts, conversation history, and configuration.
- Restoring overwrites the current workspace data — use with caution.

---

## 19. Audit Page

**Purpose:** Comprehensive event log viewer with filtering, system diagnostics, and knowledge quality analysis.

### Key Features

- **Event Log** — Chronological list of system events with type badges, timestamps, and workspace context
- **Filter Controls:**
  - **Event Type** — Filter by specific event types (tool_call, llm_call, policy_decision, backup, workspace operations, and more)
  - **Date Range** — From/to date pickers for time-bounded queries
  - **Workspace** — Scope events to a specific workspace
- **Doctor Check** — Run the system diagnostics and view a pass/fail checklist (same as the Overview quick action)
- **Knowledge Audit** — Analyzes knowledge quality:
  - Total facts count
  - Facts missing themes
  - Facts missing workspace associations
  - Duplicate facts
  - Category distribution
- **Deduplication Tool** — Detects duplicate facts and supports merging them

### Common Workflows

1. **Browse recent events:** The log shows events by default for the last 7 days.
2. **Filter by type:** Select a specific event type to focus on relevant activity.
3. **Run doctor:** Click *Run Doctor* to verify system health.
4. **Run knowledge audit:** Click *Audit Knowledge* to check fact quality.
5. **Merge duplicates:** After knowledge audit, use the deduplication interface to merge duplicate facts.

### Tips

- The date range defaults to the last 7 days — adjust for historical queries.
- Event types help narrow down specific subsystems (LLM calls, tool calls, policy decisions, etc.).
- Run a knowledge audit periodically to maintain data quality.

---

## 20. Security Page

**Purpose:** Manage password protection for the Brainiak API.

### Key Features

- **Password Status Indicator** — Shows whether a password is currently set (green badge) or not
- **Set/Change Password Form:**
  - Current password field (required when changing an existing password)
  - New password field
  - Confirm button with success/error feedback
- **Feedback** — Inline messages for success and error states

### Common Workflows

1. **Set a password:** If no password is set, enter a new password and save.
2. **Change a password:** Enter the current password, then the new password, and save.
3. **Verify password status:** The page shows a clear indicator of whether password protection is active.

### Tips

- Password protection adds a layer of security to the API server.
- If you forget the password, you may need to reset it via server configuration.
- Password changes take effect immediately on the API server.

---

## 21. Policy Page

**Purpose:** Define and manage policy rules that control which tool calls agents are allowed to make.

### Key Features

- **Policy Rules List** — Shows all rules with:
  - Name and kind (Allow, Deny, Ask)
  - Tool pattern (glob or regex matching tool names)
  - Workspace scope
  - Priority and active status
- **Create/Edit Rule Form** — Inline editor to add or modify rules with all fields
- **Delete Rule** — Remove a rule with confirmation
- **Test Tool Call** — Simulate a tool call against the policy engine:
  - Enter a tool name and see which rule would match
  - Shows the resulting decision (Allow/Deny/Ask)

### Common Workflows

1. **Create a policy rule:** Click *Add Rule*, fill in the fields, and save.
2. **Edit a rule:** Click the edit icon on any rule — the inline form opens with current values.
3. **Delete a rule:** Click the delete icon and confirm.
4. **Test a tool call:** Enter a tool name (e.g., `file_write`) and click *Test* to see the policy decision.

### Tips

- Rules are evaluated in priority order — higher priority rules take precedence.
- Use `Ask` kind for tools that require human-in-the-loop approval.
- Tool patterns support glob syntax (e.g., `file_*`, `**`).
- Workspace scope can restrict rules to specific workspaces or apply globally.

---

## 22. Gateway Metrics Page

**Purpose:** Comprehensive LLM gateway analytics — monitor usage, performance, and errors across all AI providers.

### Key Features

- **Dashboard Overview** — Aggregate metrics:
  - Total requests, errors, providers, and models tracked
  - Average latency (ms) and tokens per second
- **Model Statistics** — Per-model breakdown with:
  - Request count, average latency, tokens per second, error count
  - Model rankings with scores and categories (speed, quality, cost)
- **Provider Statistics** — Per-provider metrics:
  - Request count, average latency, error rate, rate limit count
- **Context Statistics** — Token usage, skill injection counts, tool injection counts
- **Redaction Statistics** — Secrets redacted, broken down by workspace
- **Error Statistics** — Total errors broken down by error type and HTTP status code
- **Request Log** — Detailed, paginated request log with:
  - Request ID, timestamp, provider, model, status code, latency, token counts, streaming flag
- **Tool Events** — Summary of tool calls with per-tool breakdown, recent tool events

### Common Workflows

1. **Monitor overall usage:** The dashboard overview shows key aggregate metrics.
2. **Identify slow models:** Check the Model Statistics section for per-model latency.
3. **Debug errors:** Use the Error Statistics and Request Log to find failing requests.
4. **Track costs:** Monitor token usage in Context Statistics and Request Log.
5. **Audit tool usage:** Check Tool Events for tool call patterns and errors.

### Tips

- Data is in-memory and reset when the gateway restarts — for persistent metrics, configure external logging.
- Use the per-provider error rate to identify problematic AI providers.
- Rate limit counts help you tune request throttling.

---

## 23. Settings Page

**Purpose:** Central configuration hub for the dashboard and API server.

### Key Features

- **API Key Management:**
  - Text field to enter or update the API key
  - Save button with success confirmation
  - The header status indicator updates immediately
- **General Settings:**
  - **Startup Mode** — `manual` or other modes
  - **Terminal App** — Configure the external terminal application
  - **Tray Enabled** — Toggle system tray integration
  - **Backup Schedule** — Configure automatic backup frequency
  - **Theme** — `dark` (default) theme selection
- **Telemetry:**
  - Toggle switch to enable/disable anonymous usage telemetry
  - Success/error feedback
- **Password Change:**
  - Current and new password fields
  - Confirm button with inline feedback

### Common Workflows

1. **Set the API key:** Enter your key and save. The sidebar indicator turns green.
2. **Change the theme:** Select from the theme dropdown (currently dark mode).
3. **Toggle telemetry:** Switch the telemetry toggle on or off.
4. **Change password:** Enter current and new passwords, then save.
5. **Configure backup schedule:** Select a frequency and save.

### Tips

- The API key can also be set via the `BRAINIAK_API_KEY` environment variable before starting the server.
- Telemetry data is anonymous and used only for feature improvement.
- Settings are persisted server-side and survive dashboard restarts.

---

## 24. Terminal Panel

**Purpose:** A built-in log viewer that captures real-time output from system operations and quick actions.

### Key Features

- **Floating Toggle Button** — ⌨ icon in the bottom-right corner of the screen
- **Expandable Panel** — Click to open a log viewer overlay
- **Auto-Scroll** — New log entries automatically scroll to the bottom
- **Live Updates** — Operations push log lines in real time via the global `__termPush` function
- **500-Line Buffer** — The panel retains the last 500 log entries

### Common Workflows

1. **Open the terminal:** Click the floating ⌨ button in the bottom-right corner.
2. **Watch operations in progress:** Run a quick action (e.g., Rebuild Index) — output appears live.
3. **Review past output:** Scroll up through the log buffer.
4. **Close the terminal:** Click the toggle button again or press the close button.

### Tips

- Logs persist until the page is reloaded or the buffer fills (500 lines).
- All quick actions on the Overview page push their output here.
- Use it as a persistent log while switching between pages.

---

## 25. Troubleshooting

### Dashboard Won't Start

| Symptom | Likely Cause | Solution |
|---------|-------------|----------|
| `port 1420 in use` | Another dashboard instance is running | Kill the existing process or use a different port |
| `Cannot find module` | Dependencies not installed | Run `npm install` in `apps/dashboard/` |
| Browser shows blank page | API server not running | Start the Brainiak API server first |
| API key indicator is red | No API key configured | Set the key in Settings or via `BRAINIAK_API_KEY` env var |

### Common Issues

- **Pages are slow to load:** The first load after a build may be slow due to lazy loading. Subsequent navigation is faster.
- **Graph doesn't appear:** The knowledge graph must be built first. Go to Overview and click *Rebuild Graph*.
- **Search returns no results:** Ensure the workspace index is built (Overview > Rebuild Index).
- **Provider test fails:** Verify the base URL, API key environment variable, and network connectivity.
- **Backup fails:** Check disk space and that the workspace is properly configured with a valid root path.

### Getting Help

- Run the **Doctor** check on the Overview page or Audit page for a system diagnostic.
- Check the **Audit** page for error events.
- Review the **Terminal Panel** for operation-specific error messages.
- Consult the main Brainiak documentation at `docs/` for architecture and API details.

---

*Generated from dashboard code — reflects all 20 pages of the Brainiak Memory System dashboard.*