import { useEffect, type RefObject } from "react";

export function useFocusTrap(ref: RefObject<HTMLElement | null>, open: boolean) {
	useEffect(() => {
		if (!open || !ref.current) return;
		const el = ref.current;
		const focusable = el.querySelectorAll<HTMLElement>(
			'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])',
		);
		if (focusable.length === 0) return;
		const first = focusable[0];
		const last = focusable[focusable.length - 1];
		first.focus();

		const handler = (e: KeyboardEvent) => {
			if (e.key !== "Tab") return;
			if (e.shiftKey && document.activeElement === first) {
				e.preventDefault();
				last.focus();
			} else if (!e.shiftKey && document.activeElement === last) {
				e.preventDefault();
				first.focus();
			}
		};
		el.addEventListener("keydown", handler);
		return () => el.removeEventListener("keydown", handler);
	}, [ref, open]);
}