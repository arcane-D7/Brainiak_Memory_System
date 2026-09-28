import { describe, expect, it, vi, beforeEach } from "vitest";
import {
	__resetHarnessAdapterStateForTests,
	harnessChatAdapter,
	harnessFallbackCursor,
	negotiateHarnessTransport,
} from "./harnessChatAdapter.full";

function jsonResponse(body: unknown, status = 200): Response {
	return new Response(JSON.stringify(body), {
		status,
		headers: { "Content-Type": "application/json" },
	});
}

const CAPS = {
	transport: "harness",
	protocol_version: "1",
	capabilities: [
		"streaming",
		"thinking",
		"tool_activity",
		"approvals",
		"checkpoints",
		"branch",
		"cancel",
		"resume",
		"sse",
		"mode:ask",
		"mode:plan",
		"mode:build",
		"mode:autopilot",
	],
	required: ["cancel", "resume"],
};

beforeEach(() => {
	__resetHarnessAdapterStateForTests();
	vi.unstubAllGlobals();
});

describe("negotiateHarnessTransport", () => {
	it("reports available when protocol and required caps match", async () => {
		vi.stubGlobal("fetch", vi.fn().mockResolvedValue(jsonResponse(CAPS)));
		const n = await negotiateHarnessTransport();
		expect(n.available).toBe(true);
		expect(n.protocolVersion).toBe("1");
	});

	it("reports unavailable on protocol mismatch without throwing", async () => {
		vi.stubGlobal(
			"fetch",
			vi.fn().mockResolvedValue(jsonResponse({ ...CAPS, protocol_version: "99" })),
		);
		const n = await negotiateHarnessTransport();
		expect(n.available).toBe(false);
		expect(n.reason).toContain("protocol mismatch");
	});

	it("reports unavailable when cancel+resume are missing", async () => {
		vi.stubGlobal(
			"fetch",
			vi.fn().mockResolvedValue(
				jsonResponse({ ...CAPS, capabilities: ["streaming"] }),
			),
		);
		const n = await negotiateHarnessTransport();
		expect(n.available).toBe(false);
		expect(n.reason).toContain("missing required capabilities");
	});

	it("reports unavailable when the server is unreachable", async () => {
		vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("down")));
		const n = await negotiateHarnessTransport();
		expect(n.available).toBe(false);
		expect(n.reason).toContain("unreachable");
	});
});

describe("harnessChatAdapter.capabilities", () => {
	it("degrades to ask-only when harness is unavailable", async () => {
		vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("down")));
		const caps = await harnessChatAdapter.capabilities();
		expect(caps.modes).toEqual(["ask"]);
		expect(caps.cancel).toBe(false);
	});

	it("advertises the negotiated surface when available", async () => {
		vi.stubGlobal("fetch", vi.fn().mockResolvedValue(jsonResponse(CAPS)));
		const caps = await harnessChatAdapter.capabilities();
		expect(caps.cancel).toBe(true);
		expect(caps.resume).toBe(true);
		expect(caps.checkpoints).toBe(true);
		expect(caps.modes).toContain("autopilot");
	});
});

describe("harnessChatAdapter.startTurn", () => {
	it("runs the task then replays persisted events from cursor 0", async () => {
		const fetchMock = vi.fn((url: string) => {
			if (url.includes("/harness/capabilities")) return Promise.resolve(jsonResponse(CAPS));
			if (url.includes("/harness/run"))
				return Promise.resolve(jsonResponse({ session_id: "sess-1", status: "completed" }));
			if (url.includes("/events?"))
				return Promise.resolve(
					jsonResponse({
						session_id: "sess-1",
						from_sequence: 0,
						last_sequence: 2,
						gap: false,
						events: [
							{ seq: 1, event: { event: "stream_delta", text: "hi" } },
							{ seq: 2, event: { event: "task_finished", status: "Completed" } },
						],
					}),
				);
			return Promise.resolve(jsonResponse({}, 404));
		});
		vi.stubGlobal("fetch", fetchMock);
		const stream = await harnessChatAdapter.startTurn({
			sessionId: "sess-1",
			message: "hello",
			mode: "build",
		});
		const events = [];
		for await (const e of stream) events.push(e);
		// turn_started + 2 replayed events
		expect(events.length).toBe(3);
		expect(events[0].type).toBe("turn_started");
		expect(events[1].sequence).toBe(1);
	});

	it("throws E_HARNESS_UNAVAILABLE when negotiation fails", async () => {
		vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("down")));
		await expect(
			harnessChatAdapter.startTurn({ sessionId: "s", message: "m", mode: "build" }),
		).rejects.toMatchObject({ code: "E_HARNESS_UNAVAILABLE" });
	});
});

describe("harnessChatAdapter.cancelTurn", () => {
	it("is idempotent: repeats resolve without I/O", async () => {
		const fetchMock = vi.fn().mockResolvedValue(jsonResponse(CAPS));
		vi.stubGlobal("fetch", fetchMock);
		await harnessChatAdapter.cancelTurn({ sessionId: "s", turnId: "t" });
		await harnessChatAdapter.cancelTurn({ sessionId: "s", turnId: "t" });
		expect(fetchMock).not.toHaveBeenCalled();
	});
});

describe("harnessFallbackCursor", () => {
	it("never replays mutations and clamps the cursor", () => {
		expect(harnessFallbackCursor(7)).toEqual({
			transport: "gateway",
			resumeFromSequence: 7,
			replayMutations: false,
		});
		expect(harnessFallbackCursor(-3).resumeFromSequence).toBe(0);
	});
});
