import { useEffect, useState } from "react";
import { api } from "../api";
import { usePersistedState } from "./usePersistedState";
import type { Workspace } from "../types";

export function useWorkspaceSelector(storageKey: string) {
	const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
	const [wsId, setWsId] = usePersistedState(storageKey, "");

	useEffect(() => {
		api.workspaces
			.list()
			.then((ws) => {
				setWorkspaces(ws);
				setWsId((cur) =>
					cur && ws.some((w) => w.id === cur) ? cur : (ws[0]?.id ?? ""),
				);
			})
			.catch(() => {});
	}, [setWsId]);

	return { workspaces, wsId, setWsId };
}