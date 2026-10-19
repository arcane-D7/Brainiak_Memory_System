import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import type {
	ApprovalRequest,
	ChatError,
	ChatEvent,
	ChatMode,
	ChatSession,
	ChatSessionSummary,
	ContextSnapshot,
	TurnUsage,
} from "./chatTypes";

export type ConnectionState =
	| "disconnected"
	| "connecting"
	| "connected"
	| "error";

export interface ChatMessage {
	id: string;
	sessionId: string;
	turnId: string;
	role: "user" | "assistant" | "system" | "tool";
	text: string;
	timestamp: string;
	/** Sequence of the last event that contributed to this message. */
	lastSequence: number;
}

export interface ThinkingBlock {
	turnId: string;
	text: string;
	sequence: number;
}

export interface ToolActivity {
	toolCall: { id: string; name: string; args?: Record<string, unknown> };
	status: "running" | "finished" | "failed";
	progressLines: string[];
	result?: { ok: boolean; output?: string; durationMs?: number };
	error?: ChatError;
}

export interface TurnRecord {
	turnId: string;
	mode: ChatMode;
	state: "running" | "completed" | "failed" | "cancelled";
	startedAt: string;
	completedAt?: string;
	usage?: TurnUsage;
	error?: ChatError;
	thinking: ThinkingBlock[];
	tools: ToolActivity[];
	/** Failed attempts are kept as evidence, never hidden (audit principle 7). */
	failures: ChatError[];
	/** Checkpoints accepted by the harness for this turn (S103-003). */
	checkpoints: Array<{ checkpointId: string; label: string; sequence: number }>;
}

interface ChatState {
	// Identity (persisted preferences only — audit §7.4)
	activeSessionId: string | null;
	mode: ChatMode;

	// Live state (never persisted)
	sessionsById: Record<string, ChatSession>;
	sessionList: ChatSessionSummary[];
	messagesById: Record<string, ChatMessage[]>;
	eventsBySequence: Record<string, number[]>;
	turns: Record<string, TurnRecord>;
	activeTurnId: string | null;
	connectionState: ConnectionState;
	pendingApproval:
		| (ApprovalRequest & { sessionId: string; turnId: string })
		| null;
	contextSnapshot: ContextSnapshot | null;
	lastEventId: number;
	errorByTurn: Record<string, ChatError>;

	// Actions
	setMode: (mode: ChatMode) => void;
	setConnectionState: (state: ConnectionState) => void;
	upsertSession: (session: ChatSession) => void;
	setSessionList: (sessions: ChatSessionSummary[]) => void;
	applyEvent: (event: ChatEvent) => "applied" | "duplicate" | "unknown";
	clearActiveSession: () => void;
}

/** Dedup: reject or drop repeated sequence per session (audit §7.2). */
function seen(
	eventsBySequence: Record<string, number[]>,
	sessionId: string,
	sequence: number,
) {
	const list = eventsBySequence[sessionId] ?? [];
	return list.includes(sequence);
}

export const useChatStore = create<ChatState>()(
	persist(
		(set, get) => ({
			activeSessionId: null,
			mode: "build",

			sessionsById: {},
			sessionList: [],
			messagesById: {},
			eventsBySequence: {},
			turns: {},
			activeTurnId: null,
			connectionState: "disconnected",
			pendingApproval: null,
			contextSnapshot: null,
			lastEventId: 0,
			errorByTurn: {},

			setMode: (mode) => set({ mode }),
			setConnectionState: (connectionState) => set({ connectionState }),

			upsertSession: (session) =>
				set((state) => ({
					sessionsById: { ...state.sessionsById, [session.id]: session },
				})),
			setSessionList: (sessionList) => set({ sessionList }),

			applyEvent: (event) => {
				const state = get();
				if (seen(state.eventsBySequence, event.sessionId, event.sequence)) {
					return "duplicate";
				}
				if (event.type === "unknown") {
					// Preserve unknown events for forward compatibility.
					return "unknown";
				}

				const eventsBySequence = {
					...state.eventsBySequence,
					[event.sessionId]: [
						...(state.eventsBySequence[event.sessionId] ?? []),
						event.sequence,
					],
				};
				const patch: Partial<ChatState> = {
					eventsBySequence,
					lastEventId: Math.max(state.lastEventId, event.sequence),
					contextSnapshot: state.contextSnapshot,
				};

				switch (event.type) {
					case "session_started":
						patch.sessionsById = {
							...state.sessionsById,
							[event.session.id]: event.session,
						};
						patch.activeSessionId = event.session.id;
						break;
					case "turn_started":
						patch.activeTurnId = event.turnId;
						patch.turns = {
							...state.turns,
							[event.turnId]: {
								turnId: event.turnId,
								mode: event.mode,
								state: "running",
								startedAt: event.timestamp,
								thinking: [],
								tools: [],
								failures: [],
								checkpoints: [],
							},
						};
						break;
					case "message_delta":
					case "message_completed": {
						const key = `${event.sessionId}:${event.turnId}:${event.role}`;
						const prev = state.messagesById[key] ?? [];
						const text =
							event.type === "message_delta"
								? (prev.at(-1)?.text ?? "") + event.text
								: event.text;
						patch.messagesById = {
							...state.messagesById,
							[key]: [
								...(prev.length && event.type === "message_delta"
									? prev.slice(0, -1)
									: prev),
								{
									id: key,
									sessionId: event.sessionId,
									turnId: event.turnId,
									role: event.role,
									text,
									timestamp: event.timestamp,
									lastSequence: event.sequence,
								},
							],
						};
						break;
					}
					case "thinking": {
						const turn = state.turns[event.turnId];
						if (turn) {
							patch.turns = {
								...state.turns,
								[event.turnId]: {
									...turn,
									thinking: [
										...turn.thinking,
										{
											turnId: event.turnId,
											text: event.text,
											sequence: event.sequence,
										},
									],
								},
							};
						}
						break;
					}
					case "context_prepared":
						patch.contextSnapshot = event.snapshot;
						break;
					case "tool_call_started": {
						const turn = state.turns[event.turnId];
						if (turn) {
							patch.turns = {
								...state.turns,
								[event.turnId]: {
									...turn,
									tools: [
										...turn.tools,
										{
											toolCall: event.toolCall,
											status: "running",
											progressLines: [],
										},
									],
								},
							};
						}
						break;
					}
					case "tool_call_progress": {
						const turn = state.turns[event.turnId];
						if (turn) {
							patch.turns = {
								...state.turns,
								[event.turnId]: {
									...turn,
									tools: turn.tools.map((t) =>
										t.toolCall.id === event.toolCallId
											? {
													...t,
													progressLines: [...t.progressLines, event.text],
												}
											: t,
									),
								},
							};
						}
						break;
					}
					case "approval_required":
						patch.pendingApproval = {
							...event.approval,
							sessionId: event.sessionId,
							turnId: event.turnId,
						};
						break;
					case "tool_call_finished": {
						const turn = state.turns[event.turnId];
						if (turn) {
							patch.turns = {
								...state.turns,
								[event.turnId]: {
									...turn,
									tools: turn.tools.map((t) =>
										t.toolCall.id === event.toolCallId
											? {
													...t,
													status: event.result.ok ? "finished" : "failed",
													result: event.result,
													error: event.result.error,
												}
											: t,
									),
								},
							};
						}
						break;
					}
					case "turn_completed": {
						const turn = state.turns[event.turnId];
						patch.turns = {
							...state.turns,
							[event.turnId]: turn
								? {
										...turn,
										state: "completed",
										completedAt: event.timestamp,
										usage: event.usage,
									}
								: turn,
						};
						patch.activeTurnId = null;
						break;
					}
					case "turn_failed": {
						const turn = state.turns[event.turnId];
						patch.turns = {
							...state.turns,
							[event.turnId]: turn
								? {
										...turn,
										state: "failed",
										completedAt: event.timestamp,
										error: event.error,
										failures: [...turn.failures, event.error],
									}
								: turn,
						};
						patch.errorByTurn = {
							...state.errorByTurn,
							[event.turnId]: event.error,
						};
						patch.activeTurnId = null;
						break;
					}
					case "turn_cancelled": {
						const turn = state.turns[event.turnId];
						patch.turns = {
							...state.turns,
							[event.turnId]: turn
								? { ...turn, state: "cancelled", completedAt: event.timestamp }
								: turn,
						};
						patch.activeTurnId = null;
						break;
					}
					case "checkpoint_created": {
						const turn = state.turns[event.turnId];
						if (turn) {
							patch.turns = {
								...state.turns,
								[event.turnId]: {
									...turn,
									checkpoints: [
										...turn.checkpoints,
										{
											checkpointId: event.checkpointId,
											label: event.label,
											sequence: event.sequence,
										},
									],
								},
							};
						}
						break;
					}
					case "session_completed":
						patch.activeTurnId = null;
						break;
					default:
						break;
				}

				set(patch as ChatState);
				return "applied";
			},

			clearActiveSession: () =>
				set({
					activeSessionId: null,
					messagesById: {},
					turns: {},
					pendingApproval: null,
					contextSnapshot: null,
					activeTurnId: null,
				}),
		}),
		{
			name: "brainiak:chat",
			// Storage can be unavailable (restricted contexts, Node 26 test
			// env) — degrade to in-memory persistence instead of crashing.
			storage: createJSONStorage(() =>
				typeof globalThis.localStorage !== "undefined"
					? globalThis.localStorage
					: {
							getItem: () => null,
							setItem: () => {},
							removeItem: () => {},
						},
			),
			// Persist only small references/preferences; transcripts come from the
			// backend (audit §7.4). AbortControllers/streams are never persisted.
			partialize: (state) => ({
				activeSessionId: state.activeSessionId,
				mode: state.mode,
			}),
		},
	),
);
