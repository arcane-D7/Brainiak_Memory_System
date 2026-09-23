import { Button } from "./Button";

/**
 * S93-005 — rebuilt on shadcn Button delegates (via ./Button). Props API
 * unchanged; the 4 consumer pages (Audit, Conversations, EventMemory,
 * Knowledge) keep working untouched.
 */
interface PaginationProps {
	page: number;
	totalPages: number;
	onPageChange: (page: number) => void;
}

export function Pagination({ page, totalPages, onPageChange }: PaginationProps) {
	if (totalPages <= 1) return null;
	return (
		<div className="mt-4 flex items-center justify-center gap-2">
			<Button
				size="sm"
				disabled={page === 1}
				onClick={() => onPageChange(page - 1)}
				aria-label="Previous page"
			>
				← Prev
			</Button>
			<span className="px-3 py-1.5 text-[0.85rem] text-[var(--t3)]">
				Page {page} of {totalPages}
			</span>
			<Button
				size="sm"
				disabled={page === totalPages}
				onClick={() => onPageChange(page + 1)}
				aria-label="Next page"
			>
				Next →
			</Button>
		</div>
	);
}