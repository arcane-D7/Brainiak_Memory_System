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
			className="fixed right-6 bottom-5 z-[9999] flex cursor-pointer items-center gap-2 rounded-full border border-border bg-[oklch(13%_0.015_220_/_0.96)] px-3.5 py-1.5 text-inherit shadow-[0_4px_18px_oklch(0%_0_0_/_0.5)] backdrop-blur-[12px] transition-transform duration-150 select-none hover:scale-[1.04]"
		>
			<span className="text-[0.82rem]">⌨</span>
			<span className="text-xs text-muted-foreground font-semibold">
				Terminal
			</span>
			{logs.length > 0 && (
				<span className="bg-primary text-[oklch(10% 0.01 210)] rounded-[999px] text-[0.62rem] font-bold px-[6px] py-[1px] min-w-[18px] text-center">
					{logs.length}
				</span>
			)}
			<span className="text-[0.72rem] text-[var(--t3)]">
				{expanded ? "▼" : "▲"}
			</span>
		</button>
	);

	const panel = expanded && (
		<div className="fixed right-6 bottom-[60px] z-[9998] flex h-90 w-[580px] flex-col overflow-hidden rounded-[10px] border border-[oklch(28%_0.04_220)] bg-[oklch(9%_0.012_215)] shadow-[0_12px_50px_oklch(0%_0_0_/_0.7)] backdrop-blur-[14px] [animation:fadeSlideUp_0.15s_ease]">
			<div className="flex items-center justify-between px-3.5 py-2 border-b bg-[oklch(11% 0.012 215)]">
				<span className="text-[0.76rem] font-bold tracking-[0.1em] text-muted-foreground">
					OPERATIONS LOG
				</span>
				<div className="flex gap-2">
					<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed px-[8px] py-[3px] text-[0.72rem]"
onClick={() => setLogs([])}  >
						Clear
					</button>
					<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed px-[8px] py-[3px] text-[0.72rem]"
onClick={() => setExpanded(false)}  >
						✕
					</button>
				</div>
			</div>
			<div
ref={logRef} className="flex-1 overflow-y-auto px-3.5 py-2.5 font-mono text-[0.76rem] leading-loose text-muted-foreground flex flex-col gap-0">
				{logs.length === 0 ? (
					<span className="text-[var(--t3)]">
						No output yet. Run Rebuild Index, Build Graph, or Doctor.
					</span>
				) : (
					logs.map((l, i) => (
						<span
							// biome-ignore lint/suspicious/noArrayIndexKey: logs are append-only
							key={i}
							className={
								l.startsWith("✗") || l.startsWith("Error")
									? "text-destructive"
									: l.startsWith("✓")
										? "text-primary"
										: "text-muted-foreground"
							}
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
