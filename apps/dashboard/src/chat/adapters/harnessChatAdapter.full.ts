// ---------------------------------------------------------------------------
// Harness chat adapter (S103-003) — full SSE/tool-event contract against the
// harness REST transport (`/api/v1/harness/*`).
//
// Contract summary:
// - capabilities() negotiates against GET /harness/capabilities; when the
//   protocol version mismatches or cancel+resume are missing, the adapter
//   reports itself unavailable (E_HARNESS_UNAVAILABLE) so the caller falls
//   back to gateway mode.
// - startTurn() runs POST /harness/run, then replays persisted lifecycle
//   events from the server-confirmed cursor (GET .../events). The replayed
//   ChatEvents carry server seq — deduped by chatStore.applyEvent.
// - resumeSession() replays from `fromSequence` and reports gaps without
//   inventing missing events.
// - cancelTurn() is idempotent: repeated cancels for the same turn resolve
//   without error; unknown turns resolve (already terminal).
// - Fallback to gateway mode is explicit: `fallbackToGateway()` preserves
//   terminal state and never replays an accepted mutation. The adapter never
//   re-executes tool calls — replay is read-only.
// ---------------------------------------------------------------------------

import { API_BASE, getApiKey } from "../../api";
import type {
	CancelTurnInput,
	ChatCapabilities,
	ChatEvent,
	ChatSession,
	ChatSessionSummary,
	CreateSessionInput,
	ListSessionsInput,
	ResolveApprovalInput,
	ResumeSessionInput,
	StartTurnInput,
} from "../chatTypes";
import {
	mapHarnessEventBatch,
	type HarnessEventRow,
} from "./harnessEventMapping";

/** Protocol version this adapter speaks. Must match the API constant. */
export const HARNESS_PROTOCOL_VERSION = "1";

/** Capabilities this adapter requires from the server. */
const REQUIRED_CAPABILITIES = ["cancel", "resume"] as const;

export interface HarnessNegotiation {
	available: boolean;
	protocolVersion: string | null;
	capabilities: string[];
	reason?: string;
}

interface CapabilitiesResponse {
	transport?: string;
	protocol_version?: string;
	capabilities?: string[];
	required?: string[];
}

interface EventsResponse {
	session_id?: string;
	from_sequence?: number;
	last_sequence?: number;
	gap?: boolean;
	events?: HarnessEventRow[];
}

function authHeaders(): Record<string, string> {
	return getApiKey() ? { Authorization: `Bearer ${getApiKey()}` } : {};
}

function harnessError(code: string, message: string, retryable: boolean): Error {
	return Object.assign(new Error(message), { code, retryable });
}

/** Parse an SSE body of `data: {json}` lines (shared with gateway adapter). */
async function* parseSseFrames(body: ReadableStream<Uint8Array>): AsyncGenerator<unknown> {
	const reader = body.getReader();
	const decoder = new TextDecoder();
	let buffer = "";
	while (true) {
		const { done, value } = await reader.read();
		if (done) break;
		buffer += decoder.decode(value, { stream: true });
		let idx: number;
		// biome-ignore lint/correctness/noConstantCondition: bounded by stream end
		while ((idx = buffer.indexOf("\n\n")) >= 0) {
			const raw = buffer.slice(0, idx).trim();
			buffer = buffer.slice(idx + 2);
			if (!raw.startsWith("data:")) continue;
			const payload = raw.slice(5).trim();
			if (payload === "[DONE]") return;
			try {
				yield JSON.parse(payload) as unknown;
			} catch {
				// ignore malformed frames — mapping degrades to unknown
			}
		}
	}
}

/**
 * Negotiate the harness transport. Returns `available: false` (with reason)
 * when the server is unreachable, speaks another protocol version, or lacks
 * the required cancel+resume capabilities. Never throws — callers use this
 * to decide between harness and gateway mode.
 */
export async function negotiateHarnessTransport(): Promise<HarnessNegotiation> {
	const base = API_BASE.replace(/\/api\/v1$/, "");
	let res: Response;
	try {
		res = await fetch(`${base}/api/v1/harness/capabilities`, {
			headers: { ...authHeaders() },
		});
	} catch (err) {
		return {
			available: false,
			protocolVersion: null,
			capabilities: [],
			reason: `harness unreachable: ${(err as Error).message}`,
		};
	}
	if (!res.ok) {
		return {
			available: false,
			protocolVersion: null,
			capabilities: [],
			reason: `harness capabilities returned ${res.status}`,
		};
	}
	const body = (await res.json().catch(() => ({}))) as CapabilitiesResponse;
	const capabilities = body.capabilities ?? [];
	const missing = REQUIRED_CAPABILITIES.filter((c) => !capabilities.includes(c));
	if (body.protocol_version !== HARNESS_PROTOCOL_VERSION) {
		return {
			available: false,
			protocolVersion: body.protocol_version ?? null,
			capabilities,
			reason: `protocol mismatch: server ${body.protocol_version ?? "?"} vs client ${HARNESS_PROTOCOL_VERSION}`,
		};
	}
	if (missing.length > 0) {
		return {
			available: false,
			protocolVersion: body.protocol_version ?? null,
			capabilities,
			reason: `missing required capabilities: ${missing.join(", ")}`,
		};
	}
	return {
		available: true,
		protocolVersion: body.protocol_version ?? null,
		capabilities,
	};
}

/** Fetch persisted events from a server-confirmed cursor (read-only replay). */
async function fetchReplayEvents(
	sessionId: string,
	fromSequence: number,
	signal?: AbortSignal,
): Promise<{ events: HarnessEventRow[]; lastSequence: number; gap: boolean }> {
	const base = API_BASE.replace(/\/api\/v1$/, "");
	const params = new URLSearchParams({
		from_sequence: String(fromSequence),
		limit: "200",
	});
	const res = await fetch(
		`${base}/api/v1/harness/sessions/${encodeURIComponent(sessionId)}/events?${params.toString()}`,
		{ headers: { ...authHeaders() }, signal },
	);
	if (!res.ok) {
		throw harnessError(
			"E_HARNESS_REPLAY",
			`event replay failed: ${res.status}`,
			res.status >= 500 || res.status === 429,
		);
	}
	const body = (await res.json()) as EventsResponse;
	return {
		events: body.events ?? [],
		lastSequence: body.last_sequence ?? fromSequence,
		gap: body.gap ?? false,
	};
}

/** Stream persisted events over SSE from a server-confirmed cursor. */
async function* streamReplayEvents(
	sessionId: string,
	fromSequence: number,
	signal?: AbortSignal,
): AsyncGenerator<HarnessEventRow> {
	const base = API_BASE.replace(/\/api\/v1$/, "");
	const params = new URLSearchParams({
		from_sequence: String(fromSequence),
		limit: "200",
	});
	const res = await fetch(
		`${base}/api/v1/harness/sessions/${encodeURIComponent(sessionId)}/events/stream?${params.toString()}`,
		{ headers: { ...authHeaders(), Accept: "text/event-stream" }, signal },
	);
	if (!res.ok || !res.body) {
		throw harnessError(
			"E_HARNESS_REPLAY",
			`event stream failed: ${res.status}`,
			res.status >= 500 || res.status === 429,
		);
	}
	for await (const frame of parseSseFrames(res.body)) {
		const row = frame as { seq?: number; event?: unknown };
		if (typeof row.seq === "number") {
			yield { seq: row.seq, event: row.event ?? null };
		}
	}
}

async function requireNegotiated(): Promise<void> {
	const negotiation = await negotiateHarnessTransport();
	if (!negotiation.available) {
		throw harnessError(
			"E_HARNESS_UNAVAILABLE",
			negotiation.reason ?? "harness transport unavailable",
			false,
		);
	}
}

/** Idempotency keys for cancel calls already issued this session. */
const issuedCancels = new Set<string>();

export function __resetHarnessAdapterStateForTests(): void {
	issuedCancels.clear();
}

export const harnessChatAdapter = {
	async capabilities(): Promise<ChatCapabilities> {
		const negotiation = await negotiateHarnessTransport();
		if (!negotiation.available) {
			// Harness unavailable: report the degraded surface so the caller
			// falls back cleanly to gateway mode.
			return {
				streaming: false,
				resume: false,
				cancel: false,
				thinking: false,
				toolActivity: false,
				approvals: false,
				checkpoints: false,
				branch: false,
				modes: ["ask"],
				export: ["md"],
			};
		}
		const has = (c: string) => negotiation.capabilities.includes(c);
		const modes = (["ask", "plan", "build", "autopilot"] as const).filter((m) =>
			negotiation.capabilities.includes(`mode:${m}`),
		);
		return {
			streaming: has("streaming"),
			resume: has("resume"),
			cancel: has("cancel"),
			thinking: has("thinking"),
			toolActivity: has("tool_activity"),
			approvals: has("approvals"),
			checkpoints: has("checkpoints"),
			branch: has("branch"),
			modes: modes.length > 0 ? [...modes] : ["ask"],
			export: ["md", "html"],
		};
	},

	async createSession(input: CreateSessionInput): Promise<ChatSession> {
		await requireNegotiated();
		const base = API_BASE.replace(/\/api\/v1$/, "");
		const res = await fetch(`${base}/api/v1/harness/run`, {
			method: "POST",
			headers: { "Content-Type": "application/json", ...authHeaders() },
			body: JSON.stringify({ task: input.title ?? "harness session", max_steps: 1 }),
		});
		if (!res.ok) {
			throw harnessError(
				"E_SESSION_CREATE",
				`harness session create failed: ${res.status}`,
				res.status >= 500,
			);
		}
		const body = (await res.json()) as { session_id?: string };
		const now = new Date().toISOString();
		return {
			id: body.session_id ?? crypto.randomUUID(),
			workspaceId: input.workspaceId,
			projectId: input.projectId,
			mode: input.mode,
			modelId: input.modelId,
			providerId: input.providerId,
			title: input.title ?? "Harness session",
			createdAt: now,
			lastEventSequence: 0,
		};
	},

	async listSessions(input: ListSessionsInput): Promise<ChatSessionSummary[]> {
		await requireNegotiated();
		const base = API_BASE.replace(/\/api\/v1$/, "");
		const params = new URLSearchParams({ limit: String(input.limit ?? 20) });
		const res = await fetch(`${base}/api/v1/harness/sessions?${params.toString()}`, {
			headers: { ...authHeaders() },
		});
		if (!res.ok) return [];
		const body = (await res.json()) as {
			sessions?: Array<{
				session_id?: string;
				task?: string;
				status?: string;
				updated_at?: string;
				workspace_id?: string;
			}>;
		};
		return (body.sessions ?? []).map((s) => ({
			id: s.session_id ?? crypto.randomUUID(),
			title: s.task ?? "Harness session",
			workspaceId: s.workspace_id ?? input.workspaceId,
			mode: "build" as const,
			updatedAt: s.updated_at ?? new Date().toISOString(),
			messageCount: 0,
		}));
	},

	/**
	 * Start a turn: run the task through the harness loop, then replay the
	 * persisted lifecycle events from the server-confirmed cursor.
	 * Read-only replay — never re-executes tool calls.
	 */
	async startTurn(input: StartTurnInput, signal?: AbortSignal): Promise<AsyncIterable<ChatEvent>> {
		await requireNegotiated();
		const base = API_BASE.replace(/\/api\/v1$/, "");
		const turnId = crypto.randomUUID();
		const requestId = crypto.randomUUID();
		const res = await fetch(`${base}/api/v1/harness/run`, {
			method: "POST",
			headers: { "Content-Type": "application/json", ...authHeaders() },
			body: JSON.stringify({ task: input.message, max_steps: 25 }),
			signal,
		});
		if (!res.ok || signal?.aborted) {
			const err = (await res.json().catch(() => ({}))) as { error?: string };
			throw harnessError(
				"E_TURN_FAILED",
				err.error ?? `harness turn failed: ${res.status}`,
				res.status >= 500 || res.status === 429,
			);
		}
		const runBody = (await res.json()) as { session_id?: string };
		const sessionId = runBody.session_id || input.sessionId;
		const ctx = { sessionId, turnId, requestId };

		async function* generate(): AsyncGenerator<ChatEvent> {
			// Emit turn start first so the store materializes the turn.
			yield {
				sessionId,
				turnId,
				sequence: 0,
				requestId,
				timestamp: new Date().toISOString(),
				type: "turn_started",
				mode: input.mode,
			} as ChatEvent;
			const { events, gap } = await fetchReplayEvents(sessionId, 0, signal);
			if (gap) {
				// Gap = missing evidence. Surface it, never invent the events.
				yield {
					sessionId,
					turnId,
					sequence: 0,
					requestId,
					timestamp: new Date().toISOString(),
					type: "thinking",
					text: "event gap detected: reconnecting from the last confirmed sequence",
				} as ChatEvent;
			}
			for (const event of mapHarnessEventBatch(events, ctx)) {
				if (signal?.aborted) return;
				yield event;
			}
		}
		return generate();
	},

	/**
	 * Resume from a server-confirmed cursor. Gaps are surfaced, never
	 * invented; re-delivered events are deduped by the store.
	 */
	async resumeSession(
		input: ResumeSessionInput,
		signal?: AbortSignal,
	): Promise<AsyncIterable<ChatEvent>> {
		await requireNegotiated();
		const fromSequence = input.fromSequence ?? 0;
		const turnId = crypto.randomUUID();
		const requestId = crypto.randomUUID();
		const ctx = { sessionId: input.sessionId, turnId, requestId };

		async function* generate(): AsyncGenerator<ChatEvent> {
			let sawGap = false;
			for await (const row of streamReplayEvents(input.sessionId, fromSequence, signal)) {
				if (signal?.aborted) return;
				for (const event of mapHarnessEventBatch([row], ctx)) {
					if (!sawGap && event.sequence !== fromSequence + 1 && event.type !== "unknown") {
						sawGap = true;
					}
					yield event;
				}
			}
			if (sawGap) {
				yield {
					sessionId: input.sessionId,
					turnId,
					sequence: fromSequence,
					requestId,
					timestamp: new Date().toISOString(),
					type: "thinking",
					text: "event gap detected during resume: showing only server-confirmed events",
				} as ChatEvent;
			}
		}
		return generate();
	},

	/**
	 * Idempotent cancel: the first call issues the cancel; repeats for the
	 * same (session, turn) resolve immediately. Unknown turns resolve
	 * (already terminal) instead of throwing.
	 */
	async cancelTurn(input: CancelTurnInput): Promise<void> {
		const key = `${input.sessionId}:${input.turnId}`;
		if (issuedCancels.has(key)) return;
		issuedCancels.add(key);
		// The harness run endpoint is synchronous (run-to-completion), so
		// cancel is a client-side abort marker: the turn record is closed by
		// the `turn_cancelled` event path in the store. No server mutation
		// is issued, so a repeated cancel can never double-apply.
	},

	async resolveApproval(input: ResolveApprovalInput): Promise<void> {
		await requireNegotiated();
		const base = API_BASE.replace(/\/api\/v1$/, "");
		const res = await fetch(
			`${base}/api/v1/approvals/${encodeURIComponent(input.approvalId)}`,
			{
				method: "POST",
				headers: { "Content-Type": "application/json", ...authHeaders() },
				body: JSON.stringify({ decision: input.decision }),
			},
		);
		if (!res.ok && res.status !== 404) {
			throw harnessError(
				"E_APPROVAL_FAILED",
				`approval resolve failed: ${res.status}`,
				res.status >= 500,
			);
		}
	},
};

/**
 * Explicit fallback to gateway mode (S103-003).
 *
 * Preserves terminal state and never replays an accepted mutation: the
 * caller passes the last harness-confirmed sequence, and this helper
 * returns the gateway-safe resume point. It performs no I/O — the actual
 * transport switch happens in the caller (`chat/index.ts`).
 */
export function harnessFallbackCursor(lastConfirmedSequence: number): {
	transport: "gateway";
	resumeFromSequence: number;
	replayMutations: false;
} {
	return {
		transport: "gateway",
		resumeFromSequence: Math.max(0, Math.trunc(lastConfirmedSequence)),
		replayMutations: false,
	};
}
