import { useCallback, useEffect, useRef, useState } from "react";
import { chatTransport } from "../chat";
import { useChatStore } from "../chat/chatStore";
import type { ChatCapabilities, ChatError, StartTurnInput } from "../chat/chatTypes";
import { useDashboardStore } from "../stores/useDashboardStore";
import { markTurnStarted, pushUserMessage } from "../chat/chatHelpers";
import { ApprovalCard, TurnBlock } from "../components/transcript/TranscriptBlocks";
import { KillSwitch, ModePicker } from "../components/chat/ComposerControls";

const MODE_LABELS: Record<string, string> = {
	ask: "Ask — read only",
	plan: "Plan — propose before execute",
	build: "Build — execute with inline approvals",
	autopilot: "Autopilot — full autonomy (requires policy)",
};

/**
 * Conversational home (audit P1). Accepts a task immediately; does not gate
 * on configuration. Uses only ChatTransport — never imports endpoints.
 */
export default function ChatHomePage() {
	const [capabilities, setCapabilities] = useState<ChatCapabilities | null>(null);
	const [input, setInput] = useState("");
	const [turnError, setTurnError] = useState<ChatError | null>(null);
	const [starting, setStarting] = useState(false);
	const activeTurnId = useChatStore((s) => s.activeTurnId);
	const connectionState = useChatStore((s) => s.connectionState);
	const pendingApproval = useChatStore((s) => s.pendingApproval);
	const messagesById = useChatStore((s) => s.messagesById);
	const activeSessionId = useChatStore((s) => s.activeSessionId);
	const workspaceId = useDashboardStore((s) => s.currentWorkspace);
	const abortRef = useRef<AbortController | null>(null);
	// Autopilot gate (audit §15.2 item 11): requires at least one active
	// policy rule, i.e. a configured trust boundary. Without it, Autopilot
	// stays locked in the mode picker.
	const [policyConfigured, setPolicyConfigured] = useState(false);
	const workspaceId2 = useDashboardStore((s) => s.currentWorkspace);
	useEffect(() => {
		let cancelled = false;
		import("../api")
			.then(({ api }) => api.policies.list())
			.then((res) => {
				if (!cancelled) {
					setPolicyConfigured((res.policies ?? []).some((p) => p.active));
				}
			})
			.catch(() => {
				if (!cancelled) setPolicyConfigured(false);
			});
		return () => {
			cancelled = true;
		};
	}, [workspaceId2]);

	useEffect(() => {
		let cancelled = false;
		chatTransport
			.capabilities()
			.then((caps) => {
				if (!cancelled) {
					setCapabilities(caps);
					useChatStore.getState().setConnectionState("connected");
				}
			})
			.catch(() => {
				if (!cancelled) useChatStore.getState().setConnectionState("error");
			});
		return () => {
			cancelled = true;
		};
	}, []);

	const messages = messagesById[`${activeSessionId}:*:assistant`] ?? [];
	const turns = useChatStore((s) => s.turns);
	const activeTurn = activeTurnId ? turns[activeTurnId] : null;

	const startTurn = useCallback(async () => {
		const text = input.trim();
		if (!text || !workspaceId || starting || activeTurnId) return;
		setStarting(true);
		setTurnError(null);
		const sessionId = activeSessionId ?? "pending";
		const turnId = crypto.randomUUID();
		pushUserMessage({ sessionId, turnId, text, workspaceId });
		try {
			const transportInput: StartTurnInput = {
				sessionId,
				message: text,
				mode: useChatStore.getState().mode,
			};
			const controller = new AbortController();
			abortRef.current = controller;
			markTurnStarted(turnId);
			const events = await chatTransport.startTurn(transportInput, controller.signal);
			for await (const event of events) {
				useChatStore.getState().applyEvent(event);
			}
		} catch (err) {
			const e = err as Error & { code?: string; retryable?: boolean };
			setTurnError({
				code: e.code ?? "E_TURN_FAILED",
				message: e.message,
				retryable: e.retryable ?? false,
			});
			useChatStore.getState().setConnectionState("error");
		} finally {
			setStarting(false);
			abortRef.current = null;
		}
	}, [input, workspaceId, starting, activeTurnId, activeSessionId]);

	const cancelTurn = useCallback(() => {
		abortRef.current?.abort();
	}, []);

	return (
		<div
			style={{
				display: "flex",
				flexDirection: "column",
				height: "100%",
				maxWidth: 860,
				margin: "0 auto",
				padding: "16px 12px",
				gap: 12,
			}}
		>
			<header style={{ textAlign: "center", padding: "24px 0 8px" }}>
				<h1 style={{ fontSize: 22, margin: 0, letterSpacing: 0.2 }}>What should we work on?</h1>
				<p style={{ color: "var(--fg-muted)", margin: "8px 0 0", fontSize: 13 }}>
					Send a task — the agent reads, plans, and executes inside this workspace.
				</p>
			</header>

			<div style={{ marginBottom: 8 }}>
				<ModePicker policyConfigured={policyConfigured} />
			</div>

			{capabilities && !capabilities.streaming && (
				<div role="status" style={{ fontSize: 12, color: "var(--fg-muted)", textAlign: "center" }}>
					Gateway chat API pending — transcript will stream once implemented.
				</div>
			)}

			<section aria-label="Transcript" style={{ flex: 1, overflowY: "auto" }}>
				{messages.length === 0 && !turnError && (
					<p style={{ color: "var(--fg-muted)", textAlign: "center", marginTop: 40, fontSize: 13 }}>
						No turns yet.
					</p>
				)}
				{messages.map((m, i) => (
					<div
						key={`${m.id}:${i}`}
						style={{
							background: "var(--surface)",
							border: "1px solid var(--border)",
							borderRadius: 10,
							padding: "10px 14px",
							marginBottom: 8,
							whiteSpace: "pre-wrap",
							fontSize: 13,
						}}
					>
						{m.text}
					</div>
				))}
				{activeTurn && <TurnBlock turn={activeTurn} />}
				{pendingApproval && (
					<ApprovalCard
						approval={pendingApproval}
						onResolve={(decision) => {
							if (!activeSessionId || !activeTurnId) return;
							chatTransport
								.resolveApproval({
									sessionId: activeSessionId,
									turnId: activeTurnId,
									approvalId: pendingApproval.id,
									decision,
								})
								.catch(() => {});
							useChatStore.setState({ pendingApproval: null });
						}}
					/>
				)}
				{turnError && (
					<div
						role="alert"
						style={{
							border: "1px solid #c0392b",
							borderRadius: 10,
							padding: "10px 14px",
							marginBottom: 8,
							fontSize: 13,
						}}
					>
						<strong>{turnError.code}</strong>: {turnError.message}
					</div>
				)}
			</section>

			<footer style={{ display: "flex", gap: 8, alignItems: "flex-end" }}>
				<textarea
					aria-label="Task input"
					value={input}
					onChange={(e) => setInput(e.target.value)}
					onKeyDown={(e) => {
						if (e.key === "Enter" && !e.shiftKey) {
							e.preventDefault();
							startTurn();
						}
					}}
					placeholder="Describe a task…"
					rows={2}
					style={{
						flex: 1,
						background: "var(--surface)",
						border: "1px solid var(--border)",
						borderRadius: 10,
						color: "inherit",
						padding: "10px 12px",
						fontSize: 13,
						resize: "vertical",
					}}
				/>
				{activeTurnId ? (
					<>
						<KillSwitch onCancel={cancelTurn} />
					</>
				) : (
					<button
						type="button"
						onClick={startTurn}
						disabled={!input.trim() || starting || !workspaceId}
						style={{
							background: "var(--accent, #2f6f3f)",
							color: "#fff",
							border: "none",
							borderRadius: 10,
							padding: "10px 20px",
							fontSize: 13,
							cursor: input.trim() && !starting ? "pointer" : "default",
							opacity: input.trim() && !starting ? 1 : 0.5,
						}}
					>
						{starting ? "…" : "Send"}
					</button>
				)}
			</footer>
			<div style={{ fontSize: 11, color: "var(--fg-muted)", textAlign: "center" }}>
				Mode: {MODE_LABELS[useChatStore.getState().mode] ?? useChatStore.getState().mode} ·
				connection: {connectionState}
			</div>
		</div>
	);
}
