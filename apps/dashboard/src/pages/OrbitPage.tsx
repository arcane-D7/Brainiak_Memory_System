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
    <div className="page" style={{ padding: "0 24px 40px", maxWidth: 1200, margin: "0 auto" }}>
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
        <div style={{ display: "grid", gap: 14 }}>
          {/* breadcrumb + nav */}
          <div
            className="frow"
            style={{
              alignItems: "center",
              gap: 8,
              flexWrap: "wrap",
              borderBottom: "1px solid var(--border)",
              paddingBottom: 10,
            }}
          >
            <button className="btn-ghost" onClick={backToGrid} style={{ fontSize: "0.72rem" }}>
              All projects
            </button>
            <span className="mono" style={{ fontSize: "0.72rem", color: "var(--t3)" }}>
              /
            </span>
            {crumbs.map((c, i) => (
              <span key={i} className="frow" style={{ gap: 4, alignItems: "center" }}>
                <span className="mono" style={{ fontSize: "0.72rem", color: "var(--t2)" }}>
                  {c.label}
                </span>
                {i < crumbs.length - 1 ? (
                  <span className="mono" style={{ fontSize: "0.72rem", color: "var(--t3)" }}>
                    /
                  </span>
                ) : null}
              </span>
            ))}
            <div className="fg1" />
            {stack.length > 1 ? (
              <button className="btn-ghost" onClick={back} style={{ fontSize: "0.72rem" }}>
                Back
              </button>
            ) : null}
          </div>

          {/* mode switch */}
          <div className="frow" style={{ gap: 6, flexWrap: "wrap" }}>
            {(Object.keys(ORB_MODES) as OrbModeId[]).map((m) => {
              const mode = ORB_MODES[m];
              const active = current.mode === m;
              return (
                <button
                  key={m}
                  className={active ? "btn" : "btn-ghost"}
                  onClick={() => {
                    if (!active) setMode(m);
                  }}
                  style={{
                    fontSize: "0.72rem",
                    padding: "5px 10px",
                    borderColor: active ? mode.color : undefined,
                    color: active ? mode.color : undefined,
                  }}
                >
                  {mode.label}
                </button>
              );
            })}
            <div className="fg1" />
            <span className="mono" style={{ fontSize: "0.7rem", color: "var(--t3)" }}>
              {activeNodes.length.toLocaleString()} {ORB_MODES[current.mode].label.toLowerCase()}
            </span>
          </div>

          {/* orb canvas */}
          <div
            style={{
              position: "relative",
              height: "min(62vh, 560px)",
              minHeight: 380,
              borderRadius: 10,
              border: "1px solid var(--border)",
              overflow: "hidden",
              background:
                "radial-gradient(circle at 50% 46%, var(--surface-hi) 0%, var(--bg) 78%)",
            }}
          >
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
              <div
                className="mono"
                style={{
                  position: "absolute",
                  bottom: 12,
                  left: "50%",
                  transform: "translateX(-50%)",
                  maxWidth: "min(420px, 80%)",
                  padding: "6px 10px",
                  borderRadius: 6,
                  background: "var(--surface)",
                  border: "1px solid var(--border-hi)",
                  fontSize: "0.72rem",
                  color: "var(--t1)",
                  whiteSpace: "nowrap",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  zIndex: 5,
                  pointerEvents: "none",
                }}
              >
                {hovered.label}
              </div>
            ) : null}

            {/* keyboard list (a11y overlay) */}
            <ul
              role="listbox"
              aria-label={`${ORB_MODES[current.mode].listLabel} list`}
              style={{
                position: "absolute",
                inset: 0,
                margin: 0,
                padding: 0,
                listStyle: "none",
                overflow: "hidden",
                clipPath: "inset(50%)",
                height: 1,
                width: 1,
              }}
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
