import { ErrorBoundary as ReactErrorBoundary } from "react-error-boundary";
import { ErrorFallback } from "./ErrorFallback";

export function ErrorBoundary({ children }: { children: React.ReactNode }) {
	return (
		<ReactErrorBoundary
			FallbackComponent={ErrorFallback}
			onError={(error, info) => {
				console.error("Dashboard error:", error, info);
			}}
		>
			{children}
		</ReactErrorBoundary>
	);
}