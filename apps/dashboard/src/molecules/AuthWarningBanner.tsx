import React, { useEffect, useState } from "react";
import { Alert, AlertTitle, AlertDescription } from "@/components/ui/alert";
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
    <Alert
      role="status"
      className="flex items-center gap-2 rounded-none border-x-0 border-t-0 text-[0.82rem]"
      style={{
        background: criticalWarning ? "var(--warn-bg-critical)" : "var(--warn-bg)",
        color: criticalWarning ? "var(--warn-fg-critical)" : "var(--warn-fg)",
        borderColor: criticalWarning ? "var(--warn-border-critical)" : "var(--warn-border)",
      }}
    >
      <span role="img" aria-label="warning">
        {criticalWarning ? "🚨" : "⚠️"}
      </span>
      <AlertTitle className="inline text-[0.82rem] font-bold">
        Security Notice
      </AlertTitle>
      <AlertDescription className="inline text-[0.82rem]">
        — running in <strong>{status.mode}</strong> mode{" "}
        {!status.auth_enabled && "without authentication"}.
        {displayWarning && <span className="ml-2 opacity-90">{displayWarning}</span>}
      </AlertDescription>
    </Alert>
  );
};
