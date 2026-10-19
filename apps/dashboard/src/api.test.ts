import { beforeEach, describe, expect, it, vi } from "vitest";
import { apiFetch } from "./api";
import { useDashboardStore } from "./stores/useDashboardStore";

describe("apiFetch data revalidation", () => {
	beforeEach(() => {
		// Storage is optional in restricted contexts (Node 26 test env) — clear
		// only when present.
		globalThis.localStorage?.clear();
		useDashboardStore.setState({ dataRevision: 0 });
	});

	it("invalidates data after a persisted mutation", async () => {
		const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
			const url = String(input);
			return {
				ok: true,
				status: 200,
				statusText: "OK",
				json: async () =>
					url.endsWith("/local-key") ? { key: "local-test-key" } : { ok: true },
			};
		});
		vi.stubGlobal("fetch", fetchMock);

		await apiFetch("/projects/confirm", { method: "POST", body: "{}" });

		expect(useDashboardStore.getState().dataRevision).toBe(1);
	});

	it("does not invalidate for reads or non-persisting preparation", async () => {
		vi.stubGlobal(
			"fetch",
			vi.fn(async (input: RequestInfo | URL) => ({
				ok: true,
				status: 200,
				statusText: "OK",
				json: async () =>
					String(input).endsWith("/local-key")
						? { key: "local-test-key" }
						: { ok: true },
			})),
		);

		await apiFetch("/health");
		await apiFetch("/context/prepare", { method: "POST", body: "{}" });

		expect(useDashboardStore.getState().dataRevision).toBe(0);
	});
});
