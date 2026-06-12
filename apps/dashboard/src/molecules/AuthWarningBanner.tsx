import React, { useEffect, useState } from "react";
import { API_BASE } from "../api";

interface AuthStatus {
mode: string;
auth_enabled: boolean;
warnings: string[];
}

export const AuthWarningBanner: React.FC = () => {
const [status, setStatus] = useState<AuthStatus | null>(null);

useEffect(() => {
fetch(`${API_BASE}/auth-status`)
.then((r) => (r.ok ? r.json() : null))
.then((data) => {
if (data) setStatus(data as AuthStatus);
})
.catch(() => {});
}, []);

if (!status) return null;
if (status.auth_enabled && status.warnings.length === 0) return null;

    const criticalWarning = status.warnings.find(w => w.startsWith("CRITICAL"));
    const displayWarning = criticalWarning || status.warnings[0];

    return (
        <div
            style={{
                padding: "8px 16px",
                background: criticalWarning ? "var(--warn-bg-critical, #440000)" : "var(--warn-bg, #332200)",
                color: criticalWarning ? "var(--warn-fg-critical, #ff4444)" : "var(--warn-fg, #ffcc00)",
                fontSize: "0.82rem",
                borderBottom: `1px solid ${criticalWarning ? "var(--warn-border-critical, #770000)" : "var(--warn-border, #554400)"}`,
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
                <span style={{ marginLeft: 8, opacity: 0.9 }}>
                    {displayWarning}
                </span>
            )}
        </div>
    );
};
