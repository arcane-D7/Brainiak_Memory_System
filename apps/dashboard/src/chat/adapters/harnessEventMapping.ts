// ---------------------------------------------------------------------------
// Harness event mapping (S103-003) — normalize backend HarnessEvent payloads
// into ChatEvent. Pure functions, covered by harnessEventMapping.test.ts.
// ---------------------------------------------------------------------------

import type { ChatEvent } from "../chatTypes";

/** Raw backend event row: `{ seq, event }` from the replay/SSE endpoints. */
export interface HarnessEventRow {
	seq: number;
	event: unknown;
}

interface BackendEvent {
	event?: string;
	[key: string]: unknown;
}

function base(
	sessionId: string,
	turnId: string,
	sequence: number,
	requestId: string,
	timestamp: string,
) {
	return { sessionId, turnId, sequence, requestId, timestamp };
}

function asRecord(value: unknown): Record<string, unknown> {
	return (value ?? {}) as Record<string, unknown>;
}

function asString(value: unknown, fallback = ""): string {
	return typeof value === "string" ? value : fallback;
}

/**
 * Map one backend event row to a ChatEvent.
 *
 * Identity rules (S103-003):
 * - `sequence` is the server-confirmed seq — the dedup key used by
 *   `chatStore.applyEvent`. Never synthesized, never renumbered.
 * - Unknown backend event kinds map to `{ type: "unknown" }` and are
 *   preserved, never dropped (forward compatibility).
 * - Mapping is total: it never throws, so a malformed frame degrades to
 *   `unknown` instead of killing the stream.
 */
export function mapHarnessEventRow(
	row: HarnessEventRow,
	ctx: { sessionId: string; turnId: string; requestId: string },
): ChatEvent {
	const now = new Date().toISOString();
	const raw = asRecord(row.event);
	const kind = asString((raw as BackendEvent).event, "unknown");
	const b = base(ctx.sessionId, ctx.turnId, row.seq, ctx.requestId, now);

	try {
		switch (kind) {
			case "task_started": {
				const task = asString(raw.task, "harness task");
				return {
					...b,
					type: "turn_started",
					mode: "build",
					// task text is surfaced by the caller as the user message;
					// keep the marker minimal.
					...(task ? {} : {}),
				} as ChatEvent;
			}
			case "stream_delta": {
				return {
					...b,
					type: "message_delta",
					role: "assistant",
					text: asString(raw.text),
				} as ChatEvent;
			}
			case "thinking": {
				const rationale = asString(raw.rationale);
				const content = rationale || asString(raw.content_digest);
				return { ...b, type: "thinking", text: content } as ChatEvent;
			}
			case "tool_call_started": {
				const tool = asString(raw.tool, "tool");
				const digest = asString(raw.args_digest);
				return {
					...b,
					type: "tool_call_started",
					toolCall: {
						id: `${ctx.turnId}:${row.seq}:${tool}`,
						name: tool,
						args: digest ? { args_digest: digest } : undefined,
						sandboxed: true,
					},
				} as ChatEvent;
			}
			case "tool_call_finished": {
				const tool = asString(raw.tool, "tool");
				const status = asString(raw.status, "success");
				return {
					...b,
					type: "tool_call_finished",
					toolCallId: `${ctx.turnId}:${row.seq}:${tool}`,
					result: {
						ok: status === "success",
						output: status,
						durationMs: typeof raw.duration_ms === "number" ? raw.duration_ms : undefined,
					},
				} as ChatEvent;
			}
			case "usage": {
				const prompt = typeof raw.prompt_tokens === "number" ? raw.prompt_tokens : undefined;
				const completion =
					typeof raw.completion_tokens === "number" ? raw.completion_tokens : undefined;
				return {
					...b,
					type: "turn_completed",
					usage: { inputTokens: prompt, outputTokens: completion },
				} as ChatEvent;
			}
			case "compaction_applied": {
				const saved = typeof raw.tokens_saved === "number" ? raw.tokens_saved : 0;
				return {
					...b,
					type: "thinking",
					text: `context compacted (${saved} tokens saved)`,
				} as ChatEvent;
			}
			case "task_finished": {
				const status = asString(raw.status, "completed").toLowerCase();
				const summary = asString(raw.summary);
				if (status === "cancelled") {
					return { ...b, type: "turn_cancelled" } as ChatEvent;
				}
				if (status === "failed" || status === "maxstepsreached" || status === "max_steps_reached") {
					return {
						...b,
						type: "turn_failed",
						error: {
							code: status === "failed" ? "E_HARNESS_FAILED" : "E_HARNESS_MAX_STEPS",
							message: summary || `harness run ${status}`,
							requestId: ctx.requestId,
							retryable: status !== "failed",
						},
					} as ChatEvent;
				}
				return {
					...b,
					type: "turn_completed",
					...(summary
						? {}
						: {}),
				} as ChatEvent;
			}
			case "budget_exhausted": {
				const dimension = asString(raw.dimension, "budget");
				return {
					...b,
					type: "turn_failed",
					error: {
						code: "E_HARNESS_BUDGET",
						message: `budget exhausted: ${dimension}`,
						requestId: ctx.requestId,
						retryable: false,
					},
				} as ChatEvent;
			}
			case "error": {
				return {
					...b,
					type: "turn_failed",
					error: {
						code: "E_HARNESS_ERROR",
						message: asString(raw.message, "harness error"),
						requestId: ctx.requestId,
						retryable: true,
					},
				} as ChatEvent;
			}
			default:
				return { ...b, type: "unknown", kind, payload: raw } as ChatEvent;
		}
	} catch {
		return { ...b, type: "unknown", kind, payload: raw } as ChatEvent;
	}
}

/**
 * Map a batch of rows, preserving order. Rows with non-integer seq are
 * skipped (never invented); duplicates are left in — `applyEvent` dedupes
 * by `(sessionId, sequence)`.
 */
export function mapHarnessEventBatch(
	rows: HarnessEventRow[],
	ctx: { sessionId: string; turnId: string; requestId: string },
): ChatEvent[] {
	return rows
		.filter((row) => Number.isInteger(row.seq))
		.sort((a, b) => a.seq - b.seq)
		.map((row) => mapHarnessEventRow(row, ctx));
}
