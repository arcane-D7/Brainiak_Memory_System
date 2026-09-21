// ---------------------------------------------------------------------------
// Harness chat adapter (audit §7.3) — contract for the future harness branch
// (sessions persisted, thinking, tool events, compaction, usage, resume).
// Intentionally a stub: every method throws a structured, non-retryable error
// until the harness protocol lands.
// ---------------------------------------------------------------------------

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

function stubError(op: string): never {
	throw Object.assign(new Error(`harnessChatAdapter.${op}: harness protocol not wired yet`), {
		code: "E_HARNESS_NOT_WIRED",
		retryable: false,
	});
}

export const harnessChatAdapter = {
	capabilities(): Promise<ChatCapabilities> {
		return Promise.resolve({
			streaming: true,
			resume: true,
			cancel: true,
			thinking: true,
			toolActivity: true,
			approvals: true,
			checkpoints: true,
			branch: true,
			modes: ["ask", "plan", "build", "autopilot"],
			export: ["md", "html"],
		});
	},

	createSession(_input: CreateSessionInput): Promise<ChatSession> {
		stubError("createSession");
	},

	listSessions(_input: ListSessionsInput): Promise<ChatSessionSummary[]> {
		stubError("listSessions");
	},

	startTurn(_input: StartTurnInput, _signal?: AbortSignal): Promise<AsyncIterable<ChatEvent>> {
		stubError("startTurn");
	},

	resumeSession(_input: ResumeSessionInput, _signal?: AbortSignal): Promise<AsyncIterable<ChatEvent>> {
		stubError("resumeSession");
	},

	cancelTurn(_input: CancelTurnInput): Promise<void> {
		stubError("cancelTurn");
	},

	resolveApproval(_input: ResolveApprovalInput): Promise<void> {
		stubError("resolveApproval");
	},
};
