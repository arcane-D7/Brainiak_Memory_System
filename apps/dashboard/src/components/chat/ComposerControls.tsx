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
		<div role="radiogroup" aria-label="Autonomy mode" className="flex gap-1.5 flex-wrap">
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
						className={`rounded-lg border border-border px-2.5 py-1 text-xs ${
							mode === m.id
								? "bg-primary text-primary-foreground"
								: "bg-card text-inherit"
						} ${locked ? "cursor-not-allowed opacity-45" : "cursor-pointer"}`}
					>
						{m.label}
						{locked && " 🔒"}
					</button>
				);
			})}
			{hint && (
				<span className="text-[0.688rem] text-muted-foreground self-center">{hint}</span>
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
			className="cursor-pointer rounded-lg border-0 bg-[#8f2b22] px-3.5 py-1.5 text-[0.75rem] text-[#fff]"
		>
			■ Stop
		</button>
	);
}
