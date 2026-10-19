// ---------------------------------------------------------------------------
// Shared TypeScript types — single source of truth for the dashboard
// ---------------------------------------------------------------------------

export interface Workspace {
	id: string;
	name: string;
	roots: string[];
	storage_mode: string;
	runtime_mode: string;
	created_at?: string;
	provider_id?: string;
	embedding_model?: string;
}

export interface WorkspaceCreate {
	id?: string;
	name: string;
	roots: string[];
	storage_mode?: string;
	runtime_mode?: string;
	provider_id?: string;
	embedding_model?: string;
	created_at?: string;
}

export interface Provider {
	id: string;
	kind: string;
	base_url: string;
	default_model?: string;
}

export interface ModelDescriptor {
	id: string;
	display_name: string;
	publisher: string;
	capabilities: string[];
	languages: string[];
	supports_code: boolean;
	parameter_count?: number | null;
	context_tokens?: number | null;
	native_dimension?: number | null;
	supported_dimensions: number[];
	pooling?: string | null;
	normalization?: string | null;
	quantization?: string | null;
	license: string;
	limitations: string[];
	test_levels: string[];
}

export interface ModelRecipe {
	id: string;
	model_id: string;
	format: string;
	revision: string;
	runtime: { name: string; minimum_version?: string | null };
	execution_providers: string[];
	artifacts: Array<{ path: string; sha256: string; size_bytes: number }>;
	download: { bytes: number; provenance: string };
	installed: { bytes: number; provenance: string };
	peak_ram: { bytes: number; provenance: string };
	hardware: {
		cpu: boolean;
		gpu: boolean;
		npu: boolean;
		minimum_ram_bytes?: number | null;
		operating_systems: string[];
		architectures: string[];
	};
	smoke_test?: string | null;
	test_levels: string[];
}

export interface ModelCatalogEntry {
	descriptor: ModelDescriptor;
	recipes: ModelRecipe[];
}

export interface ModelCatalog {
	schema_version: number;
	catalog_revision: string;
	signature?: string | null;
	entries: ModelCatalogEntry[];
}

export interface InstalledModelState {
	model_id: string;
	recipe_id: string;
	revision: string;
	install_path?: string | null;
	downloaded: boolean;
	verified: boolean;
	installed: boolean;
	enabled: boolean;
	loaded?: boolean;
	active?: boolean;
	always_loaded?: boolean;
	failed: boolean;
	failure_code?: string | null;
	failure_detail?: string | null;
	accepted_license?: string | null;
	updated_at: string;
}

export interface ModelStack {
	workspace_id: string;
	stack_id: string;
	bindings: Array<{
		role: string;
		model_id: string;
		capability: string;
		enabled: boolean;
		required: boolean;
		load_policy: string;
		execution_policy: { preferred_provider?: string | null; fallback_providers: string[]; allow_fallback: boolean };
		data_flow?: string;
		resource_budget: { max_loaded_models: number; max_ram_bytes: number; max_disk_bytes: number; max_batch_size: number };
		status: string;
	}>;
	active: boolean;
	updated_at?: string | null;
}

export interface ModelProgressEvent {
	event_name: string;
	request_id: string;
	model_id?: string | null;
	recipe_id?: string | null;
	role?: string | null;
	stack_id?: string | null;
	status: string;
	error_code?: string | null;
	bytes_completed?: number | null;
	bytes_total?: number | null;
	percentage?: number | null;
	provider?: string | null;
	device?: string | null;
	sequence: number;
}

export interface SubagentProfile {
	id: string;
	profile: string;
	provider: string;
	workspace: string;
	provider_kind: string;
}

export interface IdeAgentFile {
	path: string;
	name: string;
	dir: string;
	size: number;
	ide: string;
}

export interface GraphData {
	nodes: GraphNode[];
	edges: GraphEdge[];
	workspace_id: string;
}

export interface GraphNode {
	id: string;
	label: string;
	kind: string;
	node_type: string;
	summary?: string;
	file_path?: string;
	path?: string;
	edge_count?: number;
	metadata?: string;
	project_id?: string;
}

export interface GraphEdge {
	source_id: string;
	target_id: string;
	from: string;
	to: string;
	kind: string;
	edge_type: string;
	weight?: number;
}

export interface AuditEvent {
	id: string;
	workspace_id?: string;
	event_type: string;
	detail?: string;
	created_at?: string;
	timestamp?: string;
	actor?: string;
	decision?: string;
}

export interface MemoryEpisode {
	id: string;
	workspace_id?: string;
	kind?: string;
	content: string;
	summary?: string;
	created_at?: string;
	tags?: string[];
	facts?: string[];
	importance?: number;
	timestamp?: string;
}

export interface Settings {
	startup_mode?: string;
	terminal_app?: string;
	theme?: string;
	backup_schedule?: string;
	tray_enabled?: string;
	password_set?: boolean;
}

export interface SettingsSave {
	startup_mode?: string;
	terminal_app?: string;
	backup_schedule?: string;
	tray_enabled?: boolean;
	new_password?: string;
	current_password?: string;
}

// ---------------------------------------------------------------------------
// Phase 3+ types — Project Awareness, Conversations, Events, Skills
// ---------------------------------------------------------------------------

export interface Project {
	id: string;
	workspace_id: string;
	name: string;
	root_path: string;
	role: string;
	status?: string;
	created_at?: string;
}

export interface Conversation {
	id: string;
	workspace_id: string;
	project_id?: string;
	source: string;
	source_external_id?: string;
	source_path?: string;
	title?: string;
	message_count: number;
	content_hash: string;
	started_at?: string;
	last_message_at?: string;
	imported_at: string;
	last_imported_at?: string;
}

export interface ConversationMessage {
	id: string;
	conversation_id: string;
	message_index: number;
	role: string;
	content: string;
	tool_calls_json?: string;
	timestamp?: string;
	metadata_json?: string;
}

export interface EventMemory {
	id: string;
	workspace_id: string;
	event_type: string;
	source: string;
	project_id?: string;
	file_path?: string;
	conversation_id?: string;
	symbol?: string;
	context_pack_id?: string;
	payload_json: string;
	sensitivity: string;
	created_at: string;
}

export interface WorkflowSkill {
	id: string;
	workspace_id: string;
	name: string;
	description: string;
	trigger_conditions: string[];
	recommended_tools: string[];
	instructions: string;
	source_conversations: string[];
	source_events: string[];
	confidence: number;
	status: "candidate" | "approved" | "installed" | "rejected";
	created_at: string;
	updated_at: string;
}

// Context Pack types
export interface ContextSnippet {
	file: string;
	reason: string;
	content: string;
}

export interface ExcludedItem {
	path: string;
	reason: string;
}

export interface PIIScanResult {
	id?: string;
	kind: string;
	file: string;
	line: number;
	col: number;
	severity: string;
	/** True when the user approved an override for this match (UX-2801). */
	overridden?: boolean;
}

export interface BudgetEnforcementResult {
	tokens_dropped: number;
	effective_budget: number;
}

export interface ContextPack {
	id: string;
	workspace_id: string;
	task: string;
	intent: string;
	confidence: number;
	estimated_tokens: number;
	files: string[];
	symbols: string[];
	snippets: ContextSnippet[];
	tests_to_run: string[];
	prior_decisions: string[];
	risks: string[];
	excluded: ExcludedItem[];
	themes: string[];
	related_graph_nodes: string[];
	policy_notes: string[];
	provider_constraints: string[];
	redacted: boolean;
	project_id?: string;
	display_paths?: Record<string, string>;
	pii_scan_results?: PIIScanResult[];
	tokens_dropped?: number;
	effective_budget?: number;
	total_tokens?: number;
	total_candidates?: number;
}

// ---------------------------------------------------------------------------
// Tech Stack types
// ---------------------------------------------------------------------------

export interface TechStackDependency {
	name: string;
	version: string;
	source_file: string;
}

export interface TechStackProject {
	name: string;
	root_path: string;
	language: string;
	framework: string;
	build_tool: string;
	 test_framework: string;
	dependencies: TechStackDependency[];
}

export interface TechStackWorkspace {
	workspace_id: string;
	updated_at: string;
	projects: TechStackProject[];
	global: {
		languages: string[];
		build_tools: string[];
		frameworks: string[];
		all_dependencies: TechStackDependency[];
	};
}

declare global {
	interface Window {
		__termPush?: (msg: string) => void;
	}
}
