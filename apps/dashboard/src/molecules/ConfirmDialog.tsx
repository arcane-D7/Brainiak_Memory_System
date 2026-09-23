import React, { useEffect, useRef } from "react";
import {
	Dialog,
	DialogContent,
	DialogHeader,
	DialogTitle,
	DialogDescription,
	DialogFooter,
} from "@/components/ui/dialog";
import { Button } from "../atoms/Button";

/**
 * S93-008 — replaced by shadcn Dialog (Radix). Gains aria-modal, initial
 * focus, focus trap, focus restore and Escape handling from Radix. Props
 * API unchanged; the 10 consumer pages are untouched.
 */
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

	useEffect(() => {
		confirmRef.current?.focus();
	}, []);

	return (
		<Dialog open onOpenChange={(open) => !open && onCancel()}>
			<DialogContent
				ref={dialogRef as React.Ref<HTMLDivElement>}
				className="max-w-[420px]"
				aria-label={title}
			>
				<DialogHeader>
					<DialogTitle>{title}</DialogTitle>
					<DialogDescription className="text-[0.85rem] leading-relaxed">
						{message}
					</DialogDescription>
				</DialogHeader>
				<DialogFooter className="gap-2">
					<Button variant="ghost" onClick={onCancel}>
						{cancelLabel}
					</Button>
					<Button
						ref={confirmRef as React.Ref<HTMLButtonElement>}
						variant={variant === "danger" ? "danger" : "primary"}
						onClick={onConfirm}
					>
						{confirmLabel}
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
