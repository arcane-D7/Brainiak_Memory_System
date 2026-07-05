import React, { useEffect, useRef } from "react";
import { useFocusTrap } from "../hooks/useFocusTrap";

interface ConfirmDialogProps {
	title: string;
	message: string;
	confirmLabel?: string;
	cancelLabel?: string;
	variant?: "danger" | "warning";
	onConfirm: () => void;
	onCancel: () => void;
}

export function ConfirmDialog({
	title,
	message,
	confirmLabel = "Confirm",
	cancelLabel = "Cancel",
	variant = "danger",
	onConfirm,
	onCancel,
}: ConfirmDialogProps) {
	const confirmRef = useRef<HTMLButtonElement>(null);
	const dialogRef = useRef<HTMLDivElement>(null);

	useFocusTrap(dialogRef, true);

	useEffect(() => {
		confirmRef.current?.focus();
		const handleKey = (e: KeyboardEvent) => {
			if (e.key === "Escape") onCancel();
		};
		window.addEventListener("keydown", handleKey);
		return () => window.removeEventListener("keydown", handleKey);
	}, [onCancel]);

	return (
		<div
			ref={dialogRef}
			style={{
				position: "fixed",
				inset: 0,
				zIndex: 1000,
				display: "flex",
				alignItems: "center",
				justifyContent: "center",
				background: "rgba(0,0,0,0.5)",
			}}
			onClick={(e) => {
				if (e.target === e.currentTarget) onCancel();
			}}
			role="dialog"
			aria-modal="true"
			aria-label={title}
		>
			<div className="card" style={{ maxWidth: 420, width: "90%", padding: "1.5rem" }}>
				<h3 style={{ margin: "0 0 0.5rem" }}>{title}</h3>
				<p
					style={{
						margin: "0 0 1rem",
						fontSize: "0.85rem",
						color: "var(--t2)",
						lineHeight: 1.5,
					}}
				>
					{message}
				</p>
				<div style={{ display: "flex", gap: "0.5rem", justifyContent: "flex-end" }}>
					<button className="btn btn-ghost" onClick={onCancel}>
						{cancelLabel}
					</button>
					<button
						ref={confirmRef}
						className={`btn ${variant === "danger" ? "btn-danger" : ""}`}
						onClick={onConfirm}
					>
						{confirmLabel}
					</button>
				</div>
			</div>
		</div>
	);
}
