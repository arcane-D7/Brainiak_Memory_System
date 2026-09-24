import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { ErrorBoundary } from "./components/ErrorBoundary";
import App from "./App";
import "./index.css";
import "./i18n";

// Global error handlers
window.addEventListener("unhandledrejection", (event) => {
  event.preventDefault();
  const msg =
    event.reason instanceof Error ? event.reason.message : String(event.reason ?? "unknown");
  const push = (window as unknown as Record<string, unknown>).__termPush;
  if (typeof push === "function") {
    push(`[unhandled] ${msg}`);
  } else {
    console.error("[Brainiak] unhandled rejection:", msg);
  }
});

window.addEventListener("error", (event) => {
  const msg =
    event.error instanceof Error ? event.error.message : (event.message ?? "unknown error");
  const push = (window as unknown as Record<string, unknown>).__termPush;
  if (typeof push === "function") {
    push(`[error] ${msg}`);
  }
});

// Bootstrap
const rootEl = document.getElementById("root");
if (!rootEl) throw new Error("Root element #root not found");
createRoot(rootEl).render(
  <StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  </StrictMode>,
);
