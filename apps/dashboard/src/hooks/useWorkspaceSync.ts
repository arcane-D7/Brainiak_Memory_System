import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { useDashboardStore } from "../stores/useDashboardStore";
import type { Project, Workspace } from "../types";

export function normalizeWorkspaces(workspaces: Workspace[]): Workspace[] {
  return workspaces.filter((workspace) => workspace.id.trim().length > 0);
}

export function useWorkspaceSync() {
  const [error, setError] = useState("");
  const {
    workspaces,
    setWorkspaces,
    currentWorkspace,
    setCurrentWorkspace,
    projects,
    setProjects,
    dataRevision,
  } = useDashboardStore();

  const refreshWorkspaces = useCallback(() => {
    api.workspaces
      .list()
      .then((ws: Workspace[]) => {
        const validWorkspaces = normalizeWorkspaces(ws);
        setError("");
        setWorkspaces(validWorkspaces);
        if (!currentWorkspace || !validWorkspaces.some((w) => w.id === currentWorkspace)) {
          if (validWorkspaces.length > 0) setCurrentWorkspace(validWorkspaces[0].id);
        }
      })
      .catch((e: unknown) => {
        setError(e instanceof Error ? e.message : String(e));
      });
  }, [currentWorkspace, setWorkspaces, setCurrentWorkspace]);

  useEffect(() => {
    refreshWorkspaces();
  }, [refreshWorkspaces, dataRevision]);

  useEffect(() => {
    if (!currentWorkspace) {
      setProjects([]);
      return;
    }
    api.projects
      .list(currentWorkspace)
      .then((r: { projects?: Project[] }) => setProjects(r.projects ?? []))
      .catch(() => setProjects([]));
  }, [currentWorkspace, setProjects]);

  return { workspaces, currentWorkspace, projects, refreshWorkspaces, error };
}
