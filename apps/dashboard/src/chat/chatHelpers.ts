import { create } from "zustand";
import type { ChatMessage } from "./chatStore";
import { useChatStore } from "./chatStore";

/** Helpers for the user-side of the transcript. The assistant side is built
 * exclusively from transport events via applyEvent (audit §7.4). */
export function pushUserMessage(input: {
	sessionId: string;
	turnId: string;
	text: string;
	workspaceId: string;
}) {
	const message: ChatMessage = {
		id: `${input.sessionId}:${input.turnId}:user`,
		sessionId: input.sessionId,
		turnId: input.turnId,
		role: "user",
		text: input.text,
		timestamp: new Date().toISOString(),
		lastSequence: 0,
	};
	const key = `${input.sessionId}:${input.turnId}:user`;
	useChatStore.setState((state) => ({
		messagesById: { ...state.messagesById, [key]: [message] },
	}));
}

export function markTurnStarted(turnId: string) {
	// Turns are materialized by transport events; this marker only seeds local
	// UI state so the composer can show a running turn immediately.
	useChatStore.setState({ activeTurnId: turnId, connectionState: "connecting" });
}
