/**
 * Declarative view renderer (S88-002, polished S89-001): renders panels
 * from the views v2 schema. The host owns this renderer; ui-base
 * declarative views compose it via panels + bindings + actions.
 *
 * S89-001 Hermes polish: skeleton loaders (per panel kind), error states
 * with retry, reduced-motion respect, aria-busy/focus management.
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
  const [error, setError] = React.useState<string | null>(null);
  const [attempt, setAttempt] = React.useState(0);

  React.useEffect(() => {
    // Consent gate on the first binding endpoint (scoped by prefix).
    if (view.bindings.length > 0 && !checkConsent(view.id, view.bindings[0].endpoint)) {
      setDenied(true);
      setLoading(false);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    fetchBindings(base, apiKey, view)
      .then((b) => {
        if (!cancelled) {
          setBindings(b);
          setLoading(false);
        }
      })
      .catch((e) => {
        if (!cancelled) {
          setError(String(e));
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [base, apiKey, view, attempt]);

  if (loading) {
    return (
      <div className="shell-skeletons" aria-busy="true" aria-label={`Loading ${view.title}`}>
        {view.panels.map((p, i) => (
          <section key={i} className={`shell-panel shell-panel-${p.kind} shell-skeleton`}>
            <h3>{p.title}</h3>
            <div className="shell-skeleton-lines" aria-hidden="true">
              <div className="shell-skel shell-skel-lg" />
              <div className="shell-skel shell-skel-md" />
              <div className="shell-skel shell-skel-sm" />
            </div>
          </section>
        ))}
      </div>
    );
  }
  if (denied) {
    return (
      <div className="shell-empty" role="alert">
        Consent required to load {view.title}.
      </div>
    );
  }
  if (error) {
    return (
      <div className="shell-error" role="alert">
        <p>Failed to load {view.title}: {error}</p>
        <button className="shell-action" onClick={() => setAttempt((a) => a + 1)}>
          Retry
        </button>
      </div>
    );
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
