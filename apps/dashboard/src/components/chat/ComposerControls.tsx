import { useEffect, useState } from "react";
import { useChatStore } from "../../chat/chatStore";
import type { ChatMode } from "../../chat/chatTypes";

const MODES: Array<{ id: ChatMode; label: string; hint: string }> = [
	{ id: "ask", label: "Ask", hint: "Read only — nothing is mutated." },
	{ id: "plan", label: "Plan", hint: "Proposes a plan; executes with your approval." },
	{ id: "build", label: "Build", hint: "Executes; destructive actions require inline approval." },
	{ id: "autopilot", label: "Autopilot", hint: "Full autonomy inside policy guardrails." },
];

/**
 * Composer mode picker (audit §15.2 item 11 / §17.3). Autopilot only activates
 * when a policy is configured (checked via policy state below); otherwise it
 * is rendered disabled with an explanatory hint.
 */
export function ModePicker({ policyConfigured }: { policyConfigured: boolean }) {
	const mode = useChatStore((s) => s.mode);
	const setMode = useChatStore((s) => s.setMode);
	const [hint, setHint] = useState<string | null>(null);

	const active = MODES.find((m) => m.id === mode);
	useEffect(() => {
		if (active) setHint(active.hint);
	}, [active]);

	return (
		<div role="radiogroup" aria-label="Autonomy mode" style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
			{MODES.map((m) => {
				const locked = m.id === "autopilot" && !policyConfigured;
				return (
					<button
						key={m.id}
						type="button"
						role="radio"
						aria-checked={mode === m.id}
						disabled={locked}
						title={locked ? "Autopilot requires a configured policy (Policy page)" : m.hint}
						onClick={() => {
							setMode(m.id);
							setHint(m.hint);
						}}
						style={{
							background: mode === m.id ? "var(--accent, #2f6f3f)" : "var(--surface)",
							color: mode === m.id ? "#fff" : "inherit",
							border: "1px solid var(--border)",
							borderRadius: 8,
							padding: "4px 10px",
							fontSize: 12,
							cursor: locked ? "not-allowed" : "pointer",
							opacity: locked ? 0.45 : 1,
						}}
					>
						{m.label}
						{locked && " 🔒"}
					</button>
				);
			})}
			{hint && (
				<span style={{ fontSize: 11, color: "var(--fg-muted)", alignSelf: "center" }}>{hint}</span>
			)}
		</div>
	);
}

/** Kill switch — always visible while a turn runs (audit Autopilot guardrail). */
export function KillSwitch({ onCancel }: { onCancel: () => void }) {
	return (
		<button
			type="button"
			onClick={onCancel}
			aria-label="Stop agent"
			title="Stop agent immediately"
			style={{
				background: "#8f2b22",
				color: "#fff",
				border: "none",
				borderRadius: 8,
				padding: "6px 14px",
				fontSize: 12,
				cursor: "pointer",
			}}
		>
			■ Stop
		</button>
	);
}
