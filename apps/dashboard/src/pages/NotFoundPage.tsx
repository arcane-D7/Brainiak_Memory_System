import { Link } from "react-router-dom";

/** Real 404 — replaces the wildcard that silently rendered Overview (audit
 * §16.4). Offers suggestions instead of a dead end. */
export default function NotFoundPage() {
	return (
		<div className="flex flex-col items-center justify-center min-h-[50vh] gap-3 text-center">
			<h1 style={{ fontSize: 48, margin: 0, opacity: 0.5 }}>404</h1>
			<p className="text-muted-foreground m-0 text-[0.875rem]">
				This page does not exist. It may have moved during the UI consolidation.
			</p>
			<div className="flex gap-2.5 mt-2">
				<Link
					to="/"
					style={{
						background: "var(--accent, #2f6f3f)",
						color: "#fff",
						borderRadius: 8,
						padding: "8px 16px",
						textDecoration: "none",
						fontSize: 13,
					}}
				>
					Go to Chat
				</Link>
				<Link
to="/overview" className="bg-card text-inherit border rounded-lg px-4 py-2 no-underline text-[0.813rem]">
					System Status
				</Link>
			</div>
		</div>
	);
}
