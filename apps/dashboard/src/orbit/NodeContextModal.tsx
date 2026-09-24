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
className="overlay fixed inset-0 bg-[rgba(6,10,16,0.62)] flex items-center justify-center z-[50] px-4 py-0" onClick={() => onClose()}
    >
      <div
ref={dialogRef}
role="dialog"
aria-modal="true"
aria-label={`${node.label} context`}
className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] flex w-[min(560px,100%)] flex-col overflow-hidden border border-[var(--border-hi)] p-0 shadow-[0_24px_64px_rgba(0,0,0,0.45)] max-h-[min(70vh,_560px)]" onClick={(e) => e.stopPropagation()}
      >
        <div className="pt-4 px-[18px] pb-2.5 border-b">
          <div className="mono text-[0.62rem] text-[var(--t3)] tracking-[0.08em] uppercase" >
            sys.orbit · {mode?.tag ?? modeId}
          </div>
          <h3 className="mt-1.5 mr-0 ml-0 mb-0 text-[1.05rem] font-semibold leading-normal wrap-anywhere">
            {node.label}
          </h3>
        </div>

        <div className="px-[18px] py-[14px] overflow-y-auto grid gap-2.5">
          <div className="flex flex-wrap items-center gap-2 gap-1.5 flex-wrap" >
            {[node.kind, node.path ? "doc" : null, node.edgeCount != null ? `${node.edgeCount} edges` : null]
              .filter(Boolean)
              .map((b) => (
                <span key={String(b)} className="inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] whitespace-nowrap">
                  <span className="inline-block size-1.5 rounded-full shrink-0 align-middle mr-1" style={{ background: mode?.color ?? "var(--accent)" }} />
                  {b}
                </span>
              ))}
          </div>
          {node.path ? (
            <div className="mono text-[0.72rem] text-muted-foreground wrap-anywhere" >
              {node.path}
            </div>
          ) : null}

          {node.summary ? (
            <p className="m-0 text-sm text-foreground leading-relaxed">
              {node.summary}
            </p>
          ) : null}
        </div>

        <div className="px-[18px] py-[12px] flex gap-2 flex-wrap border-t">
          {modeCanOpenDoc(modeId) && node.path ? (
            <button className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none flex-[1_1_140px] min-w-[0px]" onClick={openDoc} disabled={docLoading} >
              {docLoading ? "Opening…" : "Open document"}
            </button>
          ) : null}
          {showMemories ? (
            <button className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed flex-[1_1_128px] min-w-[0px]" onClick={goMemories} >
              Show memories
            </button>
          ) : null}
          {showRelated ? (
            <button className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed flex-[1_1_128px] min-w-[0px]" onClick={goRelated} >
              Show related
            </button>
          ) : null}
          <button className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed flex-[1_1_84px] min-w-[0px]" onClick={onClose} >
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
className="overlay fixed inset-0 bg-[rgba(6,10,16,0.62)] flex items-center justify-center z-[60] px-4 py-0" onClick={onClose}
    >
      <div
ref={ref}
role="dialog"
aria-modal="true"
aria-label="Document"
className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] w-[min(760px,_100%)] h-[min(72vh,_620px)] flex flex-col p-0 border" onClick={(e) => e.stopPropagation()}
      >
        <div className="px-[18px] py-[12px] border-b flex gap-2.5 items-center">
          <div className="mono text-[0.72rem] text-muted-foreground flex-1 wrap-anywhere" >
            {doc?.path ?? ""}
          </div>
          <button className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" onClick={onClose} aria-label="Close document">
            Close
          </button>
        </div>
        <div className="flex-1 overflow-auto px-[18px] py-[14px]">
          {loading ? <p className="text-muted-foreground">Reading file…</p> : null}
          {error ? <p className="text-[var(--danger)] text-[0.8rem] py-1.5">{error}</p> : null}
          {doc ? (
            <pre className="m-0 font-mono text-[0.78rem] leading-relaxed text-foreground whitespace-pre-wrap wrap-anywhere tab-[2]">
              {doc.content}
            </pre>
          ) : null}
        </div>
      </div>
    </div>
  );
}
