/**
 * Orbit — the interactive working orb (O91-005).
 *
 * Navigation model (user requirement): one type of node at a time, never
 * mixed. Level 0 shows one orb per project. Clicking an orb fades the
 * others out and opens the project's orb in mode FILES. The mode switcher
 * swaps the entire sphere to the single selected kind. Clicking a node
 * opens its context modal; "Show memories"/"Show related" push a scoped
 * stack entry; the breadcrumb + back/forward restore prior states.
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { PageHead } from "../atoms/PageHead";
import { useWorkspaceSync } from "../hooks/useWorkspaceSync";
import { api } from "../api";
import { useDashboardStore } from "../stores/useDashboardStore";
import { OrbitCanvas } from "../orbit/OrbitCanvas";
import type { OrbitCanvasHandle } from "../orbit/OrbitCanvas";
import { ProjectOrbGrid } from "../orbit/ProjectOrbGrid";
import { NodeContextModal } from "../orbit/NodeContextModal";
import { useOrbitData } from "../orbit/useOrbitData";
import { ORB_MODES } from "../orbit/nodeKinds";
import type { OrbModeId, OrbNode } from "../orbit/nodeKinds";
import { useOrbitStore, selectStackEntry } from "../orbit/useOrbitStore";

export default function OrbitPage() {
  const { currentWorkspace } = useWorkspaceSync();
  const projects = useDashboardStore((s) => s.projects);
  const level = useOrbitStore((s) => s.level);
  const enterProject = useOrbitStore((s) => s.enterProject);
  const backToGrid = useOrbitStore((s) => s.backToGrid);
  const setMode = useOrbitStore((s) => s.setMode);
  const stack = useOrbitStore((s) => s.stack);
  const back = useOrbitStore((s) => s.back);
  const current = useOrbitStore(selectStackEntry);
  const selectedNodeId = useOrbitStore((s) => s.selectedNodeId);
  const selectNode = useOrbitStore((s) => s.selectNode);
  const projectId = useOrbitStore((s) => s.projectId);

  // per-project language lookup for ring colors (techstack)
  const [langs, setLangs] = useState<Record<string, string | undefined>>({});

  const wsId = currentWorkspace as string;
  const { loading, error, projectOrbs, nodesFor } = useOrbitData(wsId, projects);

  useEffect(() => {
    if (!wsId) return;
    (async () => {
      try {
        const t = await api.techstack.get(wsId);
        const m: Record<string, string | undefined> = {};
        for (const p of t.projects ?? []) {
          m[p.name.toLowerCase()] = p.language;
        }
        setLangs(m);
      } catch {
        /* techstack may be unavailable; ring colors fall back */
      }
    })();
  }, [wsId]);

  const [openingId, setOpeningId] = useState<string | null>(null);
  const openProject = (projectId: string, name: string) => {
    setOpeningId(projectId);
    window.setTimeout(() => {
      setOpeningId(null);
      // map project name → id in the store
      enterProject(projectId);
    }, 200);
  };

  // active mode nodes for the current stack entry
  const activeNodes = useMemo<OrbNode[]>(() => {
    if (level !== "project" || !current || !projectId) return [];
    const res = nodesFor(projectId, current.mode, current.rootNodeId);
    return res.nodes;
  }, [level, current, projectId, nodesFor]);

  const canvasHandleRef = useRef<OrbitCanvasHandle>(null);
  const [hovered, setHovered] = useState<OrbNode | null>(null);
  const [selNode, setSelNode] = useState<OrbNode | null>(null);

  const maxTotal = Math.max(1, ...projectOrbs.map((o) => o.total));

  // breadcrumb parts from the stack
  const crumbs = useMemo(() => {
    if (level === "grid") return [];
    const parts: Array<{ label: string; mode?: OrbModeId }> = [];
    if (current?.rootLabel) {
      parts.push({ label: current.rootLabel, mode: current.mode });
    } else {
      parts.push({ label: ORB_MODES[current.mode].label });
    }
    return parts;
  }, [level, current]);

  const onCanvasSelect = (node: OrbNode) => {
    setSelNode(node);
    selectNode(node.id);
  };

  return (
    <div className="animate-[fadein_0.22s_ease-out] pt-0 px-6 pb-10 max-w-[1200px] mt-0 mb-0 mr-auto ml-auto" >
      <PageHead prefix="sys.orbit" title={level === "grid" ? "Orb" : "Project orb"} />

      {/* level 0 — project orbs */}
      {level === "grid" ? (
        <ProjectOrbGrid
          orbs={projectOrbs}
          maxTotal={maxTotal}
          loading={loading}
          error={error}
          langs={langs}
          onOpen={openProject}
          openingId={openingId}
        />
      ) : null}

      {/* level 1 — a single project orb */}
      {level === "project" && current ? (
        <div className="grid gap-3.5">
          {/* breadcrumb + nav */}
          <div
className="flex flex-wrap items-center gap-2 items-center gap-2 flex-wrap border-b pb-2.5"  >
            <button className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed text-[0.72rem]" onClick={backToGrid} >
              All projects
            </button>
            <span className="mono text-[0.72rem] text-[var(--t3)]" >
              /
            </span>
            {crumbs.map((c, i) => (
              <span key={i} className="flex flex-wrap items-center gap-2 gap-1 items-center" >
                <span className="mono text-[0.72rem] text-muted-foreground" >
                  {c.label}
                </span>
                {i < crumbs.length - 1 ? (
                  <span className="mono text-[0.72rem] text-[var(--t3)]" >
                    /
                  </span>
                ) : null}
              </span>
            ))}
            <div className="grid grid-cols-1 gap-[9px]" />
            {stack.length > 1 ? (
              <button className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed text-[0.72rem]" onClick={back} >
                Back
              </button>
            ) : null}
          </div>

          {/* mode switch */}
          <div className="flex flex-wrap items-center gap-2 gap-1.5 flex-wrap" >
            {(Object.keys(ORB_MODES) as OrbModeId[]).map((m) => {
              const mode = ORB_MODES[m];
              const active = current.mode === m;
              return (
                <button
                  key={m}
                  className={
                    active
                      ? "inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px"
                      : "inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)]"
                  }
                  onClick={() => {
                    if (!active) setMode(m);
                  }}
                  style={{
                    borderColor: active ? mode.color : undefined,
                    color: active ? mode.color : undefined,
                  }}
                >
                  {mode.label}
                </button>
              );
            })}
            <div className="grid grid-cols-1 gap-[9px]" />
            <span className="mono text-[0.7rem] text-[var(--t3)]" >
              {activeNodes.length.toLocaleString()} {ORB_MODES[current.mode].label.toLowerCase()}
            </span>
          </div>

          {/* orb canvas */}
          <div className="relative h-[min(62vh,560px)] min-h-[380px] overflow-hidden rounded-[10px] border border-border bg-[radial-gradient(circle_at_50%_46%,var(--surface-hi)_0%,var(--bg)_78%)]">
            <OrbitCanvas
              nodes={activeNodes}
              colorVar={ORB_MODES[current.mode].color}
              lodCap={ORB_MODES[current.mode].lodCap}
              radius={Math.min(210, (typeof window !== "undefined" ? Math.min(window.innerWidth, 900) : 600) * 0.28)}
              spin={0.05}
              onSelectNode={onCanvasSelect}
              onHover={setHovered}
              handleRef={canvasHandleRef}
              style={undefined}
            />
            {hovered ? (
              <div className="mono pointer-events-none absolute bottom-3 left-1/2 z-[5] max-w-[min(420px,80%)] -translate-x-1/2 overflow-hidden rounded-md border border-[var(--border-hi)] bg-card px-2.5 py-1.5 text-[0.72rem] text-ellipsis whitespace-nowrap text-foreground">
                {hovered.label}
              </div>
            ) : null}

            {/* keyboard list (a11y overlay) */}
            <ul
              role="listbox"
              aria-label={`${ORB_MODES[current.mode].listLabel} list`}
              className="absolute inset-0 m-0 h-px w-px list-none overflow-hidden p-0 [clip-path:inset(50%)]"
            >
              {activeNodes.slice(0, 2000).map((n, i) => (
                <li key={n.id}>
                  <button
                    tabIndex={-1}
                    onClick={() => onCanvasSelect(n)}
                    onFocus={() => canvasHandleRef.current?.focusNodeId(n.id)}
                  >
                    {n.label}
                  </button>
                </li>
              ))}
            </ul>
          </div>
        </div>
      ) : null}

      {/* node context modal */}
      {selNode && current ? (
        <NodeContextModal
          node={selNode}
          modeId={current.mode}
          workspaceId={wsId}
          onClose={() => {
            setSelNode(null);
            selectNode(null);
          }}
        />
      ) : null}
    </div>
  );
}
