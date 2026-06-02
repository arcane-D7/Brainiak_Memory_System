import { memo, useEffect, useRef, useState } from "react";

export const TerminalPanel = memo(function TerminalPanel() {
	const [expanded, setExpanded] = useState(false);
	const [logs, setLogs] = useState<string[]>([]);
	const logRef = useRef<HTMLDivElement>(null);

	// Expose global push function
	useEffect(() => {
		(window as unknown as Record<string, unknown>).__termPush = (
			line: string,
		) => {
			setLogs((prev) => [...prev.slice(-499), line]);
		};
		return () => {
			delete (window as unknown as Record<string, unknown>).__termPush;
		};
	}, []);

	useEffect(() => {
		if (expanded && logRef.current) {
			logRef.current.scrollTop = logRef.current.scrollHeight;
		}
	}, [expanded]);

	const pill = (
		<button
			type="button"
			onClick={() => setExpanded((e) => !e)}
			style={{
				position: "fixed",
				bottom: 20,
				right: 24,
				zIndex: 9999,
				display: "flex",
				alignItems: "center",
				gap: 8,
				background: "oklch(13% 0.015 220 / 0.96)",
				border: "1px solid var(--border)",
				borderRadius: 999,
				padding: "6px 14px",
				cursor: "pointer",
				userSelect: "none",
				boxShadow: "0 4px 18px oklch(0% 0 0 / 0.5)",
				backdropFilter: "blur(12px)",
				transition: "transform 0.12s, box-shadow 0.12s",
				fontFamily: "inherit",
				fontSize: "inherit",
				color: "inherit",
				textAlign: "left",
			}}
			onMouseEnter={(e) => {
				(e.currentTarget as HTMLElement).style.transform = "scale(1.04)";
			}}
			onMouseLeave={(e) => {
				(e.currentTarget as HTMLElement).style.transform = "scale(1)";
			}}
		>
			<span style={{ fontSize: "0.82rem" }}>⌨</span>
			<span
				style={{ fontSize: "0.75rem", color: "var(--t2)", fontWeight: 600 }}
			>
				Terminal
			</span>
			{logs.length > 0 && (
				<span
					style={{
						background: "var(--accent)",
						color: "oklch(10% 0.01 210)",
						borderRadius: 999,
						fontSize: "0.62rem",
						fontWeight: 700,
						padding: "1px 6px",
						minWidth: 18,
						textAlign: "center",
					}}
				>
					{logs.length}
				</span>
			)}
			<span style={{ fontSize: "0.72rem", color: "var(--t3)" }}>
				{expanded ? "▼" : "▲"}
			</span>
		</button>
	);

	const panel = expanded && (
		<div
			style={{
				position: "fixed",
				bottom: 60,
				right: 24,
				zIndex: 9998,
				width: 580,
				height: 360,
				background: "oklch(9% 0.012 215)",
				border: "1px solid oklch(28% 0.04 220)",
				borderRadius: 10,
				boxShadow: "0 12px 50px oklch(0% 0 0 / 0.7)",
				display: "flex",
				flexDirection: "column",
				overflow: "hidden",
				backdropFilter: "blur(14px)",
				animation: "fadeSlideUp 0.15s ease",
			}}
		>
			<div
				style={{
					display: "flex",
					alignItems: "center",
					justifyContent: "space-between",
					padding: "8px 14px",
					borderBottom: "1px solid var(--border)",
					background: "oklch(11% 0.012 215)",
				}}
			>
				<span
					style={{
						fontSize: "0.76rem",
						fontWeight: 700,
						letterSpacing: "0.1em",
						color: "var(--t2)",
					}}
				>
					OPERATIONS LOG
				</span>
				<div style={{ display: "flex", gap: 8 }}>
					<button
						type="button"
						className="btn-ghost"
						onClick={() => setLogs([])}
						style={{ padding: "3px 8px", fontSize: "0.72rem" }}
					>
						Clear
					</button>
					<button
						type="button"
						className="btn-ghost"
						onClick={() => setExpanded(false)}
						style={{ padding: "3px 8px", fontSize: "0.72rem" }}
					>
						✕
					</button>
				</div>
			</div>
			<div
				ref={logRef}
				style={{
					flex: 1,
					overflowY: "auto",
					padding: "10px 14px",
					fontFamily: "'JetBrains Mono', monospace",
					fontSize: "0.76rem",
					lineHeight: 1.8,
					color: "var(--t2)",
					display: "flex",
					flexDirection: "column",
					gap: 0,
				}}
			>
				{logs.length === 0 ? (
					<span style={{ color: "var(--t3)" }}>
						No output yet. Run Rebuild Index, Build Graph, or Doctor.
					</span>
				) : (
					logs.map((l, i) => (
						<span
							// biome-ignore lint/suspicious/noArrayIndexKey: logs are append-only
							key={i}
							style={{
								color:
									l.startsWith("✗") || l.startsWith("Error")
										? "var(--danger)"
										: l.startsWith("✓")
											? "var(--accent)"
											: "var(--t2)",
							}}
						>
							{l}
						</span>
					))
				)}
			</div>
		</div>
	);

	return (
		<>
			{panel}
			{pill}
		</>
	);
});
