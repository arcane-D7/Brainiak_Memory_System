import { useCallback, useEffect, useRef, useState } from "react";
import { chatTransport, getActiveTransportName, resolveChatTransport } from "../chat";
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
	const [transportName, setTransportName] = useState<string>("gateway");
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
		// S103-003: negotiate the transport first (harness when available,
		// else gateway fallback), then read capabilities from the resolved
		// transport. The proxy `chatTransport` always delegates to it.
		resolveChatTransport()
			.catch(() => ({ name: getActiveTransportName(), transport: chatTransport }))
			.then(({ name }) => {
				if (!cancelled) setTransportName(name);
				return chatTransport.capabilities();
			})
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
		<div className="mx-auto flex h-full max-w-[860px] flex-col gap-3 px-3 py-4">
			<header className="px-0 pt-6 pb-2 text-center">
				<h1 className="m-0 text-[22px] tracking-[0.2px]">What should we work on?</h1>
				<p className="mt-2 mb-0 text-[13px] text-muted-foreground">
					Send a task — the agent reads, plans, and executes inside this workspace.
				</p>
			</header>

			<div className="mb-2">
				<ModePicker policyConfigured={policyConfigured} />
			</div>

			{capabilities && !capabilities.streaming && (
				<div role="status" className="text-[0.75rem] text-muted-foreground text-center">
					Gateway chat API pending — transcript will stream once implemented.
				</div>
			)}

			<section aria-label="Transcript" className="flex-1 overflow-y-auto">
				{messages.length === 0 && !turnError && (
					<p className="text-muted-foreground text-center mt-10 text-[0.813rem]">
						No turns yet.
					</p>
				)}
				{messages.map((m, i) => (
					<div
key={`${m.id}:${i}`} className="bg-card border rounded-[10px] px-3.5 py-2.5 mb-2 whitespace-pre-wrap text-[0.813rem]">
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
role="alert" className="border border-[#c0392b] rounded-[10px] px-3.5 py-2.5 mb-2 text-[0.813rem]">
						<strong>{turnError.code}</strong>: {turnError.message}
					</div>
				)}
			</section>

			<footer className="flex gap-2 items-end">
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
rows={2} className="flex-1 bg-card border rounded-[10px] text-inherit px-3 py-2.5 text-[0.813rem] resize-y"/>
				{activeTurnId ? (
					<>
						<KillSwitch onCancel={cancelTurn} />
					</>
				) : (
					<button
						type="button"
						onClick={startTurn}
						disabled={!input.trim() || starting || !workspaceId}
						className={`rounded-[10px] border-0 bg-primary px-5 py-2.5 text-[13px] text-primary-foreground${input.trim() && !starting ? "cursor-pointer opacity-100" : "cursor-default opacity-50"}`}
					>
						{starting ? "…" : "Send"}
					</button>
				)}
			</footer>
			<div className="text-[0.688rem] text-muted-foreground text-center">
				Mode: {MODE_LABELS[useChatStore.getState().mode] ?? useChatStore.getState().mode} ·
				transport: {transportName} · connection: {connectionState}
			</div>
		</div>
	);
}
