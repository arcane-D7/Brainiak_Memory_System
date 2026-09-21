import { Link } from "react-router-dom";

/** Real 404 — replaces the wildcard that silently rendered Overview (audit
 * §16.4). Offers suggestions instead of a dead end. */
export default function NotFoundPage() {
	return (
		<div
			style={{
				display: "flex",
				flexDirection: "column",
				alignItems: "center",
				justifyContent: "center",
				minHeight: "50vh",
				gap: 12,
				textAlign: "center",
			}}
		>
			<h1 style={{ fontSize: 48, margin: 0, opacity: 0.5 }}>404</h1>
			<p style={{ color: "var(--fg-muted)", margin: 0, fontSize: 14 }}>
				This page does not exist. It may have moved during the UI consolidation.
			</p>
			<div style={{ display: "flex", gap: 10, marginTop: 8 }}>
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
					to="/overview"
					style={{
						background: "var(--surface)",
						color: "inherit",
						border: "1px solid var(--border)",
						borderRadius: 8,
						padding: "8px 16px",
						textDecoration: "none",
						fontSize: 13,
					}}
				>
					System Status
				</Link>
			</div>
		</div>
	);
}
