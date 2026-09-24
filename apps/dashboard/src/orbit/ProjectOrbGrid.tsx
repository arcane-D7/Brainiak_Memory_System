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
import type { CSSProperties } from "react";import type { ProjectOrbSummary } from "./useOrbitData";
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
  const GRID_CLASS =
    "grid [grid-template-columns:repeat(auto-fill,minmax(220px,1fr))] gap-4";
  if (loading) {
    return (
      <div className={GRID_CLASS} role="status" aria-label="Loading project orbs">
        {[0, 1, 2, 3].map((i) => (
          <div
key={i}
className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] h-[220px] animate-pulse" aria-hidden="true"
/>
        ))}
      </div>
    );
  }
  if (error) {
    return <div className="text-[var(--danger)] text-[0.8rem] py-1.5">{error}</div>;
  }
  if (orbs.length === 0) {
    return (
      <div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] text-center px-5 py-10" >
        <p className="mb-2">No projects yet. Discover projects to populate this workspace.</p>
        <p className="inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] whitespace-nowrap justify-self-center" >
          <span className="inline-block size-1.5 rounded-full shrink-0 align-middle mr-1 bg-primary" />
          Try: discover projects
        </p>
      </div>
    );
  }

  return (
    <div className={GRID_CLASS}>
      {orbs.map(({ project, total, sample }) => {
        const lang = (langs && langs[project.id]) ?? "typescript";
        const colorVar = LANG_COLORS[lang.toLowerCase()] ?? "var(--t2)";
        const size = sizeFor(total);
        const label = project.name;
        return (
          <button
            key={project.id}
            className={`orb-card block w-full cursor-pointer rounded-lg border border-border bg-transparent px-[18px] pt-5 pb-4 text-center outline-none transition-[opacity,transform,border-color] duration-200 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)]${openingId && openingId !== project.id ? "opacity-20" : "opacity-100"}${openingId === project.id ? "scale-[0.96]" : "scale-100"}`}
            onClick={() => onOpen(project.id, label)}
            aria-label={`Open ${label} orb`}
          >
            <div
              className="relative mx-auto grid place-items-center"
              style={{ width: size, height: size }}
            >
              <OrbDot nodes={sample} colorVar={colorVar} radius={size / 2} />
              {/* center ring accent */}
              <div
                className="pointer-events-none absolute inset-0 rounded-full opacity-35"
                style={{ border: `1px solid ${colorVar}` }}
              />
            </div>
            <div className="mono mt-2.5 text-[0.72rem] text-muted-foreground">
              {project.name}
            </div>
            <div className="text-[0.7rem] text-[var(--t3)] mt-0.5">
              {total} nodes
            </div>
          </button>
        );
      })}
    </div>
  );
}
