/**
 * ProjectOrbGrid (O91-003) — level 0 of the orb.
 *
 * One orb per workspace project. Orb radius ∝ total node count, ring accent
 * color from the project's dominant language (techstack lookup), name as a
 * small mono tag below. Non-selected orbs fade out (200ms, ease-out-expo)
 * while a project is opening, matching the "click → others disappear"
 * interaction the user asked for.
 */
import { useMemo } from "react";
import type { CSSProperties } from "react";
import type { ProjectOrbSummary } from "./useOrbitData";
import { OrbDot } from "./OrbitCanvas";

const LANG_COLORS: Record<string, string> = {
  rust: "var(--accent)",
  typescript: "var(--cyan)",
  javascript: "var(--gold)",
  python: "var(--violet)",
  go: "var(--cyan)",
  c: "var(--t1)",
  cpp: "var(--t1)",
  "c++": "var(--t1)",
  java: "var(--amber)",
  kotlin: "var(--amber)",
  swift: "var(--amber)",
  scala: "var(--amber)",
  ruby: "var(--danger)",
  php: "var(--violet)",
  html: "var(--gold)",
  css: "var(--cyan)",
  shell: "var(--t2)",
  powershell: "var(--t2)",
  bash: "var(--t2)",
  json: "var(--t3)",
  yaml: "var(--t3)",
  markdown: "var(--t2)",
  toml: "var(--t3)",
  dockerfile: "var(--t3)",
};

interface Props {
  orbs: ProjectOrbSummary[];
  /** total across orbs, used for the size scale */
  maxTotal: number;
  loading: boolean;
  error?: string;
  /** language per project (techstack), for ring color */
  langs?: Record<string, string | undefined>;
  /** called while clicking an orb (fade-out); then enterProject */
  onOpen: (projectId: string, name: string) => void;
  openingId?: string | null;
}

const SIZE_MIN = 84;
const SIZE_MAX = 168;

export function ProjectOrbGrid({
  orbs,
  maxTotal,
  loading,
  error,
  langs,
  onOpen,
  openingId = null,
}: Props) {
  const sizeFor = useMemo(
    () => (total: number) => {
      if (maxTotal <= 1) return SIZE_MIN;
      const t = Math.max(0, Math.min(1, total / maxTotal));
      return Math.round(SIZE_MIN + t * (SIZE_MAX - SIZE_MIN));
    },
    [maxTotal],
  );
  const gridStyle: CSSProperties = {
    display: "grid",
    gridTemplateColumns: "repeat(auto-fill, minmax(220px, 1fr))",
    gap: "16px",
  };
  if (loading) {
    return (
      <div style={gridStyle} role="status" aria-label="Loading project orbs">
        {[0, 1, 2, 3].map((i) => (
          <div
            key={i}
            className="card"
            style={{ height: 220, animation: "pulse 1.4s ease-in-out infinite" }}
            aria-hidden="true"
          />
        ))}
      </div>
    );
  }
  if (error) {
    return <div className="msg-err">{error}</div>;
  }
  if (orbs.length === 0) {
    return (
      <div className="card" style={{ textAlign: "center", padding: "40px 20px" }}>
        <p style={{ marginBottom: 8 }}>No projects yet. Discover projects to populate this workspace.</p>
        <p className="bdg" style={{ justifySelf: "center" }}>
          <span className="dot" style={{ background: "var(--accent)" }} />
          Try: discover projects
        </p>
      </div>
    );
  }

  return (
    <div style={gridStyle}>
      {orbs.map(({ project, total, sample }) => {
        const lang = (langs && langs[project.id]) ?? "typescript";
        const colorVar = LANG_COLORS[lang.toLowerCase()] ?? "var(--t2)";
        const size = sizeFor(total);
        const label = project.name;
        return (
          <button
            key={project.id}
            className="card orb-card"
            style={{
              cursor: "pointer",
              textAlign: "center",
              padding: "20px 18px 16px",
              display: "block",
              width: "100%",
              background: "transparent",
              border: "1px solid var(--border)",
              borderRadius: 8,
              transition:
                "opacity 200ms cubic-bezier(0.16,1,0.3,1), transform 200ms cubic-bezier(0.16,1,0.3,1), border-color 150ms ease",
              opacity: openingId && openingId !== project.id ? 0.2 : 1,
              transform: openingId === project.id ? "scale(0.96)" : "none",
              outline: "none",
            }}
            onFocus={(e) => {
              // visible focus ring for keyboard users only (focus-visible)
              e.currentTarget.style.outlineColor = "var(--accent)";
              e.currentTarget.style.outlineStyle = "solid";
              e.currentTarget.style.outlineWidth = "2px";
              e.currentTarget.style.outlineOffset = "2px";
            }}
            onBlur={(e) => {
              e.currentTarget.style.outlineColor = "";
              e.currentTarget.style.outlineStyle = "";
              e.currentTarget.style.outlineWidth = "";
              e.currentTarget.style.outlineOffset = "";
            }}
            onClick={() => onOpen(project.id, label)}
            aria-label={`Open ${label} orb`}
          >
            <div
              style={{
                width: size,
                height: size,
                margin: "0 auto",
                position: "relative",
                display: "grid",
                placeItems: "center",
              }}
            >
              <OrbDot nodes={sample} colorVar={colorVar} radius={size / 2} />
              {/* center ring accent */}
              <div
                style={{
                  position: "absolute",
                  inset: 0,
                  borderRadius: "50%",
                  border: `1px solid ${colorVar}`,
                  opacity: 0.35,
                  pointerEvents: "none",
                }}
              />
            </div>
            <div
              className="mono"
              style={{ marginTop: 10, fontSize: "0.72rem", color: "var(--t2)" }}
            >
              {project.name}
            </div>
            <div style={{ fontSize: "0.7rem", color: "var(--t3)", marginTop: 2 }}>
              {total} nodes
            </div>
          </button>
        );
      })}
    </div>
  );
}
