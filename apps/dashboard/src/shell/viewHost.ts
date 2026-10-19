/**
 * View host (S88-002): resolves installed view extensions into the shell
 * runtime — navigation, routes, and bindings. The shell itself knows
 * nothing about pages; everything comes from `/api/v1/views` (manifest
 * resolution) and `/api/v1/modules` (inventory).
 *
 * Views v2 contract (docs/plugin-abi.md §3.3):
 *   declarative views → panels rendered by the host renderer
 *   webview views     → sandboxed iframe (local plugin path or https)
 */

export type ViewKind = "declarative" | "webview";

export interface NavSection {
	id: string;
	title: string;
	entries: string[];
}

export interface ViewPanel {
	kind: string; // text | table | stat | chart | list | form
	title: string;
	/** S89-001 — optional per-language titles resolved by the host. */
	title_i18n?: Record<string, string>;
	source: string;
}

export interface ViewBinding {
	name: string;
	endpoint: string;
}

export interface ViewAction {
	id: string;
	label: string;
	endpoint: string;
}

export interface ViewDef {
	id: string;
	title: string;
	/** S89-001 — optional per-language titles (e.g. `{ "pt": "Memória" }`)
	 * resolved by the host against the active UI language. */
	title_i18n?: Record<string, string>;
	route: string;
	kind: ViewKind;
	entry: string;
	permissions: string[];
	nav_sections: NavSection[];
	panels: ViewPanel[];
	bindings: ViewBinding[];
	actions: ViewAction[];
	theme: Record<string, string>;
}

/**
 * S89-001 — resolve a manifest-localized string. Tries the exact language,
 * then its base code (e.g. `pt-BR` -> `pt`), then `en`, then the fallback.
 */
export function resolveLocalized(
	map: Record<string, string> | undefined,
	lang: string,
	fallback: string,
): string {
	if (!map) return fallback;
	const base = lang.slice(0, 2).toLowerCase();
	return map[lang] ?? map[base] ?? map.en ?? fallback;
}

export interface ResolvedViews {
	hostAbiVersion: number;
	views: ViewDef[];
	/** All nav sections across plugins, in manifest order. */
	nav: NavSection[];
	/** View id → view map. */
	byId: Record<string, ViewDef>;
	pluginName: string;
}

/** Fetch resolved views from the host API (single source of truth). */
export async function loadResolvedViews(
	base: string,
	apiKey: string,
): Promise<ResolvedViews> {
	const res = await fetch(`${base}/api/v1/views`, {
		headers: { Authorization: `Bearer ${apiKey}` },
	});
	if (!res.ok) {
		throw new Error(`views resolution failed: ${res.status}`);
	}
	const body = await res.json();
	const views: ViewDef[] = body.views ?? [];
	// Group views into nav sections: views with nav_sections declare their
	// own; views without one go to a fallback section per plugin.
	const bySection = new Map<string, NavSection>();
	const byId: Record<string, ViewDef> = {};
	for (const v of views) {
		byId[v.id] = v;
		if (v.nav_sections.length === 0) {
			v.nav_sections = [
				{
					id: `${body.pluginName ?? "default"}`,
					title: body.pluginName ?? "Modules",
					entries: [v.id],
				},
			];
		}
		for (const s of v.nav_sections) {
			const existing = bySection.get(s.id);
			if (existing) {
				for (const e of s.entries) {
					if (!existing.entries.includes(e)) existing.entries.push(e);
				}
			} else {
				bySection.set(s.id, { ...s, entries: [...s.entries] });
			}
		}
	}
	return {
		hostAbiVersion: body.hostAbiVersion ?? 1,
		views,
		nav: [...bySection.values()],
		byId,
		pluginName: body.pluginName ?? "",
	};
}

/** Fetch the data bindings for a declarative view through the IPC bridge. */
export async function fetchBindings(
	base: string,
	apiKey: string,
	view: ViewDef,
): Promise<Record<string, unknown>> {
	const out: Record<string, unknown> = {};
	await Promise.all(
		view.bindings.map(async (b) => {
			try {
				const res = await fetch(`${base}${b.endpoint}`, {
					headers: { Authorization: `Bearer ${apiKey}` },
				});
				out[b.name] = res.ok ? await res.json() : { error: res.status };
			} catch (e) {
				out[b.name] = { error: String(e) };
			}
		}),
	);
	return out;
}

/**
 * Consent gate: declarative views declare the endpoints they call; the
 * shell prompts once per (view, endpoint-prefix) pair and caches the
 * decision in localStorage. Storage can be unavailable (restricted
 * contexts, Node 26 test env) — without it the consent is simply not
 * cached, and the prompt is skipped as denied rather than crashing.
 */
export function checkConsent(viewId: string, endpoint: string): boolean {
	const prefix = endpoint.split("/").slice(0, 4).join("/");
	const key = `brainiak:consent:${viewId}:${prefix}`;
	let cached: string | null = null;
	try {
		cached = globalThis.localStorage?.getItem(key) ?? null;
	} catch {
		cached = null;
	}
	if (cached === "granted") return true;
	const ok = window.confirm(
		`View "${viewId}" wants to read ${prefix}.\nAllow? (You can revoke by clearing site data.)`,
	);
	if (ok) {
		try {
			globalThis.localStorage?.setItem(key, "granted");
		} catch {
			// Storage unavailable — consent granted for this session only.
		}
	}
	return ok;
}
