import type React from "react";
import { memo } from "react";

interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
	variant?: "primary" | "ghost" | "danger";
	size?: "sm" | "md";
	children: React.ReactNode;
}

export const Button = memo(function Button({
	variant = "primary",
	size = "md",
	children,
	...props
}: ButtonProps) {
	const cls = size === "sm" ? "btn-sm" : "";
	const className = `${cls} ${
		variant === "primary"
			? "btn"
			: variant === "ghost"
				? "btn-ghost"
				: "btn-danger"
	} ${props.className || ""}`.trim();

	return (
		<button {...props} className={className}>
			{children}
		</button>
	);
});
