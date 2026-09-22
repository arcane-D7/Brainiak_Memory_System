import { lazy, Suspense } from "react";

/**
 * Dev-only theme parity page (S92-002). Not linked from navigation; lazy so
 * it never ships in a production chunk unless visited.
 *
 * Side-by-side swatches: legacy Hermes token (left) vs shadcn variable
 * (right). Every pair must be visually identical — that is the acceptance
 * contract for the token map in styles/shadcn-theme.css.
 */
function ThemePageInner() {
	const pairs: Array<{ legacy: string; shadcn: string; label: string }> = [
		{ legacy: "var(--bg)", shadcn: "var(--background)", label: "background" },
		{ legacy: "var(--surface)", shadcn: "var(--card)", label: "card/surface" },
		{ legacy: "var(--surface-hi)", shadcn: "var(--muted)", label: "muted/surface-hi" },
		{ legacy: "var(--rail)", shadcn: "var(--sidebar)", label: "sidebar/rail" },
		{ legacy: "var(--border)", shadcn: "var(--border)", label: "border" },
		{ legacy: "var(--accent)", shadcn: "var(--primary)", label: "primary/accent" },
		{ legacy: "var(--danger)", shadcn: "var(--destructive)", label: "destructive" },
		{ legacy: "var(--t1)", shadcn: "var(--foreground)", label: "foreground" },
		{ legacy: "var(--t2)", shadcn: "var(--muted-foreground)", label: "muted-fg" },
		{ legacy: "var(--t3)", shadcn: "var(--accent-fg)", label: "tertiary-fg" },
		{ legacy: "var(--gold)", shadcn: "var(--gold)", label: "gold (brand)" },
	];

	const swatch = (bg: string, text: string) => (
		<div
			className={`flex h-12 w-21 items-center justify-center rounded-lg border border-border text-[10px] ${text}`}
			style={{ backgroundColor: bg }}
		>
			Aa
		</div>
	);

	return (
		<div className="mx-auto max-w-180 p-6">
			<h1 className="mb-1 text-lg font-semibold">Theme parity (dev)</h1>
			<p className="mb-5 text-xs text-[var(--t2)]">
				Each row: legacy Hermes token vs shadcn mapped variable — both must match.
				Current toggle state drives <code>.light</code> class (shared mechanism).
			</p>
			<div className="grid gap-2">
				{pairs.map((p) => (
					<div
						key={p.label}
						className="flex items-center gap-3 rounded-[10px] border border-border bg-[var(--surface)] px-3 py-2"
					>
						<span className="w-32 text-xs text-[var(--t2)]">{p.label}</span>
						{swatch(p.legacy, "text-[var(--t1)]")}
						{swatch(p.shadcn, "text-foreground")}
						<code className="ml-auto text-[10px] text-[var(--t3)]">
							{p.legacy} = {p.shadcn}
						</code>
					</div>
				))}
			</div>
		</div>
	);
}

// Lazy even within dev so HMR graph stays small.
const ThemePage = lazy(() => Promise.resolve({ default: ThemePageInner }));

export default function DevThemePage() {
	return (
		<Suspense fallback={null}>
			<ThemePage />
		</Suspense>
	);
}
