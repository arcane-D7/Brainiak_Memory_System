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
role="alert" className="flex flex-col items-center justify-center min-h-[100vh] p-6 bg-background text-foreground">
			<h1 className="text-[1.5rem] font-semibold mb-2">
				Something went wrong
			</h1>
			<p className="mb-6 text-center max-w-[400px] text-muted-foreground">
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
onClick={() => setShowTech((s) => !s)} className="bg-transparent border-0 text-[0.82rem] underline text-[var(--t3)] cursor-pointer">
				{showTech ? "Hide technical details" : "Show technical details"}
			</button>
			{showTech && (
				<pre className="mt-4 p-4 rounded-md bg-card text-xs overflow-auto max-w-[48rem] w-full border text-muted-foreground">
					{err.stack}
				</pre>
			)}
		</div>
	);
};