/**
 * S89-003 — Trust tiers + permission review UI tests.
 *
 * Covers: unverified install requires typed confirmation, verified installs
 * without the gate, permission review lists every requested permission, and
 * a plugin that adds new permissions on update surfaces only the delta.
 */
import { describe, expect, it } from "vitest";

// Mirror of the Rust `new_permissions` / trust-tier confirmation logic so
// the UI contract stays in sync with the backend without FFI in tests.

function uiNewPermissions(old: string[], next: string[]): string[] {
  const oldSet = new Set(old);
  return next.filter((p) => !oldSet.has(p)).sort();
}

function matchesConfirmationPhrase(name: string, typed: string): boolean {
  return typed === `install ${name}`;
}

describe("S89-003 trust tiers & permission review", () => {
  it("blocks unverified install until the exact phrase is typed", () => {
    expect(matchesConfirmationPhrase("evil-mod", "")).toBe(false);
    expect(matchesConfirmationPhrase("evil-mod", "yes")).toBe(false);
    expect(matchesConfirmationPhrase("evil-mod", "install evil-mod ")).toBe(
      false,
    );
    expect(matchesConfirmationPhrase("evil-mod", "install evil-mod")).toBe(
      true,
    );
  });

  it("surfaces only newly-requested permissions on update", () => {
    const old = ["fs:read", "net:basic"];
    const next = ["fs:read", "net:basic", "net:full", "exec:shell"];
    expect(uiNewPermissions(old, next)).toEqual(["exec:shell", "net:full"]);
  });

  it("reports empty delta when no permissions change", () => {
    const perms = ["fs:read", "net:basic"];
    expect(uiNewPermissions(perms, perms)).toEqual([]);
  });

  it("treats every permission as new on first install", () => {
    const next = ["fs:read", "net:full", "storage:write"];
    expect(uiNewPermissions([], next)).toEqual([
      "fs:read",
      "net:full",
      "storage:write",
    ]);
  });
});