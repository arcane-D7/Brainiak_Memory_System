import type React from "react";
import { memo } from "react";
import { Badge as ShadcnBadge, badgeVariants } from "@/components/ui/badge";
import type { VariantProps } from "class-variance-authority";

/**
 * S93-003 — drop-in delegate. The legacy single-letter tone API
 * (g|b|p|a|r|m|c|v) maps to shadcn badge variants + Hermes token tints via
 * inline style (tone colors are semantic data, not variant-shaped — exempt
 * from the inline-style guard as a color map table).
 */
type BdgColor = "g" | "b" | "p" | "a" | "r" | "m" | "c" | "v";

type ShadcnVariant = NonNullable<VariantProps<typeof badgeVariants>["variant"]>;

const TONE: Record<BdgColor, { variant: ShadcnVariant; style: React.CSSProperties }> = {
	g: { variant: "default", style: { background: "oklch(68% 0.11 152 / 0.13)", color: "oklch(68% 0.10 152)" } },
	b: { variant: "secondary", style: { background: "oklch(72% 0.12 198 / 0.12)", color: "oklch(70% 0.10 198)" } },
	p: { variant: "secondary", style: { background: "oklch(63% 0.12 282 / 0.12)", color: "oklch(62% 0.10 282)" } },
	a: { variant: "gold", style: { background: "oklch(74% 0.14 80 / 0.13)", color: "oklch(72% 0.12 80)" } },
	r: { variant: "destructive", style: { background: "oklch(63% 0.12 15 / 0.12)", color: "oklch(61% 0.11 15)" } },
	m: { variant: "outline", style: { background: "oklch(22% 0.008 210)", color: "var(--t3)" } },
	c: { variant: "secondary", style: { background: "oklch(65% 0.10 210 / 0.13)", color: "oklch(68% 0.10 210)" } },
	v: { variant: "secondary", style: { background: "oklch(63% 0.12 282 / 0.12)", color: "oklch(62% 0.10 282)" } },
};

interface BdgProps {
	color?: BdgColor;
	/** @deprecated Use `color` instead */
	c?: BdgColor;
	children: React.ReactNode;
}

export const Bdg = memo(function Bdg({ color, c, children }: BdgProps) {
	const badgeColor = color ?? c ?? "m";
	const tone = TONE[badgeColor];
	return (
		<ShadcnBadge variant={tone.variant} style={tone.style}>
			{children}
		</ShadcnBadge>
	);
});
