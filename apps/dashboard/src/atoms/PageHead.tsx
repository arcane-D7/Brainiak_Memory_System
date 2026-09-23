import { memo } from "react";
import { Separator } from "@/components/ui/separator";

/**
 * S93-004 — rebuilt on shadcn Separator + Tailwind typography utilities.
 * Props API unchanged; all 24 pages upgrade through this single component.
 */
interface PageHeadProps {
	prefix: string;
	title: string;
}

export const PageHead = memo(function PageHead({
	prefix,
	title,
}: PageHeadProps) {
	return (
		<div className="mb-5">
			<div className="flex items-baseline gap-2.5">
				<span className="font-mono text-[0.67rem] uppercase tracking-[0.1em] text-[var(--accent)]">
					{prefix}
				</span>
				<h1 className="text-[1.2rem] font-bold tracking-[-0.02em] text-[var(--t1)]">
					{title}
				</h1>
			</div>
			<Separator className="mt-2 opacity-60" />
		</div>
	);
});
