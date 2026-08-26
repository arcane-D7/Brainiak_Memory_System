import { beforeEach, describe, expect, it } from "vitest";
import { useDashboardStore } from "../stores/useDashboardStore";

describe("useDashboardStore", () => {
  beforeEach(() => {
    // Reset store to initial state before each test
    const store = useDashboardStore;
    store.setState({
      page: "Overview",
      workspaces: [],
      currentWorkspace: "",
      projects: [],
      hasKey: false,
      logs: [],
    });
  });

  it("initializes with default page Overview", () => {
    expect(useDashboardStore.getState().page).toBe("Overview");
  });

  it("setPage updates the current page", () => {
    useDashboardStore.getState().setPage("Settings");
    expect(useDashboardStore.getState().page).toBe("Settings");
  });

  it("setWorkspaces updates workspaces list", () => {
    const workspaces = [
      {
        id: "ws1",
        name: "Test Workspace",
        roots: ["/test"],
        storage_mode: "local",
        runtime_mode: "local",
      },
    ];
    useDashboardStore.getState().setWorkspaces(workspaces);
    expect(useDashboardStore.getState().workspaces).toEqual(workspaces);
  });

  it("setWorkspaces filters records without an id", () => {
    useDashboardStore.getState().setWorkspaces([
      { id: "", name: "Invalid", roots: [], storage_mode: "local", runtime_mode: "local" },
      { id: "valid", name: "Valid", roots: [], storage_mode: "local", runtime_mode: "local" },
    ]);
    expect(useDashboardStore.getState().workspaces.map((workspace) => workspace.id)).toEqual([
      "valid",
    ]);
  });

  it("setCurrentWorkspace updates current workspace id", () => {
    useDashboardStore.getState().setCurrentWorkspace("ws-123");
    expect(useDashboardStore.getState().currentWorkspace).toBe("ws-123");
  });

  it("setProjects updates projects list", () => {
    const projects = [
      {
        id: "p1",
        name: "Project 1",
        workspace_id: "ws1",
        root_path: "/p1",
        role: "app",
      },
    ];
    useDashboardStore.getState().setProjects(projects);
    expect(useDashboardStore.getState().projects).toEqual(projects);
  });

  it("setHasKey updates hasKey flag", () => {
    useDashboardStore.getState().setHasKey(true);
    expect(useDashboardStore.getState().hasKey).toBe(true);
  });

  it("markDataChanged increments the invalidation revision", () => {
    const before = useDashboardStore.getState().dataRevision;
    useDashboardStore.getState().markDataChanged();
    expect(useDashboardStore.getState().dataRevision).toBe(before + 1);
  });

  it("pushLog appends log entries", () => {
    useDashboardStore.getState().pushLog("line 1");
    useDashboardStore.getState().pushLog("line 2");
    expect(useDashboardStore.getState().logs).toEqual(["line 1", "line 2"]);
  });

  it("pushLog caps at 500 entries", () => {
    const _store = useDashboardStore.getState();
    for (let i = 0; i < 502; i++) {
      useDashboardStore.getState().pushLog(`log ${i}`);
    }
    const logs = useDashboardStore.getState().logs;
    expect(logs.length).toBe(500);
    expect(logs[0]).toBe("log 2"); // oldest 2 dropped
  });

  it("clearLogs removes all log entries", () => {
    useDashboardStore.getState().pushLog("line 1");
    useDashboardStore.getState().clearLogs();
    expect(useDashboardStore.getState().logs).toEqual([]);
  });
});
