// ---------------------------------------------------------------------------
// Chat contract (audit S88-91 §7.2) — single source of truth for ChatHome.
// The frontend never imports chat endpoints directly; transports normalize
// backend/harness protocols into these types.
// ---------------------------------------------------------------------------

/** Autonomy modes (audit §15.2 item 11). Ask = read-only, Plan = plan-only,
 * Build = mutations with inline approval, Autopilot = full autonomy inside
 * policy guardrails (requires configured policy). */
export type ChatMode = "ask" | "plan" | "build" | "autopilot";

export interface ChatCapabilities {
	/** Streaming deltas supported by the transport. */
	streaming: boolean;
	/** Session resume by sequence id. */
	resume: boolean;
	/** Turn cancellation mid-stream. */
	cancel: boolean;
	/** Thinking blocks emitted. */
	thinking: boolean;
	/** Tool activity events emitted. */
	toolActivity: boolean;
	/** Inline approvals supported. */
	approvals: boolean;
	/** Checkpoint/restore per mutation. */
	checkpoints: boolean;
	/** Branch from message. */
	branch: boolean;
	/** Modes supported (subset of ChatMode). */
	modes: ChatMode[];
	/** Export formats supported (e.g. ["md","html"]). */
	export: string[];
}

export interface CreateSessionInput {
	workspaceId: string;
	projectId?: string;
	mode: ChatMode;
	modelId?: string;
	providerId?: string;
	title?: string;
}

export interface ChatSession {
	id: string;
	workspaceId: string;
	projectId?: string;
	mode: ChatMode;
	modelId?: string;
	providerId?: string;
	title: string;
	createdAt: string;
	lastEventSequence: number;
}

export interface ChatSessionSummary {
	id: string;
	title: string;
	workspaceId: string;
	projectId?: string;
	mode: ChatMode;
	updatedAt: string;
	messageCount: number;
}

export interface ListSessionsInput {
	workspaceId: string;
	projectId?: string;
	limit?: number;
}

export interface ResumeSessionInput {
	sessionId: string;
	fromSequence?: number;
}

/** Input for starting a turn. Attachments are references, not payloads. */
export interface StartTurnInput {
	sessionId: string;
	message: string;
	mode: ChatMode;
	attachments?: Array<{ kind: "file" | "memory" | "skill" | "url"; ref: string }>;
	modelId?: string;
	providerId?: string;
}

export interface CancelTurnInput {
	sessionId: string;
	turnId: string;
}

export interface ResolveApprovalInput {
	sessionId: string;
	turnId: string;
	approvalId: string;
	decision: "allow" | "allow_always" | "deny";
}

/** Every event carries identity for dedup/correlation (audit §7.2). */
export interface ChatEventBase {
	sessionId: string;
	turnId: string;
	sequence: number;
	requestId: string;
	timestamp: string;
}

export type ChatEvent =
	| (ChatEventBase & { type: "session_started"; session: ChatSession })
	| (ChatEventBase & { type: "turn_started"; mode: ChatMode })
	| (ChatEventBase & { type: "message_delta"; role: "assistant"; text: string })
	| (ChatEventBase & { type: "thinking"; text: string })
	| (ChatEventBase & { type: "context_prepared"; snapshot: ContextSnapshot })
	| (ChatEventBase & { type: "tool_call_started"; toolCall: ToolCall })
	| (ChatEventBase & { type: "tool_call_progress"; toolCallId: string; text: string })
	| (ChatEventBase & { type: "approval_required"; approval: ApprovalRequest })
	| (ChatEventBase & { type: "tool_call_finished"; toolCallId: string; result: ToolResult })
	| (ChatEventBase & { type: "checkpoint_created"; checkpointId: string; label: string })
	| (ChatEventBase & { type: "message_completed"; role: "assistant"; text: string })
	| (ChatEventBase & { type: "turn_completed"; usage?: TurnUsage })
	| (ChatEventBase & { type: "turn_failed"; error: ChatError })
	| (ChatEventBase & { type: "turn_cancelled" })
	| (ChatEventBase & { type: "session_completed" })
	// Forward compatibility: unknown event types must be preserved, not dropped.
	| (ChatEventBase & { type: "unknown"; kind: string; payload?: unknown });

export interface ContextSnapshot {
	tokenBudget?: number;
	tokensUsed?: number;
	sources?: string[];
	memories?: string[];
	files?: string[];
	redactions?: number;
}

export interface ToolCall {
	id: string;
	name: string;
	args?: Record<string, unknown>;
	sandboxed?: boolean;
}

export interface ToolResult {
	ok: boolean;
	output?: string;
	error?: ChatError;
	durationMs?: number;
}

/** Inline approval card payload (audit §15.2 item 10). */
export interface ApprovalRequest {
	id: string;
	toolName: string;
	summary: string;
	args?: Record<string, unknown>;
	risk: "low" | "medium" | "high";
	modesRequiringApproval: ChatMode[];
}

export interface TurnUsage {
	inputTokens?: number;
	outputTokens?: number;
	cacheHitRate?: number;
	durationMs?: number;
}

/** Structured error with correlation and retry affordance (audit §6.1). */
export interface ChatError {
	code: string;
	message: string;
	requestId?: string;
	retryable: boolean;
}

/** Transport contract (audit §7.2). ChatHome consumes only this interface. */
export interface ChatTransport {
	capabilities(): Promise<ChatCapabilities>;
	createSession(input: CreateSessionInput): Promise<ChatSession>;
	listSessions(input: ListSessionsInput): Promise<ChatSessionSummary[]>;
	startTurn(input: StartTurnInput, signal?: AbortSignal): Promise<AsyncIterable<ChatEvent>>;
	resumeSession(input: ResumeSessionInput, signal?: AbortSignal): Promise<AsyncIterable<ChatEvent>>;
	cancelTurn(input: CancelTurnInput): Promise<void>;
	resolveApproval(input: ResolveApprovalInput): Promise<void>;
}
