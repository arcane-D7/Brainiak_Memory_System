import React, { useEffect, useState } from "react";
import { api } from "../api";

interface AuthStatus {
  mode: string;
  auth_enabled: boolean;
  warnings: string[];
}

let cache: AuthStatus | null = null;

/** Test-only: reset the module-level auth-status cache between tests. */
export function _resetAuthStatusCacheForTests(): void {
  cache = null;
}

export const AuthWarningBanner: React.FC = () => {
  const [status, setStatus] = useState<AuthStatus | null>(cache);

  useEffect(() => {
    if (cache) return;
    api.authStatus
      .get()
      .then((data) => {
        cache = data;
        setStatus(data);
      })
      .catch(() => {
        /* non-fatal: banner simply stays hidden */
      });
  }, []);

  if (!status) return null;
  if (status.auth_enabled && status.warnings.length === 0) return null;

  const criticalWarning = status.warnings.find((w) => w.startsWith("CRITICAL"));
  const displayWarning = criticalWarning || status.warnings[0];

  return (
    <div
      style={{
        padding: "8px 16px",
        background: criticalWarning ? "var(--warn-bg-critical)" : "var(--warn-bg)",
        color: criticalWarning ? "var(--warn-fg-critical)" : "var(--warn-fg)",
        fontSize: "0.82rem",
        borderBottom: `1px solid ${criticalWarning ? "var(--warn-border-critical)" : "var(--warn-border)"}`,
        display: "flex",
        alignItems: "center",
        gap: 8,
      }}
    >
      <span role="img" aria-label="warning">
        {criticalWarning ? "🚨" : "⚠️"}
      </span>
      <strong>Security Notice</strong> — running in{" "}
      <strong>{status.mode}</strong> mode{" "}
      {!status.auth_enabled && "without authentication"}.
      {displayWarning && (
        <span style={{ marginLeft: 8, opacity: 0.9 }}>{displayWarning}</span>
      )}
    </div>
  );
};
