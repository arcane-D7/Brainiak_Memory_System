/**
 * useOrbitStore tests (O91-003) — navigation stack semantics.
 */
import { beforeEach, describe, expect, it } from "vitest";
import { useOrbitStore, selectStackEntry } from "./useOrbitStore";

beforeEach(() => {
  useOrbitStore.setState({
    level: "grid",
    projectId: null,
    stack: [{ mode: "files", rootNodeId: null }],
    selectedNodeId: null,
    scrollTop: 0,
  });
});

describe("useOrbitStore", () => {
  it("enters a project with a fresh files stack", () => {
    useOrbitStore.getState().enterProject("p1");
    const s = useOrbitStore.getState();
    expect(s.level).toBe("project");
    expect(s.projectId).toBe("p1");
    expect(selectStackEntry(s)).toEqual({ mode: "files", rootNodeId: null });
  });

  it("mode switch pushes onto the stack", () => {
    useOrbitStore.getState().enterProject("p1");
    useOrbitStore.getState().setMode("symbols");
    const s = useOrbitStore.getState();
    expect(s.stack.length).toBe(2);
    expect(selectStackEntry(s).mode).toBe("symbols");
  });

  it("setMode does nothing at grid level", () => {
    useOrbitStore.getState().setMode("docs");
    expect(useOrbitStore.getState().stack.length).toBe(1);
  });

  it("pushContext scopes a new entry", () => {
    useOrbitStore.getState().enterProject("p1");
    useOrbitStore.getState().pushContext({ mode: "memories", rootNodeId: "f1" });
    const s = useOrbitStore.getState();
    expect(selectStackEntry(s)).toEqual({ mode: "memories", rootNodeId: "f1" });
  });

  it("back pops, forward is a no-op, floor at one", () => {
    useOrbitStore.getState().enterProject("p1");
    useOrbitStore.getState().setMode("themes");
    useOrbitStore.getState().setMode("docs");
    useOrbitStore.getState().back();
    const s = useOrbitStore.getState();
    expect(s.stack.length).toBe(2);
    expect(selectStackEntry(s).mode).toBe("themes");
    useOrbitStore.getState().back();
    useOrbitStore.getState().back();
    expect(useOrbitStore.getState().stack.length).toBe(1);
    expect(selectStackEntry(useOrbitStore.getState()).mode).toBe("files");
  });

  it("selectNode tracks the focused node", () => {
    useOrbitStore.getState().selectNode("f1");
    expect(useOrbitStore.getState().selectedNodeId).toBe("f1");
    useOrbitStore.getState().selectNode(null);
    expect(useOrbitStore.getState().selectedNodeId).toBe(null);
  });

  it("backToGrid resets state", () => {
    useOrbitStore.getState().enterProject("p2");
    useOrbitStore.getState().setMode("symbols");
    useOrbitStore.getState().backToGrid();
    const s = useOrbitStore.getState();
    expect(s.level).toBe("grid");
    expect(s.stack.length).toBe(1);
    expect(selectStackEntry(s).mode).toBe("files");
  });
});
