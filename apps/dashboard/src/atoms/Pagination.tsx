interface PaginationProps {
	page: number;
	totalPages: number;
	onPageChange: (page: number) => void;
}

export function Pagination({ page, totalPages, onPageChange }: PaginationProps) {
	if (totalPages <= 1) return null;
	return (
		<div style={{ display: "flex", gap: 8, justifyContent: "center", marginTop: 16, alignItems: "center" }}>
			<button
				type="button"
				className="btn"
				disabled={page === 1}
				onClick={() => onPageChange(page - 1)}
				aria-label="Previous page"
			>
				← Prev
			</button>
			<span style={{ padding: "6px 12px", color: "var(--t3)", fontSize: "0.85rem" }}>
				Page {page} of {totalPages}
			</span>
			<button
				type="button"
				className="btn"
				disabled={page === totalPages}
				onClick={() => onPageChange(page + 1)}
				aria-label="Next page"
			>
				Next →
			</button>
		</div>
	);
}