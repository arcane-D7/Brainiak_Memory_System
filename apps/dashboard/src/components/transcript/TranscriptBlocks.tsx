import { useState } from "react";
import type { ThinkingBlock as ThinkingBlockData, ToolActivity as ToolActivityData, TurnRecord } from "../../chat/chatStore";
import type { ApprovalRequest } from "../../chat/chatTypes";

/** Collapsible thinking block (audit §17.3 — origin: OpenHands, Claude Code). */
export function ThinkingBlock({ thinking }: { thinking: ThinkingBlockData[] }) {
	const [open, setOpen] = useState(false);
	if (thinking.length === 0) return null;
	return (
		<div className="thinking-block" style={{ margin: "4px 0" }}>
			<button
				type="button"
				onClick={() => setOpen((o) => !o)}
				aria-expanded={open}
				style={{
					background: "none",
					border: "none",
					color: "var(--fg-muted)",
					fontSize: 11,
					cursor: "pointer",
					padding: 0,
				}}
			>
				{open ? "▾" : "▸"} Thinking ({thinking.length})
			</button>
			{open && (
				<pre
					style={{
						background: "var(--surface)",
						border: "1px solid var(--border)",
						borderRadius: 8,
						padding: 10,
						fontSize: 11,
						whiteSpace: "pre-wrap",
						maxHeight: 220,
						overflowY: "auto",
					}}
				>
					{thinking.map((t) => t.text).join("\n\n")}
				</pre>
			)}
		</div>
	);
}

/** Expandable tool activity feed (audit §17.3 — origin: Cursor, Cascade). */
export function ToolActivityBlock({ tool }: { tool: ToolActivityData }) {
	const [open, setOpen] = useState(false);
	const statusIcon = tool.status === "running" ? "◌" : tool.status === "finished" ? "✓" : "✗";
	const statusColor = tool.status === "failed" ? "#c0392b" : "var(--fg-muted)";
	return (
		<div style={{ margin: "4px 0", fontSize: 12 }}>
			<button
				type="button"
				onClick={() => setOpen((o) => !o)}
				aria-expanded={open}
				style={{
					background: "none",
					border: "none",
					color: statusColor,
					fontSize: 12,
					cursor: "pointer",
					padding: 0,
				}}
			>
				{statusIcon} {tool.toolCall.name}
				{tool.result?.durationMs != null && (
					<span style={{ color: "var(--fg-muted)", marginLeft: 6 }}>
						{(tool.result.durationMs / 1000).toFixed(1)}s
					</span>
				)}
			</button>
			{open && (
				<div
					style={{
						background: "var(--surface)",
						border: "1px solid var(--border)",
						borderRadius: 8,
						padding: 10,
						marginTop: 4,
					}}
				>
					{tool.progressLines.map((line, i) => (
						// biome-ignore lint/suspicious/noArrayIndexKey: static log lines
						<div key={i} style={{ fontFamily: "monospace", fontSize: 11 }}>
							{line}
						</div>
					))}
					{tool.result?.output && (
						<pre style={{ fontFamily: "monospace", fontSize: 11, whiteSpace: "pre-wrap" }}>
							{tool.result.output}
						</pre>
					)}
					{tool.error && (
						<div style={{ color: "#c0392b", fontSize: 11 }}>
							{tool.error.code}: {tool.error.message}
						</div>
					)}
				</div>
			)}
		</div>
	);
}

/** Inline approval card (audit §15.2 item 10 — origin: Cursor, Manus). */
export function ApprovalCard({
	approval,
	onResolve,
	busy,
}: {
	approval: ApprovalRequest;
	onResolve: (decision: "allow" | "allow_always" | "deny") => void;
	busy?: boolean;
}) {
	return (
		<div
			role="alert"
			style={{
				border: "1px solid var(--gold, #d4a72c)",
				borderRadius: 10,
				padding: "10px 14px",
				margin: "8px 0",
				background: "var(--surface)",
			}}
		>
			<div style={{ fontSize: 13 }}>
				<strong>Approval required</strong> · {approval.toolName} · risk: {approval.risk}
			</div>
			<div style={{ fontSize: 12, color: "var(--fg-muted)", margin: "4px 0 8px" }}>
				{approval.summary}
			</div>
			<div style={{ display: "flex", gap: 8 }}>
				<button type="button" disabled={busy} onClick={() => onResolve("allow")}>
					Allow
				</button>
				<button type="button" disabled={busy} onClick={() => onResolve("allow_always")}>
					Always allow
				</button>
				<button type="button" disabled={busy} onClick={() => onResolve("deny")}>
					Deny
				</button>
			</div>
		</div>
	);
}

/** Checkpoint row with revert affordance (audit §17.3 — origin: Cursor, Cascade). */
export function CheckpointRow({ checkpointId, label }: { checkpointId: string; label: string }) {
	const [reverted, setReverted] = useState(false);
	return (
		<div
			style={{
				display: "flex",
				alignItems: "center",
				gap: 8,
				fontSize: 11,
				color: "var(--fg-muted)",
				margin: "4px 0",
			}}
		>
			<span>⌂ checkpoint · {label}</span>
			<button
				type="button"
				disabled={reverted}
				onClick={() => setReverted(true)}
				title={`Restore checkpoint ${checkpointId}`}
				style={{
					background: "none",
					border: "1px solid var(--border)",
					borderRadius: 6,
					fontSize: 10,
					padding: "1px 8px",
					cursor: "pointer",
					color: "inherit",
				}}
			>
				{reverted ? "reverted" : "restore"}
			</button>
		</div>
	);
}

/** Inline diff block (audit §17.3 — origin: Cursor, OpenHands). */
export function DiffBlock({ path, diff }: { path: string; diff: string }) {
	return (
		<div style={{ margin: "6px 0" }}>
			<div style={{ fontSize: 11, color: "var(--fg-muted)", marginBottom: 2 }}>{path}</div>
			<pre
				style={{
					background: "var(--surface)",
					border: "1px solid var(--border)",
					borderRadius: 8,
					padding: 10,
					fontSize: 11,
					whiteSpace: "pre-wrap",
					maxHeight: 260,
					overflowY: "auto",
				}}
			>
				{diff}
			</pre>
		</div>
	);
}

/** Inline terminal output (audit §17.3 — origin: Cursor, Cascade). */
export function TerminalBlock({ command, output }: { command: string; output: string }) {
	return (
		<div style={{ margin: "6px 0" }}>
			<div style={{ fontFamily: "monospace", fontSize: 11, color: "var(--fg-muted)" }}>
				$ {command}
			</div>
			<pre
				style={{
					background: "var(--surface)",
					border: "1px solid var(--border)",
					borderRadius: 8,
					padding: 10,
					fontSize: 11,
					whiteSpace: "pre-wrap",
					maxHeight: 260,
					overflowY: "auto",
				}}
			>
				{output}
			</pre>
		</div>
	);
}

/** Turn summary block: thinking + tools + usage for one turn. */
export function TurnBlock({ turn }: { turn: TurnRecord }) {
	return (
		<div style={{ margin: "8px 0" }}>
			{turn.thinking.length > 0 && <ThinkingBlock thinking={turn.thinking} />}
			{turn.tools.map((t) => (
				<ToolActivityBlock key={t.toolCall.id} tool={t} />
			))}
			{turn.error && (
				<div role="alert" style={{ color: "#c0392b", fontSize: 12, margin: "4px 0" }}>
					{turn.error.code}: {turn.error.message}
					{turn.error.retryable && <span style={{ color: "var(--fg-muted)" }}> (retryable)</span>}
				</div>
			)}
			{turn.usage && (
				<div style={{ fontSize: 10, color: "var(--fg-muted)" }}>
					{turn.usage.inputTokens != null && `in ${turn.usage.inputTokens} · `}
					{turn.usage.outputTokens != null && `out ${turn.usage.outputTokens} · `}
					{turn.usage.cacheHitRate != null && `cache ${(turn.usage.cacheHitRate * 100).toFixed(0)}%`}
				</div>
			)}
		</div>
	);
}
