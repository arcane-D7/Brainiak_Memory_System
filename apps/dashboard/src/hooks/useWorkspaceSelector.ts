import { useEffect, useState } from "react";
import { api } from "../api";
import { usePersistedState } from "./usePersistedState";
import { normalizeWorkspaces } from "./useWorkspaceSync";
import type { Workspace } from "../types";

export function useWorkspaceSelector(storageKey: string) {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [wsId, setWsId] = usePersistedState(storageKey, "");

  useEffect(() => {
    api.workspaces
      .list()
      .then((ws) => {
        const validWorkspaces = normalizeWorkspaces(ws);
        setWorkspaces(validWorkspaces);
        setWsId((cur) =>
          cur && validWorkspaces.some((w) => w.id === cur) ? cur : (validWorkspaces[0]?.id ?? ""),
        );
      })
      .catch(() => {});
  }, [setWsId]);

  return { workspaces, wsId, setWsId };
}
