/**
 * Graph3D — Obsidian-style 3D force graph using vasturiano/3d-force-graph
 *
 * Performance optimizations:
 *  1. antialias:false         — eliminates MSAA; biggest single GPU win
 *  2. No nodeThreeObject      — library reuses ONE shared SphereGeometry
 *                               instead of creating new Mesh+Geometry per node
 *  3. pauseAnimation()        — render loop stops when graph is static → 0% GPU
 *  4. resumeAnimation()       — wakes on interaction only
 *  5. nodeResolution LOD      — 10 / 6 / 4 based on node count
 *  6. cooldownTicks(150)      — physics settles and stops quickly
 *  7. Particles only ≤500     — disabled for large graphs
 *  8. RAF-throttled hover     — no stacked frame callbacks
 *  9. linksRef                — fixes stale-closure in hover highlight
 */
import { useRef, useEffect, useCallback, useState } from 'react'
import ForceGraph3D from '3d-force-graph'
import * as THREE from 'three'

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------
export interface G3Node {
  id: string
  label: string
  node_type: string
  summary?: string
  file_path?: string
  metadata?: Record<string, unknown>
  // runtime fields injected by 3d-force-graph
  x?: number; y?: number; z?: number
  __threeObj?: THREE.Object3D
}

export interface G3Edge {
  source_id: string
  target_id: string
  edge_type: string
  weight?: number
  // convenience aliases used internally
  source?: string | G3Node
  target?: string | G3Node
}

// ---------------------------------------------------------------------------
// Color palette — matches the main.tsx design tokens
// ---------------------------------------------------------------------------
const TYPE_COLOR: Record<string, string> = {
  file:        '#5fcf8f',  // accent sage
  function:    '#5ec4e8',  // Brainiac cyan
  class:       '#b78cfa',  // violet
  module:      '#fbbf24',  // amber / gold
  type:        '#f87171',  // rose-red
  variable:    '#94a3b8',  // slate
  enum:        '#fb923c',  // orange
  trait:       '#a78bfa',  // purple
  impl:        '#67e8f9',  // light cyan
  struct:      '#86efac',  // light green
  concept:     '#fde68a',  // light yellow
  workspace:   '#e2e8f0',  // near-white
}
const DEFAULT_COLOR = '#64748b'
function nodeColor(type: string): string { return TYPE_COLOR[type] ?? DEFAULT_COLOR }

// Dim colour for non-highlighted state
function dimColor(hex: string): string {
  // Parse hex and darken + desaturate
  const num = parseInt(hex.slice(1), 16)
  const r = ((num >> 16) & 0xff) >> 2
  const g = ((num >>  8) & 0xff) >> 2
  const b = ( num        & 0xff) >> 2
  return `rgb(${r},${g},${b})`
}

// ---------------------------------------------------------------------------
// Node detail modal
// ---------------------------------------------------------------------------
function humanizeType(t: string): string {
  const map: Record<string, string> = {
    file: 'Source File', function: 'Function', class: 'Class',
    module: 'Module', type: 'Type Alias', variable: 'Variable',
    enum: 'Enum', trait: 'Trait', impl: 'Implementation', struct: 'Struct',
    concept: 'Concept', workspace: 'Workspace Root',
  }
  return map[t] ?? t
}

interface NodeModalProps {
  node: G3Node
  allNodes: G3Node[]
  allEdges: G3Edge[]
  onClose: () => void
  onNavigate: (id: string) => void
}

function NodeModal({ node, allNodes, allEdges, onClose, onNavigate }: NodeModalProps) {
  const nodeMap = Object.fromEntries(allNodes.map(n => [n.id, n]))

  // Find directly connected neighbours
  const connected: Array<{ node: G3Node; rel: string; dir: 'in' | 'out' }> = []
  for (const e of allEdges) {
    const srcId = typeof e.source === 'object' ? (e.source as G3Node).id : (e.source_id ?? e.source)
    const tgtId = typeof e.target === 'object' ? (e.target as G3Node).id : (e.target_id ?? e.target)
    if (srcId === node.id && nodeMap[tgtId as string]) {
      connected.push({ node: nodeMap[tgtId as string], rel: e.edge_type, dir: 'out' })
    } else if (tgtId === node.id && nodeMap[srcId as string]) {
      connected.push({ node: nodeMap[srcId as string], rel: e.edge_type, dir: 'in' })
    }
  }

  // Sort connected by relevance (in-edges first, then alphabetic)
  connected.sort((a, b) => {
    if (a.dir !== b.dir) return a.dir === 'in' ? -1 : 1
    return a.node.label.localeCompare(b.node.label)
  })

  const color = nodeColor(node.node_type)

  return (
    <div
      onClick={e => { if (e.target === e.currentTarget) onClose() }}
      style={{
        position: 'fixed', inset: 0, zIndex: 999,
        background: 'oklch(0% 0 0 / 0.72)',
        display: 'flex', alignItems: 'center', justifyContent: 'center',
        backdropFilter: 'blur(4px)',
      }}
    >
      <div style={{
        background: 'oklch(15% 0.009 210)',
        border: `1px solid ${color}44`,
        borderRadius: 10,
        padding: '24px 28px',
        width: 560, maxWidth: '90vw', maxHeight: '80vh',
        overflowY: 'auto',
        boxShadow: `0 0 40px ${color}22, 0 4px 32px oklch(0% 0 0 / 0.5)`,
      }}>
        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', marginBottom: 16 }}>
          <div>
            <div style={{
              display: 'inline-block',
              padding: '2px 10px', borderRadius: 4,
              background: `${color}22`, color,
              fontSize: '0.69rem', fontWeight: 700, letterSpacing: '0.08em',
              textTransform: 'uppercase', marginBottom: 8,
            }}>
              {humanizeType(node.node_type)}
            </div>
            <h2 style={{
              fontSize: '1.05rem', fontWeight: 700, color: 'var(--t1)',
              fontFamily: "'JetBrains Mono', monospace",
              wordBreak: 'break-all',
            }}>
              {node.label}
            </h2>
          </div>
          <button
            onClick={onClose}
            style={{
              background: 'transparent', border: 'none', color: 'var(--t3)',
              cursor: 'pointer', fontSize: '1.2rem', padding: 4, marginLeft: 16, flexShrink: 0,
            }}
          >✕</button>
        </div>

        {/* Summary */}
        {node.summary && (
          <div style={{
            background: 'oklch(10% 0.008 210)', borderRadius: 6,
            padding: '10px 14px', marginBottom: 16,
            fontSize: '0.82rem', color: 'var(--t2)', lineHeight: 1.65,
            border: '1px solid var(--border)',
          }}>
            {node.summary}
          </div>
        )}

        {/* File path */}
        {node.file_path && (
          <div style={{ marginBottom: 14 }}>
            <div style={{ fontSize: '0.67rem', letterSpacing: '0.1em', textTransform: 'uppercase', color: 'var(--t3)', marginBottom: 4, fontWeight: 600 }}>
              Source file
            </div>
            <code style={{ fontSize: '0.76rem', color: 'var(--accent)', wordBreak: 'break-all' }}>{node.file_path}</code>
          </div>
        )}

        {/* Connected nodes */}
        {connected.length > 0 && (
          <div>
            <div style={{ fontSize: '0.67rem', letterSpacing: '0.1em', textTransform: 'uppercase', color: 'var(--t3)', marginBottom: 10, fontWeight: 600 }}>
              Connected nodes ({connected.length})
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              {connected.slice(0, 20).map((c, i) => {
                const cColor = nodeColor(c.node.node_type)
                return (
                  <div
                    key={i}
                    onClick={() => onNavigate(c.node.id)}
                    style={{
                      display: 'flex', alignItems: 'center', gap: 10,
                      padding: '7px 12px', borderRadius: 6,
                      background: 'oklch(12% 0.008 210)',
                      border: '1px solid var(--border)',
                      cursor: 'pointer',
                      transition: 'border-color 0.15s, background 0.15s',
                    }}
                    onMouseEnter={e => {
                      ;(e.currentTarget as HTMLElement).style.borderColor = cColor + '66'
                      ;(e.currentTarget as HTMLElement).style.background = 'oklch(16% 0.009 210)'
                    }}
                    onMouseLeave={e => {
                      ;(e.currentTarget as HTMLElement).style.borderColor = 'var(--border)'
                      ;(e.currentTarget as HTMLElement).style.background = 'oklch(12% 0.008 210)'
                    }}
                  >
                    <span style={{
                      display: 'inline-block', width: 7, height: 7,
                      borderRadius: '50%', background: cColor, flexShrink: 0,
                      boxShadow: `0 0 5px ${cColor}88`,
                    }} />
                    <span style={{ fontSize: '0.75rem', color: 'var(--t3)', width: 50, flexShrink: 0 }}>{c.dir === 'out' ? '→' : '←'} {c.rel}</span>
                    <span style={{
                      fontSize: '0.79rem', color: 'var(--t1)',
                      fontFamily: "'JetBrains Mono', monospace",
                      overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap',
                    }}>{c.node.label}</span>
                    <span style={{
                      marginLeft: 'auto', fontSize: '0.67rem',
                      padding: '1px 7px', borderRadius: 3,
                      background: `${cColor}1a`, color: cColor,
                    }}>{humanizeType(c.node.node_type)}</span>
                  </div>
                )
              })}
              {connected.length > 20 && (
                <div style={{ color: 'var(--t3)', fontSize: '0.75rem', textAlign: 'center' }}>
                  +{connected.length - 20} more connections
                </div>
              )}
            </div>
          </div>
        )}

        {/* No connections */}
        {connected.length === 0 && (
          <div style={{ color: 'var(--t3)', fontSize: '0.81rem' }}>No direct connections.</div>
        )}
      </div>
    </div>
  )
}

// ---------------------------------------------------------------------------
// Main Graph3D component
// ---------------------------------------------------------------------------
interface Graph3DProps {
  nodes: G3Node[]
  edges: G3Edge[]
  filter?: string
  height?: number
}

export function Graph3D({ nodes, edges, filter, height = 520 }: Graph3DProps) {
  const containerRef = useRef<HTMLDivElement>(null)
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const graphRef = useRef<any>(null)
  const highlightNodes = useRef(new Set<string>())
  const highlightLinks = useRef(new Set<string>())
  const hoverNode = useRef<string | null>(null)

  const [selectedNode, setSelectedNode] = useState<G3Node | null>(null)

  // Animation lifecycle
  const engineRunning = useRef(false)
  const pauseTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const hoverRafRef  = useRef<number | null>(null)

  // Stable ref to current links — fixes stale-closure in onNodeHover after
  // data updates (mount effect captures links at t=0 via empty dep array).
  const linksRef = useRef<Array<{ source: unknown; target: unknown; _key: string }>>([])

  // Adjacency map for highlight
  const adjMap = useRef<Map<string, Set<string>>>(new Map())

  // LOD thresholds
  const nodeCount  = nodes.length
  const isLarge    = nodeCount > 500
  const resolution = nodeCount > 2000 ? 4 : nodeCount > 500 ? 6 : 10
  const useParticles = nodeCount <= 500

  // Filter
  const lf = filter?.toLowerCase() ?? ''
  const visibleNodes = lf
    ? nodes.filter(n => n.label.toLowerCase().includes(lf) || n.node_type.toLowerCase().includes(lf))
    : nodes
  const visibleNodeIds = new Set(visibleNodes.map(n => n.id))
  const visibleEdges = edges.filter(e => {
    const sid = e.source_id ?? (typeof e.source === 'object' ? (e.source as G3Node).id : e.source)
    const tid = e.target_id ?? (typeof e.target === 'object' ? (e.target as G3Node).id : e.target)
    return visibleNodeIds.has(sid as string) && visibleNodeIds.has(tid as string)
  })

  // Graph data shaped for 3d-force-graph
  const graphData = {
    nodes: visibleNodes.map(n => ({ ...n })),
    links: visibleEdges.map(e => ({
      source:    e.source_id ?? e.source,
      target:    e.target_id ?? e.target,
      edge_type: e.edge_type,
      weight:    e.weight ?? 1,
      _key:      `${e.source_id ?? e.source}→${e.target_id ?? e.target}`,
    })),
  }

  // Rebuild adjacency map + update linksRef whenever data changes
  useEffect(() => {
    const m = new Map<string, Set<string>>()
    for (const e of graphData.links) {
      const s = String(e.source)
      const t = String(e.target)
      if (!m.has(s)) m.set(s, new Set())
      if (!m.has(t)) m.set(t, new Set())
      m.get(s)!.add(t)
      m.get(t)!.add(s)
    }
    adjMap.current   = m
    linksRef.current = graphData.links  // keep ref in sync for hover closure
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nodes, edges, filter])

  // Wake the render loop; cancel any pending idle timer
  const wakeGraph = useCallback(() => {
    if (graphRef.current && !engineRunning.current) {
      graphRef.current.resumeAnimation()
      engineRunning.current = true
    }
    if (pauseTimerRef.current) {
      clearTimeout(pauseTimerRef.current)
      pauseTimerRef.current = null
    }
  }, [])

  // Schedule a render-loop pause after `delay` ms of inactivity
  const scheduleIdle = useCallback((delay: number) => {
    if (pauseTimerRef.current) clearTimeout(pauseTimerRef.current)
    pauseTimerRef.current = setTimeout(() => {
      if (graphRef.current && engineRunning.current) {
        graphRef.current.pauseAnimation()
        engineRunning.current = false
      }
    }, delay)
  }, [])

  // Apply highlight state (safe to call even while paused — triggers 1 frame)
  const updateHighlight = useCallback(() => {
    const g = graphRef.current
    if (!g) return
    g.nodeColor((node: object) => {
      const n = node as G3Node & { id: string }
      const base = nodeColor(n.node_type)
      if (highlightNodes.current.size === 0) return base
      return highlightNodes.current.has(n.id) ? base : dimColor(base)
    })
    g.nodeVal((node: object) => {
      const n = node as G3Node & { id: string }
      if (highlightNodes.current.size === 0) return 4
      if (n.id === hoverNode.current) return 14
      return highlightNodes.current.has(n.id) ? 7 : 2
    })
    g.linkColor((link: object) => {
      const l = link as { _key?: string }
      if (highlightLinks.current.size === 0) return 'rgba(100,116,139,0.25)'
      return highlightLinks.current.has(l._key ?? '') ? 'rgba(255,255,255,0.85)' : 'rgba(50,60,75,0.1)'
    })
    if (useParticles) {
      g.linkDirectionalParticles((link: object) => {
        const l = link as { _key?: string }
        return highlightLinks.current.has(l._key ?? '') ? 2 : 0
      })
    }
  }, [useParticles])

  // Mount graph (runs once)
  useEffect(() => {
    if (!containerRef.current) return

    const w = containerRef.current.clientWidth || 800
    const h = height

    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const graph = (ForceGraph3D as any)({ antialias: false, alpha: true })(containerRef.current)
      .width(w)
      .height(h)
      .backgroundColor('rgba(0,0,0,0)')
      .showNavInfo(false)
      // Node appearance — NO nodeThreeObject: lib reuses shared SphereGeometry
      .nodeLabel((node: object) => (node as G3Node).label)
      .nodeColor((node: object) => nodeColor((node as G3Node).node_type))
      .nodeVal(4)
      .nodeOpacity(0.92)
      .nodeResolution(resolution)
      // Link appearance
      .linkColor(() => 'rgba(100,116,139,0.25)')
      .linkWidth(isLarge ? 0.5 : 0.8)
      .linkOpacity(0.4)
      .linkDirectionalParticles(0)
      .linkDirectionalParticleWidth(useParticles ? 1.5 : 0)
      .linkDirectionalParticleSpeed(0.008)
      .linkLabel((link: object) => (link as { edge_type: string }).edge_type)
      // Physics — settle quickly then stop
      .d3AlphaDecay(0.025)
      .d3VelocityDecay(0.3)
      .warmupTicks(isLarge ? 80 : 20)
      .cooldownTicks(150)
      .onEngineStop(() => {
        // Physics settled → pause render loop → 0% CPU/GPU
        graph.pauseAnimation()
        engineRunning.current = false
      })
      // Hover — RAF-throttled to prevent stacked frame callbacks
      .onNodeHover((node: object | null) => {
        if (hoverRafRef.current !== null) cancelAnimationFrame(hoverRafRef.current)
        hoverRafRef.current = requestAnimationFrame(() => {
          hoverRafRef.current = null
          const n = node as (G3Node & { id: string }) | null

          wakeGraph()

          highlightNodes.current.clear()
          highlightLinks.current.clear()
          if (n) {
            hoverNode.current = n.id
            highlightNodes.current.add(n.id)
            const nbrs = adjMap.current.get(n.id) ?? new Set()
            for (const nbr of nbrs) highlightNodes.current.add(nbr)
            // Use linksRef (always current) instead of stale closure
            for (const l of linksRef.current) {
              const s = String(l.source)
              const t = String(l.target)
              if (s === n.id || t === n.id) highlightLinks.current.add(l._key)
            }
          } else {
            hoverNode.current = null
            // Short idle for large graphs (no particles to finish); longer for small
            scheduleIdle(isLarge ? 150 : 800)
          }

          containerRef.current!.style.cursor = n ? 'pointer' : 'default'
          updateHighlight()
        })
      })
      // Click → camera zoom + modal
      .onNodeClick((node: object) => {
        const n = node as G3Node
        wakeGraph()
        const dist = 80
        const distRatio = 1 + dist / Math.hypot(n.x ?? 0, n.y ?? 0, n.z ?? 0)
        graph.cameraPosition(
          { x: (n.x ?? 0) * distRatio, y: (n.y ?? 0) * distRatio, z: (n.z ?? 0) * distRatio },
          n as unknown as Parameters<typeof graph.cameraPosition>[1],
          800
        )
        setSelectedNode(n)
        scheduleIdle(1200)  // pause after camera animation completes
      })
      .graphData(graphData)

    // Directional + ambient lighting for 3D sphere shading
    const scene = graph.scene()
    scene.add(new THREE.AmbientLight(0xffffff, 0.7))
    const dirLight = new THREE.DirectionalLight(0xffffff, 0.6)
    dirLight.position.set(50, 80, 60)
    scene.add(dirLight)

    graphRef.current = graph

    // Resize observer — wake briefly then re-idle
    const ro = new ResizeObserver(() => {
      if (!containerRef.current) return
      wakeGraph()
      graph.width(containerRef.current.clientWidth)
      scheduleIdle(500)
    })
    ro.observe(containerRef.current)

    return () => {
      if (hoverRafRef.current !== null)  cancelAnimationFrame(hoverRafRef.current)
      if (pauseTimerRef.current !== null) clearTimeout(pauseTimerRef.current)
      ro.disconnect()
      graph._destructor?.()
      graphRef.current = null
    }
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  // Update data when props change (engine re-runs → settles → pauses via onEngineStop)
  useEffect(() => {
    const g = graphRef.current
    if (!g) return
    wakeGraph()
    g.graphData(graphData)
    highlightNodes.current.clear()
    highlightLinks.current.clear()
    hoverNode.current = null
    updateHighlight()
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nodes, edges, filter])

  // Navigate from modal to another node
  const handleNavigate = useCallback((id: string) => {
    const n = nodes.find(x => x.id === id)
    if (n) setSelectedNode(n)
  }, [nodes])

  return (
    <div style={{ position: 'relative' }}>
      {/* Legend */}
      <div style={{
        position: 'absolute', top: 10, right: 10, zIndex: 10,
        background: 'oklch(12% 0.008 210 / 0.85)',
        backdropFilter: 'blur(6px)',
        border: '1px solid var(--border)',
        borderRadius: 7, padding: '8px 12px',
        display: 'flex', flexDirection: 'column', gap: 4,
      }}>
        {Object.entries(TYPE_COLOR).slice(0, 8).map(([type, color]) => (
          <div key={type} style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: '0.68rem', color: 'var(--t2)' }}>
            <span style={{ width: 7, height: 7, borderRadius: '50%', background: color, display: 'inline-block', boxShadow: `0 0 4px ${color}88` }} />
            {humanizeType(type)}
          </div>
        ))}
        <div style={{ borderTop: '1px solid var(--border)', marginTop: 2, paddingTop: 4, fontSize: '0.64rem', color: 'var(--t3)' }}>
          Hover to highlight · Click to explore
        </div>
      </div>

      {/* Performance-mode badge for large graphs */}
      {isLarge && (
        <div style={{
          position: 'absolute', bottom: 12, left: 12, zIndex: 10,
          background: 'oklch(12% 0.008 210 / 0.85)',
          border: '1px solid var(--border)',
          borderRadius: 5, padding: '3px 9px',
          fontSize: '0.67rem', color: 'var(--t3)',
        }}>
          {nodeCount.toLocaleString()} nodes · {edges.length.toLocaleString()} edges · perf mode
        </div>
      )}

      {/* Canvas container */}
      <div
        ref={containerRef}
        style={{
          width: '100%', height,
          borderRadius: 8, overflow: 'hidden',
          background: 'radial-gradient(ellipse at 30% 40%, oklch(16% 0.01 210), oklch(10% 0.006 210))',
          border: '1px solid var(--border)',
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
  )
}
