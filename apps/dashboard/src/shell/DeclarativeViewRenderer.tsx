/**
 * Declarative view renderer (S88-002): renders panels from the views v2
 * schema. The host owns this renderer; ui-base declarative views compose
 * it via panels + bindings + actions.
 */
import React from "react";
import { ViewDef, fetchBindings, checkConsent } from "./viewHost";

export const DeclarativeViewRenderer: React.FC<{
  base: string;
  apiKey: string;
  view: ViewDef;
}> = ({ base, apiKey, view }) => {
  const [bindings, setBindings] = React.useState<Record<string, unknown>>({});
  const [loading, setLoading] = React.useState(true);
  const [denied, setDenied] = React.useState(false);

  React.useEffect(() => {
    // Consent gate on the first binding endpoint (scoped by prefix).
    if (view.bindings.length > 0 && !checkConsent(view.id, view.bindings[0].endpoint)) {
      setDenied(true);
      setLoading(false);
      return;
    }
    let cancelled = false;
    fetchBindings(base, apiKey, view).then((b) => {
      if (!cancelled) {
        setBindings(b);
        setLoading(false);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [base, apiKey, view]);

  if (loading) {
    return <div className="shell-skeleton" aria-busy="true">Loading {view.title}…</div>;
  }
  if (denied) {
    return <div className="shell-empty">Consent required to load {view.title}.</div>;
  }

  return (
    <div className="shell-page">
      <h2 className="shell-page-title">{view.title}</h2>
      {view.panels.map((p, i) => {
        const data = bindings[p.source];
        return (
          <section key={i} className={`shell-panel shell-panel-${p.kind}`}>
            <h3>{p.title}</h3>
            {renderPanel(p.kind, data)}
          </section>
        );
      })}
      {view.actions.map((a) => (
        <button
          key={a.id}
          className="shell-action"
          onClick={async () => {
            try {
              await fetch(`${base}${a.endpoint}`, {
                method: "POST",
                headers: {
                  Authorization: `Bearer ${apiKey}`,
                  "Content-Type": "application/json",
                },
                body: "{}",
              });
            } catch {
              /* action errors surface on next bindings refresh */
            }
          }}
        >
          {a.label}
        </button>
      ))}
    </div>
  );
};

function renderPanel(kind: string, data: unknown): React.ReactNode {
  if (data == null || (typeof data === "object" && "error" in (data as object))) {
    return <div className="shell-empty">No data.</div>;
  }
  switch (kind) {
    case "stat": {
      const value = extractStatValue(data);
      return <div className="shell-stat">{value}</div>;
    }
    case "table": {
      const rows = extractRows(data);
      if (rows.length === 0) return <div className="shell-empty">Empty.</div>;
      const cols = Object.keys(rows[0]);
      return (
        <table className="shell-table">
          <thead>
            <tr>{cols.map((c) => <th key={c}>{c}</th>)}</tr>
          </thead>
          <tbody>
            {rows.slice(0, 50).map((r, i) => (
              <tr key={i}>{cols.map((c) => <td key={c}>{String(r[c] ?? "")}</td>)}</tr>
            ))}
          </tbody>
        </table>
      );
    }
    case "list": {
      const rows = extractRows(data);
      return (
        <ul className="shell-list">
          {rows.slice(0, 50).map((r, i) => {
            const label = String(r.summary ?? r.title ?? JSON.stringify(r).slice(0, 120));
            return <li key={i}>{label}</li>;
          })}
        </ul>
      );
    }
    case "chart":
      return <div className="shell-empty">Chart rendering pending (S89 polish).</div>;
    default:
      return <pre className="shell-text">{JSON.stringify(data, null, 2).slice(0, 2000)}</pre>;
  }
}

function extractRows(data: unknown): Record<string, unknown>[] {
  if (Array.isArray(data)) return data as Record<string, unknown>[];
  if (typeof data === "object" && data !== null) {
    const obj = data as Record<string, unknown>;
    for (const key of ["results", "episodes", "events", "rows", "modules", "workspaces"]) {
      if (Array.isArray(obj[key])) return obj[key] as Record<string, unknown>[];
    }
  }
  return [];
}

function extractStatValue(data: unknown): string {
  if (typeof data === "number" || typeof data === "string") return String(data);
  if (typeof data === "object" && data !== null) {
    const obj = data as Record<string, unknown>;
    for (const key of ["count", "total", "nodes", "files", "symbols"]) {
      if (obj[key] != null) return String(obj[key]);
    }
    return String(Object.keys(obj).length);
  }
  return "—";
}
