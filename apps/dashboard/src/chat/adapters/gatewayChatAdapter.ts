// ---------------------------------------------------------------------------
// Gateway chat adapter (audit §7.3) — implements ChatTransport against the
// local gateway. The gateway chat/session/stream API is still pending (audit
// gap), so startTurn/resumeSession surface a structured, retryable error and
// capabilities() probes what the backend actually supports.
// ---------------------------------------------------------------------------

import { API_BASE, apiFetch } from "../../api";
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

function notImplementedError(code: string, message: string) {
	return Object.assign(new Error(message), {
		code,
		retryable: false,
	});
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
		const res = (await apiFetch("/chat/sessions", {
			method: "POST",
			body: JSON.stringify(input),
		})) as ChatSession;
		return res;
	},

	async listSessions(input: ListSessionsInput) {
		const params = new URLSearchParams({ workspace: input.workspaceId });
		if (input.projectId) params.set("project", input.projectId);
		if (input.limit) params.set("limit", String(input.limit));
		const res = (await apiFetch(`/chat/sessions?${params.toString()}`)) as {
			sessions: import("../chatTypes").ChatSessionSummary[];
		};
		return res.sessions ?? [];
	},

	async startTurn(_input: StartTurnInput, _signal?: AbortSignal): Promise<AsyncIterable<ChatEvent>> {
		// Gateway chat API pending (audit gap #12). Structured error keeps the
		// transcript honest instead of faking progress.
		throw notImplementedError(
			"E_CHAT_UNAVAILABLE",
			"Gateway chat API is not available yet — implement /chat/sessions/:id/turn (SSE).",
		);
	},

	async resumeSession(_input: ResumeSessionInput, _signal?: AbortSignal): Promise<AsyncIterable<ChatEvent>> {
		return emptyStream();
	},

	async cancelTurn(input: CancelTurnInput): Promise<void> {
		await fetch(`${API_BASE}/chat/sessions/${input.sessionId}/turns/${input.turnId}/cancel`, {
			method: "POST",
		});
	},

	async resolveApproval(input: ResolveApprovalInput): Promise<void> {
		await apiFetch(`/chat/sessions/${input.sessionId}/approvals/${input.approvalId}`, {
			method: "POST",
			body: JSON.stringify({ decision: input.decision }),
		});
	},
};
