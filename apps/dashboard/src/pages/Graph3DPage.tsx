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
import { useNavigate } from "react-router-dom";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { api } from "../api";
import { PageHead } from "../atoms/PageHead";
import { useDashboardStore } from "../stores/useDashboardStore";
import type { GraphData } from "../types";

/* ── palette by extension ── */
const EXT_COLOR: Record<string, [number, number, number]> = {
  ts: [0.37, 0.77, 0.91],
  tsx: [0.37, 0.77, 0.91],
  js: [0.56, 0.64, 0.7],
  jsx: [0.56, 0.64, 0.7],
  rs: [0.94, 0.64, 0.37],
  py: [0.37, 0.81, 0.56],
  go: [0.37, 0.81, 0.56],
  md: [0.72, 0.55, 0.98],
  json: [0.58, 0.64, 0.72],
  toml: [0.58, 0.64, 0.72],
  yml: [0.58, 0.64, 0.72],
  yaml: [0.58, 0.64, 0.72],
  css: [0.91, 0.56, 0.69],
  html: [0.91, 0.84, 0.37],
  sql: [0.94, 0.64, 0.37],
  sh: [0.56, 0.64, 0.7],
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
  nodeCluster: Uint32Array;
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

/** Filter state driving which nodes are rendered. */
interface FilterState {
  /** show symbol nodes (26k+ dust) — OFF by default for performance */
  symbols: boolean;
  /** show memory nodes (episodes/facts/workspaces) */
  memory: boolean;
  /** selected cluster names; empty = all */
  clusters: Set<string>;
  /** when set, only this node + its direct neighbors are visible */
  isolateNodeId: string | null;
}

const DEFAULT_FILTERS: FilterState = {
  symbols: false,
  memory: true,
  clusters: new Set(),
  isolateNodeId: null,
};

/** Above this many visible nodes, activating more requires user consent. */
const HEAVY_THRESHOLD = 25000;

const MONO = "'JetBrains Mono',monospace";

export default function Graph3DPage() {
  const currentWorkspace = useDashboardStore((s) => s.currentWorkspace);
  const setCurrentWorkspace = useDashboardStore((s) => s.setCurrentWorkspace);
  const workspaces = useDashboardStore((s) => s.workspaces);
  const wsId = currentWorkspace;
  const setWsId = setCurrentWorkspace;
  const navigate = useNavigate();

  const mountRef = useRef<HTMLDivElement>(null);
  const [graph, setGraph] = useState<GraphData | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [layoutMs, setLayoutMs] = useState<number | null>(null);
  const [fetchMs, setFetchMs] = useState<number | null>(null);
  const [hover, setHover] = useState<NodeInfo | null>(null);
  const [selected, setSelected] = useState<NodeInfo | null>(null);
  const [stats, setStats] = useState<{ nodes: number; edges: number } | null>(null);
  const [filters, setFilters] = useState<FilterState>(DEFAULT_FILTERS);
  const [showHeavyWarning, setShowHeavyWarning] = useState(false);
  const [pendingHeavy, setPendingHeavy] = useState<FilterState | null>(null);
  // layout result kept outside scene so filters can rebuild cheaply
  const layoutRef = useRef<{
    positions: Float32Array;
    edges: Uint32Array;
    nodeCluster: Uint32Array;
    clusters: Array<{ name: string; count: number }>;
    nodes: Array<{ id: string; label: string; kind: string }>;
    edgePairs: Array<[number, number]>;
    /** visible node index → original index (for highlight lookups) */
    visToOrig: Int32Array | null;
    /** per visible node: neighbor set in VISIBLE space (null = none) */
    visNeighbors: Array<Set<number> | null> | null;
    /** original per-node colors (pre-highlight) in visible order */
    baseColors: Float32Array | null;
  } | null>(null);
  /** mirror of hover state for use inside the scene-closure poll */
  const hoverIdRef = useRef<string | null>(null);
  /** mirror of filters for worker reply closures */
  const filtersRef = useRef<FilterState>(DEFAULT_FILTERS);
  useEffect(() => {
    filtersRef.current = filters;
  }, [filters]);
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
    // idle rotation + interaction state
    autoRotate: boolean;
    pointerDown: boolean;
    rotSpeed: number;
    wheelResume: number | null;
    intro: { from: THREE.Vector3; to: THREE.Vector3; t0: number; dur: number } | null;
    /** last cursor position in NDC — kept for re-raycast while rotating */
    pointerNdc: THREE.Vector2 | null;
    /** poll handle for continuous hover re-raycast */
    hoverPoll: number | null;
    /** hovered visible index (matches nodeInfos space) — drives red highlight */
    highlightIdx: number;
    /** visible node index → original index (for highlight lookups) */
    visToOrig: Int32Array | null;
    /** per visible node: neighbor set in visible space */
    visNeighbors: Array<Set<number> | null> | null;
    /** original per-node colors (pre-highlight) in visible order */
    baseColors: Float32Array | null;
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

    const renderer = new THREE.WebGLRenderer({
      antialias: true,
      alpha: false,
      powerPreference: "high-performance",
    });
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
      new THREE.PointsMaterial({
        color: 0x2a3a4f,
        size: 2.2,
        sizeAttenuation: false,
        transparent: true,
        opacity: 0.55,
      }),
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
    state.autoRotate = true;
    state.pointerDown = false;
    state.rotSpeed = 0.06; // rad/s — a full turn every ~105s
    state.wheelResume = null;
    state.intro = null;
    state.pointerNdc = null;
    state.hoverPoll = null;
    state.highlightIdx = -1;
    state.visToOrig = null;
    state.visNeighbors = null;
    state.baseColors = null;
    sceneRef.current = state;

    // render loop: ALWAYS on (needed for continuous idle rotation + hover
    // feedback), but cheap — the scene is 2 draw calls; damping + rotation
    // are the only per-frame work. User interaction pauses auto-rotation.
    let lastFrame = performance.now();
    const tick = () => {
      state.raf = requestAnimationFrame(tick);
      const now = performance.now();
      const dt = Math.min((now - lastFrame) / 1000, 0.1); // clamp tab-switch jumps
      lastFrame = now;

      if (state.intro) {
        // intro fly-in overrides rotation
        const t = Math.min((now - state.intro.t0) / state.intro.dur, 1);
        const e = 1 - Math.pow(1 - t, 3);
        state.camera.position.lerpVectors(state.intro.from, state.intro.to, e);
        const pm = state.points?.material as THREE.PointsMaterial | undefined;
        const lm = state.lines?.material as THREE.LineBasicMaterial | undefined;
        if (pm) pm.opacity = 0.78 * e;
        if (lm) lm.opacity = 0.08 * e;
        if (t >= 1) state.intro = null;
        state.needsRender = true;
      } else if (state.autoRotate && !state.pointerDown && !hoverIdRef.current) {
        // gentle idle rotation around the galaxy's Y axis — paused while a
        // node is hovered so the tooltip stays readable over its star
        const group = state.points;
        const lines = state.lines;
        if (group) group.rotation.y += state.rotSpeed * dt;
        if (lines) lines.rotation.y += state.rotSpeed * dt;
        state.needsRender = true;
      }

      if (controls.update()) state.needsRender = true;
      if (!state.needsRender) return;
      state.needsRender = false;
      renderer.render(scene, camera);
    };
    tick();

    // continuous re-raycast: while the galaxy rotates under a stationary
    // cursor, keep hit-testing so hover follows the stars, not the mouse.
    state.hoverPoll = window.setInterval(() => {
      const ndc = state.pointerNdc;
      if (!ndc || state.pointerDown || state.intro) return;
      state.raycaster.setFromCamera(ndc, state.camera);
      if (!state.points) return;
      const hits = state.raycaster.intersectObject(state.points, false);
      const info =
        hits.length > 0 && hits[0].index !== undefined
          ? (state.nodeInfos[hits[0].index] ?? null)
          : null;
      if ((info?.id ?? null) !== (hoverIdRef.current ?? null)) {
        hoverIdRef.current = info?.id ?? null;
        setHover(info);
        state.renderer.domElement.style.cursor = info ? "pointer" : "grab";
        state.needsRender = true;
      }
    }, 120);

    const onResize = () => {
      const w = mount.clientWidth || width;
      const h = mount.clientHeight || height;
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h);
    };
    window.addEventListener("resize", onResize);

    // pause auto-rotation while the user interacts
    const dom = renderer.domElement;
    const onPointerDown = () => {
      state.pointerDown = true;
    };
    const onPointerUp = () => {
      state.pointerDown = false;
    };
    const onWheel = () => {
      // wheel zoom: brief pause so zoom is precise
      state.autoRotate = false;
      if (state.wheelResume) clearTimeout(state.wheelResume);
      state.wheelResume = window.setTimeout(() => {
        state.autoRotate = true;
      }, 2500);
    };
    dom.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("pointerup", onPointerUp);
    dom.addEventListener("wheel", onWheel, { passive: true });

    state.cleanup = () => {
      cancelAnimationFrame(state.raf);
      if (state.hoverPoll) clearInterval(state.hoverPoll);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("pointerup", onPointerUp);
      dom.removeEventListener("pointerdown", onPointerDown);
      dom.removeEventListener("wheel", onWheel);
      if (state.wheelResume) clearTimeout(state.wheelResume);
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
      const { positions, edges, nodeCluster, simMs, clusters } = ev.data;
      setLayoutMs(simMs);
      layoutRef.current = {
        positions,
        edges,
        nodeCluster,
        clusters,
        nodes,
        edgePairs,
        visToOrig: null,
        visNeighbors: null,
        baseColors: null,
      };
      setClusterLegend(clusters ?? []);
      // scene effect may mount after this reply in React StrictMode remounts —
      // retry briefly instead of dropping the layout
      const tryBuild = (attempt: number) => {
        if (cancelled) return;
        if (sceneRef.current || attempt > 40) {
          buildScene(positions, edges, nodeCluster, clusters, nodes, filtersRef.current, edgePairs);
          startIntroAnimation();
        } else {
          setTimeout(() => tryBuild(attempt + 1), 50);
        }
      };
      tryBuild(0);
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

  /* ── build THREE objects from static layout, honoring filters ── */
  function buildScene(
    positions: Float32Array,
    edges: Uint32Array,
    nodeCluster: Uint32Array,
    clusters: Array<{ name: string; count: number }>,
    nodes: Array<{ id: string; label: string; kind: string }>,
    f: FilterState,
    edgePairs: Array<[number, number]> = [],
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
    const clusterIndexOf = new Map(clusters.map((c, i) => [c.name, i]));

    // neighbor sets for isolate mode (node index → connected indices)
    let neighborOf: Map<number, Set<number>> | null = null;
    let isolateIdx = -1;
    if (f.isolateNodeId) {
      isolateIdx = nodes.findIndex((nd) => nd.id === f.isolateNodeId);
      if (isolateIdx >= 0) {
        neighborOf = new Map();
        for (const [s, t] of edgePairs) {
          if (s < n && t < n) {
            if (!neighborOf.has(s)) neighborOf.set(s, new Set());
            if (!neighborOf.has(t)) neighborOf.set(t, new Set());
            neighborOf.get(s)!.add(t);
            neighborOf.get(t)!.add(s);
          }
        }
      }
    }

    // visibility mask from filters
    const visible = new Uint8Array(n);
    let visibleCount = 0;
    for (let i = 0; i < n; i++) {
      const kind = nodes[i].kind;
      let ok: boolean;
      if (kind === "symbol") ok = f.symbols;
      else if (kind === "file") ok = true;
      else ok = f.memory;
      if (ok && kind === "file" && f.clusters.size > 0) {
        const ci = nodeCluster[i];
        ok = ci !== 0xffffffff && f.clusters.has(clusters[ci]?.name ?? "");
      }
      if (ok && isolateIdx >= 0 && neighborOf) {
        // isolate mode: keep only the node itself + direct neighbors;
        // isolate overrides kind filters so the context is always visible
        ok = i === isolateIdx || neighborOf.get(isolateIdx)?.has(i) === true;
      }
      if (ok) {
        visible[i] = 1;
        visibleCount++;
      }
    }

    // compact positions for visible nodes only
    const vPositions = new Float32Array(visibleCount * 3);
    const remap = new Int32Array(n).fill(-1);
    let vi = 0;
    for (let i = 0; i < n; i++) {
      if (!visible[i]) continue;
      remap[i] = vi;
      vPositions[vi * 3] = positions[i * 3];
      vPositions[vi * 3 + 1] = positions[i * 3 + 1];
      vPositions[vi * 3 + 2] = positions[i * 3 + 2];
      vi++;
    }

    // node colors
    const colors = new Float32Array(visibleCount * 3);
    const nodeInfos: NodeInfo[] = [];
    const invIdx = new Map<string, number[]>();
    for (let i = 0; i < n; i++) {
      const v = remap[i];
      if (v < 0) continue;
      const node = nodes[i];
      const c = colorFor(node.kind, node.label);
      colors[v * 3] = c[0];
      colors[v * 3 + 1] = c[1];
      colors[v * 3 + 2] = c[2];
      nodeInfos[v] = { id: node.id, label: node.label, kind: node.kind };
      if (node.kind === "file" && node.label) {
        const base = node.label.includes("/") ? "" : node.label;
        if (base) {
          const arr = invIdx.get(base.toLowerCase());
          if (arr) arr.push(v);
          else invIdx.set(base.toLowerCase(), [v]);
        }
      }
    }

    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.BufferAttribute(vPositions, 3));
    geo.setAttribute("color", new THREE.BufferAttribute(colors, 3));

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

    // edges as faint filaments — only between visible endpoints
    const linePosArr: number[] = [];
    for (let i = 0; i < edges.length; i += 2) {
      const a = remap[edges[i]];
      const b = remap[edges[i + 1]];
      if (a < 0 || b < 0) continue;
      linePosArr.push(
        vPositions[a * 3],
        vPositions[a * 3 + 1],
        vPositions[a * 3 + 2],
        vPositions[b * 3],
        vPositions[b * 3 + 1],
        vPositions[b * 3 + 2],
      );
    }
    const linePos = new Float32Array(linePosArr);
    const lineGeo = new THREE.BufferGeometry();
    lineGeo.setAttribute("position", new THREE.BufferAttribute(linePos, 3));
    const lines = new THREE.LineSegments(
      lineGeo,
      new THREE.LineBasicMaterial({
        color: 0x223449,
        transparent: true,
        opacity: 0.08,
        blending: THREE.AdditiveBlending,
        depthWrite: false,
      }),
    );
    scene.add(lines);

    state.points = points;
    state.lines = lines;
    state.nodeInfos = nodeInfos;
    state.positions = vPositions;
    state.invIdx = invIdx;
    state.edgeIndex = [];
    state.baseColors = colors.slice();
    state.highlightIdx = -1;
    // visibility remap + neighbor sets in visible space for hover highlight
    {
      const visToOrig = new Int32Array(visibleCount);
      let vi2 = 0;
      for (let i = 0; i < n; i++) {
        if (remap[i] >= 0) visToOrig[vi2++] = i;
      }
      const origNeighbors: Array<Set<number> | null> = new Array(n).fill(null);
      for (const [s, t] of edgePairs) {
        if (s < n && t < n) {
          if (!origNeighbors[s]) origNeighbors[s] = new Set();
          if (!origNeighbors[t]) origNeighbors[t] = new Set();
          origNeighbors[s]!.add(t);
          origNeighbors[t]!.add(s);
        }
      }
      const visNeighbors: Array<Set<number> | null> = new Array(visibleCount).fill(null);
      for (let v = 0; v < visibleCount; v++) {
        const set = origNeighbors[visToOrig[v]];
        if (!set) continue;
        const visSet = new Set<number>();
        for (const o of set) {
          const vo = remap[o];
          if (vo >= 0) visSet.add(vo);
        }
        visNeighbors[v] = visSet;
      }
      state.visToOrig = visToOrig;
      state.visNeighbors = visNeighbors;
    }
    setStats({ nodes: visibleCount, edges: linePosArr.length / 6 });
    state.needsRender = true;
  }

  /* ── intro animation: camera fly-in + material fade (runs once, ~1.6s) ── */
  // Driven by the main render loop via state.intro — no separate rAF chain.
  function startIntroAnimation() {
    const state = sceneRef.current;
    if (!state) return;
    state.intro = {
      from: new THREE.Vector3(900, 700, 2600),
      to: new THREE.Vector3(180, 220, 1050),
      t0: performance.now(),
      dur: 1600,
    };
    state.needsRender = true;
  }

  /* ── hover highlight: red node + neighbors, dimmed rest ── */
  const RED: [number, number, number] = [1.0, 0.22, 0.18];
  function applyHighlight(state: NonNullable<typeof sceneRef.current>, visIdx: number) {
    if (state.highlightIdx === visIdx) return; // nothing changed
    state.highlightIdx = visIdx;
    const colors = state.points?.geometry.getAttribute("color") as
      | THREE.BufferAttribute
      | undefined;
    const base = state.baseColors;
    const neighbors = state.visNeighbors;
    if (!colors || !base) return;
    const arr = colors.array as Float32Array;
    const count = arr.length / 3;
    if (visIdx < 0) {
      // restore all
      for (let i = 0; i < count * 3; i++) arr[i] = base[i];
    } else {
      const related = neighbors?.[visIdx];
      for (let i = 0; i < count; i++) {
        if (i === visIdx) {
          // hovered node: saturated red
          arr[i * 3] = RED[0];
          arr[i * 3 + 1] = RED[1];
          arr[i * 3 + 2] = RED[2];
        } else if (related?.has(i)) {
          // direct neighbor: warm red-orange
          arr[i * 3] = 1.0;
          arr[i * 3 + 1] = 0.45;
          arr[i * 3 + 2] = 0.3;
        } else {
          // everyone else: dim hard (additive blending stacks overlap, so go low)
          arr[i * 3] = base[i * 3] * 0.05;
          arr[i * 3 + 1] = base[i * 3 + 1] * 0.05;
          arr[i * 3 + 2] = base[i * 3 + 2] * 0.05;
        }
      }
    }
    colors.needsUpdate = true;
    state.needsRender = true;
  }

  /* ── filter application with heavy-graph consent gate ── */
  const estimateVisible = (f: FilterState): number => {
    const L = layoutRef.current;
    if (!L) return 0;
    // isolate mode: node + direct neighbors only (bounded, no warning needed)
    if (f.isolateNodeId) {
      const idx = L.nodes.findIndex((nd) => nd.id === f.isolateNodeId);
      if (idx < 0) return 0;
      let count = 1;
      for (const [s, t] of L.edgePairs) {
        if (s === idx && t < L.nodes.length) count++;
        else if (t === idx && s < L.nodes.length) count++;
      }
      return count;
    }
    let count = 0;
    const clusterOk =
      f.clusters.size === 0
        ? () => true
        : (ci: number) => ci !== 0xffffffff && f.clusters.has(L.clusters[ci]?.name ?? "");
    for (let i = 0; i < L.nodes.length; i++) {
      const kind = L.nodes[i].kind;
      if (kind === "symbol") {
        if (f.symbols) count++;
      } else if (kind === "file") {
        if (clusterOk(L.nodeCluster[i])) count++;
      } else if (f.memory) count++;
    }
    return count;
  };

  const applyFilters = (next: FilterState) => {
    const visible = estimateVisible(next);
    const currentVisible = stats?.nodes ?? 0;
    // warn when the change would push us above the threshold from below
    if (visible > HEAVY_THRESHOLD && currentVisible <= HEAVY_THRESHOLD) {
      setPendingHeavy(next);
      setShowHeavyWarning(true);
      return;
    }
    setFilters(next);
    const L = layoutRef.current;
    if (L) buildScene(L.positions, L.edges, L.nodeCluster, L.clusters, L.nodes, next, L.edgePairs);
  };

  const confirmHeavy = () => {
    if (pendingHeavy) {
      setFilters(pendingHeavy);
      const L = layoutRef.current;
      if (L)
        buildScene(
          L.positions,
          L.edges,
          L.nodeCluster,
          L.clusters,
          L.nodes,
          pendingHeavy,
          L.edgePairs,
        );
    }
    setShowHeavyWarning(false);
    setPendingHeavy(null);
  };

  /* ── hover: raycast on pointer move + visual highlight of hovered node ── */
  useEffect(() => {
    hoverIdRef.current = hover?.id ?? null;
    const mount = mountRef.current;
    const state = sceneRef.current;
    if (!mount || !state) return;
    const el = state.renderer.domElement;

    // visual highlight: enlarge the hovered point + red-tint neighbors, dim rest
    const pm = state.points?.material as THREE.PointsMaterial | undefined;
    if (pm) pm.size = hover ? 6.5 : 4.2;
    if (hover) {
      const visIdx = state.nodeInfos.findIndex((n) => n?.id === hover.id);
      applyHighlight(state, visIdx);
    } else {
      applyHighlight(state, -1);
    }

    const onMove = (ev: PointerEvent) => {
      const rect = el.getBoundingClientRect();
      const ndc = new THREE.Vector2(
        ((ev.clientX - rect.left) / rect.width) * 2 - 1,
        -((ev.clientY - rect.top) / rect.height) * 2 + 1,
      );
      state.raycaster.setFromCamera(ndc, state.camera);
      if (!state.points) return;
      const hits = state.raycaster.intersectObject(state.points, false);
      const prev = hover?.id ?? null;
      let next: NodeInfo | null = null;
      if (hits.length > 0 && hits[0].index !== undefined) {
        next = state.nodeInfos[hits[0].index] ?? null;
      }
      if ((next?.id ?? null) !== prev) {
        setHover(next);
        el.style.cursor = next ? "pointer" : "grab";
      }
      // remember cursor NDC for continuous re-raycast while the galaxy rotates
      state.pointerNdc = ndc;
      state.needsRender = true;
    };
    const onLeave = () => {
      setHover(null);
      state.pointerNdc = null;
      state.needsRender = true;
    };
    const onClick = () => {
      if (hover) setSelected(hover);
    };
    el.addEventListener("pointermove", onMove);
    el.addEventListener("pointerleave", onLeave);
    el.addEventListener("click", onClick);
    return () => {
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("pointerleave", onLeave);
      el.removeEventListener("click", onClick);
    };
  }, [hover, graph]);

  const kindLabel = (kind: string) =>
    kind === "file"
      ? "file"
      : kind === "symbol"
        ? "symbol"
        : kind === "episode"
          ? "episode"
          : kind === "fact"
            ? "fact"
            : kind === "workspace"
              ? "workspace"
              : kind;

  /** Search term that scopes Memory Browser to this node's context: the file
   *  basename for files (memories often mention the filename), the label
   *  otherwise. */
  const memoryQueryFor = (n: NodeInfo): string => {
    if (n.kind === "file" && n.label) {
      // backend labels may be absolute paths with either separator
      const i = Math.max(n.label.lastIndexOf("/"), n.label.lastIndexOf("\\"));
      const base = i >= 0 ? n.label.slice(i + 1) : n.label;
      // strip extension — "auth.service" matches better than "auth.service.ts"
      const dot = base.lastIndexOf(".");
      return dot > 0 ? base.slice(0, dot) : base;
    }
    return n.label;
  };

  return (
    <div className="animate-[fadein_0.22s_ease-out]">
      <PageHead prefix="sys.07" title="Code Galaxy" />

      {/* Controls */}
      <div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
        <div className="flex flex-wrap items-center gap-2">
          <select
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-auto min-w-[160px]" value={wsId}
onChange={(e) => {
setWsId(e.target.value);
setSelected(null);
setHover(null);
setFilters(DEFAULT_FILTERS);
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

        {/* Filters */}
        <div className="flex flex-wrap gap-2 mt-3 items-center">
          <label
            style={{
              display: "inline-flex",
              gap: 6,
              alignItems: "center",
              fontSize: "0.72rem",
              fontFamily: MONO,
              cursor: "pointer",
              color: "var(--t2)",
            }}
          >
            <input
              type="checkbox"
              checked={filters.symbols}
              onChange={(e) => applyFilters({ ...filters, symbols: e.target.checked })}
            />
            symbols
          </label>
          <label
            style={{
              display: "inline-flex",
              gap: 6,
              alignItems: "center",
              fontSize: "0.72rem",
              fontFamily: MONO,
              cursor: "pointer",
              color: "var(--t2)",
            }}
          >
            <input
              type="checkbox"
              checked={filters.memory}
              onChange={(e) => applyFilters({ ...filters, memory: e.target.checked })}
            />
            memory
          </label>
          <span style={{ fontSize: "0.68rem", color: "var(--t3)", fontFamily: MONO }}>
            clusters:
          </span>
          {clusterLegend.slice(0, 6).map((c) => (
            <label
              key={c.name}
              style={{
                display: "inline-flex",
                gap: 5,
                alignItems: "center",
                fontSize: "0.7rem",
                fontFamily: MONO,
                cursor: "pointer",
                color:
                  filters.clusters.size === 0 || filters.clusters.has(c.name)
                    ? "var(--t1)"
                    : "var(--t3)",
              }}
            >
              <input
                type="checkbox"
                checked={filters.clusters.size === 0 || filters.clusters.has(c.name)}
                onChange={(e) => {
                  const next = new Set(filters.clusters);
                  // empty set = all shown; first uncheck switches to explicit selection
                  if (filters.clusters.size === 0) {
                    for (const cl of clusterLegend) next.add(cl.name);
                  }
                  if (e.target.checked) next.add(c.name);
                  else next.delete(c.name);
                  applyFilters({ ...filters, clusters: next });
                }}
              />
              {c.name.length > 18 ? `${c.name.slice(0, 17)}…` : c.name}
            </label>
          ))}
          {(filters.symbols !== DEFAULT_FILTERS.symbols ||
            filters.clusters.size > 0 ||
            !filters.memory ||
            filters.isolateNodeId) && (
            <button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none px-2.5 py-0.5 text-[0.7rem]" onClick={() => applyFilters({ ...DEFAULT_FILTERS, clusters: new Set() })}
            >
              reset filters
            </button>
          )}
        </div>
        {error && (
          <div className="text-[var(--danger)] text-[0.8rem] py-1.5 mt-2" >
            {error}
          </div>
        )}
      </div>

      {/* heavy-graph consent modal */}
      {showHeavyWarning && (
        <div
          style={{
            position: "fixed",
            inset: 0,
            zIndex: 1000,
            display: "grid",
            placeItems: "center",
            background: "rgba(0,0,0,.55)",
            backdropFilter: "blur(3px)",
          }}
          role="dialog"
          aria-modal="true"
          aria-label="Heavy graph warning"
        >
          <div
            style={{
              background: "var(--surface)",
              border: "1px solid var(--border-hi)",
              borderRadius: 10,
              padding: "22px 26px",
              maxWidth: 440,
              boxShadow: "0 16px 60px rgba(0,0,0,.6)",
              fontFamily: MONO,
            }}
          >
            <div className="text-amber font-bold text-[0.9rem] mb-2.5">
              ⚠ Heavy graph ahead
            </div>
            <div className="text-muted-foreground text-[0.78rem] leading-relaxed mb-3.5">
              Your filter selection would render{" "}
              <span className="text-gold font-bold">
                {pendingHeavy ? estimateVisible(pendingHeavy).toLocaleString() : "?"} nodes
              </span>{" "}
              at once. Large graphs may consume significant GPU & memory and feel less responsive on
              modest hardware.
            </div>
            <div className="flex gap-2.5 justify-end">
              <button
                type="button"
                className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
                onClick={() => {
                  setShowHeavyWarning(false);
                  setPendingHeavy(null);
                }}
              >
                Cancel
              </button>
              <button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none border-[var(--amber)] text-amber" onClick={confirmHeavy}
              >
                Render anyway
              </button>
            </div>
          </div>
        </div>
      )}

      {/* 3D canvas */}
      <div
className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] p-0 relative h-[560px] overflow-hidden rounded-lg"  >
        <div ref={mountRef} className="absolute inset-0"/>
        {loading && (
          <div
            style={{
              position: "absolute",
              inset: 0,
              display: "grid",
              placeItems: "center",
              background: "rgba(6,9,15,.72)",
              color: "var(--t2)",
              fontFamily: MONO,
              fontSize: "0.85rem",
            }}
          >
            computing galaxy…
          </div>
        )}
        {/* hover tooltip with actions */}
        {hover && !selected && (
          <div
            style={{
              position: "absolute",
              top: 12,
              left: 12,
              padding: "10px 14px",
              background: "var(--surface)",
              border: "1px solid var(--border-hi)",
              borderRadius: 6,
              fontSize: "0.72rem",
              fontFamily: MONO,
              maxWidth: 400,
              boxShadow: "0 8px 30px rgba(0,0,0,.5)",
            }}
          >
            <div className="flex justify-between gap-3.5 items-baseline">
              <span className="text-gold font-semibold">
                {hover.label.length > 44 ? `${hover.label.slice(0, 43)}…` : hover.label}
              </span>
              <span className="text-[var(--t3)] shrink-0">{kindLabel(hover.kind)}</span>
            </div>
            {hover.kind === "memory" && (
              <div className="flex gap-2 mt-2">
                <button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none px-[10px] py-[3px] text-[0.68rem]" onClick={() => navigate(`/memory?q=${encodeURIComponent(hover.label)}`)}
                >
                  open in Memory Browser →
                </button>
              </div>
            )}
            {hover.kind !== "memory" && (
              <div className="flex gap-2 mt-2 flex-wrap">
                <button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none px-[10px] py-[3px] text-[0.68rem]" onClick={() => navigate(`/memory?q=${encodeURIComponent(memoryQueryFor(hover))}`)}
                >
                  memories about this →
                </button>
                <button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none px-[10px] py-[3px] text-[0.68rem]" onClick={() => setSelected(hover)}
                >
                  details
                </button>
                <button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none px-[10px] py-[3px] text-[0.68rem]" onClick={() => {
// select + isolate in one action: the pinned card appears
// with the "show everything" escape hatch
setSelected(hover);
applyFilters({ ...filters, isolateNodeId: hover.id });
                  }}
                >
                  isolate
                </button>
              </div>
            )}
          </div>
        )}
        {/* selection card — pinned on click, keeps action buttons visible */}
        {selected &&
          (() => {
            const isolated = filters.isolateNodeId === selected.id;
            return (
              <div
                style={{
                  position: "absolute",
                  top: 12,
                  left: 12,
                  padding: "10px 14px",
                  maxWidth: 420,
                  background: "var(--surface)",
                  border: "1px solid var(--border-hi)",
                  borderRadius: 6,
                  fontFamily: MONO,
                  boxShadow: "0 8px 30px rgba(0,0,0,.5)",
                }}
              >
                <div className="flex justify-between gap-3 items-baseline">
                  <span className="text-foreground font-semibold text-[0.8rem]">
                    {selected.label.length > 46
                      ? `${selected.label.slice(0, 45)}…`
                      : selected.label}
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      if (filters.isolateNodeId) applyFilters({ ...filters, isolateNodeId: null });
                      setSelected(null);
                    }}
                    style={{
                      background: "none",
                      border: "none",
                      color: "var(--t3)",
                      cursor: "pointer",
                      font: "inherit",
                    }}
                  >
                    ✕
                  </button>
                </div>
                <div className="text-cyan text-[0.7rem] mt-1">
                  {kindLabel(selected.kind)}
                </div>
                <div className="flex gap-2 mt-2.5 flex-wrap">
                  {selected.kind === "memory" ? (
                    <button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none px-[10px] py-[3px] text-[0.68rem]" onClick={() => navigate(`/memory?q=${encodeURIComponent(selected.label)}`)}
                    >
                      open in Memory Browser →
                    </button>
                  ) : (
                    <button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none px-[10px] py-[3px] text-[0.68rem]" onClick={() =>
navigate(`/memory?q=${encodeURIComponent(memoryQueryFor(selected))}`)
                      }
                    >
                      memories about this →
                    </button>
                  )}
                  <button
                    type="button"
                    className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
                    style={{
                      padding: "3px 10px",
                      fontSize: "0.68rem",
                      ...(isolated ? { borderColor: "var(--amber)", color: "var(--amber)" } : {}),
                    }}
                    onClick={() =>
                      applyFilters({ ...filters, isolateNodeId: isolated ? null : selected.id })
                    }
                  >
                    {isolated ? "show everything" : "isolate connections"}
                  </button>
                </div>
              </div>
            );
          })()}
        {/* legend: kind colors + top clusters */}
        <div
          style={{
            position: "absolute",
            bottom: 10,
            left: 12,
            right: 12,
            display: "flex",
            gap: "6px 14px",
            flexWrap: "wrap",
            fontSize: "0.65rem",
            fontFamily: MONO,
            color: "var(--t3)",
            pointerEvents: "none",
          }}
        >
          <span className="inline-flex gap-1 items-center">
            <span className="w-[7px] h-[7px] rounded-[50px] bg-[#5ec4e8] inline-block"/>
            files (hue = language)
          </span>
          <span className="inline-flex gap-1 items-center">
            <span className="w-[7px] h-[7px] rounded-[50px] bg-[#3d6b8a] inline-block"/>
            symbols
          </span>
          <span className="inline-flex gap-1 items-center">
            <span className="w-[7px] h-[7px] rounded-[50px] bg-[#f0b84a] inline-block"/>
            memory
          </span>
          {clusterLegend.slice(0, 6).map((c) => (
            <span key={c.name} className="text-muted-foreground">
              ★ {c.name.length > 22 ? `${c.name.slice(0, 21)}…` : c.name} (
              {c.count.toLocaleString()})
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}
