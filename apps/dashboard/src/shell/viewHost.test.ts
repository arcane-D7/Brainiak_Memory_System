/**
 * viewHost unit tests (S88-002): nav grouping, consent key scoping.
 */
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { checkConsent } from "./viewHost";

describe("checkConsent", () => {
	// Node 26's jsdom environment exposes no localStorage — back the consent
	// cache with an in-memory stub so scoping behaves like a real browser.
	const memoryStore = new Map<string, string>();
	let storageStub: Record<string, unknown> | undefined;

	beforeEach(() => {
		memoryStore.clear();
		storageStub = {
			getItem: (key: string) => memoryStore.get(key) ?? null,
			setItem: (key: string, value: string) => memoryStore.set(key, value),
			removeItem: (key: string) => memoryStore.delete(key),
			clear: () => memoryStore.clear(),
		};
		Object.defineProperty(globalThis, "localStorage", {
			configurable: true,
			get: () => storageStub,
		});
	});

	afterEach(() => {
		delete (globalThis as Record<string, unknown>).localStorage;
	});

	it("scopes consent by view + endpoint prefix", () => {
		// jsdom has no confirm by default — stub it.
		const orig = window.confirm;
		window.confirm = () => true;
		try {
			expect(checkConsent("v1", "/api/v1/memory/search")).toBe(true);
			// Second call hits the cache, no confirm needed.
			window.confirm = () => {
				throw new Error("should not prompt twice");
			};
			expect(checkConsent("v1", "/api/v1/memory/episodes")).toBe(true);
			// Different view → prompts again.
			window.confirm = () => false;
			expect(checkConsent("v2", "/api/v1/memory/search")).toBe(false);
		} finally {
			window.confirm = orig;
		}
	});
});
