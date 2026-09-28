import { describe, expect, it } from "vitest";
import {
	mapHarnessEventBatch,
	mapHarnessEventRow,
} from "./harnessEventMapping";

const ctx = { sessionId: "s1", turnId: "t1", requestId: "r1" };

describe("mapHarnessEventRow", () => {
	it("maps task_started to turn_started without inventing identity", () => {
		const ev = mapHarnessEventRow(
			{ seq: 1, event: { event: "task_started", task: "do things", session_id: "s1" } },
			ctx,
		);
		expect(ev.type).toBe("turn_started");
		expect(ev.sequence).toBe(1);
		expect(ev.sessionId).toBe("s1");
	});

	it("maps stream deltas and thinking blocks", () => {
		const delta = mapHarnessEventRow({ seq: 2, event: { event: "stream_delta", text: "Hel" } }, ctx);
		expect(delta).toMatchObject({ type: "message_delta", sequence: 2 });
		const thinking = mapHarnessEventRow(
			{ seq: 3, event: { event: "thinking", rationale: "plan" } },
			ctx,
		);
		expect(thinking).toMatchObject({ type: "thinking", text: "plan" });
	});

	it("maps tool start/finish with a stable derived call id", () => {
		const started = mapHarnessEventRow(
			{ seq: 4, event: { event: "tool_call_started", tool: "read_file", args_digest: "ab" } },
			ctx,
		) as unknown as { toolCall: { id: string; name: string } };
		expect(started.toolCall.name).toBe("read_file");
		const finished = mapHarnessEventRow(
			{ seq: 5, event: { event: "tool_call_finished", tool: "read_file", status: "success" } },
			ctx,
		) as unknown as { toolCallId: string };
		// finish references the same derived id shape (turn:seq:tool)
		expect(finished.toolCallId).toContain("read_file");
	});

	it("maps budget exhaustion to a non-retryable terminal failure", () => {
		const ev = mapHarnessEventRow(
			{ seq: 6, event: { event: "budget_exhausted", dimension: "tokens" } },
			ctx,
		) as unknown as { error: { code: string; retryable: boolean } };
		expect(ev.error.code).toBe("E_HARNESS_BUDGET");
		expect(ev.error.retryable).toBe(false);
	});

	it("maps task_finished cancelled to turn_cancelled", () => {
		const ev = mapHarnessEventRow(
			{ seq: 7, event: { event: "task_finished", status: "Cancelled", summary: "killed" } },
			ctx,
		);
		expect(ev.type).toBe("turn_cancelled");
	});

	it("preserves unknown kinds instead of dropping them", () => {
		const ev = mapHarnessEventRow(
			{ seq: 8, event: { event: "future_kind", data: 1 } },
			ctx,
		) as unknown as { type: string; kind: string };
		expect(ev.type).toBe("unknown");
		expect(ev.kind).toBe("future_kind");
	});

	it("never throws on malformed payloads", () => {
		const ev = mapHarnessEventRow({ seq: 9, event: null }, ctx);
		expect(ev.type).toBe("unknown");
		expect(ev.sequence).toBe(9);
	});
});

describe("mapHarnessEventBatch", () => {
	it("sorts by seq, skips non-integer seq, never invents rows", () => {
		const out = mapHarnessEventBatch(
			[
				{ seq: 3, event: { event: "stream_delta", text: "c" } },
				{ seq: 1, event: { event: "stream_delta", text: "a" } },
				{ seq: 1.5, event: { event: "stream_delta", text: "bogus" } },
				{ seq: 2, event: { event: "stream_delta", text: "b" } },
			],
			ctx,
		);
		expect(out.map((e) => e.sequence)).toEqual([1, 2, 3]);
	});
});
