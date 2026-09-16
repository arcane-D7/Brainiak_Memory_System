/**
 * viewHost unit tests (S88-002): nav grouping, consent key scoping.
 */
import { describe, expect, it } from "vitest";
import { checkConsent } from "./viewHost";

describe("checkConsent", () => {
  it("scopes consent by view + endpoint prefix", () => {
    localStorage.clear();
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
      localStorage.clear();
    }
  });
});
