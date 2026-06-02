import type { Dispatch, SetStateAction } from "react";
import { useEffect, useState } from "react";

export function usePersistedState<T>(
	key: string,
	defaultValue: T,
): [T, Dispatch<SetStateAction<T>>] {
	const [state, setState] = useState<T>(() => {
		try {
			const raw = localStorage.getItem(key);
			return raw !== null ? (JSON.parse(raw) as T) : defaultValue;
		} catch {
			return defaultValue;
		}
	});

	useEffect(() => {
		try {
			localStorage.setItem(key, JSON.stringify(state));
		} catch {
			// storage full or private mode
		}
	}, [key, state]);

	return [state, setState];
}
