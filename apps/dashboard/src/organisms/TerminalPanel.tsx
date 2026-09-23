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
			<span className="text-[0.82rem]">⌨</span>
			<span className="text-xs text-muted-foreground font-semibold">
				Terminal
			</span>
			{logs.length > 0 && (
				<span className="bg-primary text-[oklch(10% 0.01 210)] rounded-[999px] text-[0.039rem] font-bold px-[6px] py-[1px] min-w-[18px] text-center">
					{logs.length}
				</span>
			)}
			<span className="text-[0.045rem] text-[var(--t3)]">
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
			<div className="flex items-center justify-between px-3.5 py-2 border-b bg-[oklch(11% 0.012 215)]">
				<span className="text-[0.048rem] font-bold tracking-[0.1em] text-muted-foreground">
					OPERATIONS LOG
				</span>
				<div className="flex gap-2">
					<button
type="button"
className="btn-ghost px-[8px] py-[3px] text-[0.045rem]"
onClick={() => setLogs([])}  >
						Clear
					</button>
					<button
type="button"
className="btn-ghost px-[8px] py-[3px] text-[0.045rem]"
onClick={() => setExpanded(false)}  >
						✕
					</button>
				</div>
			</div>
			<div
ref={logRef} className="flex-1 overflow-y-auto px-3.5 py-2.5 font-mono text-[0.048rem] leading-loose text-muted-foreground flex flex-col gap-0">
				{logs.length === 0 ? (
					<span className="text-[var(--t3)]">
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
