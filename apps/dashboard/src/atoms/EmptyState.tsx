import React from "react";

/**
 * Audit F11: shared empty-state component (Impeccable pass).
 * Replaces scattered "No X yet" text with a consistent, actionable
 * pattern: icon, title, hint, and an optional action button.
 */
export const EmptyState: React.FC<{
  icon?: string;
  title: string;
  hint?: string;
  actionLabel?: string;
  onAction?: () => void;
}> = ({ icon = "◇", title, hint, actionLabel, onAction }) => (
  <div
    role="status"
    style={{
      display: "flex",
      flexDirection: "column",
      alignItems: "center",
      justifyContent: "center",
      gap: 8,
      padding: "48px 24px",
      textAlign: "center",
      border: "1px dashed var(--border)",
      borderRadius: 8,
      background: "var(--surface)",
      margin: "16px 0",
    }}
  >
    <span aria-hidden style={{ fontSize: "1.6rem", opacity: 0.5, lineHeight: 1 }}>
      {icon}
    </span>
    <span style={{ color: "var(--t1)", fontWeight: 600, fontSize: "0.9rem" }}>
      {title}
    </span>
    {hint && (
      <span style={{ color: "var(--t3)", fontSize: "0.78rem", maxWidth: 360 }}>
        {hint}
      </span>
    )}
    {actionLabel && onAction && (
      <button
        type="button"
        onClick={onAction}
        style={{
          marginTop: 8,
          padding: "6px 14px",
          background: "var(--accent-lo)",
          color: "var(--accent)",
          border: "1px solid var(--accent-dim)",
          borderRadius: 6,
          cursor: "pointer",
          fontSize: "0.78rem",
          fontWeight: 600,
        }}
      >
        {actionLabel}
      </button>
    )}
  </div>
);

/**
 * Audit F11: skeleton loader for async views. Replaces the binary
 * loading-text fallback with a shimmering placeholder that communicates
 * structure (reduces perceived latency).
 */
export const Skeleton: React.FC<{ rows?: number; height?: number }> = ({
  rows = 4,
  height = 48,
}) => (
  <div role="status" aria-label="Loading" style={{ display: "grid", gap: 10 }}>
    {Array.from({ length: rows }, (_, i) => (
      <div
        key={i}
        className="brainiak-skeleton-row"
        style={{
          height,
          borderRadius: 6,
          background:
            "linear-gradient(100deg, var(--surface) 40%, var(--surface-hi) 50%, var(--surface) 60%)",
          backgroundSize: "200% 100%",
          animation: "brainiak-skeleton-shimmer 1.4s ease infinite",
          opacity: 1 - i * 0.12,
        }}
      />
    ))}
    <style>{`@keyframes brainiak-skeleton-shimmer { to { background-position: -200% 0; } }`}</style>
  </div>
);
