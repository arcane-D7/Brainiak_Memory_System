import type React from "react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

type Theme = "dark" | "light";

export const ThemeToggle: React.FC = () => {
	const { t } = useTranslation();
	const [theme, setThemeState] = useState<Theme>(() => {
		// Storage can be unavailable (restricted contexts and the Node 26 jsdom
		// test environment) — fall back to the OS preference / default instead
		// of panicking during render.
		let stored: string | null = null;
		try {
			stored = globalThis.localStorage?.getItem("brainiak-theme") ?? null;
		} catch {
			stored = null;
		}
		if (stored === "light" || stored === "dark") return stored;
		// Audit F10: honor the OS preference on first visit instead of
		// defaulting everyone to dark.
		return window.matchMedia?.("(prefers-color-scheme: light)").matches
			? "light"
			: "dark";
	});

	useEffect(() => {
		const root = document.documentElement;
		// design system: dark is the default token set; `.light` overrides it.
		root.classList.toggle("light", theme === "light");
		try {
			globalThis.localStorage?.setItem("brainiak-theme", theme);
		} catch {
			// Storage unavailable — theme persists for this session only.
		}
	}, [theme]);

	const icons: Record<Theme, string> = {
		dark: "🌙",
		light: "☀️",
	};

	return (
		<button
			type="button"
			onClick={() => setThemeState((p) => (p === "dark" ? "light" : "dark"))}
			title={`${t("theme.label")}: ${t(`theme.${theme}`)}`}
			aria-label={t("theme.switch", { theme: t(`theme.${theme}`) })}
			className="inline-flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-md border border-border bg-muted text-[0.95rem] leading-none text-[var(--t2)] transition-[border-color,color] duration-150"
		>
			{icons[theme]}
		</button>
	);
};
