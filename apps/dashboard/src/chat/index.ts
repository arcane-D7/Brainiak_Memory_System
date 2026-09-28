import type { ChatTransport } from "./chatTypes";
import { gatewayChatAdapter } from "./adapters/gatewayChatAdapter";
import { harnessChatAdapter } from "./adapters/harnessChatAdapter.full";
import { negotiateHarnessTransport } from "./adapters/harnessChatAdapter.full";

/** Active transport name. UI code reads this to label the current mode. */
export type ActiveTransportName = "gateway" | "harness";

/**
 * Transport selector (S103-003): capability negotiation decides between
 * harness and gateway mode.
 *
 * - Harness is selected only when negotiation reports `available` (protocol
 *   match + cancel/resume capabilities).
 * - Otherwise — or when the caller forces gateway — the gateway adapter is
 *   used. Fallback is explicit and never replays a harness-accepted
 *   mutation (see `harnessFallbackCursor`).
 * - UI code should call `resolveChatTransport()` once (e.g. on page load)
 *   and keep using `chatTransport` for turns; `refreshChatTransport()`
 *   re-negotiates (e.g. after reconnect).
 */
let activeTransportName: ActiveTransportName = "gateway";
let activeTransport: ChatTransport = gatewayChatAdapter;

export function getActiveTransportName(): ActiveTransportName {
	return activeTransportName;
}

export async function resolveChatTransport(opts?: {
	force?: ActiveTransportName;
}): Promise<{ name: ActiveTransportName; transport: ChatTransport }> {
	if (opts?.force) {
		activeTransportName = opts.force;
		activeTransport =
			opts.force === "harness" ? harnessChatAdapter : gatewayChatAdapter;
		return { name: activeTransportName, transport: activeTransport };
	}
	const negotiation = await negotiateHarnessTransport().catch(() => ({
		available: false as const,
		protocolVersion: null,
		capabilities: [] as string[],
		reason: "negotiation threw",
	}));
	if (negotiation.available) {
		activeTransportName = "harness";
		activeTransport = harnessChatAdapter;
	} else {
		activeTransportName = "gateway";
		activeTransport = gatewayChatAdapter;
	}
	return { name: activeTransportName, transport: activeTransport };
}

export async function refreshChatTransport(): Promise<ActiveTransportName> {
	const { name } = await resolveChatTransport();
	return name;
}

/** Active transport. Resolved via `resolveChatTransport()` (S103-003);
 * defaults to gateway until negotiation completes. UI code only ever
 * imports this accessor (audit §7.3). */
export const chatTransport: ChatTransport = new Proxy(gatewayChatAdapter, {
	get(_target, prop, receiver) {
		const current = activeTransport as unknown as Record<string | symbol, unknown>;
		const value = current[prop];
		return typeof value === "function" ? (value as Function).bind(activeTransport) : value;
	},
});
