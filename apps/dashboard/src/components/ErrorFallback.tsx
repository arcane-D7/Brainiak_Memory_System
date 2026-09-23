import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import type { FallbackProps } from "react-error-boundary";

export const ErrorFallback: React.FC<FallbackProps> = ({
	error,
	resetErrorBoundary,
}) => {
	const { t } = useTranslation();
	const [showTech, setShowTech] = useState(false);
	const err = error instanceof Error ? error : new Error(String(error));

	return (
		<div
			role="alert"
			className="flex min-h-screen flex-col items-center justify-center bg-background p-6 text-foreground"
		>
			<h1 className="mb-2 text-[1.5rem] font-semibold">{t("errorBoundary.title")}</h1>
			<p className="mb-6 max-w-[400px] text-center text-muted-foreground">
				{t("errorBoundary.description")}
			</p>
			<button
				type="button"
				onClick={resetErrorBoundary}
				className="mb-4 rounded-md bg-primary px-4 py-2 text-primary-foreground"
			>
				{t("errorBoundary.retry")}
			</button>
			<button
				type="button"
				onClick={() => setShowTech((s) => !s)}
				className="cursor-pointer border-0 bg-transparent text-[0.82rem] text-[var(--t3)] underline"
			>
				{showTech ? t("errorBoundary.hideTech") : t("errorBoundary.showTech")}
			</button>
			{showTech && (
				<pre className="mt-4 w-full max-w-[48rem] overflow-auto rounded-md border border-border bg-card p-4 text-xs text-muted-foreground">
					{err.stack}
				</pre>
			)}
		</div>
	);
};