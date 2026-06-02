import type React from "react";
import { memo } from "react";

type BdgColor = "g" | "b" | "p" | "a" | "r" | "m" | "c" | "v";

const BDG: Record<BdgColor, React.CSSProperties> = {
	g: { background: "oklch(68% 0.11 152 / 0.13)", color: "oklch(68% 0.10 152)" },
	b: { background: "oklch(72% 0.12 198 / 0.12)", color: "oklch(70% 0.10 198)" },
	p: { background: "oklch(63% 0.12 282 / 0.12)", color: "oklch(62% 0.10 282)" },
	a: { background: "oklch(74% 0.14 80  / 0.13)", color: "oklch(72% 0.12  80)" },
	r: { background: "oklch(63% 0.12 15  / 0.12)", color: "oklch(61% 0.11  15)" },
	m: { background: "oklch(22% 0.008 210)", color: "var(--t3)" },
	c: { background: "oklch(65% 0.10 210 / 0.13)", color: "oklch(68% 0.10 210)" },
	v: { background: "oklch(63% 0.12 282 / 0.12)", color: "oklch(62% 0.10 282)" },
};

interface BdgProps {
	color?: BdgColor;
	/** @deprecated Use `color` instead */
	c?: BdgColor;
	children: React.ReactNode;
}

export const Bdg = memo(function Bdg({ color, c, children }: BdgProps) {
	const badgeColor = color ?? c ?? "m";
	return (
		<span className="bdg" style={BDG[badgeColor]}>
			{children}
		</span>
	);
});
