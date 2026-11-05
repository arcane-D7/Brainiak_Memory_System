import { memo, useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";
import { NAV_SECTIONS, type NavPage, navLabelKey } from "../constants/navigation";
import { useDashboardStore } from "../stores/useDashboardStore";
import { Icons } from "../atoms/Icon";
import { api } from "../api";
import {
	CommandDialog,
	CommandEmpty,
	CommandGroup,
	CommandInput,
	CommandItem,
	CommandList,
	CommandSeparator,
} from "@/components/ui/command";

/**
 * S95-002 — unified command palette on shadcn Command (cmdk).
 *
 * Replaces the hand-rolled fuzzy matcher + highlight index with cmdk's
 * scoring and keyboard navigation. Keeps: Ctrl+K toggle, recents ordering,
 * page navigation, and the built-in actions (theme, settings, workspaces).
 */

const RECENTS_KEY = "brainiak:palette-recents";

function navPath(label: NavPage): string {
	const map: Record<NavPage, string> = {
		Chat: "/",
		Overview: "/overview",
		Workspaces: "/workspaces",
		"Model Providers": "/providers",
		"Model Management": "/models",
		Subagents: "/subagents",
		"Context Pack": "/context-pack",
		"Memory Browser": "/memory",
		"Code Galaxy": "/galaxy",
		Orbit: "/orbit",
		Projects: "/projects",
		Conversations: "/conversations",
		Skills: "/skills",
		Marketplace: "/marketplace",
		"Event Memory": "/event-memory",
		Knowledge: "/knowledge",
		"Tech Stack": "/tech-stack",
		"Approval Queue": "/approval-queue",
		Backup: "/backup",
		Audit: "/audit",
		Security: "/security",
		Policy: "/policy",
		"Gateway Metrics": "/gateway-metrics",
		Settings: "/settings",
	};
	return map[label];
}

function getRecents(): string[] {
	try {
		const raw = localStorage.getItem(RECENTS_KEY);
		return raw ? (JSON.parse(raw) as string[]).slice(0, 6) : [];
	} catch {
		return [];
	}
}

function pushRecent(label: string) {
	try {
		const next = [label, ...getRecents().filter((r) => r !== label)].slice(0, 6);
		localStorage.setItem(RECENTS_KEY, JSON.stringify(next));
	} catch {
		/* storage unavailable — recents are a nicety */
	}
}

export const CommandPalette = memo(function CommandPalette() {
	const { t } = useTranslation();
	const navigate = useNavigate();
	const setPage = useDashboardStore((s) => s.setPage);
	const currentWorkspace = useDashboardStore((s) => s.currentWorkspace);
	const [open, setOpen] = useState(false);
	const [query, setQuery] = useState("");
	const [searchResults, setSearchResults] = useState<
		Array<{ kind: string; name?: string; path?: string; file?: string }>
	>([]);

	// Ctrl+K / Cmd+K toggle (unchanged behavior).
	useEffect(() => {
		const onKey = (e: KeyboardEvent) => {
			if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
				e.preventDefault();
				setOpen((o) => !o);
			}
		};
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, []);

	// S95-002: absorb GlobalSearch — symbols/files appear as a palette group.
	useEffect(() => {
		if (!open || query.trim().length < 2 || !currentWorkspace) {
			setSearchResults([]);
			return;
		}
		let cancelled = false;
		const t = setTimeout(async () => {
			try {
				const [symbols, files] = await Promise.allSettled([
					api.search.symbol(currentWorkspace, query),
					api.search.files(currentWorkspace, query),
				]);
				if (cancelled) return;
				const sym =
					symbols.status === "fulfilled"
						? (symbols.value.matches ?? []).slice(0, 6).map((s) => ({
								kind: "symbol",
								name: s.name ?? "",
								file: s.file,
							}))
						: [];
				const fil =
					files.status === "fulfilled"
						? (files.value.files ?? []).slice(0, 6).map((p) => ({
								kind: "file",
								name: p.split(/[\\/]/).pop(),
								path: p,
							}))
						: [];
				setSearchResults([...sym, ...fil]);
			} catch {
				if (!cancelled) setSearchResults([]);
			}
		}, 250);
		return () => {
			cancelled = true;
			clearTimeout(t);
		};
	}, [open, query, currentWorkspace]);

	const runPage = useCallback(
		(label: NavPage, path: string) => {
			pushRecent(label);
			setPage(label);
			setOpen(false);
			navigate(path);
		},
		[navigate, setPage],
	);

	const actions = useMemo(
		() => [
			{
				id: "toggle-theme",
				labelKey: "palette.toggleTheme",
				hint: "dark/light",
				run: () => {
					const root = document.documentElement;
					root.classList.toggle("light");
					localStorage.setItem(
						"brainiak-theme",
						root.classList.contains("light") ? "light" : "dark",
					);
				},
			},
			{
				id: "go-settings",
				labelKey: "palette.goSettings",
				hint: "config",
				run: () => navigate("/settings"),
			},
			{
				id: "go-workspaces",
				labelKey: "palette.goWorkspaces",
				hint: "manage",
				run: () => navigate("/workspaces"),
			},
		],
		[navigate],
	);

	// Pages ordered by recents (cmdk re-scores on query, so recents only
	// affect the empty-query ordering).
	const pages = useMemo(() => {
		const recents = getRecents();
		return NAV_SECTIONS.flatMap(({ heading, pages: sectionPages }) =>
			sectionPages.map((label) => ({ label, path: navPath(label), heading })),
		).sort((a, b) => {
			const ar = recents.includes(a.label) ? 1 : 0;
			const br = recents.includes(b.label) ? 1 : 0;
			return br - ar;
		});
	}, []);

	return (
		<CommandDialog open={open} onOpenChange={setOpen} title={t("palette.title")}>
			<CommandInput
				placeholder={t("palette.placeholder")}
				aria-label={t("palette.searchAria")}
				value={query}
				onValueChange={setQuery}
			/>
			<CommandList>
				<CommandEmpty>{t("palette.noResults")}</CommandEmpty>
				{searchResults.length > 0 && (
					<>
						<CommandGroup heading={t("palette.groupSymbols")}>
							{searchResults.map((r, i) => (
								<CommandItem
									// biome-ignore lint/suspicious/noArrayIndexKey: search hits are ephemeral
									key={`${r.kind}-${r.name}-${i}`}
									value={`${r.name ?? ""} ${r.path ?? r.file ?? ""}`}
									onSelect={() => {
										setOpen(false);
										if (r.kind === "file" && r.path) navigate("/galaxy");
									}}
								>
									<span className="flex-1">{r.name}</span>
									<span className="truncate font-mono text-[0.62rem] text-[var(--t3)]">
										{r.path ?? r.file}
									</span>
								</CommandItem>
							))}
						</CommandGroup>
						<CommandSeparator />
					</>
				)}
				<CommandGroup heading={t("palette.groupPages")}>
					{pages.map((p) => {
						const Ic = Icons[p.label];
						const labelKey = navLabelKey(p.label);
						return (
							<CommandItem
								key={p.label}
								value={`${p.label} ${p.path} ${p.heading}`}
								onSelect={() => runPage(p.label, p.path)}
							>
								{Ic && <Ic />}
								<span className="flex-1">{labelKey ? t(labelKey, p.label) : p.label}</span>
								<span className="font-mono text-[0.62rem] text-[var(--t3)]">{p.path}</span>
							</CommandItem>
						);
					})}
				</CommandGroup>
				<CommandSeparator />
				<CommandGroup heading={t("palette.groupActions")}>
					{actions.map((a) => (
						<CommandItem
							key={a.id}
							value={`${t(a.labelKey)} ${a.hint}`}
							onSelect={() => {
								setOpen(false);
								a.run();
							}}
						>
							<span className="flex-1">{t(a.labelKey)}</span>
							<span className="font-mono text-[0.62rem] text-[var(--t3)]">{a.hint}</span>
						</CommandItem>
					))}
				</CommandGroup>
			</CommandList>
		</CommandDialog>
	);
});
