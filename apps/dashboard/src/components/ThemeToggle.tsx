import React, { useEffect, useState } from "react";

type Theme = "dark" | "light";

export const ThemeToggle: React.FC = () => {
  const [theme, setThemeState] = useState<Theme>(() => {
    const stored = localStorage.getItem("brainiak-theme");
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
    localStorage.setItem("brainiak-theme", theme);
  }, [theme]);

  const icons: Record<Theme, string> = {
    dark: "🌙",
    light: "☀️",
  };

  return (
    <button
      type="button"
      onClick={() => setThemeState((p) => (p === "dark" ? "light" : "dark"))}
      title={`Theme: ${theme}`}
      aria-label={`Switch theme (currently ${theme})`}
      style={{
        display: "inline-flex",
        alignItems: "center",
        justifyContent: "center",
        width: 32,
        height: 32,
        flexShrink: 0,
        background: "var(--surface-hi)",
        border: "1px solid var(--border)",
        borderRadius: 6,
        cursor: "pointer",
        fontSize: "0.95rem",
        lineHeight: 1,
        color: "var(--t2)",
        transition: "border-color .15s, color .15s",
      }}
    >
      {icons[theme]}
    </button>
  );
};
