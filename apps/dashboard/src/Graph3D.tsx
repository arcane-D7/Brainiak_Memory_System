/**
 * Graph2D — Obsidian-style knowledge graph using force-graph (2D Canvas)
 *
 * Replaced 3d-force-graph (WebGL) with force-graph (Canvas2D) for:
 *  1. No WebGL GPU sub-process          — eliminates GPU RAM overhead
 *  2. ~1.3 MB smaller bundle            — removed three.js + 3d-force-graph
 *  3. Full interactivity always on      — zoom, pan, drag, hover, click work
 *  4. autoPauseRedraw (default true)    — canvas redraw stops when physics
 *                                         settles → ~0% CPU when static
 *  5. graph.resumeAnimation()           — safe redraw trigger in force-graph
 *  6. Fake-3D sphere via radial gradient — visually richer than flat circles
 *  7. nodePointerAreaPaint              — precise hit detection area
 *
 * Key API (force-graph):
 *   .nodeCanvasObject(fn(node, ctx, scale))     custom node drawing
 *   .nodePointerAreaPaint(fn(node, color, ctx)) hit-test area
 *   .centerAt(x, y, ms) / .zoom(k, ms)         programmatic navigation
 *   .zoomToFit(ms, padding)                     fit all nodes
 *   .resumeAnimation()                          re-enable redraw loop
 *   autoPauseRedraw: true (default)             safe perf opt, NOT freezing
 */

import ForceGraph from "force-graph";
import { useCallback, useEffect, useRef, useState } from "react";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------
export interface G3Node {
	id: string;
	label: string;
	node_type: string;
	summary?: string;
	file_path?: string;
	metadata?: Record<string, unknown>;
	// injected by force-graph at runtime
	x?: number;
	y?: number;
}

export interface G3Edge {
	source_id: string;
	target_id: string;
	edge_type: string;
	weight?: number;
	// convenience aliases used internally
	source?: string | G3Node;
	target?: string | G3Node;
}

// ---------------------------------------------------------------------------
// Color palette — matches the main.tsx design tokens
// ---------------------------------------------------------------------------
const TYPE_COLOR: Record<string, string> = {
	file: "#5fcf8f", // accent sage
	function: "#5ec4e8", // Brainiac cyan
	class: "#b78cfa", // violet
	module: "#fbbf24", // amber / gold
	type: "#f87171", // rose-red
	variable: "#94a3b8", // slate
	enum: "#fb923c", // orange
	trait: "#a78bfa", // purple
	impl: "#67e8f9", // light cyan
	struct: "#86efac", // light green
	concept: "#fde68a", // light yellow
	workspace: "#e2e8f0", // near-white
};
const DEFAULT_COLOR = "#64748b";
function nodeColor(type: string): string {
	return TYPE_COLOR[type] ?? DEFAULT_COLOR;
}

// Dim colour for non-highlighted state
// ---------------------------------------------------------------------------
// Node detail modal
// ---------------------------------------------------------------------------
function humanizeType(t: string): string {
	const map: Record<string, string> = {
		file: "Source File",
		function: "Function",
		class: "Class",
		module: "Module",
		type: "Type Alias",
		variable: "Variable",
		enum: "Enum",
		trait: "Trait",
		impl: "Implementation",
		struct: "Struct",
		concept: "Concept",
		workspace: "Workspace Root",
	};
	return map[t] ?? t;
}

interface NodeModalProps {
	node: G3Node;
	allNodes: G3Node[];
	allEdges: G3Edge[];
	onClose: () => void;
	onNavigate: (id: string) => void;
}

function NodeModal({
	node,
	allNodes,
	allEdges,
	onClose,
	onNavigate,
}: NodeModalProps) {
	const nodeMap = Object.fromEntries(allNodes.map((n) => [n.id, n]));

	// Find directly connected neighbours
	const connected: Array<{ node: G3Node; rel: string; dir: "in" | "out" }> = [];
	for (const e of allEdges) {
		const srcId =
			typeof e.source === "object"
				? (e.source as G3Node).id
				: (e.source_id ?? e.source);
		const tgtId =
			typeof e.target === "object"
				? (e.target as G3Node).id
				: (e.target_id ?? e.target);
		if (srcId === node.id && nodeMap[tgtId as string]) {
			connected.push({
				node: nodeMap[tgtId as string],
				rel: e.edge_type,
				dir: "out",
			});
		} else if (tgtId === node.id && nodeMap[srcId as string]) {
			connected.push({
				node: nodeMap[srcId as string],
				rel: e.edge_type,
				dir: "in",
			});
		}
	}

	// Sort connected by relevance (in-edges first, then alphabetic)
	connected.sort((a, b) => {
		if (a.dir !== b.dir) return a.dir === "in" ? -1 : 1;
		return a.node.label.localeCompare(b.node.label);
	});

	const color = nodeColor(node.node_type);

	return (
		// biome-ignore lint/a11y/noStaticElementInteractions: modal overlay needs click-to-close
		<div
			role="presentation"
			tabIndex={-1}
			onClick={(e) => {
				if (e.target === e.currentTarget) onClose();
			}}
			onKeyDown={(e) => {
				if (e.key === "Escape") onClose();
			}}
			style={{
				position: "fixed",
				inset: 0,
				zIndex: 999,
				background: "oklch(0% 0 0 / 0.72)",
				display: "flex",
				alignItems: "center",
				justifyContent: "center",
				backdropFilter: "blur(4px)",
			}}
		>
			<div
				style={{
					background: "oklch(15% 0.009 210)",
					border: `1px solid ${color}44`,
					borderRadius: 10,
					padding: "24px 28px",
					width: 560,
					maxWidth: "90vw",
					maxHeight: "80vh",
					overflowY: "auto",
					boxShadow: `0 0 40px ${color}22, 0 4px 32px oklch(0% 0 0 / 0.5)`,
				}}
			>
				{/* Header */}
				<div
					style={{
						display: "flex",
						alignItems: "flex-start",
						justifyContent: "space-between",
						marginBottom: 16,
					}}
				>
					<div>
						<div
							style={{
								display: "inline-block",
								padding: "2px 10px",
								borderRadius: 4,
								background: `${color}22`,
								color,
								fontSize: "0.69rem",
								fontWeight: 700,
								letterSpacing: "0.08em",
								textTransform: "uppercase",
								marginBottom: 8,
							}}
						>
							{humanizeType(node.node_type)}
						</div>
						<h2
							style={{
								fontSize: "1.05rem",
								fontWeight: 700,
								color: "var(--t1)",
								fontFamily: "'JetBrains Mono', monospace",
								wordBreak: "break-all",
							}}
						>
							{node.label}
						</h2>
					</div>
					<button
						type="button"
						onClick={onClose}
						style={{
							background: "transparent",
							border: "none",
							color: "var(--t3)",
							cursor: "pointer",
							fontSize: "1.2rem",
							padding: 4,
							marginLeft: 16,
							flexShrink: 0,
						}}
					>
						✕
					</button>
				</div>

				{/* Summary */}
				{node.summary && (
					<div
						style={{
							background: "oklch(10% 0.008 210)",
							borderRadius: 6,
							padding: "10px 14px",
							marginBottom: 16,
							fontSize: "0.82rem",
							color: "var(--t2)",
							lineHeight: 1.65,
							border: "1px solid var(--border)",
						}}
					>
						{node.summary}
					</div>
				)}

				{/* File path */}
				{node.file_path && (
					<div style={{ marginBottom: 14 }}>
						<div
							style={{
								fontSize: "0.67rem",
								letterSpacing: "0.1em",
								textTransform: "uppercase",
								color: "var(--t3)",
								marginBottom: 4,
								fontWeight: 600,
							}}
						>
							Source file
						</div>
						<code
							style={{
								fontSize: "0.76rem",
								color: "var(--accent)",
								wordBreak: "break-all",
							}}
						>
							{node.file_path}
						</code>
					</div>
				)}

				{/* Connected nodes */}
				{connected.length > 0 && (
					<div>
						<div
							style={{
								fontSize: "0.67rem",
								letterSpacing: "0.1em",
								textTransform: "uppercase",
								color: "var(--t3)",
								marginBottom: 10,
								fontWeight: 600,
							}}
						>
							Connected nodes ({connected.length})
						</div>
						<div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
							{connected.slice(0, 20).map((c, i) => {
								const cColor = nodeColor(c.node.node_type);
								return (
									<button
										type="button"
										// biome-ignore lint/suspicious/noArrayIndexKey: connected nodes are stable
										key={i}
										onClick={() => onNavigate(c.node.id)}
										style={{
											display: "flex",
											alignItems: "center",
											gap: 10,
											padding: "7px 12px",
											borderRadius: 6,
											background: "oklch(12% 0.008 210)",
											border: "1px solid var(--border)",
											cursor: "pointer",
											transition: "border-color 0.15s, background 0.15s",
											textAlign: "left",
											width: "100%",
											fontFamily: "inherit",
											fontSize: "inherit",
											color: "inherit",
										}}
										onMouseEnter={(e) => {
											(e.currentTarget as HTMLElement).style.borderColor =
												`${cColor}66`;
											(e.currentTarget as HTMLElement).style.background =
												"oklch(16% 0.009 210)";
										}}
										onMouseLeave={(e) => {
											(e.currentTarget as HTMLElement).style.borderColor =
												"var(--border)";
											(e.currentTarget as HTMLElement).style.background =
												"oklch(12% 0.008 210)";
										}}
									>
										<span
											style={{
												display: "inline-block",
												width: 7,
												height: 7,
												borderRadius: "50%",
												background: cColor,
												flexShrink: 0,
												boxShadow: `0 0 5px ${cColor}88`,
											}}
										/>
										<span
											style={{
												fontSize: "0.75rem",
												color: "var(--t3)",
												width: 50,
												flexShrink: 0,
											}}
										>
											{c.dir === "out" ? "→" : "←"} {c.rel}
										</span>
										<span
											style={{
												fontSize: "0.79rem",
												color: "var(--t1)",
												fontFamily: "'JetBrains Mono', monospace",
												overflow: "hidden",
												textOverflow: "ellipsis",
												whiteSpace: "nowrap",
											}}
										>
											{c.node.label}
										</span>
										<span
											style={{
												marginLeft: "auto",
												fontSize: "0.67rem",
												padding: "1px 7px",
												borderRadius: 3,
												background: `${cColor}1a`,
												color: cColor,
											}}
										>
											{humanizeType(c.node.node_type)}
										</span>
									</button>
								);
							})}
							{connected.length > 20 && (
								<div
									style={{
										color: "var(--t3)",
										fontSize: "0.75rem",
										textAlign: "center",
									}}
								>
									+{connected.length - 20} more connections
								</div>
							)}
						</div>
					</div>
				)}

				{/* No connections */}
				{connected.length === 0 && (
					<div style={{ color: "var(--t3)", fontSize: "0.81rem" }}>
						No direct connections.
					</div>
				)}
			</div>
		</div>
	);
}

// ---------------------------------------------------------------------------
// Fake-3D sphere drawing via Canvas2D radial gradient
// ---------------------------------------------------------------------------
function drawSphere(
	x: number,
	y: number,
	r: number,
	base: string,
	ctx: CanvasRenderingContext2D,
	hovered: boolean,
	dimmed: boolean,
	label: string,
	globalScale: number,
) {
	// force-graph can briefly yield non-finite coordinates during simulation
	// transitions; skip this frame to avoid Canvas gradient crashes.
	if (
		!Number.isFinite(x) ||
		!Number.isFinite(y) ||
		!Number.isFinite(r) ||
		r <= 0
	)
		return;

	ctx.save();

	if (dimmed) ctx.globalAlpha = 0.12;

	// Outer glow ring — only on hovered node
	if (hovered) {
		const glow = ctx.createRadialGradient(x, y, r * 0.8, x, y, r + 9);
		glow.addColorStop(0, `${base}bb`);
		glow.addColorStop(1, `${base}00`);
		ctx.beginPath();
		ctx.arc(x, y, r + 9, 0, Math.PI * 2);
		ctx.fillStyle = glow;
		ctx.fill();
	}

	// Sphere body: top-left directional highlight → base color → dark shadow
	const sphere = ctx.createRadialGradient(
		x - r * 0.3,
		y - r * 0.35,
		r * 0.05,
		x,
		y,
		r,
	);
	sphere.addColorStop(0, "rgba(255,255,255,0.62)");
	sphere.addColorStop(0.3, base);
	sphere.addColorStop(1, "rgba(0,0,0,0.52)");

	ctx.beginPath();
	ctx.arc(x, y, r, 0, Math.PI * 2);
	ctx.fillStyle = sphere;
	ctx.fill();

	ctx.restore();

	// Label: shown when hovered or sufficiently zoomed in
	const safeScale =
		Number.isFinite(globalScale) && globalScale > 0 ? globalScale : 1;
	if (!dimmed && (hovered || safeScale > 2.5)) {
		const maxLen = 24;
		const text =
			label.length > maxLen ? `${label.slice(0, maxLen - 1)}\u2026` : label;
		const fs = Math.max(7, 11 / safeScale);

		ctx.save();
		ctx.font = `${fs}px 'JetBrains Mono', ui-monospace, monospace`;
		ctx.textAlign = "center";
		ctx.textBaseline = "top";
		ctx.shadowColor = "rgba(0,0,0,0.95)";
		ctx.shadowBlur = 4;
		ctx.fillStyle = hovered
			? "rgba(255,255,255,0.96)"
			: "rgba(210,220,235,0.88)";
		ctx.fillText(text, x, y + r + 3);
		ctx.restore();
	}
}

// ---------------------------------------------------------------------------
// Main Graph3D component (name kept for backward compatibility)
// ---------------------------------------------------------------------------
interface Graph3DProps {
	nodes: G3Node[];
	edges: G3Edge[];
	filter?: string;
	height?: number;
}

interface ForceGraphInstance {
	resumeAnimation: () => void;
	zoomToFit: (duration?: number, padding?: number) => void;
	zoom: (scale: number, duration?: number) => void;
	centerAt: (x: number, y: number, duration?: number) => void;
	width: (w: number) => ForceGraphInstance;
	graphData: (data: unknown) => ForceGraphInstance;
	_destructor?: () => void;
}

export function Graph3D({ nodes, edges, filter, height = 520 }: Graph3DProps) {
	const containerRef = useRef<HTMLDivElement>(null);
	const graphRef = useRef<ForceGraphInstance | null>(null);
	const highlightNodes = useRef(new Set<string>());
	const highlightLinks = useRef(new Set<string>());
	const hoverNode = useRef<string | null>(null);
	const firstLoad = useRef(true);

	const [selectedNode, setSelectedNode] = useState<G3Node | null>(null);

	const requestRedraw = useCallback(() => {
		const g = graphRef.current;
		if (g && typeof g.resumeAnimation === "function") {
			g.resumeAnimation();
		}
	}, []);

	// Stable link ref — fixes stale-closure in onNodeHover after data updates
	const linksRef = useRef<
		Array<{ source: unknown; target: unknown; _key: string }>
	>([]);
	// Adjacency map for fast neighbour lookup during hover highlight
	const adjMap = useRef<Map<string, Set<string>>>(new Map());

	const nodeCount = nodes.length;
	const isLarge = nodeCount > 500;
	const useParticles = nodeCount <= 500;

	// Filter
	const lf = filter?.toLowerCase() ?? "";
	const visibleNodes = lf
		? nodes.filter(
				(n) =>
					n.label.toLowerCase().includes(lf) ||
					n.node_type.toLowerCase().includes(lf),
			)
		: nodes;
	const visibleNodeIds = new Set(visibleNodes.map((n) => n.id));
	const visibleEdges = edges.filter((e) => {
		const sid =
			e.source_id ??
			(typeof e.source === "object" ? (e.source as G3Node).id : e.source);
		const tid =
			e.target_id ??
			(typeof e.target === "object" ? (e.target as G3Node).id : e.target);
		return (
			visibleNodeIds.has(sid as string) && visibleNodeIds.has(tid as string)
		);
	});

	// Graph data shaped for force-graph
	const graphData = {
		nodes: visibleNodes.map((n) => ({ ...n })),
		links: visibleEdges.map((e) => ({
			source: e.source_id ?? e.source,
			target: e.target_id ?? e.target,
			edge_type: e.edge_type,
			weight: e.weight ?? 1,
			_key: `${e.source_id ?? e.source}→${e.target_id ?? e.target}`,
		})),
	};

	// Rebuild adjacency map + update linksRef whenever data changes
	useEffect(() => {
		const m = new Map<string, Set<string>>();
		for (const e of graphData.links) {
			const s = String(e.source);
			const t = String(e.target);
			if (!m.has(s)) m.set(s, new Set());
			if (!m.has(t)) m.set(t, new Set());
			m.get(s)?.add(t);
			m.get(t)?.add(s);
		}
		adjMap.current = m;
		linksRef.current = graphData.links; // keep ref in sync for hover closure
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, [graphData.links]);

	// ---------------------------------------------------------------------------
	// Mount graph (once)
	// ---------------------------------------------------------------------------
	useEffect(() => {
		if (!containerRef.current) return;

		const w = containerRef.current.clientWidth || 800;
		const h = height;

		// biome-ignore lint/suspicious/noExplicitAny: ForceGraph has no type declarations
		const graph = (ForceGraph as any)()(containerRef.current)
			.width(w)
			.height(h)
			.backgroundColor("rgba(0,0,0,0)")

			// ---- Node rendering: fake-3D sphere --------------------------------
			.nodeCanvasObject(
				(node: object, ctx: CanvasRenderingContext2D, globalScale: number) => {
					const n = node as G3Node & { x: number; y: number; id: string };
					if (!Number.isFinite(n.x) || !Number.isFinite(n.y)) return;
					const hov = hoverNode.current === n.id;
					const hasH = highlightNodes.current.size > 0;
					const dim = hasH && !highlightNodes.current.has(n.id);
					const r = hov ? 9 : 5.5;
					drawSphere(
						n.x,
						n.y,
						r,
						nodeColor(n.node_type),
						ctx,
						hov,
						dim,
						String(n.label ?? n.id),
						globalScale,
					);
				},
			)
			.nodeCanvasObjectMode(() => "replace")

			// ---- Hit detection: slightly larger circle than visual radius -------
			.nodePointerAreaPaint(
				(node: object, color: string, ctx: CanvasRenderingContext2D) => {
					const n = node as G3Node & { x: number; y: number };
					if (!Number.isFinite(n.x) || !Number.isFinite(n.y)) return;
					ctx.beginPath();
					ctx.arc(n.x, n.y, 9, 0, Math.PI * 2);
					ctx.fillStyle = color;
					ctx.fill();
				},
			)

			// ---- Link styling: reads refs → correct at every redraw ------------
			.linkColor((link: object) => {
				const l = link as { _key?: string };
				if (highlightLinks.current.size === 0) return "rgba(100,116,139,0.28)";
				return highlightLinks.current.has(l._key ?? "")
					? "rgba(255,255,255,0.88)"
					: "rgba(50,60,75,0.10)";
			})
			.linkWidth((link: object) => {
				const l = link as { _key?: string };
				if (highlightLinks.current.size === 0) return isLarge ? 0.5 : 0.8;
				return highlightLinks.current.has(l._key ?? "") ? 1.8 : 0.4;
			})
			.linkDirectionalParticles((link: object) => {
				if (!useParticles) return 0;
				const l = link as { _key?: string };
				return highlightLinks.current.has(l._key ?? "") ? 2 : 0;
			})
			.linkDirectionalParticleSpeed(0.008)
			.linkDirectionalParticleWidth(3)
			.linkLabel((link: object) => (link as { edge_type: string }).edge_type)

			// ---- Physics --------------------------------------------------------
			.d3AlphaDecay(0.025)
			.d3VelocityDecay(0.3)
			.warmupTicks(isLarge ? 80 : 20)
			.cooldownTicks(200)
			// autoPauseRedraw: true (default) — stops canvas redraws when physics
			// settles, BUT keeps zoom / pan / drag / hover / click fully interactive.
			// This is NOT the same as pauseAnimation() which freezes everything.

			.onEngineStop(() => {
				// First load: fit all nodes in viewport with a smooth transition
				if (firstLoad.current && graphRef.current) {
					graphRef.current.zoomToFit(400, 40);
					firstLoad.current = false;
				}
			})

			// ---- Hover ----------------------------------------------------------
			// autoPauseRedraw pauses canvas drawing, not interaction tracking.
			// Resume animation to ensure hover highlight paints immediately.
			.onNodeHover((node: object | null) => {
				const n = node as (G3Node & { id: string }) | null;

				highlightNodes.current.clear();
				highlightLinks.current.clear();

				if (n) {
					hoverNode.current = n.id;
					highlightNodes.current.add(n.id);
					const nbrs = adjMap.current.get(n.id) ?? new Set<string>();
					for (const nbr of nbrs) highlightNodes.current.add(nbr);
					// Use linksRef to avoid stale closure after data updates
					for (const l of linksRef.current) {
						const s = String(l.source);
						const t = String(l.target);
						if (s === n.id || t === n.id) highlightLinks.current.add(l._key);
					}
				} else {
					hoverNode.current = null;
				}

				if (containerRef.current) {
					containerRef.current.style.cursor = n ? "pointer" : "default";
				}
				// Trigger redraw safely for the installed force-graph version.
				requestRedraw();
			})

			// ---- Click: center + zoom + open modal ------------------------------
			.onNodeClick((node: object) => {
				const n = node as G3Node & { x: number; y: number };
				if (!Number.isFinite(n.x) || !Number.isFinite(n.y)) return;
				graph.centerAt(n.x, n.y, 600);
				graph.zoom(4, 600);
				setSelectedNode(n as G3Node);
			})

			.graphData(graphData) as ForceGraphInstance;

		graphRef.current = graph;

		// Resize observer — update canvas width when container resizes
		const ro = new ResizeObserver(() => {
			if (containerRef.current && graphRef.current) {
				graphRef.current.width(containerRef.current.clientWidth);
			}
		});
		ro.observe(containerRef.current);

		return () => {
			ro.disconnect();
			graph._destructor?.();
			graphRef.current = null;
		};
		// biome-ignore lint/correctness/useExhaustiveDependencies: graphData is intentionally stable here
	}, [graphData, useParticles, height, requestRedraw, isLarge]);

	// ---------------------------------------------------------------------------
	// Update data when props change
	// ---------------------------------------------------------------------------
	useEffect(() => {
		const g = graphRef.current;
		if (!g) return;
		g.graphData(graphData);
		highlightNodes.current.clear();
		highlightLinks.current.clear();
		hoverNode.current = null;
		requestRedraw();
		// biome-ignore lint/correctness/useExhaustiveDependencies: graphData is intentionally stable here
	}, [requestRedraw, graphData]);

	// ---------------------------------------------------------------------------
	// Navigate from modal to another node
	// ---------------------------------------------------------------------------
	const handleNavigate = useCallback(
		(id: string) => {
			const n = nodes.find((x) => x.id === id);
			if (n) setSelectedNode(n);
		},
		[nodes],
	);

	// ---------------------------------------------------------------------------
	// Render
	// ---------------------------------------------------------------------------
	return (
		<div style={{ position: "relative" }}>
			{/* Legend */}
			<div
				style={{
					position: "absolute",
					top: 10,
					right: 10,
					zIndex: 10,
					background: "oklch(12% 0.008 210 / 0.85)",
					backdropFilter: "blur(6px)",
					border: "1px solid var(--border)",
					borderRadius: 7,
					padding: "8px 12px",
					display: "flex",
					flexDirection: "column",
					gap: 4,
				}}
			>
				{Object.entries(TYPE_COLOR)
					.slice(0, 8)
					.map(([type, color]) => (
						<div
							key={type}
							style={{
								display: "flex",
								alignItems: "center",
								gap: 6,
								fontSize: "0.68rem",
								color: "var(--t2)",
							}}
						>
							<span
								style={{
									width: 7,
									height: 7,
									borderRadius: "50%",
									background: color,
									display: "inline-block",
									boxShadow: `0 0 4px ${color}88`,
								}}
							/>
							{humanizeType(type)}
						</div>
					))}
				<div
					style={{
						borderTop: "1px solid var(--border)",
						marginTop: 2,
						paddingTop: 4,
						fontSize: "0.64rem",
						color: "var(--t3)",
					}}
				>
					Hover to highlight · Click to explore
				</div>
			</div>

			{/* Performance-mode badge for large graphs */}
			{isLarge && (
				<div
					style={{
						position: "absolute",
						bottom: 12,
						left: 12,
						zIndex: 10,
						background: "oklch(12% 0.008 210 / 0.85)",
						border: "1px solid var(--border)",
						borderRadius: 5,
						padding: "3px 9px",
						fontSize: "0.67rem",
						color: "var(--t3)",
					}}
				>
					{nodeCount.toLocaleString()} nodes · {edges.length.toLocaleString()}{" "}
					edges · perf mode
				</div>
			)}

			{/* Canvas container */}
			<div
				ref={containerRef}
				style={{
					width: "100%",
					height,
					borderRadius: 8,
					overflow: "hidden",
					background:
						"radial-gradient(ellipse at 30% 40%, oklch(16% 0.01 210), oklch(10% 0.006 210))",
					border: "1px solid var(--border)",
				}}
			/>

			{/* Node detail modal */}
			{selectedNode && (
				<NodeModal
					node={selectedNode}
					allNodes={nodes}
					allEdges={edges}
					onClose={() => setSelectedNode(null)}
					onNavigate={handleNavigate}
				/>
			)}
		</div>
	);
}
