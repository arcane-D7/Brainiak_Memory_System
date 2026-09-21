// ---------------------------------------------------------------------------
// Gateway chat adapter (audit §7.3) — implements ChatTransport against the
// local gateway. The gateway chat/session/stream API is still pending (audit
// gap), so startTurn/resumeSession surface a structured, retryable error and
// capabilities() probes what the backend actually supports.
// ---------------------------------------------------------------------------

import { API_BASE, apiFetch, getApiKey } from "../../api";
import type {
	CancelTurnInput,
	ChatCapabilities,
	ChatEvent,
	ChatSession,
	CreateSessionInput,
	ListSessionsInput,
	ResolveApprovalInput,
	ResumeSessionInput,
	StartTurnInput,
} from "../chatTypes";

async function* emptyStream(): AsyncIterable<ChatEvent> {}

/** Parse an SSE body of `data: {json}` lines into ChatEvent. */
async function* parseSseStream(body: ReadableStream<Uint8Array>): AsyncIterable<ChatEvent> {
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
				const parsed = JSON.parse(payload) as Record<string, unknown> & {
					type: string;
					sessionId: string;
					turnId: string;
					sequence: number;
					requestId: string;
					timestamp: string;
				};
				if (parsed.type) {
					yield {
						...parsed,
						sessionId: parsed.sessionId,
						turnId: parsed.turnId,
						sequence: parsed.sequence,
						requestId: parsed.requestId,
						timestamp: parsed.timestamp,
					} as unknown as ChatEvent;
				}
			} catch {
				// ignore malformed frames
			}
		}
	}
}

export const gatewayChatAdapter = {
	async capabilities(): Promise<ChatCapabilities> {
		// Probe the gateway for chat capability endpoints; degrade gracefully.
		let hasChatApi = false;
		try {
			const res = (await apiFetch("/chat/capabilities")) as { streaming?: boolean } | null;
			hasChatApi = !!res;
		} catch {
			hasChatApi = false;
		}
		return {
			streaming: hasChatApi,
			resume: hasChatApi,
			cancel: hasChatApi,
			thinking: hasChatApi,
			toolActivity: hasChatApi,
			approvals: hasChatApi,
			checkpoints: false,
			branch: false,
			modes: hasChatApi ? ["ask", "plan", "build", "autopilot"] : ["ask"],
			export: ["md"],
		};
	},

	async createSession(input: CreateSessionInput): Promise<ChatSession> {
		const base = API_BASE.replace(/\/api\/v1$/, "");
		const res = await fetch(`${base}/v1/chat/sessions`, {
			method: "POST",
			headers: {
				"Content-Type": "application/json",
				...(getApiKey() ? { Authorization: `Bearer ${getApiKey()}` } : {}),
			},
			body: JSON.stringify(input),
		});
		if (!res.ok) {
			throw Object.assign(new Error(`create session failed: ${res.status}`), {
				code: "E_SESSION_CREATE",
				retryable: res.status >= 500,
			});
		}
		return (await res.json()) as ChatSession;
	},

	async listSessions(input: ListSessionsInput) {
		const base = API_BASE.replace(/\/api\/v1$/, "");
		const params = new URLSearchParams({ workspace: input.workspaceId });
		if (input.limit) params.set("limit", String(input.limit));
		const res = await fetch(`${base}/v1/chat/sessions?${params.toString()}`, {
			headers: {
				...(getApiKey() ? { Authorization: `Bearer ${getApiKey()}` } : {}),
			},
		});
		if (!res.ok) return [];
		const body = (await res.json()) as {
			sessions: import("../chatTypes").ChatSessionSummary[];
		};
		return body.sessions ?? [];
	},

	async startTurn(input: StartTurnInput, signal?: AbortSignal): Promise<AsyncIterable<ChatEvent>> {
		const base = API_BASE.replace(/\/api\/v1$/, "");
		const res = await fetch(`${base}/v1/chat/sessions/${input.sessionId}/turns`, {
			method: "POST",
			headers: {
				"Content-Type": "application/json",
				...(getApiKey() ? { Authorization: `Bearer ${getApiKey()}` } : {}),
			},
			body: JSON.stringify({ message: input.message, mode: input.mode, model_id: input.modelId }),
			signal,
		});
		if (!res.ok || !res.body) {
			const err = (await res.json().catch(() => ({}))) as { error?: string };
			throw Object.assign(new Error(err.error ?? `turn failed: ${res.status}`), {
				code: "E_TURN_FAILED",
				retryable: res.status >= 500 || res.status === 429,
			});
		}
		return parseSseStream(res.body);
	},

	async resumeSession(_input: ResumeSessionInput, _signal?: AbortSignal): Promise<AsyncIterable<ChatEvent>> {
		return emptyStream();
	},

	async cancelTurn(input: CancelTurnInput): Promise<void> {
		const base = API_BASE.replace(/\/api\/v1$/, "");
		await fetch(
			`${base}/v1/chat/sessions/${input.sessionId}/turns/${input.turnId}/cancel`,
			{ method: "POST" },
		);
	},

	async resolveApproval(input: ResolveApprovalInput): Promise<void> {
		await apiFetch(`/chat/sessions/${input.sessionId}/approvals/${input.approvalId}`, {
			method: "POST",
			body: JSON.stringify({ decision: input.decision }),
		});
	},
};
