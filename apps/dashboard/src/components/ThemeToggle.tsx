import React, { useEffect, useState } from "react";

type Theme = "dark" | "light" | "system";

export const ThemeToggle: React.FC = () => {
	const [theme, setThemeState] = useState<Theme>(() => {
		return (localStorage.getItem("brainiak-theme") as Theme) || "dark";
	});

	useEffect(() => {
		const root = document.documentElement;
		if (theme === "dark") {
			root.classList.remove("light");
			root.classList.add("dark");
		} else if (theme === "light") {
			root.classList.remove("dark");
			root.classList.add("light");
		} else {
			// system
			const prefersDark = window.matchMedia(
				"(prefers-color-scheme: dark)",
			).matches;
			root.classList.toggle("dark", prefersDark);
			root.classList.toggle("light", !prefersDark);
		}
		localStorage.setItem("brainiak-theme", theme);
	}, [theme]);

	const cycle = () => {
		setThemeState((prev) => {
			if (prev === "dark") return "light";
			if (prev === "light") return "system";
			return "dark";
		});
	};

	const icons: Record<Theme, string> = {
		dark: "🌙",
		light: "☀️",
		system: "🖥️",
	};

	return (
		<button
			type="button"
			onClick={cycle}
			title={`Theme: ${theme}`}
			aria-label={`Switch theme (currently ${theme})`}
			style={{
				background: "none",
				border: "none",
				cursor: "pointer",
				fontSize: "1rem",
				padding: "4px 8px",
				borderRadius: 4,
				color: "var(--t2)",
				transition: "color 0.15s",
			}}
		>
			{icons[theme]}
		</button>
	);
};