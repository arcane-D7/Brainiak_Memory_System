import React, { useState } from "react";
import type { FallbackProps } from "react-error-boundary";

export const ErrorFallback: React.FC<FallbackProps> = ({
	error,
	resetErrorBoundary,
}) => {
	const [showTech, setShowTech] = useState(false);
	const err = error instanceof Error ? error : new Error(String(error));

	return (
		<div
role="alert" className="flex flex-col items-center justify-center min-h-screen p-6 bg-background text-foreground">
			<h1 className="text-[0.094rem] font-semibold mb-2">
				Something went wrong
			</h1>
			<p
				style={{
					marginBottom: 24,
					textAlign: "center",
					maxWidth: 400,
					color: "var(--t2)",
				}}
			>
				The dashboard encountered an unexpected error. You can try again or
				check the technical details below.
			</p>
			<button
type="button"
onClick={resetErrorBoundary}
className="btn mb-4"  >
				Try Again
			</button>
			<button
				type="button"
				onClick={() => setShowTech((s) => !s)}
				style={{
					background: "none",
					border: "none",
					fontSize: "0.82rem",
					textDecoration: "underline",
					color: "var(--t3)",
					cursor: "pointer",
				}}
			>
				{showTech ? "Hide technical details" : "Show technical details"}
			</button>
			{showTech && (
				<pre
					style={{
						marginTop: 16,
						padding: 16,
						borderRadius: 6,
						background: "var(--surface)",
						fontSize: "0.75rem",
						overflow: "auto",
						maxWidth: "48rem",
						width: "100%",
						border: "1px solid var(--border)",
						color: "var(--t2)",
					}}
				>
					{err.stack}
				</pre>
			)}
		</div>
	);
};