// ---------------------------------------------------------------------------
// API layer — all fetch calls go through apiFetch
// ---------------------------------------------------------------------------

import { useDashboardStore } from "./stores/useDashboardStore";

const isTauri =
	typeof (window as Window & { __TAURI__?: unknown }).__TAURI__ !== "undefined";

// The Brainiak REST API runs on port 7747 by default. Align the frontend base URL.
export const API_BASE = isTauri ? "http://127.0.0.1:7747/api/v1" : "/api/v1";

// Storage can be unavailable (restricted contexts and the Node 26 jsdom
// test environment) — degrade to "no key" instead of panicking at import.
function readStoredApiKey(): string {
	try {
		return globalThis.localStorage?.getItem("brainiak_api_key") ?? "";
	} catch {
		return "";
	}
}

export let _apiKey: string = readStoredApiKey();

export function getApiKey(): string {
	return _apiKey;
}

export function setApiKey(key: string): void {
	_apiKey = key;
	try {
		globalThis.localStorage?.setItem("brainiak_api_key", key);
	} catch {
		// Storage unavailable — keep the in-memory key only.
	}
}

function mutatesData(method: string, path: string): boolean {
	if (["GET", "HEAD", "OPTIONS"].includes(method)) return false;
	// These POST endpoints calculate or preview data without persisting changes.
	if (
		path === "/context/prepare" ||
		path === "/model-stacks/preview" ||
		path.startsWith("/model-progress/") ||
		path.endsWith("/discover") ||
		path.endsWith("/detect") ||
		path.endsWith("/test")
	) {
		return false;
	}
	return true;
}

async function refreshApiKey(): Promise<void> {
	if (isTauri) {
		const { invoke } = await import("@tauri-apps/api/core");
		const key = await invoke<string>("get_api_key");
		if (key) {
			setApiKey(key);
		} else {
			setApiKey("");
		}
		return;
	}
	const res = await fetch("/api/v1/local-key");
	if (!res.ok) return;
	const body = (await res.json()) as { key?: string };
	if (body.key) {
		setApiKey(body.key);
	} else {
		setApiKey("");
	}
}

export const _keyInit: Promise<void> = refreshApiKey().catch(() => {});

/** Structured API error (audit §6.1): code + request id + retry affordance
 * instead of a bare string. */
export class ApiError extends Error {
	code: string;
	requestId?: string;
	status?: number;
	retryable: boolean;

	constructor(
		message: string,
		opts: {
			code?: string;
			requestId?: string;
			status?: number;
			retryable?: boolean;
		} = {},
	) {
		super(message);
		this.name = "ApiError";
		this.code = opts.code ?? "E_API";
		this.requestId = opts.requestId;
		this.status = opts.status;
		this.retryable =
			opts.retryable ??
			(opts.status == null || opts.status >= 500 || opts.status === 429);
	}
}

export async function apiFetch(
	path: string,
	opts?: RequestInit,
): Promise<unknown> {
	await _keyInit;
	const makeHeaders = (): HeadersInit => ({
		"Content-Type": "application/json",
		...(_apiKey ? { Authorization: `Bearer ${_apiKey}` } : {}),
		...opts?.headers,
	});

	let res = await fetch(`${API_BASE}${path}`, {
		...opts,
		headers: makeHeaders(),
	});
	if (res.status === 401) {
		await refreshApiKey().catch(() => {});
		res = await fetch(`${API_BASE}${path}`, {
			...opts,
			headers: makeHeaders(),
		});
	}

	if (!res.ok) {
		const err = (await res.json().catch(() => ({}))) as {
			error?: string;
			code?: string;
			request_id?: string;
		};
		throw new ApiError(err.error ?? res.statusText, {
			code: err.code,
			requestId: err.request_id ?? res.headers.get("x-request-id") ?? undefined,
			status: res.status,
			// 401 is retryable once (key refresh happened above); other 4xx are not.
			retryable: res.status >= 500 || res.status === 429 || res.status === 401,
		});
	}
	const body = await res.json();
	if (mutatesData(opts?.method?.toUpperCase() ?? "GET", path)) {
		useDashboardStore.getState().markDataChanged();
	}
	return body;
}

// Gateway API fetch — gateway routes are NOT under /api/v1
const GATEWAY_BASE = isTauri ? "http://127.0.0.1:7747" : "";

export async function gatewayFetch(
	path: string,
	signal?: AbortSignal,
): Promise<unknown> {
	await _keyInit;
	const headers: HeadersInit = {
		"Content-Type": "application/json",
		...(_apiKey ? { Authorization: `Bearer ${_apiKey}` } : {}),
	};
	const res = await fetch(`${GATEWAY_BASE}${path}`, { headers, signal });
	if (!res.ok) {
		const err = (await res.json().catch(() => ({}))) as {
			error?: string;
			code?: string;
			request_id?: string;
		};
		throw new ApiError(err.error ?? res.statusText, {
			code: err.code,
			requestId: err.request_id ?? res.headers.get("x-request-id") ?? undefined,
			status: res.status,
			retryable: res.status >= 500 || res.status === 429 || res.status === 401,
		});
	}
	return res.json();
}

// Typed helpers
// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export interface ApprovalRequest {
	id: string;
	agent_id: string;
	tool_name: string;
	arguments: unknown;
	reason: string;
	workspace_id: string;
	created_at: string;
	status: "Pending" | "Approved" | "Denied" | "Expired";
}

export interface PolicyRule {
	id: string;
	name: string;
	kind: "Allow" | "Deny" | "Ask";
	tool_pattern: string;
	workspace_scope: string;
	priority: number;
	active: boolean;
	created_at?: string;
	updated_at?: string;
}

export const api = {
	search: {
		symbol: (workspace: string, query: string) =>
			apiFetch(
				`/search/symbol?workspace=${encodeURIComponent(workspace)}&q=${encodeURIComponent(query)}`,
			) as Promise<{
				matches: Array<{
					kind: string;
					name?: string;
					file?: string;
					line?: number;
					symbol_kind?: string;
				}>;
			}>,
		files: (workspace: string, query: string) =>
			apiFetch(
				`/search/files?workspace=${encodeURIComponent(workspace)}&q=${encodeURIComponent(query)}`,
			) as Promise<{ files: string[] }>,
	},
	health: () =>
		apiFetch("/health") as Promise<{ status: string; version?: string }>,
	localKey: () => apiFetch("/local-key") as Promise<{ key: string }>,
	authStatus: {
		get: () =>
			apiFetch("/auth-status") as Promise<{
				mode: string;
				auth_enabled: boolean;
				warnings: string[];
			}>,
	},

	workspaces: {
		list: () =>
			apiFetch("/workspaces") as Promise<import("./types").Workspace[]>,
		create: (w: import("./types").WorkspaceCreate) =>
			apiFetch("/workspaces", { method: "POST", body: JSON.stringify(w) }),
		delete: (id: string) => apiFetch(`/workspaces/${id}`, { method: "DELETE" }),
	},

	providers: {
		list: () => apiFetch("/providers") as Promise<unknown[]>,
		add: (p: unknown) =>
			apiFetch("/providers", { method: "POST", body: JSON.stringify(p) }),
		delete: (id: string) => apiFetch(`/providers/${id}`, { method: "DELETE" }),
		test: (id: string) =>
			apiFetch(`/providers/${id}/test`, { method: "POST" }) as Promise<{
				ok?: boolean;
				message?: string;
			}>,
		models: (id: string) => apiFetch(`/providers/${id}/models`),
	},

	models: {
		catalog: () =>
			apiFetch("/models/catalog") as Promise<import("./types").ModelCatalog>,
		catalogEntry: (modelId: string) =>
			apiFetch(`/models/catalog/${encodeURIComponent(modelId)}`) as Promise<
				import("./types").ModelCatalogEntry
			>,
		installed: () =>
			apiFetch("/models/installed") as Promise<{
				models: import("./types").InstalledModelState[];
				count: number;
			}>,
		recommendations: (role = "embedding", preset = "balanced_local") =>
			apiFetch(
				`/models/recommendations?role=${encodeURIComponent(role)}&preset=${encodeURIComponent(preset)}`,
			),
		stacks: () =>
			apiFetch("/model-stacks") as Promise<{
				stacks: import("./types").ModelStack[];
				count: number;
			}>,
		benchmarks: () =>
			apiFetch("/models/benchmarks") as Promise<{
				runs: Array<{
					id: string;
					model_id: string;
					model_revision: string;
					recipe_id: string;
					role: string;
					runtime: string;
					provider: string;
					device: string;
					driver?: string | null;
					benchmark_revision: string;
					corpus_id: string;
					corpus_revision: string;
					synthetic: boolean;
					metrics_json: string;
					status: string;
					created_at: string;
				}>;
				count: number;
			}>,
		previewStack: (body: {
			workspace_id: string;
			stack_id?: string;
			request_id: string;
			allow_model_download: boolean;
			load_consent: boolean;
			max_ram_bytes?: number;
			max_disk_bytes?: number;
		}) =>
			apiFetch("/model-stacks/preview", {
				method: "POST",
				body: JSON.stringify(body),
			}) as Promise<Record<string, unknown>>,
		activateStack: (body: {
			workspace_id: string;
			stack_id?: string;
			request_id: string;
			allow_model_download: boolean;
			load_consent: boolean;
			max_ram_bytes?: number;
			max_disk_bytes?: number;
		}) =>
			apiFetch("/model-stacks/activate", {
				method: "POST",
				body: JSON.stringify(body),
			}) as Promise<Record<string, unknown>>,
		deactivateStack: (body: {
			workspace_id: string;
			stack_id?: string;
			request_id: string;
		}) =>
			apiFetch("/model-stacks/deactivate", {
				method: "POST",
				body: JSON.stringify(body),
			}) as Promise<Record<string, unknown>>,
		install: (
			modelId: string,
			body: {
				recipe_id: string;
				request_id: string;
				source_dir: string;
				license_accepted: boolean;
				download_consented: boolean;
				cancel_requested?: boolean;
			},
		) =>
			apiFetch(`/models/${encodeURIComponent(modelId)}/install`, {
				method: "POST",
				body: JSON.stringify(body),
			}) as Promise<Record<string, unknown>>,
		update: (
			modelId: string,
			body: {
				recipe_id: string;
				request_id: string;
				source_dir: string;
				license_accepted: boolean;
				download_consented: boolean;
			},
		) =>
			apiFetch(`/models/${encodeURIComponent(modelId)}/update`, {
				method: "POST",
				body: JSON.stringify(body),
			}) as Promise<Record<string, unknown>>,
		setEnabled: (
			modelId: string,
			enabled: boolean,
			body: { recipe_id: string; request_id: string },
		) =>
			apiFetch(`/models/${encodeURIComponent(modelId)}/enabled/${enabled}`, {
				method: "POST",
				body: JSON.stringify(body),
			}) as Promise<Record<string, unknown>>,
		runtime: (
			modelId: string,
			action: "load" | "unload",
			body: {
				recipe_id: string;
				request_id: string;
				workspace_id: string;
				stack_id?: string;
			},
		) =>
			apiFetch(`/models/${encodeURIComponent(modelId)}/runtime/${action}`, {
				method: "POST",
				body: JSON.stringify(body),
			}) as Promise<Record<string, unknown>>,
		benchmark: (
			modelId: string,
			body: { recipe_id: string; request_id: string; workspace_id?: string },
		) =>
			apiFetch(`/models/${encodeURIComponent(modelId)}/benchmark`, {
				method: "POST",
				body: JSON.stringify(body),
			}) as Promise<Record<string, unknown>>,
		remove: (
			modelId: string,
			body: {
				recipe_id: string;
				request_id: string;
				workspace_id?: string;
				stack_id?: string;
				confirm: boolean;
				confirm_deactivation?: boolean;
			},
		) => {
			const params = new URLSearchParams();
			for (const [key, value] of Object.entries(body)) {
				if (value !== undefined) params.set(key, String(value));
			}
			return apiFetch(
				`/models/${encodeURIComponent(modelId)}?${params.toString()}`,
				{
					method: "DELETE",
				},
			) as Promise<Record<string, unknown>>;
		},
		progress: (requestId: string) =>
			apiFetch(`/model-progress/${encodeURIComponent(requestId)}`) as Promise<{
				request_id: string;
				event: import("./types").ModelProgressEvent | null;
			}>,
	},

	subagents: {
		list: () =>
			apiFetch("/subagents") as Promise<import("./types").SubagentProfile[]>,
		create: (s: unknown) =>
			apiFetch("/subagents", { method: "POST", body: JSON.stringify(s) }),
		ideFiles: () =>
			apiFetch("/subagents/ide-files") as Promise<{
				files: import("./types").IdeAgentFile[];
			}>,
		readFile: (path: string) =>
			apiFetch(
				`/subagents/ide-file?path=${encodeURIComponent(path)}`,
			) as Promise<{
				path: string;
				content: string;
			}>,
		writeFile: (path: string, content: string) =>
			apiFetch("/subagents/ide-file", {
				method: "PUT",
				body: JSON.stringify({ path, content }),
			}),
	},

	context: {
		prepare: (workspaceId: string, task: string) =>
			apiFetch("/context/prepare", {
				method: "POST",
				body: JSON.stringify({ workspace_id: workspaceId, task }),
			}),
		orientation: (id: string) => apiFetch(`/context/orientation/${id}`),
		// PII redaction overrides (UX-2801)
		piiOverride: (body: {
			workspace: string;
			file: string;
			line: number;
			pii_type: string;
		}) =>
			apiFetch("/context/pii-override", {
				method: "POST",
				body: JSON.stringify(body),
			}) as Promise<{ status: string; id: string }>,
		listPiiOverrides: (workspace: string) =>
			apiFetch(
				`/context/pii-override/${encodeURIComponent(workspace)}`,
			) as Promise<{
				overrides: Array<{
					id: string;
					file: string;
					line: number;
					pii_type: string;
				}>;
				count: number;
			}>,
		removePiiOverride: (workspace: string, id: string) =>
			apiFetch(
				`/context/pii-override/${encodeURIComponent(workspace)}/${encodeURIComponent(id)}`,
				{ method: "DELETE" },
			) as Promise<{ status: string }>,
	},

	graph: {
		// Backend serves this from an in-memory cache (O(N+E) build, gzip on
		// the wire) — cheap enough for the Code Map page.
		get: (wsId: string) =>
			apiFetch(`/graph/${wsId}`) as Promise<import("./types").GraphData>,
	},

	ops: {
		indexRebuild: (wsId: string) =>
			apiFetch(`/ops/index/${wsId}`, { method: "POST" }) as Promise<{
				ok: boolean;
				files: number;
				symbols: number;
				revision: number;
				freshness: string;
				pending_files: number;
				ann_ready: boolean;
			}>,
		indexStatus: (wsId: string) =>
			apiFetch(`/ops/index/${wsId}`) as Promise<{
				ok: boolean;
				files: number;
				symbols: number;
				revision: number;
				freshness: string;
				pending_files: number;
				last_success_unix_ms?: number;
				stale_reason?: string;
				ann_generation?: number;
				ann_pending: boolean;
				ann_ready: boolean;
				graph_pending: boolean;
				graph_ready: boolean;
				graph_error?: string;
			}>,
		graphRebuild: (wsId: string) =>
			apiFetch(`/ops/graph/${wsId}`, { method: "POST" }) as Promise<{
				ok: boolean;
				nodes: number;
				edges: number;
			}>,
		doctor: () =>
			apiFetch("/ops/doctor") as Promise<{
				status: string;
				checks: Array<{ check: string; ok: boolean; detail: string }>;
				workspace_count: number;
			}>,
	},

	backup: {
		run: (workspaceId: string) =>
			apiFetch("/backup/run", {
				method: "POST",
				body: JSON.stringify({ workspace_id: workspaceId }),
			}),
		list: (wsId: string) => apiFetch(`/backup/${wsId}/list`),
		restore: (wsId: string, backupId?: string) =>
			apiFetch(`/backup/${wsId}/restore`, {
				method: "POST",
				body: JSON.stringify({ backup_id: backupId }),
			}),
	},

	audit: {
		list: (wsId?: string) =>
			apiFetch(wsId ? `/audit?workspace_id=${wsId}` : "/audit") as Promise<{
				events: import("./types").AuditEvent[];
			}>,
	},

	memory: {
		list: (wsId: string, q?: string) =>
			apiFetch(
				`/memory/${wsId}/episodes${q ? `?q=${encodeURIComponent(q)}` : ""}`,
			) as Promise<{
				episodes: import("./types").MemoryEpisode[];
			}>,
		record: (wsId: string, content: string, eventType?: string) =>
			apiFetch(`/memory/${wsId}/record`, {
				method: "POST",
				body: JSON.stringify({
					content,
					event_type: eventType ?? "manual.entry",
				}),
			}),
		delete: (wsId: string, id: string) =>
			apiFetch(`/workspaces/${wsId}/memory/episodes/${id}`, {
				method: "DELETE",
			}),
	},

	// Phase 3+ — Tech Stack
	techstack: {
		global: () =>
			apiFetch("/techstack") as Promise<{
				workspaces: import("./types").TechStackWorkspace[];
			}>,
		get: (workspaceId: string) =>
			apiFetch(`/techstack/${workspaceId}`) as Promise<{
				workspace_id: string;
				projects: import("./types").TechStackProject[];
				global: {
					languages: string[];
					build_tools: string[];
					frameworks: string[];
					all_dependencies: import("./types").TechStackDependency[];
				};
			}>,
		detect: (workspaceId: string) =>
			apiFetch(`/techstack/${workspaceId}/detect`, {
				method: "POST",
			}) as Promise<{
				workspace_id: string;
				projects: import("./types").TechStackProject[];
				global: {
					languages: string[];
					build_tools: string[];
					frameworks: string[];
					all_dependencies: import("./types").TechStackDependency[];
				};
			}>,
		save: (workspaceId: string) =>
			apiFetch(`/techstack/${workspaceId}`, {
				method: "POST",
			}) as Promise<{ ok: boolean }>,
	},

	// Phase 3+ — Project awareness
	projects: {
		list: (workspace?: string) =>
			apiFetch(
				`/projects${workspace ? `?workspace=${encodeURIComponent(workspace)}` : ""}`,
			) as Promise<{ projects: import("./types").Project[]; count: number }>,
		discover: (workspace: string) =>
			apiFetch(
				`/projects/discover?workspace=${encodeURIComponent(workspace)}`,
			) as Promise<{
				candidates: import("./types").Project[];
				count: number;
			}>,
		confirm: (workspace: string, projectIds: string[]) =>
			apiFetch("/projects/confirm", {
				method: "POST",
				body: JSON.stringify({ workspace, project_ids: projectIds }),
			}) as Promise<{ registered: number }>,
	},

	// Phase 5 — Conversation import
	conversations: {
		list: (workspace?: string) =>
			apiFetch(
				`/conversations${workspace ? `?workspace=${encodeURIComponent(workspace)}` : ""}`,
			) as Promise<{
				conversations: import("./types").Conversation[];
				count: number;
			}>,
		search: (workspace: string, query: string, limit?: number) =>
			apiFetch(
				`/conversations/search?workspace=${encodeURIComponent(workspace)}&query=${encodeURIComponent(query)}${limit ? `&limit=${limit}` : ""}`,
			) as Promise<{
				results: import("./types").ConversationMessage[];
				count: number;
			}>,
		messages: (conversationId: string, limit?: number) =>
			apiFetch(
				`/conversations/${conversationId}/messages${limit ? `?limit=${limit}` : ""}`,
			) as Promise<{
				messages: import("./types").ConversationMessage[];
				count: number;
			}>,
		syncVscode: (workspace: string, projectId?: string) =>
			apiFetch(
				`/conversations/sync-vscode?workspace=${encodeURIComponent(workspace)}${projectId ? `&project_id=${encodeURIComponent(projectId)}` : ""}`,
				{ method: "POST" },
			) as Promise<{
				synced: boolean;
				sessions: number;
				total_messages: number;
				results: unknown[];
			}>,
		delete: (workspace: string, id: string) =>
			apiFetch(`/workspaces/${workspace}/conversations/${id}`, {
				method: "DELETE",
			}),
	},

	// Phase 6 — Event memory
	events: {
		list: (
			workspaceId: string,
			eventType?: string,
			query?: string,
			projectId?: string,
			limit?: number,
		) => {
			const p = new URLSearchParams();
			if (eventType) p.set("event_type", eventType);
			if (query) p.set("query", query);
			if (projectId) p.set("project_id", projectId);
			if (limit) p.set("limit", String(limit));
			const qs = p.toString();
			return apiFetch(
				`/event-memory/${workspaceId}${qs ? `?${qs}` : ""}`,
			) as Promise<{
				events: import("./types").EventMemory[];
				count: number;
			}>;
		},
	},

	// Phase 7 — Workflow skills
	skills: {
		list: (workspaceId: string, status?: string) =>
			apiFetch(
				`/skills/${workspaceId}${status ? `?status=${encodeURIComponent(status)}` : ""}`,
			) as Promise<{
				skills: import("./types").WorkflowSkill[];
				count: number;
			}>,
	},

	// S89-004 — Marketplace catalog + install intent
	marketplace: {
		catalog: () =>
			apiFetch("/marketplace/catalog") as Promise<{
				entries: Array<{
					name: string;
					version: string;
					description: string;
					tier: "official" | "verified" | "unverified";
					source: string;
					permissions: string[];
					artifact?: string | null;
				}>;
				generated_at: string;
			}>,
		install: (payload: { name: string; source: string; tier: string }) =>
			apiFetch("/marketplace/install", {
				method: "POST",
				body: JSON.stringify(payload),
			}) as Promise<{ status: string }>,
	},

	// S86-005 — Installed modules inventory (used by Marketplace installed tab)
	modules: {
		list: () =>
			apiFetch("/modules") as Promise<{
				modules: Array<{ name: string; version: string }>;
				hostAbiVersion: number;
			}>,
	},

	settings: {
		get: () => apiFetch("/settings") as Promise<import("./types").Settings>,
		save: (s: import("./types").SettingsSave) =>
			apiFetch("/settings", { method: "PUT", body: JSON.stringify(s) }),
	},

	approvals: {
		pending: () =>
			apiFetch("/approvals/pending") as Promise<{
				requests: ApprovalRequest[];
				count: number;
			}>,
		resolve: (id: string, approved: boolean) =>
			apiFetch(`/approvals/${id}`, {
				method: "POST",
				body: JSON.stringify({ approved }),
			}) as Promise<{ status: string }>,
		// UX-2702: agent runtime control
		running: () =>
			apiFetch("/agents/running") as Promise<{
				agents: Array<{
					agent_id: string;
					workspace_id: string;
					task: string;
					started_at: string;
				}>;
				count: number;
			}>,
		cancel: (agentId: string) =>
			apiFetch(`/agents/${encodeURIComponent(agentId)}/cancel`, {
				method: "POST",
			}) as Promise<{ status: string; agent_id: string }>,
	},

	policies: {
		list: () => apiFetch("/policies") as Promise<{ policies: PolicyRule[] }>,
		create: (p: Partial<PolicyRule>) =>
			apiFetch("/policies", { method: "POST", body: JSON.stringify(p) }),
		update: (id: string, p: Partial<PolicyRule>) =>
			apiFetch(`/policies/${id}`, { method: "PUT", body: JSON.stringify(p) }),
		delete: (id: string) => apiFetch(`/policies/${id}`, { method: "DELETE" }),
		test: (toolName: string, workspaceId: string) =>
			apiFetch("/policies/test", {
				method: "POST",
				body: JSON.stringify({
					tool_name: toolName,
					workspace_id: workspaceId,
				}),
			}) as Promise<{ matched_rule: string }>,
	},

	telemetry: {
		status: () =>
			apiFetch("/telemetry/status") as Promise<{
				enabled: boolean;
				events_collected: number;
			}>,
		set: (enabled: boolean) =>
			apiFetch("/telemetry/config", {
				method: "POST",
				body: JSON.stringify({ enabled }),
			}) as Promise<{ enabled: boolean }>,
	},

	embedding: {
		configure: (providerId: string, model: string) =>
			apiFetch("/embedding/configure", {
				method: "POST",
				body: JSON.stringify({ provider_id: providerId, model }),
			}),
	},

	knowledge: {
		list: (params?: {
			query?: string;
			theme?: string;
			workspace_id?: string;
			project_id?: string;
			category?: string;
			limit?: number;
			offset?: number;
		}) => {
			const p = new URLSearchParams();
			if (params?.query) p.set("query", params.query);
			if (params?.theme) p.set("theme", params.theme);
			if (params?.workspace_id) p.set("workspace_id", params.workspace_id);
			if (params?.project_id) p.set("project_id", params.project_id);
			if (params?.category) p.set("category", params.category);
			if (params?.limit) p.set("limit", String(params.limit));
			if (params?.offset) p.set("offset", String(params.offset));
			const qs = p.toString();
			return apiFetch(`/knowledge${qs ? `?${qs}` : ""}`) as Promise<{
				facts: Array<{
					id: string;
					workspace_id: string;
					project_id?: string | null;
					fact: string;
					themes: string[];
					category: string;
					language?: string | null;
					tags: string[];
					confidence: number;
					sensitivity: string;
					created_at: string;
					source_url?: string | null;
				}>;
				total: number;
				limit: number;
				offset: number;
			}>;
		},
		create: (body: {
			fact: string;
			themes?: string[];
			category?: string;
			project_id?: string;
			workspace_id?: string;
			language?: string;
			tags?: string[];
			confidence?: number;
			sensitivity?: string;
			session_id?: string;
			source_url?: string;
		}) =>
			apiFetch("/knowledge", {
				method: "POST",
				body: JSON.stringify(body),
			}) as Promise<{ ok: boolean; id: string }>,
		sessions: (workspace?: string) =>
			apiFetch(
				workspace
					? `/knowledge/sessions?workspace=${encodeURIComponent(workspace)}`
					: "/knowledge/sessions",
			) as Promise<{
				sessions: Array<{
					session_id: string;
					updated_at: string;
					fact_count: number;
				}>;
			}>,
		sessionFacts: (sessionId: string, workspace?: string) =>
			apiFetch(
				workspace
					? `/knowledge/sessions/${encodeURIComponent(sessionId)}?workspace=${encodeURIComponent(workspace)}`
					: `/knowledge/sessions/${encodeURIComponent(sessionId)}`,
			) as Promise<{
				session_id: string;
				workspace_id: string;
				facts: Array<{
					id: string;
					fact: string;
					themes: string[];
					category: string;
					confidence: number;
					session_id: string | null;
				}>;
			}>,
		dedup: (workspace?: string) =>
			apiFetch(
				workspace
					? `/knowledge/dedup/find?workspace=${encodeURIComponent(workspace)}`
					: "/knowledge/dedup/find",
			) as Promise<{
				workspace_id: string;
				duplicate_groups: Array<{
					fact_text: string;
					ids: string[];
					items: Array<{
						id: string;
						fact: string;
						themes: string[];
						category: string;
						confidence: number;
					}>;
				}>;
				group_count: number;
			}>,
		mergeDedup: (body: {
			keep_id: string;
			merge_ids: string[];
			workspace?: string;
		}) =>
			apiFetch("/knowledge/dedup/merge", {
				method: "POST",
				body: JSON.stringify(body),
			}) as Promise<{ ok: boolean; merged: number }>,
		delete: (workspace: string, id: string) =>
			apiFetch(`/workspaces/${workspace}/memory/facts/${id}`, {
				method: "DELETE",
			}),
	},

	gateway: {
		health: () =>
			gatewayFetch("/health") as Promise<{ status: string; version?: string }>,
		models: () =>
			gatewayFetch("/v1/models") as Promise<{
				object: string;
				data: Array<{
					id: string;
					object: string;
					created: number;
					owned_by: string;
				}>;
			}>,
		dashboard: () =>
			gatewayFetch("/dashboard") as Promise<{
				total_requests?: number;
				errors?: number;
				providers?: number;
				models?: number;
				avg_latency_ms?: number;
				avg_tokens_per_second?: number;
			}>,
		metricsModels: () =>
			gatewayFetch("/metrics/models") as Promise<{
				stats: Array<{
					model: string;
					requests: number;
					avg_latency_ms: number;
					avg_tokens_per_second: number;
					errors: number;
				}>;
				rankings: Array<{
					model_id: string;
					category: string;
					score: number;
					rank: number;
				}>;
			}>,
		metricsProviders: () =>
			gatewayFetch("/metrics/providers") as Promise<
				Array<{
					provider: string;
					requests: number;
					avg_latency_ms: number;
					error_rate: number;
					rate_limit_count: number;
				}>
			>,
		metricsRedactions: () =>
			gatewayFetch("/metrics/redactions") as Promise<{
				total_secrets_redacted: number;
				by_workspace: Record<string, number>;
			}>,
		metricsConversations: () =>
			gatewayFetch("/metrics/conversations") as Promise<{
				unique_conversations: number;
				requests_by_conversation: Record<string, number>;
			}>,
		metricsContext: () =>
			gatewayFetch("/metrics/context") as Promise<{
				total_context_tokens: number;
				avg_per_request: number;
				total_skills_injected: number;
				total_tools_injected: number;
			}>,
		metricsErrors: () =>
			gatewayFetch("/metrics/errors") as Promise<{
				total_errors: number;
				by_error_type: Record<string, number>;
				by_status_code: Record<string, number>;
			}>,
		requestLog: (params?: {
			limit?: number;
			offset?: number;
			provider?: string;
			model?: string;
		}) => {
			const p = new URLSearchParams();
			if (params?.limit) p.set("limit", String(params.limit));
			if (params?.offset) p.set("offset", String(params.offset));
			if (params?.provider) p.set("provider", params.provider);
			if (params?.model) p.set("model", params.model);
			const qs = p.toString();
			return gatewayFetch(`/request-log${qs ? `?${qs}` : ""}`) as Promise<{
				total: number;
				offset: number;
				limit: number;
				entries: Array<{
					request_id: string;
					timestamp: string;
					provider: string;
					model: string;
					status: number;
					latency_ms: number;
					input_tokens: number;
					output_tokens: number;
					streaming: boolean;
				}>;
			}>;
		},
		toolEvents: () =>
			gatewayFetch("/tool-events") as Promise<{
				summary: {
					total_calls: number;
					by_tool: Record<string, number>;
					by_status: Record<string, number>;
				};
				recent: Array<{
					request_id: string;
					tool_name: string;
					result_status: string;
					duration_ms: number;
					redacted: boolean;
					timestamp: string;
				}>;
			}>,
		routingDecisions: () =>
			gatewayFetch("/routing-decisions") as Promise<{
				provider_distribution: Record<string, number>;
				model_distribution: Record<string, number>;
				policy_decision_distribution: Record<string, number>;
				fallback_stats: {
					total_fallbacks: number;
					by_reason: Record<string, number>;
				};
				recent: Array<{
					request_id: string;
					provider: string;
					model: string;
					policy_decision: string;
					timestamp: string;
				}>;
			}>,
	},
};
