/**
 * Code Galaxy — a lightweight, interactive 3D view of the workspace graph.
 *
 * Design constraints (learned from the failed force-graph attempts):
 *   - Physics runs ZERO times at runtime. Layout is precomputed once in a
 *     Web Worker (d3-force-3d → static Float32Array positions).
 *   - Rendering is on-demand: three.js renders only when the camera moves,
 *     the graph loads or hover changes. Idle cost ≈ 0.
 *   - One THREE.Points draw call for all nodes + one LineSegments for all
 *     edges — GPU-friendly at 50k+ nodes.
 *   - OrbitControls: drag to rotate, wheel to zoom, right-drag to pan.
 *
 * Visual: dark-space galaxy — files are bright stars colored by language,
 * symbols are dim dust, edges are faint filaments. Hovering highlights the
 * node + its direct links; clicking a file shows its details in a card.
 */
import { useEffect, useMemo, useRef, useState } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { api } from "../api";
import { PageHead } from "../atoms/PageHead";
import { useDashboardStore } from "../stores/useDashboardStore";
import type { GraphData } from "../types";

/* ── palette by extension ── */
const EXT_COLOR: Record<string, [number, number, number]> = {
  ts: [0.37, 0.77, 0.91], tsx: [0.37, 0.77, 0.91], js: [0.56, 0.64, 0.7], jsx: [0.56, 0.64, 0.7],
  rs: [0.94, 0.64, 0.37], py: [0.37, 0.81, 0.56], go: [0.37, 0.81, 0.56], md: [0.72, 0.55, 0.98],
  json: [0.58, 0.64, 0.72], toml: [0.58, 0.64, 0.72], yml: [0.58, 0.64, 0.72], yaml: [0.58, 0.64, 0.72],
  css: [0.91, 0.56, 0.69], html: [0.91, 0.84, 0.37], sql: [0.94, 0.64, 0.37], sh: [0.56, 0.64, 0.7],
};
const FALLBACK: [number, number, number] = [0.45, 0.5, 0.58];
const FOLDER_BLUE: [number, number, number] = [0.24, 0.42, 0.54];
const MEMORY_AMBER: [number, number, number] = [0.94, 0.72, 0.29];

function extOf(label: string): string {
  const i = label.lastIndexOf(".");
  return i > 0 ? label.slice(i + 1).toLowerCase() : "";
}

function colorFor(kind: string, label: string): [number, number, number] {
  if (kind === "file") return EXT_COLOR[extOf(label)] ?? FALLBACK;
  if (kind === "symbol") return FOLDER_BLUE;
  return MEMORY_AMBER; // memory kinds pop as amber stars
}

/* ── worker plumbing ── */
type LayoutDone = {
  type: "layout-done";
  positions: Float32Array;
  edges: Uint32Array;
  simMs: number;
  clusters: Array<{ name: string; count: number }>;
};
type WorkerMsg = {
  type: "layout";
  ids: string[];
  kinds: string[];
  paths: string[];
  edgePairs: Array<[number, number]>;
};

function createWorker(): Worker {
  return new Worker(new URL("../graph/layout.worker.ts", import.meta.url), { type: "module" });
}

interface NodeInfo {
  id: string;
  label: string;
  kind: string;
}

const MONO = "'JetBrains Mono',monospace";

export default function Graph3DPage() {
  const currentWorkspace = useDashboardStore((s) => s.currentWorkspace);
  const setCurrentWorkspace = useDashboardStore((s) => s.setCurrentWorkspace);
  const workspaces = useDashboardStore((s) => s.workspaces);
  const wsId = currentWorkspace;
  const setWsId = setCurrentWorkspace;

  const mountRef = useRef<HTMLDivElement>(null);
  const [graph, setGraph] = useState<GraphData | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [layoutMs, setLayoutMs] = useState<number | null>(null);
  const [fetchMs, setFetchMs] = useState<number | null>(null);
  const [hover, setHover] = useState<NodeInfo | null>(null);
  const [selected, setSelected] = useState<NodeInfo | null>(null);
  const [stats, setStats] = useState<{ nodes: number; edges: number } | null>(null);

  // Latest-data handles for the render loop
  const sceneRef = useRef<{
    renderer: THREE.WebGLRenderer;
    camera: THREE.PerspectiveCamera;
    controls: OrbitControls;
    scene: THREE.Scene;
    points: THREE.Points | null;
    lines: THREE.LineSegments | null;
    nodeInfos: NodeInfo[];
    positions: Float32Array;
    invIdx: Map<string, number[]>;
    edgeIndex: Array<[number, number]>;
    raf: number;
    needsRender: boolean;
    raycaster: THREE.Raycaster;
    cleanup: () => void;
  } | null>(null);

  /* ── data fetch ── */
  useEffect(() => {
    if (!wsId) return;
    let cancelled = false;
    setLoading(true);
    setError("");
    const t0 = performance.now();
    api.graph
      .get(wsId)
      .then((d) => {
        if (cancelled) return;
        setFetchMs(Math.round(performance.now() - t0));
        setGraph(d);
      })
      .catch((e) => !cancelled && setError(String(e)))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
  }, [wsId]);

  const nodeMaps = useMemo(() => {
    const nodes = (graph?.nodes ?? []).map((n) => ({
      id: n.id,
      label: n.label,
      kind: n.kind,
      file_path: n.path,
    }));
    const idToIdx = new Map<string, number>();
    nodes.forEach((n, i) => idToIdx.set(n.id, i));
    const edgePairs: Array<[number, number]> = [];
    for (const e of graph?.edges ?? []) {
      const s = idToIdx.get(e.from);
      const t = idToIdx.get(e.to);
      if (s !== undefined && t !== undefined) edgePairs.push([s, t]);
    }
    return { nodes, edgePairs };
  }, [graph]);

  // cluster legend from the worker response
  const [clusterLegend, setClusterLegend] = useState<Array<{ name: string; count: number }>>([]);

  /* ── 3D scene lifecycle ── */
  useEffect(() => {
    const mount = mountRef.current;
    if (!mount) return;

    const width = mount.clientWidth || 800;
    const height = mount.clientHeight || 520;

    const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false, powerPreference: "high-performance" });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.setSize(width, height);
    renderer.setClearColor(0x06090f, 1);
    mount.appendChild(renderer.domElement);

    const camera = new THREE.PerspectiveCamera(55, width / height, 0.5, 8000);
    camera.position.set(180, 220, 1050);

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;
    controls.rotateSpeed = 0.55;
    controls.zoomSpeed = 0.9;
    controls.panSpeed = 0.6;
    controls.minDistance = 40;
    controls.maxDistance = 2400;

    // starfield backdrop — cheap, static, pretty
    const starGeo = new THREE.BufferGeometry();
    const starCount = 900;
    const starPos = new Float32Array(starCount * 3);
    for (let i = 0; i < starCount; i++) {
      starPos[i * 3] = (Math.random() - 0.5) * 5000;
      starPos[i * 3 + 1] = (Math.random() - 0.5) * 5000;
      starPos[i * 3 + 2] = (Math.random() - 0.5) * 5000;
    }
    starGeo.setAttribute("position", new THREE.BufferAttribute(starPos, 3));
    const stars = new THREE.Points(
      starGeo,
      new THREE.PointsMaterial({ color: 0x2a3a4f, size: 2.2, sizeAttenuation: false, transparent: true, opacity: 0.55 }),
    );
    const scene = new THREE.Scene();
    scene.add(stars);

    const state = sceneRef.current ?? ({} as NonNullable<typeof sceneRef.current>);
    state.renderer = renderer;
    state.camera = camera;
    state.controls = controls;
    state.scene = scene;
    state.points = null;
    state.lines = null;
    state.nodeInfos = [];
    state.positions = new Float32Array(0);
    state.invIdx = new Map();
    state.edgeIndex = [];
    state.needsRender = true;
    state.raycaster = new THREE.Raycaster();
    state.raycaster.params.Points = { threshold: 6 };
    sceneRef.current = state;

    // render-on-demand: only draw when something changed (camera/hover/data)
    const invalidate = () => {
      state.needsRender = true;
    };
    const tick = () => {
      state.raf = requestAnimationFrame(tick);
      if (controls.update()) invalidate();
      if (!state.needsRender) return;
      state.needsRender = false;
      renderer.render(scene, camera);
    };
    tick();

    const onResize = () => {
      const w = mount.clientWidth || width;
      const h = mount.clientHeight || height;
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h);
      invalidate();
    };
    window.addEventListener("resize", onResize);

    state.cleanup = () => {
      cancelAnimationFrame(state.raf);
      window.removeEventListener("resize", onResize);
      controls.dispose();
      renderer.dispose();
      scene.traverse((obj) => {
        const mesh = obj as THREE.Mesh;
        if (mesh.geometry) mesh.geometry.dispose();
        const mat = mesh.material as THREE.Material | THREE.Material[] | undefined;
        if (Array.isArray(mat)) mat.forEach((m) => m.dispose());
        else mat?.dispose();
      });
      if (renderer.domElement.parentElement === mount) mount.removeChild(renderer.domElement);
    };

    return () => {
      sceneRef.current?.cleanup();
      sceneRef.current = null;
    };
  }, []);

  /* ── layout worker: compute positions when graph changes ── */
  useEffect(() => {
    if (!graph) return;
    const { nodes, edgePairs } = nodeMaps;
    if (nodes.length === 0) return;

    const worker = createWorker();
    let cancelled = false;

    worker.onmessage = (ev: MessageEvent<LayoutDone>) => {
      if (cancelled || ev.data.type !== "layout-done") return;
      const { positions, edges, simMs, clusters } = ev.data;
      setLayoutMs(simMs);
      setClusterLegend(clusters ?? []);
      buildScene(positions, edges, nodes, edgePairs);
      worker.terminate();
    };
    worker.onerror = (e) => {
      if (!cancelled) setError(`Layout worker failed: ${e.message || "unknown error"}`);
      worker.terminate();
    };

    worker.postMessage({
      type: "layout",
      ids: nodes.map((n) => n.id),
      kinds: nodes.map((n) => n.kind),
      paths: nodes.map((n) => n.file_path ?? n.label),
      edgePairs,
    } satisfies WorkerMsg);

    return () => {
      cancelled = true;
      worker.terminate();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [graph]);

  /* ── build THREE objects from static layout ── */
  function buildScene(
    positions: Float32Array,
    edges: Uint32Array,
    nodes: Array<{ id: string; label: string; kind: string }>,
    edgePairs: Array<[number, number]>,
  ) {
    const state = sceneRef.current;
    if (!state) return;
    const { scene } = state;

    // dispose previous graph objects (keep starfield)
    if (state.points) {
      scene.remove(state.points);
      state.points.geometry.dispose();
      (state.points.material as THREE.Material).dispose();
    }
    if (state.lines) {
      scene.remove(state.lines);
      state.lines.geometry.dispose();
      (state.lines.material as THREE.Material).dispose();
    }

    const n = nodes.length;

    // normalize scale into ~[-400, 400]
    let maxR = 1;
    for (let i = 0; i < n; i++) {
      const x = positions[i * 3];
      const y = positions[i * 3 + 1];
      const z = positions[i * 3 + 2];
      const r = Math.sqrt(x * x + y * y + z * z);
      if (r > maxR) maxR = r;
    }
    const scale = 400 / maxR;
    for (let i = 0; i < n * 3; i++) positions[i] *= scale;

    // node colors + sizes
    const colors = new Float32Array(n * 3);
    const sizes = new Float32Array(n);
    const nodeInfos: NodeInfo[] = [];
    const invIdx = new Map<string, number[]>();
    for (let i = 0; i < n; i++) {
      const node = nodes[i];
      const c = colorFor(node.kind, node.label);
      colors[i * 3] = c[0];
      colors[i * 3 + 1] = c[1];
      colors[i * 3 + 2] = c[2];
      sizes[i] = node.kind === "file" ? 7 : node.kind === "symbol" ? 3 : 9;
      nodeInfos.push({ id: node.id, label: node.label, kind: node.kind });
      if (node.kind === "file" && node.label) {
        const base = node.label.includes("/") ? "" : node.label;
        if (base) {
          const arr = invIdx.get(base.toLowerCase());
          if (arr) arr.push(i);
          else invIdx.set(base.toLowerCase(), [i]);
        }
      }
    }

    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
    geo.setAttribute("color", new THREE.BufferAttribute(colors, 3));
    geo.setAttribute("size", new THREE.BufferAttribute(sizes, 1));

    const points = new THREE.Points(
      geo,
      new THREE.PointsMaterial({
        size: 4.2,
        vertexColors: true,
        transparent: true,
        opacity: 0.78,
        sizeAttenuation: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending,
      }),
    );
    scene.add(points);

    // edges as faint filaments
    const linePos = new Float32Array(edges.length * 3);
    for (let i = 0; i < edges.length; i++) {
      const ni = edges[i];
      linePos[i * 3] = positions[ni * 3];
      linePos[i * 3 + 1] = positions[ni * 3 + 1];
      linePos[i * 3 + 2] = positions[ni * 3 + 2];
    }
    const lineGeo = new THREE.BufferGeometry();
    lineGeo.setAttribute("position", new THREE.BufferAttribute(linePos, 3));
    const lines = new THREE.LineSegments(
      lineGeo,
      new THREE.LineBasicMaterial({ color: 0x223449, transparent: true, opacity: 0.08, blending: THREE.AdditiveBlending, depthWrite: false }),
    );
    scene.add(lines);

    state.points = points;
    state.lines = lines;
    state.nodeInfos = nodeInfos;
    state.positions = positions;
    state.invIdx = invIdx;
    state.edgeIndex = edges.length > 0 ? Array.from({ length: edges.length / 2 }, (_, i) => [edges[i * 2], edges[i * 2 + 1]] as [number, number]) : [];
    setStats({ nodes: n, edges: state.edgeIndex.length });
    state.needsRender = true;
  }

  /* ── hover: raycast the points cloud on pointer move (cheap, no loop) ── */
  useEffect(() => {
    const mount = mountRef.current;
    const state = sceneRef.current;
    if (!mount || !state) return;
    const el = state.renderer.domElement;

    const onMove = (ev: PointerEvent) => {
      const rect = el.getBoundingClientRect();
      const ndc = new THREE.Vector2(
        ((ev.clientX - rect.left) / rect.width) * 2 - 1,
        -((ev.clientY - rect.top) / rect.height) * 2 + 1,
      );
      state.raycaster.setFromCamera(ndc, state.camera);
      if (!state.points) return;
      const hits = state.raycaster.intersectObject(state.points, false);
      if (hits.length > 0 && hits[0].index !== undefined) {
        const info = state.nodeInfos[hits[0].index];
        setHover(info ?? null);
        el.style.cursor = info ? "pointer" : "grab";
      } else {
        setHover(null);
        el.style.cursor = "grab";
      }
    };
    const onClick = () => {
      if (hover) setSelected(hover);
    };
    el.addEventListener("pointermove", onMove);
    el.addEventListener("click", onClick);
    return () => {
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("click", onClick);
    };
  }, [hover, graph]);

  const kindLabel = (kind: string) =>
    kind === "file" ? "file" : kind === "symbol" ? "symbol" : kind === "episode" ? "episode" : kind === "fact" ? "fact" : kind === "workspace" ? "workspace" : kind;

  return (
    <div className="page">
      <PageHead prefix="sys.07" title="Code Galaxy" />

      {/* Controls */}
      <div className="card">
        <div className="frow">
          <select
            className="field"
            style={{ width: "auto", minWidth: 160 }}
            value={wsId}
            onChange={(e) => {
              setWsId(e.target.value);
              setSelected(null);
              setHover(null);
            }}
            aria-label="Select workspace"
          >
            {workspaces.map((w) => (
              <option key={w.id} value={w.id}>
                {w.name || w.id}
              </option>
            ))}
          </select>
          {fetchMs !== null && (
            <span style={{ fontSize: "0.75rem", color: "var(--t3)", fontFamily: MONO }}>
              fetch {fetchMs}ms{layoutMs !== null ? ` · layout ${layoutMs}ms` : ""}
            </span>
          )}
          {stats && (
            <span style={{ fontSize: "0.75rem", color: "var(--t3)", fontFamily: MONO }}>
              {stats.nodes.toLocaleString()} nodes · {stats.edges.toLocaleString()} links
            </span>
          )}
          <span style={{ fontSize: "0.72rem", color: "var(--t3)", fontFamily: MONO }}>
            drag rotate · wheel zoom · right-drag pan
          </span>
        </div>
        {error && <div className="msg-err" style={{ marginTop: 8 }}>{error}</div>}
      </div>

      {/* 3D canvas */}
      <div
        className="card"
        style={{ padding: 0, position: "relative", height: 560, overflow: "hidden", borderRadius: 8 }}
      >
        <div ref={mountRef} style={{ position: "absolute", inset: 0 }} />
        {loading && (
          <div
            style={{
              position: "absolute", inset: 0, display: "grid", placeItems: "center",
              background: "rgba(6,9,15,.72)", color: "var(--t2)", fontFamily: MONO, fontSize: "0.85rem",
            }}
          >
            computing galaxy…
          </div>
        )}
        {/* hover chip */}
        {hover && !selected && (
          <div
            style={{
              position: "absolute", top: 12, left: 12, padding: "8px 12px",
              background: "var(--surface)", border: "1px solid var(--border-hi)", borderRadius: 6,
              fontSize: "0.72rem", fontFamily: MONO, pointerEvents: "none", maxWidth: 360,
            }}
          >
            <span style={{ color: "var(--gold)" }}>{hover.label.length > 44 ? `${hover.label.slice(0, 43)}…` : hover.label}</span>
            <span style={{ color: "var(--t3)" }}> · {kindLabel(hover.kind)}</span>
          </div>
        )}
        {/* selection card */}
        {selected && (
          <div
            style={{
              position: "absolute", top: 12, left: 12, padding: "10px 14px", maxWidth: 420,
              background: "var(--surface)", border: "1px solid var(--border-hi)", borderRadius: 6,
              fontFamily: MONO, boxShadow: "0 8px 30px rgba(0,0,0,.5)",
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", gap: 12, alignItems: "baseline" }}>
              <span style={{ color: "var(--t1)", fontWeight: 600, fontSize: "0.8rem" }}>
                {selected.label.length > 46 ? `${selected.label.slice(0, 45)}…` : selected.label}
              </span>
              <button
                type="button"
                onClick={() => setSelected(null)}
                style={{ background: "none", border: "none", color: "var(--t3)", cursor: "pointer", font: "inherit" }}
              >
                ✕
              </button>
            </div>
            <div style={{ color: "var(--cyan)", fontSize: "0.7rem", marginTop: 4 }}>{kindLabel(selected.kind)}</div>
          </div>
        )}
        {/* legend: kind colors + top clusters */}
        <div
          style={{
            position: "absolute", bottom: 10, left: 12, right: 12, display: "flex", gap: "6px 14px", flexWrap: "wrap",
            fontSize: "0.65rem", fontFamily: MONO, color: "var(--t3)", pointerEvents: "none",
          }}
        >
          <span style={{ display: "inline-flex", gap: 4, alignItems: "center" }}>
            <span style={{ width: 7, height: 7, borderRadius: "50%", background: "#5ec4e8", display: "inline-block" }} />files (hue = language)
          </span>
          <span style={{ display: "inline-flex", gap: 4, alignItems: "center" }}>
            <span style={{ width: 7, height: 7, borderRadius: "50%", background: "#3d6b8a", display: "inline-block" }} />symbols
          </span>
          <span style={{ display: "inline-flex", gap: 4, alignItems: "center" }}>
            <span style={{ width: 7, height: 7, borderRadius: "50%", background: "#f0b84a", display: "inline-block" }} />memory
          </span>
          {clusterLegend.slice(0, 6).map((c) => (
            <span key={c.name} style={{ color: "var(--t2)" }}>
              ★ {c.name.length > 22 ? `${c.name.slice(0, 21)}…` : c.name} ({c.count.toLocaleString()})
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}
