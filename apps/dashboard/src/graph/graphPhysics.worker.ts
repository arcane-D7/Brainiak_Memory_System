/// <reference lib="webworker" />
/**
 * Graph physics worker — runs d3-force off the main thread.
 *
 * Protocol:
 *   main → worker: { type: "load", nodes: [{id, x?}], links: [[sourceIdx, targetIdx]], iterations }
 *   worker → main: { type: "tick", positions: Float32Array (x,y pairs, transferable) }
 *   worker → main: { type: "done" }          // simulation settled (alpha < alphaMin)
 *   worker → main: { type: "progress", alpha }
 *   main  → worker: { type: "reheat", alpha }  // resume after filter changes
 *   main  → worker: { type: "stop" }
 */
import { forceSimulation, forceManyBody, forceLink, forceCenter, forceCollide, type SimulationLinkDatum, type SimulationNodeDatum } from "d3-force";

interface WorkerNode extends SimulationNodeDatum {
  id: string;
}

interface WorkerLink extends SimulationLinkDatum<WorkerNode> {
  // source/target are indices resolved by forceLink
}

let nodes: WorkerNode[] = [];
let linkIndex: Array<[number, number]> = [];
let running = false;
let onSettle: (() => void) | null = null;

const simulation = forceSimulation<WorkerNode>()
  .force("charge", forceManyBody<WorkerNode>().strength(-30).distanceMax(600))
  .force(
    "link",
    forceLink<WorkerNode, WorkerLink>([]).distance(40).strength(0.5),
  )
  .force("center", forceCenter())
  .force("collide", forceCollide<WorkerNode>().radius(4))
  .alphaDecay(0.028)
  .velocityDecay(0.35)
  .stop();

function postPositions(alpha: number): void {
  const n = nodes.length;
  const positions = new Float32Array(n * 2);
  for (let i = 0; i < n; i++) {
    positions[i * 2] = nodes[i].x ?? 0;
    positions[i * 2 + 1] = nodes[i].y ?? 0;
  }
  const transfer = [positions.buffer];
  (self as unknown as Worker).postMessage({ type: "tick", positions, alpha }, transfer);
}

// Throttle position posts for large graphs (~30Hz) — the main thread only
// renders when a new buffer arrives, so this caps both sides' work.
let lastPost = 0;

simulation.on("tick", () => {
  if (nodes.length === 0) return;
  const now = performance.now();
  const minFrame = nodes.length > 8000 ? 33 : 16;
  if (now - lastPost < minFrame) return;
  lastPost = now;
  postPositions(simulation.alpha());
});

simulation.on("end", () => {
  running = false;
  postPositions(0);
  (self as unknown as Worker).postMessage({ type: "done" });
  onSettle?.();
  onSettle = null;
});

self.onmessage = (e: MessageEvent) => {
  const msg = e.data;
  if (msg.type === "load") {
    simulation.stop();
    nodes = (msg.nodes as Array<{ id: string; x?: number; y?: number }>).map((n, i) => {
      // deterministic golden-angle spiral — stable layout between reloads
      const golden = Math.PI * (3 - Math.sqrt(5));
      const r = 40 * Math.sqrt(i + 1);
      return {
        id: n.id,
        x: n.x ?? Math.cos(i * golden) * r,
        y: n.y ?? Math.sin(i * golden) * r,
      };
    });
    linkIndex = msg.links as Array<[number, number]>;
    // Drop dangling edges — the backend graph can reference nodes that were
    // filtered out client-side; d3-force throws "node not found" on those.
    const n = nodes.length;
    linkIndex = linkIndex.filter(([s, t]) => s < n && t < n && s !== t);
    // IMPORTANT: set nodes BEFORE links — d3-force resolves index-based link
    // endpoints against the current node array at assignment time.
    simulation.nodes(nodes);
    const linkForce = simulation.force("link") as ReturnType<typeof forceLink<WorkerNode, WorkerLink>>;
    linkForce.links(
      linkIndex.map(([s, t]) => ({ source: s, target: t })),
    );
    simulation.alpha(msg.alpha ?? 1).restart();
    running = true;
    return;
  }
  if (msg.type === "reheat") {
    if (nodes.length === 0) return;
    simulation.alpha(msg.alpha ?? 0.3).restart();
    running = true;
    return;
  }
  if (msg.type === "stop") {
    simulation.stop();
    running = false;
    return;
  }
  if (msg.type === "positions") {
    // one-shot position request (after settle, e.g. resize)
    postPositions(simulation.alpha());
    return;
  }
};

export {};
