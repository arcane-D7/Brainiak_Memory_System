import { useEffect } from "react";
import { useDashboardStore } from "../stores/useDashboardStore";
import { normalizeWorkspaces } from "./useWorkspaceSync";
import type { Workspace } from "../types";

/**
 * Facade over the single global workspace context (audit P4). The storageKey
 * parameter is kept for call-site compatibility but is IGNORED: selection now
 * lives in one place (useDashboardStore.currentWorkspace) instead of per-page
 * localStorage keys. Remove the parameter in a follow-up cleanup pass.
 */
export function useWorkspaceSelector(_storageKey = "") {
  const workspaces = useDashboardStore((s) => s.workspaces) as Workspace[];
  const wsId = useDashboardStore((s) => s.currentWorkspace);
  const setWsId = useDashboardStore((s) => s.setCurrentWorkspace);
  const setWorkspaces = useDashboardStore((s) => s.setWorkspaces);

  // Keep the global list fresh and the selection valid (defensive; the sync
  // hook in AppLayout remains the owner of periodic refresh).
  useEffect(() => {
    if (workspaces.length === 0) {
      import("../api")
        .then(({ api }) => api.workspaces.list())
        .then((ws) => {
          const valid = normalizeWorkspaces(ws as Workspace[]);
          setWorkspaces(valid);
          if (!wsId && valid.length > 0) setWsId(valid[0].id);
        })
        .catch(() => {});
    } else if (wsId && !workspaces.some((w) => w.id === wsId)) {
      setWsId(workspaces[0]?.id ?? "");
    }
  }, [workspaces, wsId, setWorkspaces, setWsId]);

  return { workspaces, wsId, setWsId };
}
