import { describe, expect, it } from "vitest";
import { useChatStore } from "./chatStore";
import type { ChatEvent } from "./chatTypes";

function ev(partial: Partial<ChatEvent> & { type: ChatEvent["type"]; sequence: number }): ChatEvent {
	return {
		sessionId: "s1",
		turnId: "t1",
		requestId: "r1",
		timestamp: "2026-09-21T00:00:00Z",
		...partial,
	} as ChatEvent;
}

describe("chatStore.applyEvent", () => {
	it("applies session_started and sets activeSessionId", () => {
		const s = useChatStore.getState();
		const res = s.applyEvent(
			ev({
				type: "session_started",
				sequence: 0,
				session: {
					id: "s1",
					workspaceId: "w",
					mode: "build",
					title: "T",
					createdAt: "2026-09-21T00:00:00Z",
					lastEventSequence: 0,
				},
			}) as ChatEvent,
		);
		expect(res).toBe("applied");
		expect(useChatStore.getState().activeSessionId).toBe("s1");
	});

	it("deduplicates repeated sequence", () => {
		const e = ev({ type: "turn_started", sequence: 1, mode: "build" });
		const first = useChatStore.getState().applyEvent(e);
		const second = useChatStore.getState().applyEvent(e);
		expect(first).toBe("applied");
		expect(second).toBe("duplicate");
	});

	it("preserves unknown events without crashing", () => {
		const res = useChatStore.getState().applyEvent(
			ev({ type: "unknown", sequence: 2, kind: "future_thing" }),
		);
		expect(res).toBe("unknown");
	});

	it("accumulates message deltas and finalizes on message_completed", () => {
		const store = useChatStore.getState();
		store.applyEvent(ev({ type: "turn_started", sequence: 3, mode: "ask" }));
		store.applyEvent(ev({ type: "message_delta", sequence: 4, role: "assistant", text: "Hel" }));
		store.applyEvent(ev({ type: "message_delta", sequence: 5, role: "assistant", text: "lo" }));
		store.applyEvent(ev({ type: "message_completed", sequence: 6, role: "assistant", text: "Hello world" }));
		const msgs = Object.values(useChatStore.getState().messagesById).flat();
		const last = msgs.at(-1);
		expect(last?.text).toBe("Hello world");
	});

	it("records turn failure as evidence in failures[]", () => {
		const store = useChatStore.getState();
		store.applyEvent(ev({ type: "turn_started", sequence: 7, mode: "build" }));
		store.applyEvent(
			ev({
				type: "turn_failed",
				sequence: 8,
				error: { code: "E_TIMEOUT", message: "boom", retryable: true },
			}),
		);
		const turn = useChatStore.getState().turns["t1"];
		expect(turn?.state).toBe("failed");
		expect(turn?.failures).toHaveLength(1);
		expect(turn?.failures[0].code).toBe("E_TIMEOUT");
	});

	it("captures approval_required into pendingApproval", () => {
		const res = useChatStore.getState().applyEvent(
			ev({
				type: "approval_required",
				sequence: 9,
				approval: {
					id: "a1",
					toolName: "write_file",
					summary: "Write src/x.ts",
					risk: "medium",
					modesRequiringApproval: ["build"],
				},
			}) as ChatEvent,
		);
		expect(res).toBe("applied");
		expect(useChatStore.getState().pendingApproval?.id).toBe("a1");
	});
});
