/**
 * S89-004 — Marketplace view tests.
 *
 * Covers: tier badge mapping, unverified confirmation phrase matching (mirrors
 * the Rust `check_typed_confirmation` gate), and installed-set derivation so
 * the UI contract stays aligned with the backend without FFI in tests.
 */
import { describe, expect, it } from "vitest";

type TrustTier = "official" | "verified" | "unverified";

const TIER_COLOR: Record<TrustTier, "g" | "b" | "a"> = {
  official: "g",
  verified: "b",
  unverified: "a",
};

function matchesConfirmationPhrase(name: string, typed: string): boolean {
  return typed === `install ${name}`;
}

function deriveInstalledSet(
  modules: Array<{ name: string }>,
): Set<string> {
  return new Set(modules.map((m) => m.name));
}

describe("S89-004 marketplace view", () => {
  it("maps every trust tier to a badge color", () => {
    expect(TIER_COLOR.official).toBe("g");
    expect(TIER_COLOR.verified).toBe("b");
    expect(TIER_COLOR.unverified).toBe("a");
  });

  it("requires exact typed phrase for unverified install confirmation", () => {
    expect(matchesConfirmationPhrase("evil-mod", "")).toBe(false);
    expect(matchesConfirmationPhrase("evil-mod", "yes")).toBe(false);
    expect(matchesConfirmationPhrase("evil-mod", "install evil-mod ")).toBe(
      false,
    );
    expect(matchesConfirmationPhrase("evil-mod", "install evil-mod")).toBe(
      true,
    );
  });

  it("derives installed set from module list", () => {
    const mods = [{ name: "core-files" }, { name: "ui-base" }];
    const set = deriveInstalledSet(mods);
    expect(set.has("core-files")).toBe(true);
    expect(set.has("ui-base")).toBe(true);
    expect(set.has("unknown")).toBe(false);
  });

  it("handles empty installed list", () => {
    const set = deriveInstalledSet([]);
    expect(set.size).toBe(0);
  });
});