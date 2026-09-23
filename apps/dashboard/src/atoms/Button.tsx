import type React from "react";
import { memo } from "react";
import { Button as ShadcnButton } from "@/components/ui/button";

/**
 * S93-002 — drop-in delegate. Public API is unchanged from the legacy atom
 * (variant: primary|ghost|danger, size: sm|md); the rendered element is the
 * shadcn Button with cva variants. Page imports stay on this file so the
 * S94 page waves never churn imports.
 *
 * Variant map (legacy -> shadcn):
 *   primary -> default, ghost -> ghost, danger -> destructive
 */
type LegacyVariant = "primary" | "ghost" | "danger";
type LegacySize = "sm" | "md";

interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
	variant?: LegacyVariant;
	size?: LegacySize;
	children: React.ReactNode;
	ref?: React.Ref<HTMLButtonElement>;
}

const VARIANT_MAP: Record<
	LegacyVariant,
	"default" | "ghost" | "destructive"
> = {
	primary: "default",
	ghost: "ghost",
	danger: "destructive",
};

export const Button = memo(function Button({
	variant = "primary",
	size = "md",
	children,
	ref,
	...props
}: ButtonProps) {
	const shadcnSize = size === "sm" ? ("sm" as const) : ("default" as const);
	return (
		<ShadcnButton ref={ref} variant={VARIANT_MAP[variant]} size={shadcnSize} {...props}>
			{children}
		</ShadcnButton>
	);
});
