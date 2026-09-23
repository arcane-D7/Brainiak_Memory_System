import React from "react";
import { Card } from "@/components/ui/card";

/**
 * S93-006 — rebuilt on shadcn Card. Same audit-F11 contract: icon, title,
 * hint, optional action. Props API unchanged; also reused by chat empty
 * states (S94-008).
 */
export const EmptyState: React.FC<{
  icon?: string;
  title: string;
  hint?: string;
  actionLabel?: string;
  onAction?: () => void;
}> = ({ icon = "◇", title, hint, actionLabel, onAction }) => (
  <Card
    role="status"
    className="mx-0 my-4 flex flex-col items-center justify-center gap-2 rounded-lg border-dashed px-6 py-12 text-center"
  >
    <span aria-hidden className="text-[1.6rem] leading-none opacity-50">
      {icon}
    </span>
    <span className="text-[0.9rem] font-semibold text-[var(--t1)]">{title}</span>
    {hint && <span className="max-w-90 text-[0.78rem] text-[var(--t3)]">{hint}</span>}
    {actionLabel && onAction && (
      <button
        type="button"
        onClick={onAction}
        className="mt-2 cursor-pointer rounded-md border border-[var(--accent-dim)] bg-[var(--accent-lo)] px-3.5 py-1.5 text-[0.78rem] font-semibold text-[var(--accent)]"
      >
        {actionLabel}
      </button>
    )}
  </Card>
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
