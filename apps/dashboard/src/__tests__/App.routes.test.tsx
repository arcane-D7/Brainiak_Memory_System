import { render } from "@testing-library/react";
import { Navigate, MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { describe, expect, it } from "vitest";
import { CANONICAL_ROUTE_PATHS, LEGACY_REDIRECTS } from "../routes";

function LocationProbe() {
  return <output data-testid="location">{useLocation().pathname}</output>;
}

describe("route contracts", () => {
  it("defines every legacy consolidation redirect", () => {
    expect(LEGACY_REDIRECTS).toHaveLength(9);
    expect(LEGACY_REDIRECTS).toEqual(
      expect.arrayContaining([
        { from: "/providers", to: "/models" },
        { from: "/context-pack", to: "/memory" },
        { from: "/event-memory", to: "/memory" },
        { from: "/knowledge", to: "/memory" },
        { from: "/tech-stack", to: "/projects" },
        { from: "/approval-queue", to: "/policy" },
        { from: "/backup", to: "/audit" },
        { from: "/security", to: "/audit" },
        { from: "/gateway-metrics", to: "/audit" },
      ]),
    );
  });

  it.each(LEGACY_REDIRECTS)("redirects $from to $to", ({ from, to }) => {
    const { getByTestId } = render(
      <MemoryRouter initialEntries={[from]}>
        <Routes>
          <Route path={from} element={<Navigate to={to} replace />} />
          <Route path="*" element={<LocationProbe />} />
        </Routes>
      </MemoryRouter>,
    );

    expect(getByTestId("location")).toHaveTextContent(to);
  });

  it("keeps canonical routes and redirect sources unique", () => {
    const paths = [...CANONICAL_ROUTE_PATHS, ...LEGACY_REDIRECTS.map(({ from }) => from), "*"];
    expect(new Set(paths).size).toBe(paths.length);
  });

  it("only redirects to canonical routes", () => {
    for (const { to } of LEGACY_REDIRECTS) {
      expect(CANONICAL_ROUTE_PATHS).toContain(to);
    }
  });
});
