/**
 * NodeContextModal (O91-004) — context dialog for a clicked orb node.
 *
 * Shows name, kind, path, edge count, summary. Actions:
 *   - "Open document": fetches the file via the subagents endpoint and
 *     shows it in a second modal (mono, scrollable, error state).
 *   - "Show memories": pushes a memories-mode stack entry scoped to this
 *     root node.
 *   - "Show related": pushes a same-mode stack entry scoped to this root.
 *
 * Focus-trapped, ESC/backdrop closes. The page-level breadcrumb handles
 * the back/forward stack so the modal itself stays lean.
 */
import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useFocusTrap } from "../hooks/useFocusTrap";
import { ORB_MODES, modeCanOpenDoc } from "./nodeKinds";
import type { OrbModeId, OrbNode } from "./nodeKinds";
import { useOrbitStore, selectStackEntry } from "./useOrbitStore";

interface Props {
  node: OrbNode;
  modeId: OrbModeId;
  workspaceId: string;
  onClose: () => void;
  /** called when the modal asks to enter a related mode */
  onExplain?: (m: string) => void;
}

export function NodeContextModal({ node, modeId, workspaceId, onClose, onExplain }: Props) {
  const dialogRef = useRef<HTMLDivElement>(null);
  const [docOpen, setDocOpen] = useState(false);
  const [doc, setDoc] = useState<{ path: string; content: string } | null>(null);
  const [docError, setDocError] = useState("");
  const [docLoading, setDocLoading] = useState(false);
  const mode = ORB_MODES[modeId];
  const current = useOrbitStore(selectStackEntry);
  const pushContext = useOrbitStore((s) => s.pushContext);
  const selectNode = useOrbitStore((s) => s.selectNode);

  useFocusTrap(dialogRef, true);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (docOpen) {
          setDocOpen(false);
        } else {
          onClose();
        }
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [docOpen, onClose]);

  const openDoc = async () => {
    if (!node.path) {
      setDocError("This node has no path to open.");
      return;
    }
    setDocLoading(true);
    setDocError("");
    try {
      const r = await api.subagents.readFile(node.path);
      setDoc(r);
      setDocOpen(true);
    } catch (e) {
      setDocError(String(e));
      setDocOpen(true);
    } finally {
      setDocLoading(false);
    }
  };

  const goMemories = () => {
    pushContext({ mode: "memories", rootNodeId: node.id, rootLabel: node.label });
    selectNode(null);
    onClose();
  };
  const goRelated = () => {
    pushContext({ mode: modeId, rootNodeId: node.id, rootLabel: node.label });
    selectNode(null);
    onClose();
  };

  const showMemories = modeId !== "memories";
  // in memories mode the "related" action is the same jump (kept once)
  const showRelated = modeId === "memories";

  return (
    <div
      className="overlay"
      style={{
        position: "fixed",
        inset: 0,
        background: "rgba(6,10,16,0.62)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        zIndex: 50,
        padding: "0 16px",
      }}
      onClick={() => onClose()}
    >
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-label={`${node.label} context`}
        className="card"
        style={{
          width: "min(560px, 100%)",
          maxHeight: "min(70vh, 560px)",
          overflow: "hidden",
          display: "flex",
          flexDirection: "column",
          padding: 0,
          border: "1px solid var(--border-hi)",
          boxShadow: "0 24px 64px rgba(0,0,0,0.45)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div style={{ padding: "16px 18px 10px", borderBottom: "1px solid var(--border)" }}>
          <div className="mono" style={{ fontSize: "0.62rem", color: "var(--t3)", letterSpacing: "0.08em", textTransform: "uppercase" }}>
            sys.orbit · {mode?.tag ?? modeId}
          </div>
          <h3 style={{ margin: "6px 0 0", fontSize: "1.05rem", fontWeight: 600, lineHeight: 1.25, overflowWrap: "anywhere" }}>
            {node.label}
          </h3>
        </div>

        <div style={{ padding: "14px 18px", overflowY: "auto", display: "grid", gap: 10 }}>
          <div className="frow" style={{ gap: 6, flexWrap: "wrap" }}>
            {[node.kind, node.path ? "doc" : null, node.edgeCount != null ? `${node.edgeCount} edges` : null]
              .filter(Boolean)
              .map((b) => (
                <span key={String(b)} className="bdg">
                  <span className="dot" style={{ background: mode?.color ?? "var(--accent)" }} />
                  {b}
                </span>
              ))}
          </div>
          {node.path ? (
            <div className="mono" style={{ fontSize: "0.72rem", color: "var(--t2)", overflowWrap: "anywhere" }}>
              {node.path}
            </div>
          ) : null}

          {node.summary ? (
            <p style={{ margin: 0, fontSize: "0.85rem", color: "var(--t1)", lineHeight: 1.55 }}>
              {node.summary}
            </p>
          ) : null}
        </div>

        <div style={{ padding: "12px 18px", display: "flex", gap: 8, flexWrap: "wrap", borderTop: "1px solid var(--border)" }}>
          {modeCanOpenDoc(modeId) && node.path ? (
            <button className="btn" onClick={openDoc} disabled={docLoading} style={{ flex: "1 1 140px", minWidth: 0 }}>
              {docLoading ? "Opening…" : "Open document"}
            </button>
          ) : null}
          {showMemories ? (
            <button className="btn-ghost" onClick={goMemories} style={{ flex: "1 1 128px", minWidth: 0 }}>
              Show memories
            </button>
          ) : null}
          {showRelated ? (
            <button className="btn-ghost" onClick={goRelated} style={{ flex: "1 1 128px", minWidth: 0 }}>
              Show related
            </button>
          ) : null}
          <button className="btn-ghost" onClick={onClose} style={{ flex: "1 1 84px", minWidth: 0 }}>
            Close
          </button>
        </div>
      </div>

      {docOpen ? <DocModal doc={doc} loading={docLoading} error={docError} onClose={() => setDocOpen(false)} /> : null}
    </div>
  );
}

function DocModal({
  doc,
  loading,
  error,
  onClose,
}: {
  doc: { path: string; content: string } | null;
  loading: boolean;
  error: string;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useFocusTrap(ref, true);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <div
      className="overlay"
      style={{
        position: "fixed",
        inset: 0,
        background: "rgba(6,10,16,0.62)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        zIndex: 60,
        padding: "0 16px",
      }}
      onClick={onClose}
    >
      <div
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-label="Document"
        className="card"
        style={{
          width: "min(760px, 100%)",
          height: "min(72vh, 620px)",
          display: "flex",
          flexDirection: "column",
          padding: 0,
          border: "1px solid var(--border-hi)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div style={{ padding: "12px 18px", borderBottom: "1px solid var(--border)", display: "flex", gap: 10, alignItems: "center" }}>
          <div className="mono" style={{ fontSize: "0.72rem", color: "var(--t2)", flex: 1, overflowWrap: "anywhere" }}>
            {doc?.path ?? ""}
          </div>
          <button className="btn-ghost" onClick={onClose} aria-label="Close document">
            Close
          </button>
        </div>
        <div style={{ flex: 1, overflow: "auto", padding: "14px 18px" }}>
          {loading ? <p style={{ color: "var(--t2)" }}>Reading file…</p> : null}
          {error ? <p className="msg-err">{error}</p> : null}
          {doc ? (
            <pre
              style={{
                margin: 0,
                fontFamily: "var(--font-mono, 'JetBrains Mono', monospace)",
                fontSize: "0.78rem",
                lineHeight: 1.6,
                color: "var(--t1)",
                whiteSpace: "pre-wrap",
                overflowWrap: "anywhere",
                tabSize: 2,
              }}
            >
              {doc.content}
            </pre>
          ) : null}
        </div>
      </div>
    </div>
  );
}
