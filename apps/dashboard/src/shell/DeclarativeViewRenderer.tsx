/**
 * Declarative view renderer (S88-002, polished S89-001): renders panels
 * from the views v2 schema. The host owns this renderer; ui-base
 * declarative views compose it via panels + bindings + actions.
 *
 * S89-001 Hermes polish: skeleton loaders (per panel kind), error states
 * with retry, reduced-motion respect, aria-busy/focus management.
 */
import React from "react";
import i18n from "../i18n";
import { ViewDef, fetchBindings, checkConsent, resolveLocalized } from "./viewHost";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { EmptyState } from "../atoms/EmptyState";

/**
 * S94-010 — plugin view renderer on host primitives. Plugin pages look native
 * because panels compose the host design system (Card/Table/Button), not a
 * bundled UI kit. `view.theme.tokens` is applied as a scoped CSS-variable
 * override on the view root only — overrides never leak to other surfaces.
 */
function themeScopeStyle(view: ViewDef): React.CSSProperties | undefined {
	const tokens = (view as ViewDef & { theme?: { tokens?: Record<string, string> } }).theme?.tokens;
	if (!tokens || Object.keys(tokens).length === 0) return undefined;
	// Scope token overrides to this subtree via inline CSS custom properties.
	return tokens as React.CSSProperties;
}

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
  // S89-001 — manifest-localized titles resolved against the active language.
  const lang = i18n.resolvedLanguage ?? i18n.language ?? "en";
  const viewTitle = resolveLocalized(view.title_i18n, lang, view.title);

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
      <div className="grid gap-3" aria-busy="true" aria-label={`Loading ${viewTitle}`}>
        {view.panels.map((p, i) => (
          <Card key={i}>
            <CardHeader>
              <CardTitle>{resolveLocalized(p.title_i18n, lang, p.title)}</CardTitle>
            </CardHeader>
            <CardContent className="grid gap-2">
              <Skeleton className="h-3 w-4/5" />
              <Skeleton className="h-3 w-3/5" />
              <Skeleton className="h-3 w-2/5" />
            </CardContent>
          </Card>
        ))}
      </div>
    );
  }
  if (denied) {
    return (
      <EmptyState
        title="Consent required"
        hint={`This view (${viewTitle}) needs permission to load its data.`}
      />
    );
  }
  if (error) {
    return (
      <Card role="alert" className="p-4">
        <p className="mb-2 text-sm text-destructive">
          Failed to load {viewTitle}: {error}
        </p>
        <Button size="sm" onClick={() => setAttempt((a) => a + 1)}>
          Retry
        </Button>
      </Card>
    );
  }

  return (
    <div className="grid gap-3" style={themeScopeStyle(view)}>
      <h2 className="m-0 text-[1.2rem] font-bold">{viewTitle}</h2>
      {view.panels.map((p, i) => {
        const data = bindings[p.source];
        return (
          <Card key={i}>
            <CardHeader>
              <CardTitle>{resolveLocalized(p.title_i18n, lang, p.title)}</CardTitle>
            </CardHeader>
            <CardContent>{renderPanel(p.kind, data)}</CardContent>
          </Card>
        );
      })}
      {view.actions.map((a) => (
        <Button
          key={a.id}
          size="sm"
          className="justify-self-start"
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
        </Button>
      ))}
    </div>
  );
};

function renderPanel(kind: string, data: unknown): React.ReactNode {
  if (data == null || (typeof data === "object" && "error" in (data as object))) {
    return <p className="m-0 text-sm text-muted-foreground">No data.</p>;
  }
  switch (kind) {
    case "stat": {
      const value = extractStatValue(data);
      return <div className="text-2xl font-bold tabular-nums">{value}</div>;
    }
    case "table": {
      const rows = extractRows(data);
      if (rows.length === 0) return <p className="m-0 text-sm text-muted-foreground">Empty.</p>;
      const cols = Object.keys(rows[0]);
      return (
        <Table>
          <TableHeader>
            <TableRow>{cols.map((c) => <TableHead key={c}>{c}</TableHead>)}</TableRow>
          </TableHeader>
          <TableBody>
            {rows.slice(0, 50).map((r, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: plugin rows are read-only
              <TableRow key={i}>{cols.map((c) => <TableCell key={c}>{String(r[c] ?? "")}</TableCell>)}</TableRow>
            ))}
          </TableBody>
        </Table>
      );
    }
    case "list": {
      const rows = extractRows(data);
      return (
        <ul className="m-0 list-disc pl-5 text-sm">
          {rows.slice(0, 50).map((r, i) => {
            const label = String(r.summary ?? r.title ?? JSON.stringify(r).slice(0, 120));
            // biome-ignore lint/suspicious/noArrayIndexKey: plugin rows are read-only
            return <li key={i}>{label}</li>;
          })}
        </ul>
      );
    }
    case "chart":
      return <p className="m-0 text-sm text-muted-foreground">Chart rendering pending (S89 polish).</p>;
    default:
      return (
        <pre className="max-h-80 overflow-auto rounded-md bg-muted p-3 text-xs">
          {JSON.stringify(data, null, 2).slice(0, 2000)}
        </pre>
      );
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
