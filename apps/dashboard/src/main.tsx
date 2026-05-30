import { StrictMode, useState, useEffect, useCallback, useRef, Dispatch, SetStateAction, createContext, useContext } from 'react'
import { createRoot } from 'react-dom/client'
import {
  _keyInit, _apiKey, setApiKey, getApiKey,
  api,
} from './api'

// Augment window with Brainiak dashboard helpers
declare global { interface Window { __termPush?: (msg: string) => void } }
import type {
  Workspace, Provider, SubagentProfile, AuditEvent, MemoryEpisode,
  Settings as SettingsType, IdeAgentFile, GraphData, GraphNode, GraphEdge,
  ContextPack,
  Project, Conversation, ConversationMessage, WorkflowSkill,
} from './types'

// =========================================================================
// WorkspaceContext — global workspace selection shared across all pages
// =========================================================================
interface WsCtx {
  workspaces: Workspace[]
  current: string
  setCurrent: (id: string) => void
  projects: Project[]
  refreshProjects: () => void
}
const WorkspaceContext = createContext<WsCtx>({
  workspaces: [], current: '', setCurrent: () => {}, projects: [], refreshProjects: () => {},
})
function useWorkspace() { return useContext(WorkspaceContext) }

// =========================================================================
// Global Search Bar — symbol, file, and workspace search
// =========================================================================
function GlobalSearch() {
  const { current } = useWorkspace()
  const [q, setQ] = useState('')
  const [mode, setMode] = useState<'all' | 'symbol' | 'file'>('all')
  const [results, setResults] = useState<Array<{ kind: string; path?: string; name?: string; file?: string; line?: number; symbol_kind?: string }>>([])
  const [busy, setBusy] = useState(false)
  const [open, setOpen] = useState(false)

  const doSearch = useCallback(async () => {
    if (!q.trim() || !current) return
    setBusy(true); setOpen(true)
    try {
      if (mode === 'symbol') {
        const r = await (api as any).searchSymbol?.(current, q) ?? null
        if (r) setResults(r.matches ?? [])
      } else if (mode === 'file') {
        const r = await (api as any).searchFile?.(current, q) ?? null
        if (r) setResults(r.files?.map((f: string) => ({ kind: 'file', path: f })) ?? [])
      } else {
        setResults([{ kind: 'hint', path: 'Use symbol/file mode for targeted search' }])
      }
    } catch { setResults([]) } finally { setBusy(false) }
  }, [q, mode, current])

  useEffect(() => { const t = setTimeout(doSearch, 300); return () => clearTimeout(t) }, [q, mode, doSearch])

  return (
    <div style={{ position: 'relative', marginRight: 16 }}>
      <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
        <input className="field" style={{ width: 220, fontSize: '0.76rem', padding: '4px 10px' }}
          placeholder="Search symbols, files…" value={q}
          onChange={e => setQ(e.target.value)}
          onFocus={() => { if (results.length > 0) setOpen(true) }}
          onBlur={() => setTimeout(() => setOpen(false), 200)}
        />
        <select className="field" style={{ width: 'auto', fontSize: '0.7rem', padding: '3px 6px' }}
          value={mode} onChange={e => setMode(e.target.value as any)}>
          <option value="all">All</option>
          <option value="symbol">Symbol</option>
          <option value="file">File</option>
        </select>
        {busy && <span style={{ fontSize: '0.7rem', color: 'var(--t3)' }}>⟳</span>}
      </div>
      {open && results.length > 0 && (
        <div style={{
          position: 'absolute', top: '100%', left: 0, right: 0, zIndex: 999,
          background: 'oklch(13% 0.012 215)', border: '1px solid var(--border)',
          borderRadius: 6, maxHeight: 240, overflowY: 'auto', boxShadow: '0 8px 30px oklch(0% 0 0 / 0.6)',
        }}>
          {results.slice(0, 12).map((r, i) => (
            <div key={i} style={{ padding: '5px 10px', fontSize: '0.73rem', fontFamily: "'JetBrains Mono', monospace",
              color: 'var(--t2)', borderBottom: '1px solid var(--border)', cursor: 'pointer' }}>
              <span style={{ color: 'var(--accent)', marginRight: 6 }}>{r.kind === 'symbol' ? '◆' : '📄'}</span>
              {r.name && <span style={{ fontWeight: 600 }}>{r.name}</span>}
              {r.symbol_kind && <span style={{ color: 'var(--t3)', marginLeft: 4 }}>({r.symbol_kind})</span>}
              {(r.file || r.path) && <span style={{ marginLeft: 8, color: 'var(--t3)' }}>{r.file || r.path}{r.line ? `:${r.line}` : ''}</span>}
            </div>
          ))}
        </div>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Persistent state — reads from localStorage on mount, writes on every change
// ---------------------------------------------------------------------------
function usePersistedState<T>(key: string, defaultValue: T): [T, Dispatch<SetStateAction<T>>] {
  const [state, setState] = useState<T>(() => {
    try {
      const raw = localStorage.getItem(key)
      return raw !== null ? (JSON.parse(raw) as T) : defaultValue
    } catch { return defaultValue }
  })
  useEffect(() => {
    try { localStorage.setItem(key, JSON.stringify(state)) } catch {}
  }, [key, state])
  return [state, setState]
}
import { Graph3D } from './Graph3D'
import type { G3Node, G3Edge } from './Graph3D'

// ---------------------------------------------------------------------------
// Design-system CSS injection
// Fonts already loaded via index.html. This block handles tokens,
// interactive states, animations — anything needing pseudo-classes.
// ---------------------------------------------------------------------------
;(() => {
  const css = `
*, *::before, *::after { box-sizing: border-box; margin: 0; padding: 0; }

:root {
  /* Backgrounds — dark slate, lifted from near-void */
  --bg:         oklch(11%   0.008 210);
  --surface:    oklch(15%   0.008 210);
  --surface-hi: oklch(19%   0.009 210);
  --border:     oklch(25%   0.009 210);
  --border-hi:  oklch(38%   0.011 210);
  /* Accent palette — mineral sage (low-chroma, modern) */
  --accent:     oklch(68%   0.11  152);
  --accent-lo:  oklch(68%   0.11  152 / 0.09);
  --accent-dim: oklch(52%   0.08  152);
  /* Prismatic spectrum — Obsidian graph + Iron Man HUD */
  --gold:       oklch(74%   0.14   80);  /* Iron Man amber — CTAs & active */
  --cyan:       oklch(72%   0.12  198);  /* Brainiac crystal teal */
  --violet:     oklch(63%   0.12  282);  /* cold violet */
  --amber:      oklch(73%   0.13   72);
  --danger:     oklch(58%   0.16   22);
  /* Text scale */
  --t1:         oklch(87%   0.006 210);
  --t2:         oklch(63%   0.007 210);
  --t3:         oklch(42%   0.007 210);
}

html, body { height: 100%; }
body {
  font-family: 'Space Grotesk', system-ui, sans-serif;
  background: var(--bg);
  color: var(--t1);
  line-height: 1.5;
  -webkit-font-smoothing: antialiased;
}
/* Iron Man circuit grid + Brainiac / Obsidian color blooms */
body::before {
  content: '';
  position: fixed; inset: 0;
  background-image:
    radial-gradient(ellipse 70% 55% at 8% 92%,  oklch(68% 0.11 152 / 0.07) 0%, transparent 60%),
    radial-gradient(ellipse 55% 65% at 92% 8%,  oklch(63% 0.12 282 / 0.05) 0%, transparent 55%),
    linear-gradient(oklch(68% 0.11 152 / 0.028) 1px, transparent 1px),
    linear-gradient(90deg, oklch(68% 0.11 152 / 0.028) 1px, transparent 1px);
  background-size: 100% 100%, 100% 100%, 32px 32px, 32px 32px;
  pointer-events: none; z-index: 0;
}
#root { position: relative; z-index: 1; height: 100vh; }

::-webkit-scrollbar { width: 4px; height: 4px; }
::-webkit-scrollbar-track { background: transparent; }
::-webkit-scrollbar-thumb { background: var(--border-hi); border-radius: 2px; }
::-webkit-scrollbar-thumb:hover { background: var(--accent-dim); }

code {
  font-family: 'JetBrains Mono', monospace;
  font-size: 0.82em; color: var(--accent-dim);
  background: oklch(68% 0.11 152 / 0.1);
  padding: 1px 5px; border-radius: 3px;
}
pre { font-family: 'JetBrains Mono', monospace; }
pre code { background: transparent; padding: 0; color: inherit; }

.nav-item {
  display: flex; align-items: center; gap: 9px;
  width: 100%; padding: 7px 16px;
  background: transparent; border: none;
  color: var(--t2); cursor: pointer;
  font-size: 0.8rem; font-family: 'Space Grotesk', inherit; font-weight: 500;
  letter-spacing: 0.025em; text-align: left;
  transition: color 0.15s ease-out, background 0.15s ease-out;
}
.nav-item:hover { color: var(--t1); background: var(--surface-hi); }
.nav-item.active {
  color: var(--gold);
  background: oklch(74% 0.14 80 / 0.09);
}

.btn {
  display: inline-flex; align-items: center; gap: 5px;
  padding: 6px 14px; background: var(--accent); color: oklch(8% 0.008 210);
  border: none; border-radius: 5px; cursor: pointer;
  font-size: 0.75rem; font-family: inherit; font-weight: 700;
  letter-spacing: 0.06em; text-transform: uppercase;
  transition: background 0.18s ease-out, color 0.18s ease-out, transform 0.1s ease-out;
  white-space: nowrap;
}
.btn:hover { background: var(--gold); color: oklch(8% 0.008 210); transform: translateY(-1px); }
.btn:active { transform: translateY(0); }
.btn:disabled { opacity: 0.35; cursor: not-allowed; transform: none; }

.btn-ghost {
  display: inline-flex; align-items: center; gap: 5px;
  padding: 5px 13px; background: transparent; color: var(--t2);
  border: 1px solid var(--border); border-radius: 5px; cursor: pointer;
  font-size: 0.75rem; font-family: inherit; font-weight: 500;
  letter-spacing: 0.06em; text-transform: uppercase;
  transition: border-color 0.15s, color 0.15s, background 0.15s; white-space: nowrap;
}
.btn-ghost:hover { border-color: var(--accent-dim); color: var(--t1); background: var(--surface-hi); }
.btn-ghost:disabled { opacity: 0.35; cursor: not-allowed; }

.btn-danger {
  display: inline-flex; align-items: center; gap: 5px;
  padding: 5px 13px; background: transparent; color: var(--danger);
  border: 1px solid oklch(58% 0.16 22 / 0.3); border-radius: 5px; cursor: pointer;
  font-size: 0.75rem; font-family: inherit; font-weight: 500;
  letter-spacing: 0.06em; text-transform: uppercase;
  transition: background 0.15s, border-color 0.15s; white-space: nowrap;
}
.btn-danger:hover { background: oklch(58% 0.16 22 / 0.08); border-color: var(--danger); }

.field {
  display: block; width: 100%; padding: 8px 11px;
  background: oklch(12% 0.008 210); border: 1px solid var(--border); border-radius: 6px;
  color: var(--t1); font-size: 0.82rem; font-family: inherit; outline: none;
  transition: border-color 0.15s, box-shadow 0.15s;
}
.field:focus { border-color: var(--accent-dim); box-shadow: 0 0 0 3px oklch(68% 0.11 152 / 0.1); }
.field::placeholder { color: var(--t3); }
.field option { background: oklch(14% 0.009 210); color: var(--t1); }

.card {
  background: linear-gradient(145deg, oklch(16% 0.009 210), oklch(14% 0.008 210));
  border: 1px solid var(--border);
  border-radius: 8px; padding: 18px 20px; margin-bottom: 12px;
  box-shadow: 0 1px 2px oklch(0% 0 0 / 0.18), 0 4px 14px oklch(0% 0 0 / 0.12);
}
.card-title {
  font-size: 0.69rem; font-weight: 600;
  letter-spacing: 0.1em; text-transform: uppercase;
  color: var(--t3); margin-bottom: 14px;
}

.tbl { width: 100%; border-collapse: collapse; font-size: 0.81rem; }
.tbl th {
  text-align: left; padding: 8px 12px; color: var(--t3);
  font-size: 0.69rem; font-weight: 600; letter-spacing: 0.09em; text-transform: uppercase;
  border-bottom: 1px solid var(--border); white-space: nowrap;
}
.tbl td { padding: 9px 12px; border-bottom: 1px solid oklch(25% 0.009 210 / 0.7); color: var(--t2); }
.tbl td:first-child { color: var(--t1); }
.tbl tbody tr:hover td { background: var(--surface-hi); }
.tbl tbody tr:last-child td { border-bottom: none; }

/* Prismatic badge system — Obsidian graph node colors */
.bdg {
  display: inline-flex; align-items: center; gap: 4px;
  padding: 2px 8px; border-radius: 4px;
  font-size: 0.69rem; font-weight: 600; letter-spacing: 0.03em; white-space: nowrap;
}

.dot {
  display: inline-block; width: 6px; height: 6px;
  border-radius: 50%; flex-shrink: 0; vertical-align: middle; margin-right: 4px;
}
.dot-g { background: var(--accent); box-shadow: 0 0 5px oklch(68% 0.11 152 / 0.5); }
.dot-r { background: var(--danger); }
.dot-m { background: var(--border-hi); }

@keyframes pulse-glow {
  0%, 100% { box-shadow: 0 0 3px oklch(68% 0.11 152 / 0.4); opacity: 1; }
  50%       { box-shadow: 0 0 8px oklch(68% 0.11 152 / 0.7); opacity: 0.85; }
}
.dot-live { animation: pulse-glow 2.8s ease-in-out infinite; }

@keyframes fadein {
  from { opacity: 0; transform: translateY(6px); }
  to   { opacity: 1; transform: translateY(0); }
}
.page { animation: fadein 0.22s ease-out; }

.msg-err { color: var(--danger); font-size: 0.8rem; padding: 6px 0; }
.msg-ok  { color: var(--accent); font-size: 0.8rem; padding: 6px 0; }
.sub-label { font-size: 0.68rem; letter-spacing: 0.1em; text-transform: uppercase; color: var(--t3); margin-bottom: 6px; font-weight: 600; }

@keyframes fadeSlideUp {
  from { opacity: 0; transform: translateY(12px); }
  to   { opacity: 1; transform: translateY(0); }
}

.fg2 { display: grid; grid-template-columns: 1fr 1fr; gap: 9px; }
.fg1 { display: grid; grid-template-columns: 1fr; gap: 9px; }
.frow { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }

.check-row { display: flex; align-items: center; gap: 8px; font-size: 0.82rem; color: var(--t2); cursor: pointer; }
.check-row input { accent-color: var(--accent); width: 14px; height: 14px; cursor: pointer; }

.stat-strip {
  display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
  gap: 2px; border: 1px solid var(--border); border-radius: 8px; overflow: hidden; margin-bottom: 12px;
  background: var(--border);
}
.stat-cell { background: var(--surface); padding: 16px 18px; transition: background 0.15s; }
.stat-cell:hover { background: var(--surface-hi); }
.stat-label { font-size: 0.67rem; letter-spacing: 0.1em; text-transform: uppercase; color: var(--t3); margin-bottom: 8px; }
.stat-value { font-size: 0.95rem; font-weight: 600; color: var(--t1); display: flex; align-items: center; gap: 4px; }

.snippet {
  margin: 7px 0 0; font-size: 0.74rem; color: var(--t2);
  white-space: pre-wrap; overflow-wrap: break-word;
  background: oklch(10% 0.007 210); padding: 10px 12px; border-radius: 5px;
  font-family: 'JetBrains Mono', monospace; border: 1px solid var(--border); line-height: 1.6;
}
.sub-label { font-size: 0.69rem; font-weight: 600; letter-spacing: 0.1em; text-transform: uppercase; color: var(--t3); margin-bottom: 8px; }
.tag-row { display: flex; gap: 5px; flex-wrap: wrap; margin-top: 6px; }
`
  const el = document.createElement('style')
  el.textContent = css
  document.head.appendChild(el)
})()

// ---------------------------------------------------------------------------
// Global unhandled-rejection / error catch — prevents the black screen
// when an async API call rejects inside a `useEffect`.
// ---------------------------------------------------------------------------
window.addEventListener('unhandledrejection', (event) => {
  event.preventDefault()
  const msg = event.reason instanceof Error
    ? event.reason.message
    : String(event.reason ?? 'unknown')
  // Log to the terminal panel if it's active, otherwise to console.
  const push = (window as unknown as Record<string, unknown>).__termPush
  if (typeof push === 'function') {
    push(`[unhandled] ${msg}`)
  } else {
    console.error('[Brainiak] unhandled rejection:', msg)
  }
})

window.addEventListener('error', (event) => {
  const msg = event.error instanceof Error
    ? event.error.message
    : (event.message ?? 'unknown error')
  const push = (window as unknown as Record<string, unknown>).__termPush
  if (typeof push === 'function') {
    push(`[error] ${msg}`)
  }
})

// ---------------------------------------------------------------------------
// API
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Layout tokens (static inline styles — no pseudo-class needed)
// ---------------------------------------------------------------------------
const s = {
  root:        { display: 'flex', height: '100vh', overflow: 'hidden' } as React.CSSProperties,
  sidebar:     {
    width: 212,
    background: 'linear-gradient(180deg, oklch(14% 0.009 210), oklch(11% 0.008 210))',
    borderRight: '1px solid var(--border)',
    display: 'flex', flexDirection: 'column' as const, flexShrink: 0, overflow: 'hidden',
  } as React.CSSProperties,
  sidebarHead: { padding: '20px 16px 16px', borderBottom: '1px solid var(--border)' } as React.CSSProperties,
  navScroll:   { flex: 1, overflowY: 'auto' as const, padding: '8px 0' } as React.CSSProperties,
  sidebarFoot: { borderTop: '1px solid var(--border)', padding: '12px 16px' } as React.CSSProperties,
  main:        { flex: 1, overflow: 'auto', padding: '28px 32px' } as React.CSSProperties,
}

// ---------------------------------------------------------------------------
// Icons — compact 16x16 geometric SVG rendered via dangerouslySetInnerHTML
// ---------------------------------------------------------------------------
type Ico = () => React.JSX.Element
function mkIco(d: string): Ico {
  return () => (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none"
      stroke="currentColor" strokeWidth="1.4" strokeLinecap="square" strokeLinejoin="round"
      dangerouslySetInnerHTML={{ __html: d }} />
  )
}

const Icons: Record<string, Ico> = {
  'Overview':        mkIco('<rect x="1" y="1" width="6" height="6"/><rect x="9" y="1" width="6" height="6"/><rect x="1" y="9" width="6" height="6"/><rect x="9" y="9" width="6" height="6"/>'),
  'Workspaces':      mkIco('<path d="M8 2L15 5.5L8 9L1 5.5L8 2z"/><path d="M1 9.5l7 3.5 7-3.5"/>'),
  'Model Providers': mkIco('<rect x="4" y="4" width="8" height="8"/><line x1="1.5" y1="6" x2="4" y2="6"/><line x1="1.5" y1="10" x2="4" y2="10"/><line x1="12" y1="6" x2="14.5" y2="6"/><line x1="12" y1="10" x2="14.5" y2="10"/><line x1="6" y1="1.5" x2="6" y2="4"/><line x1="10" y1="1.5" x2="10" y2="4"/><line x1="6" y1="12" x2="6" y2="14.5"/><line x1="10" y1="12" x2="10" y2="14.5"/>'),
  'Subagents':       mkIco('<circle cx="8" cy="8" r="1.8"/><circle cx="2.5" cy="3.5" r="1.5"/><circle cx="13.5" cy="3.5" r="1.5"/><circle cx="2.5" cy="12.5" r="1.5"/><circle cx="13.5" cy="12.5" r="1.5"/><line x1="3.9" y1="4.9" x2="6.5" y2="6.8"/><line x1="12.1" y1="4.9" x2="9.5" y2="6.8"/><line x1="3.9" y1="11.1" x2="6.5" y2="9.2"/><line x1="12.1" y1="11.1" x2="9.5" y2="9.2"/>'),
  'Context Pack':    mkIco('<path d="M8 1L15 4.5V11.5L8 15L1 11.5V4.5L8 1z"/><line x1="8" y1="1" x2="8" y2="15"/><path d="M1 4.5L8 8L15 4.5"/>'),
  'Memory Browser':  mkIco('<path d="M5 2C5 2 11 3.5 11 8S5 14 5 14"/><path d="M11 2C11 2 5 3.5 5 8S11 14 11 14"/><line x1="4.5" y1="8" x2="11.5" y2="8"/>'),
  'Graph':           mkIco('<circle cx="8" cy="8" r="1.8"/><circle cx="2.5" cy="8" r="1.5"/><circle cx="13.5" cy="8" r="1.5"/><circle cx="5.5" cy="2.5" r="1.5"/><circle cx="10.5" cy="13.5" r="1.5"/><line x1="4" y1="8" x2="6.2" y2="8"/><line x1="9.8" y1="8" x2="12" y2="8"/><line x1="6.4" y1="3.1" x2="7.2" y2="6.3"/><line x1="8.8" y1="9.7" x2="9.6" y2="12.9"/>'),
  'Backup':          mkIco('<rect x="1" y="3" width="14" height="3"/><path d="M2 6v7h12V6"/><line x1="6" y1="9.5" x2="10" y2="9.5"/>'),
  'Audit':           mkIco('<rect x="3" y="1" width="10" height="14"/><line x1="5.5" y1="5" x2="10.5" y2="5"/><line x1="5.5" y1="8" x2="10.5" y2="8"/><line x1="5.5" y1="11" x2="8.5" y2="11"/>'),
  'Projects':        mkIco('<rect x="1" y="2" width="6" height="5" rx="1"/><rect x="9" y="2" width="6" height="5" rx="1"/><rect x="1" y="9" width="6" height="5" rx="1"/><rect x="9" y="9" width="6" height="5" rx="1"/>'),
  'Conversations':   mkIco('<path d="M2 3h12a1 1 0 011 1v6a1 1 0 01-1 1H6l-3 3V4a1 1 0 011-1z"/><line x1="5" y1="7" x2="9" y2="7"/><line x1="5" y1="10" x2="11" y2="10"/>'),
  'Skills':          mkIco('<path d="M8 1L15 4.5V11.5L8 15L1 11.5V4.5L8 1z"/><circle cx="8" cy="8" r="2" fill="none"/><line x1="8" y1="6" x2="8" y2="10"/><line x1="6" y1="8" x2="10" y2="8"/>'),
  'Event Memory':    mkIco('<circle cx="8" cy="8" r="6"/><line x1="8" y1="3" x2="8" y2="8"/><line x1="8" y1="8" x2="11" y2="10"/><circle cx="8" cy="8" r="1.2"/>'),
  'Knowledge':       mkIco('<path d="M2 3h5l3 3h4v8H2V3z"/><circle cx="11" cy="10" r="2.5"/><line x1="11" y1="8" x2="11" y2="12"/><line x1="9" y1="10" x2="13" y2="10"/>'),
  'Security':        mkIco('<path d="M8 1L14 4v5c0 3.5-6 6-6 6S2 12.5 2 9V4L8 1z"/>'),
  'Settings':        mkIco('<circle cx="8" cy="8" r="2.5"/><path d="M8 1.5V3M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M3.4 12.6l1.1-1.1M11.5 4.5l1.1-1.1"/>'),
}

// Brainiac intelligence mark — crystal containment sphere + circuit traces
function BrainakMark() {
  return (
    <svg width="22" height="22" viewBox="0 0 24 24" fill="none"
      stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round" strokeLinecap="round"
      style={{ color: 'var(--accent)', flexShrink: 0 }}>
      {/* Outer containment sphere */}
      <circle cx="12" cy="12" r="9.5" strokeOpacity="0.3" />
      {/* Inner crystal hexagon */}
      <path d="M12 4.5L18.2 8.25V15.75L12 19.5L5.8 15.75V8.25L12 4.5Z" />
      {/* Circuit cross traces */}
      <line x1="12" y1="7" x2="12" y2="17" strokeOpacity="0.5" />
      <line x1="7.5" y1="9.7" x2="16.5" y2="14.3" strokeOpacity="0.5" />
      <line x1="7.5" y1="14.3" x2="16.5" y2="9.7" strokeOpacity="0.5" />
      {/* Core node */}
      <circle cx="12" cy="12" r="1.6" fill="currentColor" stroke="none" />
    </svg>
  )
}

// ---------------------------------------------------------------------------
// Shared UI primitives
// ---------------------------------------------------------------------------

type BdgColor = 'g' | 'b' | 'p' | 'a' | 'r' | 'm' | 'c' | 'v'
const BDG: Record<BdgColor, React.CSSProperties> = {
  g: { background: 'oklch(68% 0.11 152 / 0.13)', color: 'oklch(68% 0.10 152)' },  // sage-mineral
  b: { background: 'oklch(72% 0.12 198 / 0.12)', color: 'oklch(70% 0.10 198)' },  // Brainiac crystal
  p: { background: 'oklch(63% 0.12 282 / 0.12)', color: 'oklch(62% 0.10 282)' },  // cold violet
  a: { background: 'oklch(74% 0.14 80  / 0.13)', color: 'oklch(72% 0.12  80)' },  // Iron Man gold
  r: { background: 'oklch(63% 0.12 15  / 0.12)', color: 'oklch(61% 0.11  15)' },  // rose-red
  m: { background: 'oklch(22% 0.008 210)',        color: 'var(--t3)' },             // muted
  c: { background: 'oklch(65% 0.10 210 / 0.13)',  color: 'oklch(68% 0.10 210)' },  // cyan
  v: { background: 'oklch(63% 0.12 282 / 0.12)',  color: 'oklch(62% 0.10 282)' },  // violet
}
function Bdg({ c, children }: { c: BdgColor; children: React.ReactNode }) {
  return <span className="bdg" style={BDG[c]}>{children}</span>
}

function PageHead({ prefix, title }: { prefix: string; title: string }) {
  return (
    <div style={{ display: 'flex', alignItems: 'baseline', gap: 10, marginBottom: 22 }}>
      <span style={{ fontFamily: "'JetBrains Mono', monospace", fontSize: '0.67rem', color: 'var(--accent)', letterSpacing: '0.1em', textTransform: 'uppercase' as const }}>
        {prefix}
      </span>
      <h1 style={{ fontSize: '1.2rem', fontWeight: 700, letterSpacing: '-0.02em', color: 'var(--t1)' }}>{title}</h1>
    </div>
  )
}

// ---------------------------------------------------------------------------
// Page components
// ---------------------------------------------------------------------------

function OverviewPage() {
  const { workspaces, current, setCurrent } = useWorkspace()
  const [health, setHealth] = useState<{ status: string; version?: string } | null>(null)
  const [cmdResult, setCmdResult] = useState<Record<string, string>>({})
  const [cmdBusy, setCmdBusy] = useState<Record<string, boolean>>({})

  useEffect(() => {
    api.health().then(setHealth).catch(() => setHealth({ status: 'unreachable' }))
  }, [])

  const termPush = (line: string) => {
    const fn = (window as unknown as Record<string, unknown>).__termPush
    if (typeof fn === 'function') fn(line)
  }
  const runCmd = async (cmd: 'index' | 'graph' | 'doctor') => {
    setCmdBusy(b => ({ ...b, [cmd]: true }))
    setCmdResult(r => ({ ...r, [cmd]: '' }))
    try {
      if (cmd === 'doctor') {
        const r = await api.ops.doctor()
        const lines = r.checks.map(c => `${c.ok ? '✓' : '✗'} ${c.check}: ${c.detail}`).join('\n')
        const result = `Status: ${r.status}\n${lines}`
        setCmdResult(x => ({ ...x, doctor: result }))
        termPush(`[doctor] ${r.status}`)
        r.checks.forEach(c => termPush(`  ${c.ok ? '✓' : '✗'} ${c.check}: ${c.detail}`))
      } else if (cmd === 'index') {
        if (!current) { setCmdResult(x => ({ ...x, index: 'Select a workspace first.' })); return }
        const r = await api.ops.indexRebuild(current)
        const msg = `✓ Indexed ${r.files} files, ${r.symbols} symbols`
        setCmdResult(x => ({ ...x, index: msg }))
        termPush(`[index:${current}] ${msg}`)
      } else {
        if (!current) { setCmdResult(x => ({ ...x, graph: 'Select a workspace first.' })); return }
        const r = await api.ops.graphRebuild(current)
        const msg = `✓ Graph built: ${r.nodes} nodes, ${r.edges} edges`
        setCmdResult(x => ({ ...x, graph: msg }))
        termPush(`[graph:${current}] ${msg}`)
      }
    } catch (e) {
      const msg = `✗ ${String(e)}`
      setCmdResult(x => ({ ...x, [cmd]: msg }))
      termPush(`[${cmd}] ${msg}`)
    } finally {
      setCmdBusy(b => ({ ...b, [cmd]: false }))
    }
  }

  const ok = health?.status === 'ok'
  return (
    <div className="page">
      <PageHead prefix="sys.01" title="System Status" />
      <div className="stat-strip">
        <div className="stat-cell">
          <div className="stat-label">API Server</div>
          <div className="stat-value">
            <span className={`dot ${ok ? 'dot-g dot-live' : 'dot-r'}`} />
            {health?.status ?? '—'}
          </div>
        </div>
        <div className="stat-cell">
          <div className="stat-label">Workspaces</div>
          <div className="stat-value">{workspaces.length}</div>
        </div>
        <div className="stat-cell">
          <div className="stat-label">Version</div>
          <div className="stat-value" style={{ color: 'var(--t3)', fontSize: '0.8rem' }}>{health?.version ?? '—'}</div>
        </div>
        <div className="stat-cell">
          <div className="stat-label">Mode</div>
          <div className="stat-value" style={{ color: 'var(--t3)', fontSize: '0.8rem' }}>local</div>
        </div>
      </div>

      {/* Quick Actions */}
      <div className="card">
        <div className="card-title">Quick Actions</div>
        <div style={{ display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap', marginBottom: 12 }}>
          <select
            className="field"
            style={{ width: 'auto', minWidth: 160 }}
            value={current}
            onChange={e => setCurrent(e.target.value)}
          >
            {workspaces.length === 0 && <option value="">— no workspaces —</option>}
            {workspaces.map(w => <option key={w.id} value={w.id}>{w.name || w.id}</option>)}
          </select>
          <button className="btn" disabled={cmdBusy.index || !current} onClick={() => runCmd('index')}>
            {cmdBusy.index ? '⟳ Indexing…' : '⚡ Rebuild Index'}
          </button>
          <button className="btn-ghost" disabled={cmdBusy.graph || !current} onClick={() => runCmd('graph')}>
            {cmdBusy.graph ? '⟳ Building…' : '⬡ Build Graph'}
          </button>
          <button className="btn-ghost" disabled={cmdBusy.doctor} onClick={() => runCmd('doctor')}>
            {cmdBusy.doctor ? '⟳ Running…' : '🩺 Doctor'}
          </button>
        </div>
        {(cmdResult.index || cmdResult.graph || cmdResult.doctor) && (
          <pre style={{
            fontFamily: "'JetBrains Mono', monospace", fontSize: '0.76rem',
            color: 'var(--t2)', background: 'oklch(10% 0.007 210)',
            border: '1px solid var(--border)', borderRadius: 6,
            padding: '10px 14px', whiteSpace: 'pre-wrap', margin: 0,
          }}>
            {[cmdResult.index, cmdResult.graph, cmdResult.doctor].filter(Boolean).join('\n\n')}
          </pre>
        )}
      </div>

      <div className="card">
        <div className="card-title">Initialization Sequence</div>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 11 }}>
          {([
            ['01', 'Create workspace',        'brainiak workspace create --id <name>'],
            ['02', 'Register model provider', 'brainiak model add'],
            ['03', 'Configure subagent',      'brainiak subagent create'],
            ['04', 'Build knowledge index',   'brainiak index rebuild --workspace <id>'],
            ['05', 'Attach MCP server',       'brainiak mcp start'],
          ] as [string, string, string][]).map(([n, label, cmd]) => (
            <div key={n} style={{ display: 'flex', gap: 14, alignItems: 'baseline' }}>
              <span style={{ fontFamily: "'JetBrains Mono', monospace", fontSize: '0.67rem', color: 'var(--accent)', width: 20, flexShrink: 0 }}>{n}</span>
              <span style={{ fontSize: '0.83rem', color: 'var(--t2)', flex: 1 }}>{label}</span>
              <code>{cmd}</code>
            </div>
          ))}
        </div>
      </div>
    </div>
  )
}

function WorkspacesPage() {
  const { workspaces, refreshProjects } = useWorkspace()
  const [error, setError] = useState('')
  const [form, setForm] = useState({ id: '', name: '', root: '', storage_mode: 'local_only', runtime_mode: 'external_ide_subagent' })

  const reload = useCallback(() => {
    refreshProjects()
  }, [refreshProjects])

  const create = async () => {
    try {
      await api.workspaces.create({ id: form.id, name: form.name, roots: [form.root], storage_mode: form.storage_mode, runtime_mode: form.runtime_mode, created_at: new Date().toISOString() })
      setForm({ id: '', name: '', root: '', storage_mode: 'local_only', runtime_mode: 'external_ide_subagent' })
      refreshProjects()
    } catch (e) { setError(String(e)) }
  }

  const remove = async (id: string) => {
    try { await api.workspaces.delete(id); refreshProjects() }
    catch (e) { setError(String(e)) }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.02" title="Workspaces" />
      {error && <div className="msg-err">{error}</div>}
      <div className="card">
        <div className="card-title">New Workspace</div>
        <div className="fg2" style={{ marginBottom: 10 }}>
          <input className="field" placeholder="ID — lowercase slug" value={form.id} onChange={e => setForm({ ...form, id: e.target.value })} />
          <input className="field" placeholder="Display name" value={form.name} onChange={e => setForm({ ...form, name: e.target.value })} />
          <input className="field" placeholder="Root path" value={form.root} onChange={e => setForm({ ...form, root: e.target.value })} />
          <select className="field" value={form.storage_mode} onChange={e => setForm({ ...form, storage_mode: e.target.value })}>
            <option value="local_only">Local Only</option>
            <option value="local_plus_backup">Local + Backup</option>
            <option value="online_only">Online Only (⚠)</option>
          </select>
        </div>
        <button type="button" className="btn" onClick={create}>Create Workspace</button>
      </div>
      {workspaces.length > 0 && (
        <table className="tbl">
          <thead>
            <tr><th>ID</th><th>Name</th><th>Storage</th><th>Runtime</th><th></th></tr>
          </thead>
          <tbody>
            {workspaces.map(ws => (
              <tr key={ws.id}>
                <td><code>{ws.id}</code></td>
                <td>{ws.name}</td>
                <td><Bdg c="b">{String(ws.storage_mode ?? '')}</Bdg></td>
                <td><Bdg c="p">{String(ws.runtime_mode ?? '')}</Bdg></td>
                <td style={{ textAlign: 'right' }}>
                  <button type="button" className="btn-danger" onClick={() => remove(ws.id)}>Delete</button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  )
}

function ProvidersPage() {
  const [providers, setProviders] = useState<Provider[]>([])
  const [error, setError] = useState('')
  const [form, setForm] = useState({ id: '', kind: 'open_ai_compatible', base_url: '', api_key_env: '', default_model: '' })
  const [testing, setTesting] = useState<Record<string, string>>({})

  const load = useCallback(() => {
    api.providers.list().then((d: unknown) => setProviders(d as Provider[])).catch(e => setError(String(e)))
  }, [])
  useEffect(() => { load() }, [load])

  const add = async () => {
    try {
      const body: Record<string, unknown> = {
        id: form.id, kind: form.kind, base_url: form.base_url,
        chat_path: '', models_path: null, supports_tool_calls: true, supports_streaming: false, supports_json_mode: false,
        extra_headers: [], created_at: new Date().toISOString(),
      }
      if (form.api_key_env) body.api_key_secret_ref = `env:${form.api_key_env}`
      if (form.default_model) body.default_model = form.default_model
      await api.providers.add(body)
      setForm({ id: '', kind: 'open_ai_compatible', base_url: '', api_key_env: '', default_model: '' })
      load()
    } catch (e) { setError(String(e)) }
  }

  const test = async (id: string) => {
    setTesting(t => ({ ...t, [id]: 'testing...' }))
    try {
      const result = await api.providers.test(id)
      setTesting(t => ({ ...t, [id]: result.ok ? 'online' : `${result.message}` }))
    } catch (e) { setTesting(t => ({ ...t, [id]: `error: ${e}` })) }
  }

  const remove = async (id: string) => {
    try { await api.providers.delete(id); load() }
    catch (e) { setError(String(e)) }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.03" title="Model Providers" />
      {error && <div className="msg-err">{error}</div>}
      <div className="card">
        <div className="card-title">Register Provider</div>
        <div className="fg2" style={{ marginBottom: 10 }}>
          <input className="field" placeholder="Provider ID" value={form.id} onChange={e => setForm({ ...form, id: e.target.value })} />
          <select className="field" value={form.kind} onChange={e => setForm({ ...form, kind: e.target.value })}>
            <option value="open_ai_compatible">OpenAI Compatible</option>
            <option value="nvidia_nim">NVIDIA NIM</option>
            <option value="open_router">OpenRouter</option>
            <option value="ollama_http">Ollama HTTP</option>
            <option value="vllm">vLLM</option>
            <option value="tgi">TGI</option>
            <option value="custom_http">Custom HTTP</option>
          </select>
          <input className="field" placeholder="Base URL" value={form.base_url} onChange={e => setForm({ ...form, base_url: e.target.value })} />
          <input className="field" placeholder="API key env var (e.g. OPENAI_API_KEY)" value={form.api_key_env} onChange={e => setForm({ ...form, api_key_env: e.target.value })} />
          <input className="field" placeholder="Default model (optional)" value={form.default_model} onChange={e => setForm({ ...form, default_model: e.target.value })} />
        </div>
        <button type="button" className="btn" onClick={add}>Add Provider</button>
      </div>
      {providers.length > 0 && (
        <table className="tbl">
          <thead>
            <tr><th>ID</th><th>Kind</th><th>Base URL</th><th>Model</th><th></th></tr>
          </thead>
          <tbody>
            {providers.map(p => (
              <tr key={p.id}>
                <td><code>{p.id}</code></td>
                <td><Bdg c="a">{String(p.kind ?? '')}</Bdg></td>
                <td style={{ color: 'var(--t3)', fontFamily: "'JetBrains Mono', monospace", fontSize: '0.76rem' }}>{p.base_url}</td>
                <td style={{ color: 'var(--t3)' }}>{p.default_model ?? '—'}</td>
                <td style={{ textAlign: 'right' }}>
                  <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end', alignItems: 'center' }}>
                    {testing[p.id] && (
                      <span style={{ fontSize: '0.75rem', fontFamily: "'JetBrains Mono', monospace", color: testing[p.id].startsWith('online') ? 'var(--accent)' : 'var(--danger)' }}>
                        {testing[p.id]}
                      </span>
                    )}
                    <button type="button" className="btn-ghost" onClick={() => test(p.id)}>Test</button>
                    <button type="button" className="btn-danger" onClick={() => remove(p.id)}>Delete</button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  )
}

function SubagentsPage() {
  const [tab, setTab] = useState<'brainiak' | 'ide'>('brainiak')
  // -- Brainiak agents --
  const [agents, setAgents] = useState<SubagentProfile[]>([])
  const [error, setError] = useState('')
  const [form, setForm] = useState({ profile: 'context-librarian', provider: 'copilot', workspace: '', install: false })
  // -- IDE agents --
  const [ideFiles, setIdeFiles] = useState<IdeAgentFile[]>([])
  const [ideLoading, setIdeLoading] = useState(false)
  const [ideFilter, setIdeFilter] = useState('')
  const [selectedFile, setSelectedFile] = useState<{ path: string; content: string } | null>(null)
  const [fileContent, setFileContent] = useState('')
  const [fileSaving, setFileSaving] = useState(false)
  const [fileSaveMsg, setFileSaveMsg] = useState('')

  const loadAgents = useCallback(() => {
    api.subagents.list().then(setAgents).catch(e => setError(String(e)))
  }, [])

  const loadIdeFiles = useCallback(() => {
    setIdeLoading(true)
    api.subagents.ideFiles()
      .then((d) => setIdeFiles(d.files ?? []))
      .catch(e => setError(String(e)))
      .finally(() => setIdeLoading(false))
  }, [])

  useEffect(() => { loadAgents() }, [loadAgents])

  const create = async () => {
    try {
      await api.subagents.create(form)
      setForm({ profile: 'context-librarian', provider: 'copilot', workspace: '', install: false })
      loadAgents()
    } catch (e) { setError(String(e)) }
  }

  const openFile = async (path: string) => {
    try {
      const r = await api.subagents.readFile(path)
      setSelectedFile(r)
      setFileContent(r.content)
      setFileSaveMsg('')
    } catch (e) { setError(String(e)) }
  }

  const saveFile = async () => {
    if (!selectedFile) return
    setFileSaving(true)
    try {
      await api.subagents.writeFile(selectedFile.path, fileContent)
      setFileSaveMsg('Saved ✓')
      setTimeout(() => setFileSaveMsg(''), 2500)
    } catch (e) { setFileSaveMsg(`Error: ${e}`) }
    finally { setFileSaving(false) }
  }

  // Group IDE files by ide field
  const byIde: Record<string, IdeAgentFile[]> = {}
  for (const f of ideFiles) {
    if (ideFilter && !f.name.toLowerCase().includes(ideFilter.toLowerCase()) && !f.ide.toLowerCase().includes(ideFilter.toLowerCase())) continue
    ;(byIde[f.ide] ??= []).push(f)
  }

  const IDE_COLOR: Record<string, BdgColor> = {
    'vscode-insiders': 'b', 'vscode': 'g', 'cursor': 'p', 'windsurf': 'a', 'local': 'm',
  }

  const Tab = ({ id, label }: { id: 'brainiak' | 'ide'; label: string }) => (
    <button
      type="button"
      onClick={() => { setTab(id); if (id === 'ide' && ideFiles.length === 0) loadIdeFiles() }}
      style={{
        padding: '6px 18px', background: 'transparent', border: 'none',
        borderBottom: `2px solid ${tab === id ? 'var(--gold)' : 'transparent'}`,
        color: tab === id ? 'var(--t1)' : 'var(--t3)',
        cursor: 'pointer', fontSize: '0.78rem', fontWeight: 600,
        letterSpacing: '0.05em', textTransform: 'uppercase', fontFamily: 'inherit',
        transition: 'color 0.15s',
      }}
    >{label}</button>
  )

  return (
    <div className="page">
      <PageHead prefix="sys.04" title="Subagents" />
      {error && <div className="msg-err">{error}</div>}

      {/* Tab bar */}
      <div style={{ display: 'flex', borderBottom: '1px solid var(--border)', marginBottom: 16 }}>
        <Tab id="brainiak" label="Brainiak Agents" />
        <Tab id="ide" label="IDE Agents" />
      </div>

      {tab === 'brainiak' && (
        <>
          <div className="card">
            <div className="card-title">New Subagent Profile</div>
            <div className="fg2" style={{ marginBottom: 10 }}>
              <select className="field" value={form.profile} onChange={e => setForm({ ...form, profile: e.target.value })}>
                <option value="context-librarian">Context Librarian</option>
                <option value="safe-coder">Safe Coder</option>
              </select>
              <select className="field" value={form.provider} onChange={e => setForm({ ...form, provider: e.target.value })}>
                {['copilot', 'claude-code', 'cursor', 'cline', 'opencode', 'codex-cli'].map(p => <option key={p} value={p}>{p}</option>)}
              </select>
              <input className="field" placeholder="Workspace ID" value={form.workspace} onChange={e => setForm({ ...form, workspace: e.target.value })} />
              <label className="check-row">
                <input type="checkbox" checked={form.install} onChange={e => setForm({ ...form, install: e.target.checked })} />
                Install config files now
              </label>
            </div>
            <button type="button" className="btn" onClick={create}>Create</button>
          </div>
          {agents.length > 0 && (
            <table className="tbl">
              <thead><tr><th>ID</th><th>Profile</th><th>Provider</th><th>Workspace</th><th>Kind</th></tr></thead>
              <tbody>
                {agents.map(a => (
                  <tr key={a.id}>
                    <td><code style={{ fontSize: '0.74rem' }}>{a.id.slice(0, 8)}…</code></td>
                    <td>{a.profile}</td>
                    <td><Bdg c="b">{a.provider}</Bdg></td>
                    <td style={{ color: 'var(--t3)' }}>{a.workspace}</td>
                    <td><Bdg c="p">{String(a.provider_kind ?? '')}</Bdg></td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </>
      )}

      {tab === 'ide' && (
        <div style={{ display: 'flex', gap: 14, height: 600 }}>
          {/* File list panel */}
          <div style={{ width: 280, flexShrink: 0, display: 'flex', flexDirection: 'column', gap: 8 }}>
            <div className="frow" style={{ gap: 6 }}>
              <input
                className="field"
                style={{ flex: 1 }}
                placeholder="Filter files…"
                value={ideFilter}
                onChange={e => setIdeFilter(e.target.value)}
              />
              <button className="btn-ghost" onClick={loadIdeFiles} disabled={ideLoading} style={{ padding: '6px 10px' }}>
                {ideLoading ? '⟳' : '↻'}
              </button>
            </div>
            <div style={{ flex: 1, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 10 }}>
              {Object.entries(byIde).map(([ide, files]) => (
                <div key={ide}>
                  <div style={{ fontSize: '0.66rem', fontWeight: 700, letterSpacing: '0.12em', textTransform: 'uppercase', color: 'var(--t3)', marginBottom: 5, paddingLeft: 4 }}>
                    <Bdg c={IDE_COLOR[ide] ?? 'm'}>{ide}</Bdg>
                    <span style={{ marginLeft: 6 }}>{files.length} files</span>
                  </div>
                  {files.map(f => (
                    <div
                      key={f.path}
                      onClick={() => openFile(f.path)}
                      style={{
                        padding: '7px 10px', borderRadius: 5, cursor: 'pointer',
                        background: selectedFile?.path === f.path ? 'oklch(20% 0.01 210)' : 'transparent',
                        border: `1px solid ${selectedFile?.path === f.path ? 'var(--accent-dim)' : 'transparent'}`,
                        transition: 'background 0.12s, border-color 0.12s',
                      }}
                      onMouseEnter={e => { if (selectedFile?.path !== f.path) (e.currentTarget as HTMLElement).style.background = 'var(--surface-hi)' }}
                      onMouseLeave={e => { if (selectedFile?.path !== f.path) (e.currentTarget as HTMLElement).style.background = 'transparent' }}
                    >
                      <div style={{ fontSize: '0.78rem', color: 'var(--t1)', fontFamily: "'JetBrains Mono', monospace", overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{f.name}</div>
                      <div style={{ fontSize: '0.66rem', color: 'var(--t3)', marginTop: 2 }}>{(f.size / 1024).toFixed(1)} KB</div>
                    </div>
                  ))}
                </div>
              ))}
              {Object.keys(byIde).length === 0 && !ideLoading && (
                <div style={{ color: 'var(--t3)', fontSize: '0.81rem', padding: '12px 4px' }}>
                  No agent files found. Check that VS Code / Cursor is installed.
                </div>
              )}
              {ideLoading && <div style={{ color: 'var(--t3)', fontSize: '0.81rem', padding: '12px 4px' }}>Loading…</div>}
            </div>
          </div>

          {/* File editor panel */}
          <div style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 8, minWidth: 0 }}>
            {selectedFile ? (
              <>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
                  <code style={{ fontSize: '0.72rem', color: 'var(--t2)', wordBreak: 'break-all' }}>{selectedFile.path}</code>
                  <div className="frow" style={{ gap: 6 }}>
                    {fileSaveMsg && <span style={{ fontSize: '0.75rem', color: fileSaveMsg.startsWith('Error') ? 'var(--danger)' : 'var(--accent)' }}>{fileSaveMsg}</span>}
                    <button className="btn" onClick={saveFile} disabled={fileSaving}>{fileSaving ? 'Saving…' : 'Save'}</button>
                  </div>
                </div>
                <textarea
                  value={fileContent}
                  onChange={e => setFileContent(e.target.value)}
                  spellCheck={false}
                  style={{
                    flex: 1, width: '100%', resize: 'none',
                    background: 'oklch(10% 0.007 210)',
                    border: '1px solid var(--border)', borderRadius: 6,
                    color: 'var(--t1)', fontFamily: "'JetBrains Mono', monospace",
                    fontSize: '0.78rem', lineHeight: 1.7, padding: '12px 14px',
                    outline: 'none',
                  }}
                />
              </>
            ) : (
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100%', color: 'var(--t3)', fontSize: '0.83rem' }}>
                Select a file to view or edit
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  )
}

function AuditPage() {
  const [events, setEvents] = useState<AuditEvent[]>([])
  const [doctor, setDoctor] = useState<{ status: string; checks: Array<{ check: string; ok: boolean; detail: string }>; workspace_count: number } | null>(null)
  const [doctorBusy, setDoctorBusy] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    api.audit.list().then((d) => setEvents(d.events ?? [])).catch(e => setError(String(e)))
  }, [])

  const runDoctor = async () => {
    setDoctorBusy(true)
    try {
      setDoctor(await api.ops.doctor())
    } catch (e) { setError(String(e)) }
    finally { setDoctorBusy(false) }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.09" title="Audit & Diagnostics" />
      {error && <div className="msg-err">{error}</div>}

      {/* Doctor */}
      <div className="card">
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: doctor ? 14 : 0 }}>
          <div className="card-title" style={{ marginBottom: 0 }}>System Doctor</div>
          <button className="btn-ghost" onClick={runDoctor} disabled={doctorBusy}>
            {doctorBusy ? '⟳ Running…' : '🩺 Run Diagnostics'}
          </button>
        </div>
        {doctor && (
          <>
            <div style={{ marginBottom: 10, display: 'flex', gap: 8, alignItems: 'center' }}>
              <Bdg c={doctor.status === 'ok' ? 'g' : 'r'}>{doctor.status}</Bdg>
              <span style={{ color: 'var(--t3)', fontSize: '0.78rem' }}>{doctor.workspace_count} workspace{doctor.workspace_count !== 1 ? 's' : ''}</span>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              {doctor.checks.map((c, i) => (
                <div key={i} style={{
                  display: 'flex', alignItems: 'flex-start', gap: 10,
                  padding: '7px 12px', borderRadius: 5,
                  background: c.ok ? 'oklch(68% 0.11 152 / 0.05)' : 'oklch(58% 0.16 22 / 0.07)',
                  border: `1px solid ${c.ok ? 'oklch(68% 0.11 152 / 0.2)' : 'oklch(58% 0.16 22 / 0.2)'}`,
                }}>
                  <span style={{ color: c.ok ? 'var(--accent)' : 'var(--danger)', fontWeight: 700, fontSize: '0.9rem', flexShrink: 0 }}>{c.ok ? '✓' : '✗'}</span>
                  <div>
                    <div style={{ fontSize: '0.79rem', color: 'var(--t1)', fontWeight: 600 }}>{c.check}</div>
                    <div style={{ fontSize: '0.74rem', color: 'var(--t3)', marginTop: 2 }}>{c.detail}</div>
                  </div>
                </div>
              ))}
            </div>
          </>
        )}
      </div>

      {/* Audit log */}
      {events.length === 0
        ? <div style={{ color: 'var(--t3)', fontSize: '0.82rem', padding: '20px 0' }}>No audit events recorded.</div>
        : (
          <table className="tbl">
            <thead>
              <tr><th>Workspace</th><th>Event Type</th><th>Detail</th><th>Timestamp</th></tr>
            </thead>
            <tbody>
              {events.map((e, i) => (
                <tr key={e.id ?? i}>
                  <td><code>{e.workspace_id}</code></td>
                  <td><Bdg c="a">{e.event_type}</Bdg></td>
                  <td style={{ color: 'var(--t2)' }}>{e.detail}</td>
                  <td style={{ color: 'var(--t3)', fontFamily: "'JetBrains Mono', monospace", fontSize: '0.74rem' }}>{e.created_at ?? '—'}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )
      }
    </div>
  )
}

function BackupPage() {
  const [workspaceId, setWorkspaceId] = usePersistedState('brainiak:bk:wsId', '')
  const [result, setResult] = useState('')
  const [error, setError] = useState('')
  const [backups, setBackups] = useState<{ id: string; created_at?: string }[]>([])
  const [schedule, setSchedule] = useState('none')
  const [schedSaved, setSchedSaved] = useState(false)

  const saveSchedule = async () => {
    try {
      await api.settings.save({ backup_schedule: schedule })
      setSchedSaved(true); setTimeout(() => setSchedSaved(false), 2000)
    } catch (e) { setError(String(e)) }
  }

  const runBackup = async () => {
    setError(''); setResult('')
    try {
      const res = await api.backup.run(workspaceId) as { backup_id?: string }
      setResult(`Backup created: ${res.backup_id}`)
      listBackups()
    } catch (e) { setError(String(e)) }
  }

  const listBackups = async () => {
    if (!workspaceId) return
    try {
      const res = await api.backup.list(workspaceId) as { backups?: { id: string; created_at?: string }[] }
      setBackups(res.backups ?? [])
    } catch (_) { /* ignore */ }
  }

  const restoreBackup = async (backupId?: string) => {
    setError(''); setResult('')
    try {
      const res = await api.backup.restore(workspaceId, backupId) as { bytes?: number; backup_id?: string }
      setResult(`Restored ${res.bytes} bytes from backup ${res.backup_id}`)
    } catch (e) { setError(String(e)) }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.08" title="Backup" />
      {error && <div className="msg-err">{error}</div>}
      {result && <div className="msg-ok">{result}</div>}
      <div className="card">
        <div className="card-title">Run Backup</div>
        <div className="frow">
          <input className="field" style={{ flex: 1, minWidth: 160 }} placeholder="Workspace ID" value={workspaceId} onChange={e => setWorkspaceId(e.target.value)} />
          <button type="button" className="btn" onClick={runBackup}>Run Backup</button>
          <button type="button" className="btn-ghost" onClick={listBackups}>List</button>
        </div>
      </div>
      {backups.length > 0 && (
        <div className="card">
          <div className="card-title">Available Snapshots</div>
          <table className="tbl">
            <thead><tr><th>Backup ID</th><th>Created</th><th></th></tr></thead>
            <tbody>
              {backups.map(b => (
                <tr key={b.id}>
                  <td><code style={{ fontSize: '0.74rem' }}>{b.id}</code></td>
                  <td style={{ color: 'var(--t3)', fontFamily: "'JetBrains Mono', monospace", fontSize: '0.76rem' }}>{b.created_at ?? '—'}</td>
                  <td style={{ textAlign: 'right' }}>
                    <button type="button" className="btn-ghost" onClick={() => restoreBackup(b.id)}>Restore</button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <div className="card">
        <div className="card-title">Restore Latest</div>
        <p style={{ color: 'var(--t3)', fontSize: '0.82rem', marginBottom: 12 }}>
          Restore the most recent snapshot. CLI: <code>brainiak backup restore --workspace &lt;id&gt;</code>
        </p>
        <button type="button" className="btn-ghost" onClick={() => restoreBackup()} disabled={!workspaceId}>
          Restore Latest
        </button>
      </div>
      <div className="card">
        <div className="card-title">Automatic Schedule</div>
        <div className="frow">
          <select className="field" style={{ width: 'auto', minWidth: 180 }} value={schedule} onChange={e => setSchedule(e.target.value)}>
            <option value="none">Disabled</option>
            <option value="hourly">Every Hour</option>
            <option value="daily">Daily</option>
            <option value="weekly">Weekly</option>
          </select>
          <button className="btn-ghost" onClick={saveSchedule}>Save Schedule</button>
          {schedSaved && <span style={{ color: 'var(--accent)', fontSize: '0.78rem' }}>Saved ✓</span>}
        </div>
        <p style={{ color: 'var(--t3)', fontSize: '0.76rem', marginTop: 8 }}>
          Scheduled backups run via the API server daemon.
        </p>
      </div>
    </div>
  )
}

function SecurityPage() {
  const [curPwd, setCurPwd] = useState('')
  const [newPwd, setNewPwd] = useState('')
  const [pwdMsg, setPwdMsg] = useState('')
  const [pwdSet, setPwdSet] = useState(false)

  useEffect(() => {
    api.settings.get().then((s) => {
      setPwdSet((s as { password_set?: boolean }).password_set ?? false)
    }).catch(() => {})
  }, [])

  const savePassword = async () => {
    if (!newPwd) { setPwdMsg('New password cannot be empty.'); return }
    try {
      await api.settings.save({ new_password: newPwd, current_password: curPwd })
      setPwdMsg('Password updated ✓'); setCurPwd(''); setNewPwd(''); setPwdSet(true)
      setTimeout(() => setPwdMsg(''), 3000)
    } catch (e) { setPwdMsg(`Error: ${e}`) }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.10" title="Security" />
      <div className="card">
        <div className="card-title">API Password {pwdSet && <Bdg c="g">Set</Bdg>}</div>
        <p style={{ color: 'var(--t3)', fontSize: '0.82rem', marginBottom: 12 }}>
          Protects the API server with a password. Required on startup when set.
        </p>
        <div className="fg2" style={{ marginBottom: 10 }}>
          {pwdSet && <input className="field" type="password" placeholder="Current password" value={curPwd} onChange={e => setCurPwd(e.target.value)} />}
          <input className="field" type="password" placeholder="New password" value={newPwd} onChange={e => setNewPwd(e.target.value)} />
        </div>
        <button className="btn" onClick={savePassword}>{pwdSet ? 'Change Password' : 'Set Password'}</button>
        {pwdMsg && <div className={`msg-${pwdMsg.startsWith('Error') ? 'err' : 'ok'}`} style={{ marginTop: 8 }}>{pwdMsg}</div>}
      </div>
      <div className="card">
        <div className="card-title">Policy Levels</div>
        <table className="tbl">
          <thead><tr><th>Level</th><th>Default Action</th><th>Scope</th></tr></thead>
          <tbody>
            {([
              ['0', 'Allow',       'Public read-only operations'],
              ['1', 'Allow',       'Workspace read operations'],
              ['2', 'Ask',         'File writes with preview'],
              ['3', 'Allowlist',   'Tool calls require allowlist'],
              ['4', 'Ask / Deny',  'Sensitive data access'],
              ['5', 'Deny',        'Credential / secret file access'],
            ] as [string, string, string][]).map(([lvl, action, desc]) => (
              <tr key={lvl}>
                <td><Bdg c="p">{lvl}</Bdg></td>
                <td>{action}</td>
                <td style={{ color: 'var(--t3)' }}>{desc}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="card">
        <div className="card-title">Always Protected Paths</div>
        <div style={{ display: 'flex', gap: '6px 10px', flexWrap: 'wrap', marginTop: 4 }}>
          {['.env', '.ssh', '.aws/credentials', 'id_rsa', 'id_ed25519', 'secrets/', '*.pem', '*.key'].map(p => (
            <code key={p}>{p}</code>
          ))}
        </div>
      </div>
    </div>
  )
}

function SettingsPage({ onSaved }: { onSaved?: () => void }) {
  const [key, setKey] = useState(_apiKey)
  const [keySaved, setKeySaved] = useState(false)
  const [settings, setSettings] = useState({
    startup_mode: 'manual',
    terminal_app: '',
    tray_enabled: false,
    backup_schedule: 'none',
    theme: 'dark',
  })
  const [settingsSaved, setSettingsSaved] = useState(false)
  const [settingsErr, setSettingsErr] = useState('')

  useEffect(() => {
    api.settings.get().then((s) => {
      setSettings(prev => ({
        ...prev,
        startup_mode: String((s as Record<string, unknown>).startup_mode ?? prev.startup_mode),
        terminal_app: String(s.terminal_app ?? ''),
        tray_enabled: String(s.tray_enabled) === 'true',
        backup_schedule: String(s.backup_schedule ?? 'none'),
        theme: String(s.theme ?? 'dark'),
      }))
    }).catch(() => {})
  }, [])

  const saveKey = () => {
    setApiKey(key.trim())
    setKeySaved(true)
    onSaved?.()
    setTimeout(() => setKeySaved(false), 2000)
  }

  const saveSettings = async () => {
    setSettingsErr('')
    try {
      await api.settings.save({
        startup_mode: settings.startup_mode,
        terminal_app: settings.terminal_app,
        tray_enabled: settings.tray_enabled,
        backup_schedule: settings.backup_schedule,
      })
      setSettingsSaved(true)
      setTimeout(() => setSettingsSaved(false), 2500)
    } catch (e) { setSettingsErr(String(e)) }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.11" title="Settings" />

      {/* API Key */}
      <div className="card">
        <div className="card-title">API Authentication</div>
        <p style={{ color: 'var(--t3)', fontSize: '0.82rem', marginBottom: 12 }}>
          Paste the key printed by <code>brainiak api</code> on startup, or run <code>brainiak api-key</code>.
        </p>
        <div className="frow" style={{ marginBottom: 8 }}>
          <input
            className="field"
            style={{ flex: 1, minWidth: 220, fontFamily: "'JetBrains Mono', monospace" }}
            type="password"
            placeholder="Bearer token…"
            value={key}
            onChange={e => setKey(e.target.value)}
            onKeyDown={e => e.key === 'Enter' && saveKey()}
          />
          <button type="button" className="btn" onClick={saveKey}>Save</button>
        </div>
        {keySaved && <div className="msg-ok">Saved — key active.</div>}
      </div>

      {/* App settings */}
      <div className="card">
        <div className="card-title">Application</div>
        <div className="fg2" style={{ marginBottom: 14 }}>
          <div>
            <div className="sub-label">Startup Mode</div>
            <select className="field" value={settings.startup_mode} onChange={e => setSettings(s => ({ ...s, startup_mode: e.target.value }))}>
              <option value="manual">Manual (start from CLI)</option>
              <option value="os_startup">OS Startup (auto-launch)</option>
              <option value="vscode_startup">VS Code Extension</option>
            </select>
          </div>
          <div>
            <div className="sub-label">Terminal App</div>
            <input
              className="field"
              placeholder="e.g. wt, cmd, bash, iterm"
              value={settings.terminal_app}
              onChange={e => setSettings(s => ({ ...s, terminal_app: e.target.value }))}
            />
          </div>
          <div>
            <div className="sub-label">Backup Schedule</div>
            <select className="field" value={settings.backup_schedule} onChange={e => setSettings(s => ({ ...s, backup_schedule: e.target.value }))}>
              <option value="none">Disabled</option>
              <option value="hourly">Every Hour</option>
              <option value="daily">Daily</option>
              <option value="weekly">Weekly</option>
            </select>
          </div>
          <div>
            <div className="sub-label" style={{ marginBottom: 10 }}>System Tray</div>
            <label className="check-row">
              <input
                type="checkbox"
                checked={settings.tray_enabled}
                onChange={e => setSettings(s => ({ ...s, tray_enabled: e.target.checked }))}
              />
              Enable system tray icon
            </label>
          </div>
        </div>
        {settingsErr && <div className="msg-err" style={{ marginBottom: 8 }}>{settingsErr}</div>}
        <div className="frow">
          <button className="btn" onClick={saveSettings}>Save Settings</button>
          {settingsSaved && <span style={{ color: 'var(--accent)', fontSize: '0.78rem' }}>Saved ✓</span>}
        </div>
      </div>

      <div className="card">
        <div className="card-title">CLI Reference</div>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
          {([
            ['Initialize',       'brainiak init --password <pass>'],
            ['Start API server', 'brainiak api --addr 127.0.0.1:7747'],
            ['Set storage mode', 'brainiak workspace set-mode --mode local_only'],
          ] as [string, string][]).map(([label, cmd]) => (
            <div key={label} style={{ display: 'flex', gap: 14, alignItems: 'baseline' }}>
              <span style={{ fontSize: '0.81rem', color: 'var(--t3)', width: 140, flexShrink: 0 }}>{label}</span>
              <code>{cmd}</code>
            </div>
          ))}
        </div>
      </div>
    </div>
  )
}

// ---------------------------------------------------------------------------
// Context Pack Explorer
// ---------------------------------------------------------------------------

function ContextPackPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [wsId, setWsId] = usePersistedState('brainiak:cp:wsId', '')
  const [task, setTask] = usePersistedState('brainiak:cp:task', '')
  const [result, setResult] = useState<ContextPack | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    api.workspaces.list().then((ws) => {
      setWorkspaces(ws)
      setWsId(cur => (cur && ws.some(w => w.id === cur)) ? cur : (ws[0]?.id ?? ''))
    }).catch(() => {})
  }, [])

  const prepare = async () => {
    if (!wsId || !task.trim()) { setError('Select a workspace and enter a task.'); return }
    setLoading(true); setError(''); setResult(null)
    try {
      setResult(await api.context.prepare(wsId, task) as ContextPack)
    } catch (e) { setError(String(e)) } finally { setLoading(false) }
  }

  const Sect = ({ title, items, empty }: { title: string; items: string[]; empty?: string }) => {
    if (items.length === 0 && !empty) return null
    return (
      <div style={{ marginTop: 14 }}>
        <div className="sub-label">{title}</div>
        {items.length === 0
          ? <div style={{ color: 'var(--t3)', fontSize: '0.8rem' }}>{empty}</div>
          : <ul style={{ paddingLeft: '1.1rem' }}>
              {items.map((it, i) => <li key={i} style={{ color: 'var(--t2)', fontSize: '0.81rem', marginBottom: 3 }}>{it}</li>)}
            </ul>
        }
      </div>
    )
  }

  return (
    <div className="page">
      <PageHead prefix="sys.05" title="Context Pack Explorer" />
      <div className="card">
        <div className="frow">
          <select className="field" style={{ width: 'auto', minWidth: 160 }} value={wsId} onChange={e => setWsId(e.target.value)}>
            {workspaces.map(w => <option key={w.id} value={w.id}>{w.name || w.id}</option>)}
          </select>
          <input
            className="field" style={{ flex: 1, minWidth: 200 }}
            placeholder="Describe your coding task…"
            value={task} onChange={e => setTask(e.target.value)}
            onKeyDown={e => e.key === 'Enter' && prepare()}
          />
          <button type="button" className="btn" onClick={prepare} disabled={loading}>
            {loading ? 'Preparing…' : 'Prepare Pack'}
          </button>
        </div>
        {error && <div className="msg-err" style={{ marginTop: 8 }}>{error}</div>}
      </div>

      {result && (
        <div className="card">
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 12, alignItems: 'center' }}>
            <span style={{ fontFamily: "'JetBrains Mono', monospace", fontSize: '0.72rem', color: 'var(--t3)' }}>id:{result.id.slice(0, 8)}</span>
            <Bdg c="b">~{result.estimated_tokens} tokens</Bdg>
            <Bdg c="p">confidence {typeof result.confidence === 'number' ? (result.confidence * 100).toFixed(0) : '?'}%</Bdg>
            {result.redacted && <Bdg c="r">redacted</Bdg>}
          </div>
          {result.intent && (
            <div style={{ marginBottom: 12, fontSize: '0.83rem', color: 'var(--t2)' }}>
              <span style={{ color: 'var(--t3)' }}>intent — </span>{result.intent}
            </div>
          )}
          <div>
            <div className="sub-label">Files ({result.files.length})</div>
            {result.files.length === 0
              ? <div style={{ color: 'var(--t3)', fontSize: '0.8rem' }}>
                  No files indexed. Run <code>brainiak index rebuild --workspace {wsId}</code> first.
                </div>
              : result.files.map((f, i) => {
                  const snips = result.snippets.filter(s => s.file === f)
                  return (
                    <div key={i} className="card" style={{ marginBottom: 4 }}>
                      <code style={{ fontSize: '0.8rem', color: 'var(--blue)' }}>{f}</code>
                      {snips.length === 0 && <div style={{ color: 'var(--t3)', fontSize: '0.76rem', marginTop: 3 }}>no snippets extracted</div>}
                      {snips.map((s, j) => (
                        <div key={j} style={{ marginTop: 6 }}>
                          <div style={{ color: 'var(--t3)', fontSize: '0.73rem' }}>{s.reason}</div>
                          <pre className="snippet">{s.content}</pre>
                        </div>
                      ))}
                    </div>
                  )
                })
            }
          </div>
          <Sect title="Tests to run"        items={result.tests_to_run}        empty="none identified" />
          <Sect title="Prior decisions"     items={result.prior_decisions}     empty="none recorded" />
          <Sect title="Risks"               items={result.risks}               empty="none identified" />
          <Sect title="Themes"              items={result.themes} />
          <Sect title="Policy notes"        items={result.policy_notes} />
          <Sect title="Provider constraints" items={result.provider_constraints} />
          {result.excluded.length > 0 && (
            <div style={{ marginTop: 14 }}>
              <div className="sub-label">Excluded ({result.excluded.length})</div>
              <ul style={{ paddingLeft: '1.1rem' }}>
                {result.excluded.map((ex, i) => (
                  <li key={i} style={{ color: 'var(--t3)', fontSize: '0.8rem', marginBottom: 3 }}>
                    <code style={{ color: 'var(--t2)' }}>{ex.path}</code> — {ex.reason}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Memory Browser
// ---------------------------------------------------------------------------

type RawEpisode = { id: string; title?: string; summary?: string; content?: string; kind?: string; created_at?: string; tags?: string[]; themes?: string[]; sensitivity?: string }

function MemoryBrowserPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [wsId, setWsId] = usePersistedState('brainiak:mb:wsId', '')
  const [episodes, setEpisodes] = useState<RawEpisode[]>([])
  const [query, setQuery] = usePersistedState('brainiak:mb:query', '')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')
  const [expandedId, setExpandedId] = useState<string | null>(null)
  // Record form
  const [recContent, setRecContent] = useState('')
  const [recType, setRecType] = useState('manual.entry')
  const [recBusy, setRecBusy] = useState(false)
  const [recMsg, setRecMsg] = useState('')

  useEffect(() => {
    api.workspaces.list().then((ws) => {
      setWorkspaces(ws)
      setWsId(cur => (cur && ws.some(w => w.id === cur)) ? cur : (ws[0]?.id ?? ''))
    }).catch(() => {})
  }, [])

  const search = useCallback(async () => {
    if (!wsId) return
    setLoading(true); setError('')
    try {
      const r = await api.memory.list(wsId, query || undefined) as { episodes?: RawEpisode[] }
      setEpisodes(r.episodes ?? [])
    } catch (e) { setError(String(e)) } finally { setLoading(false) }
  }, [wsId, query])

  // Auto-load when workspace is selected
  useEffect(() => { if (wsId) search() }, [wsId])

  const recordMemory = async () => {
    if (!wsId || !recContent.trim()) { setRecMsg('Select workspace and enter content.'); return }
    setRecBusy(true); setRecMsg('')
    try {
      await api.memory.record(wsId, recContent, recType)
      setRecMsg('Recorded ✓'); setRecContent('')
      setTimeout(() => setRecMsg(''), 2500)
      search()
    } catch (e) { setRecMsg(`Error: ${e}`) }
    finally { setRecBusy(false) }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.06" title="Memory Browser" />

      {/* Record new memory */}
      <div className="card">
        <div className="card-title">Record Memory Event</div>
        <div className="frow" style={{ marginBottom: 8 }}>
          <select className="field" style={{ width: 'auto', minWidth: 160 }} value={wsId} onChange={e => setWsId(e.target.value)}>
            <option value="">Select workspace…</option>
            {workspaces.map(w => <option key={w.id} value={w.id}>{w.name || w.id}</option>)}
          </select>
          <select className="field" style={{ width: 'auto', minWidth: 160 }} value={recType} onChange={e => setRecType(e.target.value)}>
            <option value="manual.entry">Manual Entry</option>
            <option value="decision.made">Decision Made</option>
            <option value="lesson.learned">Lesson Learned</option>
            <option value="issue.encountered">Issue Encountered</option>
            <option value="context.note">Context Note</option>
          </select>
        </div>
        <textarea
          className="field"
          style={{ minHeight: 80, resize: 'vertical', fontFamily: 'inherit', marginBottom: 8 }}
          placeholder="Describe what you want to remember…"
          value={recContent}
          onChange={e => setRecContent(e.target.value)}
        />
        <div className="frow">
          <button className="btn" onClick={recordMemory} disabled={recBusy}>{recBusy ? 'Recording…' : '+ Record'}</button>
          {recMsg && <span style={{ color: recMsg.startsWith('Error') ? 'var(--danger)' : 'var(--accent)', fontSize: '0.78rem' }}>{recMsg}</span>}
        </div>
      </div>

      {/* Search bar */}
      <div className="card">
        <div className="frow">
          <input
            className="field" style={{ flex: 1, minWidth: 180 }}
            placeholder="Search memory — leave empty for all episodes"
            value={query} onChange={e => setQuery(e.target.value)}
            onKeyDown={e => e.key === 'Enter' && search()}
          />
          <button type="button" className="btn-ghost" onClick={search} disabled={loading}>
            {loading ? 'Searching…' : 'Search'}
          </button>
        </div>
        {error && <div className="msg-err" style={{ marginTop: 8 }}>{error}</div>}
        {episodes.length > 0 && <div style={{ fontSize: '0.7rem', color: 'var(--t3)', marginTop: 6 }}>{episodes.length} episodes</div>}
      </div>

      {/* Episodes */}
      {episodes.length > 0 ? (
        <div>
          {episodes.map((ep, i) => {
            const isExp = expandedId === ep.id
            const title = ep.title ?? ep.kind ?? 'Episode'
            const body = ep.summary ?? ep.content ?? ''
            return (
              <div key={ep.id || i}
                className="card"
                style={{ borderLeft: `3px solid var(--accent)`, cursor: 'pointer' }}
                onClick={() => setExpandedId(isExp ? null : (ep.id || null))}
              >
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', marginBottom: 6 }}>
                  <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' as const }}>
                    <Bdg c="g">{ep.kind ?? 'episode'}</Bdg>
                    {ep.sensitivity && ep.sensitivity !== 'internal' && <Bdg c="m">{ep.sensitivity}</Bdg>}
                    <span style={{ fontWeight: 600, fontSize: '0.83rem', color: 'var(--t1)' }}>{title}</span>
                  </div>
                  <span style={{ color: 'var(--t3)', fontSize: '0.7rem', fontFamily: "'JetBrains Mono', monospace", whiteSpace: 'nowrap' as const }}>
                    {ep.created_at?.slice(0, 16)}
                  </span>
                </div>
                <div style={{ fontSize: '0.81rem', color: 'var(--t2)', lineHeight: 1.55 }}>
                  {isExp ? body : (body.length > 200 ? body.slice(0, 200) + '…' : body)}
                </div>
                {ep.themes && ep.themes.length > 0 && (
                  <div className="tag-row" style={{ marginTop: 8 }}>
                    {ep.themes.map(t => <Bdg key={t} c="b">{t}</Bdg>)}
                  </div>
                )}
                {ep.tags && ep.tags.length > 0 && (
                  <div className="tag-row" style={{ marginTop: 6 }}>
                    {ep.tags.map(t => <Bdg key={t} c="a">{t}</Bdg>)}
                  </div>
                )}
                {isExp && ep.id && (
                  <div style={{ marginTop: 8, fontSize: '0.68rem', color: 'var(--t3)', fontFamily: "'JetBrains Mono', monospace" }}>
                    id: {ep.id}
                  </div>
                )}
              </div>
            )
          })}
        </div>
      ) : (
        !loading && (
          <div style={{ padding: '40px 20px', textAlign: 'center', color: 'var(--t3)' }}>
            <div style={{ fontSize: '2rem', marginBottom: 10 }}>🧠</div>
            <div style={{ fontSize: '0.9rem', marginBottom: 6 }}>No memory episodes yet</div>
            <div style={{ fontSize: '0.72rem' }}>Record events above or run <code>brainiak memory add-episode</code></div>
          </div>
        )
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Knowledge Graph
// ---------------------------------------------------------------------------

const KIND_COLOR: Record<string, BdgColor> = { file: 'b', function: 'g', class: 'p', module: 'a', type: 'r' }

function GraphPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [wsId, setWsId] = usePersistedState('brainiak:graph:wsId', '')
  const [graph, setGraph] = useState<GraphData | null>(null)
  const [filter, setFilter] = usePersistedState('brainiak:graph:filter', '')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')
  const [viewTab, setViewTab] = usePersistedState<'table' | '3d'>('brainiak:graph:viewTab', '3d')
  const autoLoadedRef = useRef(false)

  useEffect(() => {
    api.workspaces.list().then((ws) => {
      setWorkspaces(ws)
      // Keep persisted wsId if it's still a valid workspace; otherwise fall back to first
      setWsId(cur => (cur && ws.some(w => w.id === cur)) ? cur : (ws[0]?.id ?? ''))
    }).catch(() => {})
  }, [])

  // Auto-load the graph on first mount when a persisted wsId is available
  useEffect(() => {
    if (wsId && !autoLoadedRef.current) {
      autoLoadedRef.current = true
      setLoading(true)
      setError('')
      api.graph.get(wsId)
        .then(d => setGraph(d))
        .catch(e => setError(String(e)))
        .finally(() => setLoading(false))
    }
  }, [wsId])

  const load = async () => {
    if (!wsId) { setError('Select a workspace first.'); return }
    setLoading(true); setError('')
    try {
      setGraph(await api.graph.get(wsId) as GraphData)
    } catch (e) { setError(String(e)) } finally { setLoading(false) }
  }

  const filtered = graph?.nodes?.filter(n =>
    !filter || n.label.toLowerCase().includes(filter.toLowerCase()) || n.kind.toLowerCase().includes(filter.toLowerCase())
  ) ?? []

  // Convert to G3 format
  const g3nodes: G3Node[] = (graph?.nodes ?? []).map(n => ({
    id: n.id,
    label: n.label,
    node_type: n.kind,
    file_path: n.path,
    metadata: { edge_count: n.edge_count },
  }))
  const g3edges: G3Edge[] = (graph?.edges ?? []).map(e => ({
    source_id: e.from,
    target_id: e.to,
    edge_type: e.kind,
    weight: 1,
  }))

  const GTab = ({ id, label }: { id: 'table' | '3d'; label: string }) => (
    <button
      type="button"
      onClick={() => setViewTab(id)}
      style={{
        padding: '6px 18px', background: 'transparent', border: 'none',
        borderBottom: `2px solid ${viewTab === id ? 'var(--gold)' : 'transparent'}`,
        color: viewTab === id ? 'var(--t1)' : 'var(--t3)',
        cursor: 'pointer', fontSize: '0.78rem', fontWeight: 600,
        letterSpacing: '0.05em', textTransform: 'uppercase', fontFamily: 'inherit',
        transition: 'color 0.15s',
      }}
    >{label}</button>
  )

  return (
    <div className="page">
      <PageHead prefix="sys.07" title="Knowledge Graph" />
      <div className="card">
        <div className="frow">
          <select className="field" style={{ width: 'auto', minWidth: 160 }} value={wsId} onChange={e => setWsId(e.target.value)}>
            {workspaces.map(w => <option key={w.id} value={w.id}>{w.name || w.id}</option>)}
          </select>
          <button type="button" className="btn" onClick={load} disabled={loading}>
            {loading ? 'Loading…' : 'Load Graph'}
          </button>
        </div>
        {error && <div className="msg-err" style={{ marginTop: 8 }}>{error}</div>}
      </div>
      {graph && (
        <>
          <div className="stat-strip">
            <div className="stat-cell">
              <div className="stat-label">Nodes</div>
              <div className="stat-value">{graph.nodes?.length ?? 0}</div>
            </div>
            <div className="stat-cell">
              <div className="stat-label">Edges</div>
              <div className="stat-value">{graph.edges?.length ?? 0}</div>
            </div>
          </div>

          {/* View tabs */}
          <div style={{ display: 'flex', borderBottom: '1px solid var(--border)', marginBottom: 16 }}>
            <GTab id="3d" label="3D Force Graph" />
            <GTab id="table" label="Table" />
          </div>

          {viewTab === '3d' && (
            <div className="card" style={{ padding: 0, overflow: 'hidden', borderRadius: 8 }}>
              <Graph3D nodes={g3nodes} edges={g3edges} filter={filter} height={580} />
            </div>
          )}

          {viewTab === 'table' && (
            <div className="card">
              <input className="field" style={{ marginBottom: 14 }} placeholder="Filter by label or kind…" value={filter} onChange={e => setFilter(e.target.value)} />
              {filtered.length === 0
                ? <div style={{ color: 'var(--t3)', fontSize: '0.82rem' }}>
                    No nodes. Run <code>brainiak index rebuild --workspace {wsId}</code> first.
                  </div>
                : (
                  <table className="tbl">
                    <thead><tr><th>Kind</th><th>Label</th><th>Path</th><th>Edges</th></tr></thead>
                    <tbody>
                      {filtered.slice(0, 200).map((n, i) => (
                        <tr key={n.id || i}>
                          <td><Bdg c={KIND_COLOR[n.kind] ?? 'm'}>{n.kind}</Bdg></td>
                          <td>{n.label}</td>
                          <td style={{ fontFamily: "'JetBrains Mono', monospace", fontSize: '0.74rem', color: 'var(--t3)' }}>{n.path ?? '—'}</td>
                          <td style={{ color: 'var(--t3)' }}>{n.edge_count ?? '—'}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )
              }
              {filtered.length > 200 && (
                <div style={{ color: 'var(--t3)', fontSize: '0.78rem', marginTop: 8 }}>
                  Showing 200 of {filtered.length} nodes.
                </div>
              )}
            </div>
          )}

          {viewTab === 'table' && (graph.edges ?? []).length > 0 && (() => {
            const nodeById = Object.fromEntries((graph.nodes ?? []).map(n => [n.id, n]))
            const resolveLabel = (id: string) => nodeById[id]?.label ?? id
            const resolveKind  = (id: string) => nodeById[id]?.kind
            return (
              <div className="card">
                <div className="card-title">Edges (first 100)</div>
                <table className="tbl">
                  <thead><tr><th>From</th><th>Relation</th><th>To</th></tr></thead>
                  <tbody>
                    {(graph.edges ?? []).slice(0, 100).map((e, i) => (
                      <tr key={i}>
                        <td>
                          {resolveKind(e.from) && <Bdg c={KIND_COLOR[resolveKind(e.from)!] ?? 'm'}>{resolveKind(e.from)}</Bdg>}
                          <span style={{ marginLeft: 6, fontFamily: "'JetBrains Mono', monospace", fontSize: '0.75rem', color: 'var(--blue)' }}>{resolveLabel(e.from)}</span>
                        </td>
                        <td><Bdg c="a">{e.kind}</Bdg></td>
                        <td>
                          {resolveKind(e.to) && <Bdg c={KIND_COLOR[resolveKind(e.to)!] ?? 'm'}>{resolveKind(e.to)}</Bdg>}
                          <span style={{ marginLeft: 6, fontFamily: "'JetBrains Mono', monospace", fontSize: '0.75rem', color: 'var(--purple)' }}>{resolveLabel(e.to)}</span>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )
          })()}
        </>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Projects page (Phase 3)
// ---------------------------------------------------------------------------
function ProjectsPage() {
  const { current, projects, refreshProjects } = useWorkspace()
  const [discovering, setDiscovering] = useState(false)
  const [candidates, setCandidates] = useState<Project[]>([])
  const [showModal, setShowModal] = useState(false)
  const [selected, setSelected] = useState<Set<string>>(new Set())
  const [confirming, setConfirming] = useState(false)
  const [error, setError] = useState('')

  const runDiscover = async () => {
    if (!current) return
    setDiscovering(true)
    setError('')
    try {
      const r = await api.projects.discover(current)
      const cands = r.candidates ?? []
      setCandidates(cands)
      if (cands.length === 0) {
        setError('No new project candidates found in workspace roots.')
      } else {
        setSelected(new Set()) // reset selection
        setShowModal(true)
      }
    } catch (e) { setError(String(e)) }
    finally { setDiscovering(false) }
  }

  const toggleCandidate = (id: string) => {
    setSelected(prev => {
      const next = new Set(prev)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  }

  const toggleAll = () => {
    if (selected.size === candidates.length) {
      setSelected(new Set())
    } else {
      setSelected(new Set(candidates.map(c => c.id)))
    }
  }

  const confirmSelection = async () => {
    if (!current || selected.size === 0) return
    setConfirming(true)
    setError('')
    try {
      const ids = Array.from(selected)
      await api.projects.confirm(current, ids)
      setShowModal(false)
      setCandidates([])
      refreshProjects()
    } catch (e) { setError(String(e)) }
    finally { setConfirming(false) }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.12" title="Projects" />
      {error && <div className="msg-err" style={{ marginBottom: 12 }}>{error}</div>}

      {!current && <div style={{ color: 'var(--t3)', fontSize: '0.82rem', padding: '20px 0' }}>
        Select a workspace in the sidebar to view projects.
      </div>}

      {current && (
        <div className="card" style={{ marginBottom: 16 }}>
          <div className="frow" style={{ justifyContent: 'space-between' }}>
            <span style={{ fontSize: '0.82rem', color: 'var(--t2)' }}>
              {projects.length} project{projects.length !== 1 ? 's' : ''} registered
            </span>
            <button className="btn" onClick={runDiscover} disabled={discovering}>
              {discovering ? '⟳ Scanning…' : '🔍 Discover Projects'}
            </button>
          </div>
        </div>
      )}

      {current && projects.length > 0 ? (
        <div className="card">
          <div className="card-title">Projects in {current} ({projects.length})</div>
          <table className="tbl">
            <thead><tr><th>ID</th><th>Name</th><th>Root</th><th>Role</th></tr></thead>
            <tbody>
              {projects.map(p => (
                <tr key={p.id}>
                  <td><code>{p.id}</code></td>
                  <td>{p.name}</td>
                  <td><code style={{ fontSize: '0.72rem' }}>{p.root_path}</code></td>
                  <td><Bdg c="m">{p.role}</Bdg></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        current ? <div style={{ color: 'var(--t3)', fontSize: '0.82rem', padding: '20px 0' }}>
          No projects found for workspace {current}. Click "Discover Projects" to scan.
        </div> : null
      )}

      {/* ── Discovery Modal ── */}
      {showModal && (
        <div style={{
          position: 'fixed', inset: 0, zIndex: 10000,
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          background: 'oklch(0% 0 0 / 0.65)',
          backdropFilter: 'blur(6px)',
          animation: 'fadein 0.15s ease-out',
        }}>
          <div style={{
            background: 'oklch(14% 0.009 210)',
            border: '1px solid var(--border-hi)',
            borderRadius: 12,
            width: 560, maxHeight: '80vh',
            display: 'flex', flexDirection: 'column',
            boxShadow: '0 16px 60px oklch(0% 0 0 / 0.7)',
          }}>
            {/* Header */}
            <div style={{
              padding: '18px 22px',
              borderBottom: '1px solid var(--border)',
              display: 'flex', alignItems: 'center', justifyContent: 'space-between',
            }}>
              <div>
                <div style={{ fontSize: '0.95rem', fontWeight: 700, color: 'var(--t1)' }}>
                  Discover Projects
                </div>
                <div style={{ fontSize: '0.72rem', color: 'var(--t3)', marginTop: 3 }}>
                  Found {candidates.length} candidate{candidates.length !== 1 ? 's' : ''} in workspace roots
                </div>
              </div>
              <button
                className="btn-ghost"
                onClick={() => setShowModal(false)}
                style={{ padding: '4px 10px', fontSize: '0.8rem' }}
              >✕</button>
            </div>

            {/* Candidate list */}
            <div style={{ flex: 1, overflowY: 'auto', padding: '12px 22px' }}>
              <label
                className="check-row"
                style={{ marginBottom: 10, padding: '6px 0', borderBottom: '1px solid var(--border)' }}
              >
                <input
                  type="checkbox"
                  checked={selected.size === candidates.length && candidates.length > 0}
                  onChange={toggleAll}
                />
                <span style={{ fontWeight: 600, color: 'var(--t2)' }}>
                  Select all ({candidates.length})
                </span>
              </label>

              {candidates.map(c => (
                <label
                  key={c.id}
                  className="check-row"
                  style={{
                    padding: '10px 12px',
                    borderRadius: 6,
                    marginBottom: 4,
                    background: selected.has(c.id) ? 'oklch(68% 0.11 152 / 0.06)' : 'transparent',
                    border: `1px solid ${selected.has(c.id) ? 'oklch(68% 0.11 152 / 0.2)' : 'transparent'}`,
                    transition: 'background 0.12s, border-color 0.12s',
                  }}
                >
                  <input
                    type="checkbox"
                    checked={selected.has(c.id)}
                    onChange={() => toggleCandidate(c.id)}
                  />
                  <div style={{ flex: 1 }}>
                    <div style={{ fontWeight: 600, color: 'var(--t1)', fontSize: '0.84rem' }}>
                      {c.name}
                    </div>
                    <div style={{ fontSize: '0.7rem', color: 'var(--t3)', fontFamily: "'JetBrains Mono', monospace", marginTop: 2 }}>
                      {c.root_path}
                    </div>
                  </div>
                </label>
              ))}
            </div>

            {/* Footer */}
            <div style={{
              padding: '14px 22px',
              borderTop: '1px solid var(--border)',
              display: 'flex', gap: 10, justifyContent: 'flex-end',
            }}>
              <button className="btn-ghost" onClick={() => setShowModal(false)}>
                Cancel
              </button>
              <button
                className="btn"
                onClick={confirmSelection}
                disabled={confirming || selected.size === 0}
              >
                {confirming ? 'Registering…' : `Register ${selected.size} project${selected.size !== 1 ? 's' : ''}`}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Conversations page (Phase 5)
// ---------------------------------------------------------------------------
function ConversationsPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [wsId, setWsId] = usePersistedState('brainiak:cv:wsId', '')
  const [convs, setConvs] = useState<Conversation[]>([])
  const [query, setQuery] = useState('')
  const [searchResults, setSearchResults] = useState<ConversationMessage[]>([])
  const [loading, setLoading] = useState(false)
  const [syncing, setSyncing] = useState(false)
  const [syncMsg, setSyncMsg] = useState('')
  // Message view
  const [openConvId, setOpenConvId] = useState<string | null>(null)
  const [messages, setMessages] = useState<ConversationMessage[]>([])
  const [msgLoading, setMsgLoading] = useState(false)

  useEffect(() => {
    api.workspaces.list().then(ws => {
      setWorkspaces(ws)
      setWsId(cur => (cur && ws.some(w => w.id === cur)) ? cur : (ws[0]?.id ?? ''))
    }).catch(() => {})
  }, [])

  const loadList = useCallback(async (ws = wsId) => {
    if (!ws) return
    setLoading(true)
    try {
      const res = await api.conversations.list(ws)
      setConvs(res.conversations ?? [])
    } catch (e: any) { window.__termPush?.(`[convs] ${e.message ?? e}`) }
    finally { setLoading(false) }
  }, [wsId])

  // Auto-load when workspace changes
  useEffect(() => { if (wsId) loadList(wsId) }, [wsId])

  const doSearch = useCallback(async () => {
    if (!wsId || !query) return
    setLoading(true)
    try {
      const res = await api.conversations.search(wsId, query)
      setSearchResults(res.results ?? [])
    } catch (e: any) { window.__termPush?.(`[search] ${e.message ?? e}`) }
    finally { setLoading(false) }
  }, [wsId, query])

  const openMessages = async (convId: string) => {
    setOpenConvId(convId); setMessages([]); setMsgLoading(true)
    try {
      const res = await api.conversations.messages(convId)
      setMessages(res.messages ?? [])
    } catch (e: any) { window.__termPush?.(`[msgs] ${e.message ?? e}`) }
    finally { setMsgLoading(false) }
  }

  const syncVscode = async () => {
    if (!wsId) { setSyncMsg('Select a workspace first.'); return }
    setSyncing(true); setSyncMsg('')
    try {
      const res = await api.conversations.syncVscode(wsId)
      setSyncMsg(`Synced ${res.sessions} sessions · ${res.total_messages} messages`)
      loadList()
    } catch (e: any) { setSyncMsg(`Error: ${e.message ?? e}`) }
    finally { setSyncing(false) }
  }

  const getModel = (msg: ConversationMessage) => {
    try { const m = JSON.parse(msg.metadata_json ?? '{}'); return m.model ?? '' } catch { return '' }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.13" title="Conversations" />

      {/* Controls */}
      <div className="card">
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' as const, alignItems: 'center' }}>
          <select className="field" style={{ width: 'auto', minWidth: 180 }} value={wsId} onChange={e => setWsId(e.target.value)}>
            <option value="">Select workspace…</option>
            {workspaces.map(w => <option key={w.id} value={w.id}>{w.name || w.id}</option>)}
          </select>
          <button className="btn-ghost" onClick={() => loadList()} disabled={loading}>↺ Refresh</button>
          <button className="btn" onClick={syncVscode} disabled={syncing}>{syncing ? '⟳ Syncing…' : '⬇ Sync VS Code'}</button>
          {syncMsg && <span style={{ fontSize: '0.78rem', color: syncMsg.startsWith('Error') ? 'var(--danger)' : 'var(--accent)' }}>{syncMsg}</span>}
        </div>
      </div>

      {/* Search */}
      <div className="card">
        <div className="frow">
          <input className="field" style={{ flex: 1 }} placeholder="Search messages…" value={query}
            onChange={e => setQuery(e.target.value)} onKeyDown={e => e.key === 'Enter' && doSearch()} />
          <button className="btn-ghost" onClick={doSearch} disabled={loading || !query}>Search</button>
        </div>
        {searchResults.length > 0 && (
          <div style={{ marginTop: 12 }}>
            <div style={{ fontSize: '0.72rem', color: 'var(--t3)', marginBottom: 8 }}>Search results ({searchResults.length})</div>
            {searchResults.map((m, i) => (
              <div key={i} style={{ padding: '8px 0', borderBottom: '1px solid var(--border)', fontSize: '0.81rem', display: 'flex', gap: 10 }}>
                <Bdg c={m.role === 'user' ? 'b' : 'g'}>{m.role}</Bdg>
                <span style={{ color: 'var(--t2)' }}>{m.content?.slice(0, 300)}</span>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Conversations list */}
      {convs.length > 0 ? (
        <div className="card" style={{ padding: 0, overflow: 'auto' }}>
          <table className="tbl" style={{ margin: 0 }}>
            <thead>
              <tr><th>Title</th><th>Msgs</th><th>Source</th><th>Imported</th><th></th></tr>
            </thead>
            <tbody>
              {convs.map(c => (
                <tr key={c.id} onClick={() => openMessages(c.id)} style={{ cursor: 'pointer' }}>
                  <td>
                    <span style={{ fontWeight: 500, fontSize: '0.83rem' }}>{c.title ?? 'Untitled'}</span>
                    <div style={{ fontSize: '0.68rem', color: 'var(--t3)', fontFamily: "'JetBrains Mono', monospace" }}>{c.id?.slice(0, 18)}…</div>
                  </td>
                  <td style={{ textAlign: 'center' as const }}>{c.message_count}</td>
                  <td><Bdg c="v">{c.source}</Bdg></td>
                  <td style={{ color: 'var(--t3)', fontSize: '0.72rem', whiteSpace: 'nowrap' as const }}>{c.imported_at?.slice(0, 16)}</td>
                  <td>
                    <button className="btn-ghost" style={{ fontSize: '0.72rem', padding: '2px 8px' }}
                      onClick={ev => { ev.stopPropagation(); openMessages(c.id) }}>View</button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        !loading && wsId && (
          <div style={{ color: 'var(--t3)', textAlign: 'center' as const, padding: '40px 20px' }}>
            <div style={{ fontSize: '2rem', marginBottom: 10 }}>💬</div>
            <div>No conversations yet. Click "Sync VS Code" to import chat history.</div>
          </div>
        )
      )}

      {/* Messages modal */}
      {openConvId && (
        <div
          style={{ position: 'fixed', inset: 0, background: 'oklch(0% 0 0 / 0.75)', zIndex: 1000, display: 'flex', alignItems: 'stretch', justifyContent: 'flex-end' }}
          onClick={() => setOpenConvId(null)}
        >
          <div
            style={{ background: 'var(--surface)', borderLeft: '1px solid var(--border)', width: '100%', maxWidth: 640, overflow: 'auto', padding: 24, display: 'flex', flexDirection: 'column' as const, gap: 0 }}
            onClick={e => e.stopPropagation()}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 16, alignItems: 'center' }}>
              <div>
                <div style={{ fontWeight: 600 }}>{convs.find(c => c.id === openConvId)?.title ?? 'Conversation'}</div>
                <div style={{ fontSize: '0.7rem', color: 'var(--t3)', fontFamily: "'JetBrains Mono', monospace" }}>{openConvId}</div>
              </div>
              <button className="btn-ghost" style={{ padding: '2px 10px' }} onClick={() => setOpenConvId(null)}>✕</button>
            </div>
            {msgLoading ? (
              <div style={{ color: 'var(--t3)', textAlign: 'center' as const, padding: 40 }}>Loading messages…</div>
            ) : messages.length === 0 ? (
              <div style={{ color: 'var(--t3)', textAlign: 'center' as const, padding: 40 }}>No messages found.</div>
            ) : (
              <div style={{ display: 'flex', flexDirection: 'column' as const, gap: 12 }}>
                {messages.map((m, i) => {
                  const model = getModel(m)
                  const isUser = m.role === 'user'
                  return (
                    <div key={i} style={{ display: 'flex', flexDirection: 'column' as const, alignItems: isUser ? 'flex-end' : 'flex-start' }}>
                      <div style={{ display: 'flex', gap: 6, alignItems: 'center', marginBottom: 4, flexDirection: isUser ? 'row-reverse' as const : 'row' as const }}>
                        <Bdg c={isUser ? 'b' : 'g'}>{m.role}</Bdg>
                        {model && <Bdg c="a">{model}</Bdg>}
                        {m.timestamp && <span style={{ fontSize: '0.65rem', color: 'var(--t3)' }}>{String(m.timestamp).slice(0, 16)}</span>}
                      </div>
                      <div style={{
                        background: isUser ? 'oklch(25% 0.04 230)' : 'oklch(16% 0.005 210)',
                        border: '1px solid var(--border)',
                        borderRadius: isUser ? '12px 4px 12px 12px' : '4px 12px 12px 12px',
                        padding: '8px 14px',
                        fontSize: '0.82rem',
                        lineHeight: 1.6,
                        color: 'var(--t1)',
                        maxWidth: '90%',
                        whiteSpace: 'pre-wrap' as const,
                        wordBreak: 'break-word' as const,
                      }}>
                        {m.content}
                      </div>
                    </div>
                  )
                })}
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Skills page (Phase 7)
// ---------------------------------------------------------------------------
const STATUS_COLOR: Record<string, BdgColor> = {
  candidate: 'a', approved: 'b', installed: 'g', rejected: 'r',
}

function SkillsPage() {
  const { current } = useWorkspace()

  const ws = current
  const [skills, setSkills] = useState<WorkflowSkill[]>([])
  const [statusFilter, setStatusFilter] = useState('')
  const [loading, setLoading] = useState(false)
  const [expanded, setExpanded] = useState<Record<string, boolean>>({})

  const load = useCallback(async () => {
    if (!ws) return
    setLoading(true)
    try {
      const res = await api.skills.list(ws, statusFilter || undefined)
      setSkills(res.skills ?? [])
    } catch (e: any) { window.__termPush?.(`[skills] ${e.message ?? e}`) }
    finally { setLoading(false) }
  }, [ws, statusFilter])

  const toggle = (id: string) => setExpanded(prev => ({ ...prev, [id]: !prev[id] }))

  return (
    <div className="page">
      <PageHead prefix="sys.15" title="Workflow Skills" />
      <div className="card">
        <div className="frow">
          <select className="field" style={{ width: 'auto', minWidth: 140 }} value={statusFilter} onChange={e => { setStatusFilter(e.target.value) }}>
            <option value="">All Statuses</option>
            <option value="candidate">Candidate</option>
            <option value="approved">Approved</option>
            <option value="installed">Installed</option>
            <option value="rejected">Rejected</option>
          </select>
          <button className="btn" onClick={load} disabled={loading}>{loading ? '⟳ Loading…' : 'Load Skills'}</button>
        </div>
      </div>
      {skills.length > 0 ? (
        skills.map(s => (
          <div key={s.id} className="card" style={{ borderLeft: `3px solid ${STATUS_COLOR[s.status] ? 'var(--accent)' : 'var(--border)'}` }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', cursor: 'pointer' }}
              onClick={() => toggle(s.id)}>
              <div style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
                <Bdg c={STATUS_COLOR[s.status] ?? 'm'}>{s.status}</Bdg>
                <span style={{ fontWeight: 600, fontSize: '0.9rem' }}>{s.name}</span>
                <span style={{ color: 'var(--t3)', fontSize: '0.72rem' }}>
                  confidence {Math.round(s.confidence * 100)}%
                </span>
              </div>
              <span style={{ color: 'var(--t3)', fontSize: '0.72rem' }}>{expanded[s.id] ? '▲' : '▼'}</span>
            </div>
            {expanded[s.id] && (
              <div style={{ marginTop: 12, paddingTop: 12, borderTop: '1px solid var(--border)' }}>
                <p style={{ color: 'var(--t2)', fontSize: '0.83rem', marginBottom: 10 }}>{s.description}</p>
                {s.instructions && (
                  <pre className="snippet">{s.instructions}</pre>
                )}
                {s.trigger_conditions.length > 0 && (
                  <div style={{ marginTop: 10 }}>
                    <div className="sub-label">Triggers</div>
                    <div className="tag-row">
                      {s.trigger_conditions.map((t, i) => <Bdg key={i} c="b">{t}</Bdg>)}
                    </div>
                  </div>
                )}
                {s.recommended_tools.length > 0 && (
                  <div style={{ marginTop: 10 }}>
                    <div className="sub-label">Tools</div>
                    <div className="tag-row">
                      {s.recommended_tools.map((t, i) => <code key={i}>{t}</code>)}
                    </div>
                  </div>
                )}
                <div style={{ marginTop: 10, color: 'var(--t3)', fontSize: '0.72rem' }}>
                  updated: {s.updated_at?.slice(0, 16)}
                </div>
              </div>
            )}
          </div>
        ))
      ) : (
        <div style={{ color: 'var(--t3)', fontSize: '0.82rem', padding: '20px 0' }}>
          No skills found. Enter a workspace ID and click Load.
        </div>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Event Memory page (Phase 6)
// ---------------------------------------------------------------------------
function EventMemoryPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [wsId, setWsId] = usePersistedState('brainiak:em:wsId', '')
  const [events, setEvents] = useState<import('./types').EventMemory[]>([])
  const [eventType, setEventType] = useState('')
  const [query, setQuery] = useState('')
  const [loading, setLoading] = useState(false)
  const [selected, setSelected] = useState<import('./types').EventMemory | null>(null)

  useEffect(() => {
    api.workspaces.list().then(ws => {
      setWorkspaces(ws)
      setWsId(cur => (cur && ws.some(w => w.id === cur)) ? cur : (ws[0]?.id ?? ''))
    }).catch(() => {})
  }, [])

  const load = useCallback(async (ws = wsId) => {
    if (!ws) return
    setLoading(true)
    try {
      const res = await api.events.list(ws, eventType || undefined, query || undefined, undefined, 500)
      setEvents(res.events ?? [])
    } catch (e: any) { window.__termPush?.(`[events] ${e.message ?? e}`) }
    finally { setLoading(false) }
  }, [wsId, eventType, query])

  // Auto-load when workspace changes
  useEffect(() => { if (wsId) load(wsId) }, [wsId])

  const payloadPreview = (p: string) => {
    try {
      const obj = JSON.parse(p)
      const text = obj.content ?? obj.tool ?? obj.summary ?? obj.action ?? obj.description ?? p
      return typeof text === 'string' ? text.slice(0, 130) : JSON.stringify(text).slice(0, 130)
    } catch { return p.slice(0, 130) }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.14" title="Event Memory" />

      {/* Filters */}
      <div className="card">
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' as const, alignItems: 'center' }}>
          <select className="field" style={{ width: 'auto', minWidth: 160 }} value={wsId} onChange={e => setWsId(e.target.value)}>
            <option value="">Select workspace…</option>
            {workspaces.map(w => <option key={w.id} value={w.id}>{w.name || w.id}</option>)}
          </select>
          <select className="field" style={{ width: 'auto', minWidth: 150 }} value={eventType} onChange={e => { setEventType(e.target.value); setTimeout(() => load(), 50) }}>
            <option value="">All Types</option>
            <option value="mcp_call">mcp_call</option>
            <option value="mcp.tool.call">mcp.tool.call</option>
            <option value="import">import</option>
            <option value="decision">decision</option>
            <option value="agent">agent</option>
            <option value="manual.entry">manual.entry</option>
            <option value="context.note">context.note</option>
          </select>
          <input className="field" style={{ flex: 1, minWidth: 140 }} placeholder="Search payload…"
            value={query} onChange={e => setQuery(e.target.value)}
            onKeyDown={e => e.key === 'Enter' && load()} />
          <button className="btn" onClick={() => load()} disabled={loading}>{loading ? '⟳' : 'Load'}</button>
        </div>
        {events.length > 0 && (
          <div style={{ fontSize: '0.7rem', color: 'var(--t3)', marginTop: 8 }}>
            {events.length} events{eventType ? ` · type: ${eventType}` : ''}
          </div>
        )}
      </div>

      {/* Table */}
      {events.length > 0 ? (
        <div className="card" style={{ padding: 0, overflow: 'auto' }}>
          <table className="tbl" style={{ margin: 0 }}>
            <thead>
              <tr>
                <th>Type</th>
                <th>Source</th>
                <th>Project</th>
                <th style={{ minWidth: 220 }}>Payload</th>
                <th>Sens.</th>
                <th>Created</th>
              </tr>
            </thead>
            <tbody>
              {events.map(e => (
                <tr key={e.id} style={{ cursor: 'pointer' }} onClick={() => setSelected(e)}>
                  <td><Bdg c="a">{e.event_type}</Bdg></td>
                  <td style={{ color: 'var(--t3)', fontSize: '0.72rem', whiteSpace: 'nowrap' as const }}>{e.source}</td>
                  <td style={{ color: 'var(--t3)', fontSize: '0.72rem' }}>{e.project_id?.slice(0, 14) ?? '—'}</td>
                  <td style={{ maxWidth: 280, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' as const }}>
                    <code style={{ fontSize: '0.72rem', color: 'var(--t2)' }}>{payloadPreview(e.payload_json)}</code>
                  </td>
                  <td><Bdg c={e.sensitivity === 'sensitive' ? 'r' : 'm'}>{e.sensitivity}</Bdg></td>
                  <td style={{ color: 'var(--t3)', fontSize: '0.72rem', whiteSpace: 'nowrap' as const }}>{e.created_at?.slice(0, 16)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <div style={{ color: 'var(--t3)', fontSize: '0.82rem', padding: '40px 20px', textAlign: 'center' as const }}>
          {wsId ? (
            <>
              <div style={{ fontSize: '2rem', marginBottom: 10 }}>📭</div>
              <div>No events found.</div>
              <div style={{ fontSize: '0.72rem', marginTop: 4 }}>Record events via MCP tools or <code>brainiak memory record-event</code>.</div>
            </>
          ) : <div>Select a workspace to view events.</div>}
        </div>
      )}

      {/* Detail modal */}
      {selected && (
        <div
          style={{ position: 'fixed', inset: 0, background: 'oklch(0% 0 0 / 0.7)', zIndex: 1000, display: 'flex', alignItems: 'center', justifyContent: 'center', padding: 20 }}
          onClick={() => setSelected(null)}
        >
          <div
            style={{ background: 'var(--surface)', border: '1px solid var(--border)', borderRadius: 10, maxWidth: 720, width: '100%', maxHeight: '85vh', overflow: 'auto', padding: 24 }}
            onClick={e => e.stopPropagation()}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 14 }}>
              <Bdg c="a">{selected.event_type}</Bdg>
              <button className="btn-ghost" style={{ padding: '2px 10px' }} onClick={() => setSelected(null)}>✕</button>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: '120px 1fr', gap: '5px 12px', fontSize: '0.78rem', marginBottom: 14 }}>
              {([['ID', selected.id], ['Workspace', selected.workspace_id], ['Source', selected.source], ['Project', selected.project_id ?? '—'], ['Sensitivity', selected.sensitivity], ['Created', selected.created_at?.slice(0, 19) ?? '']] as [string, string][]).map(([k, v]) => (
                <>
                  <span style={{ color: 'var(--t3)', fontFamily: "'JetBrains Mono', monospace" }}>{k}</span>
                  <span style={{ color: 'var(--t1)' }}>{v}</span>
                </>
              ))}
            </div>
            <div style={{ fontSize: '0.72rem', color: 'var(--t3)', marginBottom: 5 }}>Payload JSON</div>
            <pre style={{ background: 'oklch(10% 0.008 210)', borderRadius: 6, padding: '10px 14px', fontSize: '0.72rem', overflowX: 'auto', color: 'var(--t2)', lineHeight: 1.6, margin: 0 }}>
              {(() => { try { return JSON.stringify(JSON.parse(selected.payload_json), null, 2) } catch { return selected.payload_json } })()}
            </pre>
          </div>
        </div>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Knowledge Page — Global knowledge base browser ("mini-Confluence")
// ---------------------------------------------------------------------------

type Fact = {
  id: string; workspace_id: string; project_id?: string | null; fact: string;
  themes: string[]; category: string; language?: string | null;
  tags: string[]; confidence: number; sensitivity: string; created_at: string
}

type WorkspaceInfo = { id: string; name: string }
type ProjectInfo = { id: string; name: string; root_path: string }

const CATEGORIES = [
  { key: '',           label: 'All',        icon: '📚', color: 'var(--t2)' },
  { key: 'documentation', label: 'Docs',    icon: '📄', color: 'oklch(65% 0.12 230)' },
  { key: 'snippet',    label: 'Snippets',   icon: '📋', color: 'oklch(70% 0.14 180)' },
  { key: 'architecture', label: 'Arch',     icon: '🏗️', color: 'oklch(68% 0.10 260)' },
  { key: 'dependency', label: 'Deps',       icon: '🔗', color: 'oklch(68% 0.11 152)' },
  { key: 'known_bug',  label: 'Bugs',       icon: '🐛', color: 'oklch(58% 0.16 22)' },
  { key: 'breaking_change', label: 'Breaking', icon: '⚠️', color: 'oklch(65% 0.17 40)' },
  { key: 'security',   label: 'Security',   icon: '🔒', color: 'oklch(60% 0.15 0)' },
  { key: 'performance', label: 'Perf',      icon: '⚡', color: 'oklch(72% 0.15 100)' },
  { key: 'best_practice', label: 'Practices', icon: '✅', color: 'oklch(65% 0.13 140)' },
  { key: 'general',    label: 'General',    icon: '💡', color: 'var(--t3)' },
]

// ── Lightweight markdown renderer ─────────────────────────────────────────────
function _mdInline(text: string): React.ReactNode[] {
  const tokens: React.ReactNode[] = []
  let s = text, k = 0
  while (s.length > 0) {
    // **bold**
    const bm = s.match(/^\*\*(.+?)\*\*/)
    if (bm) { tokens.push(<strong key={k++} style={{ color: 'var(--t1)', fontWeight: 700 }}>{bm[1]}</strong>); s = s.slice(bm[0].length); continue }
    // *italic*
    const im = s.match(/^\*([^*\n]+)\*/)
    if (im) { tokens.push(<em key={k++} style={{ color: 'var(--t2)' }}>{im[1]}</em>); s = s.slice(im[0].length); continue }
    // `code`
    const cm = s.match(/^`([^`\n]+)`/)
    if (cm) {
      tokens.push(<code key={k++} style={{ background: 'oklch(14% 0.01 220)', padding: '0 4px', borderRadius: 3, fontSize: '0.88em', color: 'oklch(76% 0.14 250)', fontFamily: "'JetBrains Mono',monospace" }}>{cm[1]}</code>)
      s = s.slice(cm[0].length); continue
    }
    // [text](url)
    const lm = s.match(/^\[([^\]]+)\]\((https?:\/\/[^)]+)\)/)
    if (lm) { tokens.push(<a key={k++} href={lm[2]} target="_blank" rel="noopener noreferrer" style={{ color: 'var(--accent)' }}>{lm[1]}</a>); s = s.slice(lm[0].length); continue }
    // bare https://
    const um = s.match(/^(https?:\/\/[^\s)>\]]+)/)
    if (um) {
      const url = um[1].replace(/[.,;!?:]+$/, '')
      tokens.push(<a key={k++} href={url} target="_blank" rel="noopener noreferrer" style={{ color: 'var(--accent)', wordBreak: 'break-all' }}>{url}</a>)
      s = s.slice(url.length); continue
    }
    // accumulate plain char
    if (typeof tokens[tokens.length - 1] === 'string') {
      tokens[tokens.length - 1] = (tokens[tokens.length - 1] as string) + s[0]
    } else { tokens.push(s[0]) }
    s = s.slice(1)
  }
  return tokens
}

function renderMarkdown(text: string): React.ReactNode {
  if (!text) return null
  const segments: Array<{ type: 'text' | 'code'; content: string; lang: string }> = []
  const fenceRe = /```(\w*)\n([\s\S]*?)```/g
  let last = 0, m: RegExpExecArray | null
  while ((m = fenceRe.exec(text))) {
    if (m.index > last) segments.push({ type: 'text', content: text.slice(last, m.index), lang: '' })
    segments.push({ type: 'code', content: m[2], lang: m[1] })
    last = m.index + m[0].length
  }
  if (last < text.length) segments.push({ type: 'text', content: text.slice(last), lang: '' })

  return (
    <>
      {segments.map((seg, si) => {
        if (seg.type === 'code') return (
          <pre key={si} style={{ background: 'oklch(10% 0.008 220)', border: '1px solid oklch(22% 0.01 220)', borderRadius: 6, padding: '8px 12px', fontSize: '0.75rem', overflowX: 'auto', color: 'oklch(80% 0.06 220)', fontFamily: "'JetBrains Mono',monospace", marginTop: 8, marginBottom: 8 }}>
            {seg.lang && <span style={{ fontSize: '0.6rem', color: 'var(--t3)', display: 'block', marginBottom: 4 }}>{seg.lang}</span>}
            {seg.content.trimEnd()}
          </pre>
        )
        const lines = seg.content.split('\n')
        return (
          <div key={si}>
            {lines.map((line, li) => {
              if (line.trim() === '') return <div key={li} style={{ height: 6 }} />
              // headings
              const hm = line.match(/^(#{1,3})\s+(.+)/)
              if (hm) {
                const sizes = ['1rem', '0.9rem', '0.82rem']
                return <div key={li} style={{ fontWeight: 700, fontSize: sizes[hm[1].length - 1], color: 'var(--t1)', marginTop: 10, marginBottom: 4 }}>{_mdInline(hm[2])}</div>
              }
              // list items
              const listm = line.match(/^\s*[-*+]\s+(.+)/) || line.match(/^\s*\d+\.\s+(.+)/)
              if (listm) return (
                <div key={li} style={{ display: 'flex', gap: 6, paddingLeft: 10, marginBottom: 2, lineHeight: 1.6 }}>
                  <span style={{ color: 'var(--t3)', minWidth: 10, marginTop: 1 }}>·</span>
                  <span>{_mdInline(listm[1])}</span>
                </div>
              )
              return <div key={li} style={{ marginBottom: 2, lineHeight: 1.65 }}>{_mdInline(line)}</div>
            })}
          </div>
        )
      })}
    </>
  )
}
// ─────────────────────────────────────────────────────────────────────────────

function KnowledgePage() {
  const [facts, setFacts] = useState<Fact[]>([])
  const [total, setTotal] = useState(0)
  const [query, setQuery] = useState('')
  const [workspaceId, setWorkspaceId] = useState('global')
  const [projectId, setProjectId] = useState('')
  const [category, setCategory] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [page, setPage] = useState(0)
  const [expandedId, setExpandedId] = useState<string | null>(null)
  const [modalFact, setModalFact] = useState<Fact | null>(null)
  const [workspaces, setWorkspaces] = useState<WorkspaceInfo[]>([])
  const [projects, setProjects] = useState<ProjectInfo[]>([])
  // Manual fact creation
  const [showAdd, setShowAdd] = useState(false)
  const [newFact, setNewFact] = useState('')
  const [newCat, setNewCat] = useState('general')
  const [newThemes, setNewThemes] = useState('')
  const [addingFact, setAddingFact] = useState(false)
  const pageSize = 25

  // Load workspaces
  useEffect(() => {
    (async () => {
      try {
        const ws = await (api as any).workspaces?.list() as WorkspaceInfo[] | undefined
        if (ws && ws.length > 0) setWorkspaces(ws)
      } catch { /* ok */ }
    })()
  }, [])

  // Load projects when workspace changes
  useEffect(() => {
    if (workspaceId === 'global') { setProjects([]); setProjectId(''); return }
    ;(async () => {
      try {
        const r = await (api as any).projects?.list(workspaceId)
        if (r?.projects) setProjects(r.projects)
      } catch { setProjects([]) }
    })()
  }, [workspaceId])

  const load = useCallback(async (pageNum: number) => {
    setBusy(true); setError('')
    try {
      const r = await (api as any).knowledge?.list?.({
        query: query || undefined,
        workspace_id: workspaceId || 'global',
        project_id: projectId || undefined,
        category: category || undefined,
        limit: pageSize,
        offset: pageNum * pageSize,
      })
      if (r) {
        setFacts(r.facts ?? [])
        setTotal(r.total ?? 0)
      }
    } catch (e: any) { setError(e.message ?? 'Failed to load facts') }
    finally { setBusy(false) }
  }, [query, workspaceId, projectId, category])

  useEffect(() => { load(0); setPage(0) }, [load])

  const goPage = (n: number) => { setPage(n); load(n) }

  const totalPages = Math.ceil(total / pageSize)
  const pages: number[] = []
  const start = Math.max(0, page - 3)
  const end = Math.min(totalPages, page + 4)
  for (let i = start; i < end; i++) pages.push(i)
  if (start > 0) pages.unshift(-1)
  if (end < totalPages) pages.push(-1)

  const trunc = (s: string, n: number) => s.length > n ? s.slice(0, n) + '…' : s
  const ts = (ts: string) => {
    try { return new Date(ts).toLocaleString() } catch { return ts.slice(0, 19) }
  }

  const handleAddFact = async () => {
    if (!newFact.trim()) return
    setAddingFact(true)
    try {
      const themes = newThemes ? newThemes.split(',').map(t => t.trim()).filter(Boolean) : []
      await (api as any).knowledge?.create?.({
        fact: newFact.trim(),
        category: newCat,
        themes,
        workspace_id: workspaceId || 'global',
        project_id: projectId || undefined,
      })
      setNewFact(''); setNewThemes(''); setShowAdd(false)
      load(page)
    } catch (e: any) { setError(e.message ?? 'Failed to add fact') }
    finally { setAddingFact(false) }
  }

  // ----- category badge render -----
  const catInfo = (cat: string) => CATEGORIES.find(c => c.key === cat) ?? CATEGORIES[0]

  const categoryBadge = (cat: string, size: 'sm' | 'md' = 'sm') => {
    const ci = catInfo(cat)
    return (
      <span style={{
        display: 'inline-flex', alignItems: 'center', gap: 3,
        padding: size === 'sm' ? '1px 7px' : '3px 10px',
        borderRadius: 4, fontSize: size === 'sm' ? '0.62rem' : '0.7rem',
        fontWeight: 600, letterSpacing: '0.04em',
        background: ci.color + '18', color: ci.color,
        border: `1px solid ${ci.color}40`,
        fontFamily: "'JetBrains Mono', monospace",
      }}>
        {ci.icon} {ci.label}
      </span>
    )
  }

  const tagChip = (t: string) => (
    <span key={t} style={{
      display: 'inline-flex', padding: '0px 6px', borderRadius: 3, fontSize: '0.6rem',
      background: 'var(--border)', color: 'var(--t3)', fontFamily: "'JetBrains Mono', monospace",
    }}>{t}</span>
  )

  const renderFact = (f: Fact) => {
    const isExpanded = expandedId === f.id
    const ci = catInfo(f.category)

    return (
      <div key={f.id} style={{
        background: 'var(--surface)', border: '1px solid var(--border)', borderRadius: 8,
        padding: '12px 16px', marginBottom: 8, cursor: 'pointer',
        transition: 'border-color 0.18s, background 0.18s', borderLeft: `3px solid ${ci.color}`,
        ...(isExpanded ? { borderColor: 'var(--accent-dim)', background: 'var(--surface-hi)' } : {}),
      }}
        onClick={() => setExpandedId(isExpanded ? null : f.id)}
      >
        {/* Top row: icon + category + project + language */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8, flexWrap: 'wrap' as const }}>
          <span style={{ fontSize: '1.1rem' }}>{ci.icon}</span>
          {categoryBadge(f.category, 'sm')}
          {f.project_id && (
            <span style={{
              fontSize: '0.62rem', fontWeight: 600, color: 'oklch(73% 0.13 72)',
              background: 'oklch(73% 0.13 72 / 0.12)', padding: '1px 7px', borderRadius: 4,
            }}>📦 {f.project_id}</span>
          )}
          {f.language && (
            <span style={{
              fontSize: '0.62rem', color: 'oklch(72% 0.12 198)',
              background: 'oklch(72% 0.12 198 / 0.12)', padding: '1px 7px', borderRadius: 4,
            }}>🔤 {f.language}</span>
          )}
          <div style={{ flex: 1 }} />
          <span title="Confidence" style={{ fontSize: '0.62rem', color: 'var(--t3)', display: 'flex', alignItems: 'center', gap: 3 }}>
            <span style={{
              background: f.confidence > 0.7 ? 'var(--accent)' : 'var(--amber)',
              width: 6, height: 6, borderRadius: '50%', display: 'inline-block',
            }} />
            {Math.round(f.confidence * 100)}%
          </span>
          <button
            className="btn-ghost" style={{ fontSize: '0.62rem', padding: '1px 7px' }}
            onClick={e => { e.stopPropagation(); setModalFact(f) }}
          >View Full ↗</button>
        </div>

        {/* Fact text */}
        <div style={{ fontSize: '0.82rem', color: 'var(--t1)', lineHeight: 1.55, wordBreak: 'break-word', paddingLeft: 4 }}>
          {isExpanded ? renderMarkdown(f.fact) : renderMarkdown(trunc(f.fact, 240))}
        </div>

        {/* Tags row */}
        {f.tags && f.tags.length > 0 && (
          <div style={{ display: 'flex', gap: 4, marginTop: 8, flexWrap: 'wrap' as const }}>
            {f.tags.map(tagChip)}
          </div>
        )}

        {/* Timestamp */}
        <div style={{ display: 'flex', justifyContent: 'space-between', marginTop: 6, fontSize: '0.62rem', color: 'var(--t3)' }}>
          <span>{ts(f.created_at)}</span>
          <span>{f.sensitivity}</span>
        </div>

        {/* Expanded details */}
        {isExpanded && (
          <div style={{ marginTop: 12, padding: '10px 14px', background: 'oklch(11% 0.008 210)', borderRadius: 6, fontSize: '0.7rem', color: 'var(--t3)', fontFamily: "'JetBrains Mono', monospace" }}>
            <div><b>ID:</b> {f.id}</div>
            <div><b>Workspace:</b> {f.workspace_id}</div>
            <div><b>Category:</b> {f.category} · <b>Sensitivity:</b> {f.sensitivity}</div>
            <div><b>Themes:</b> {(f.themes ?? []).join(', ') || '—'}</div>
            <div style={{ marginTop: 6, color: 'var(--t2)' }}>{renderMarkdown(f.fact)}</div>
          </div>
        )}
      </div>
    )
  }

  return (
    <div className="page">
      <PageHead prefix="sys.08" title="Global Knowledge" />

      {/* ── Selectors row ── */}
      <div style={{ display: 'flex', gap: 10, alignItems: 'flex-end', flexWrap: 'wrap', marginBottom: 10 }}>
        {/* Workspace */}
        <div style={{ minWidth: 160 }}>
          <div className="sub-label">Workspace</div>
          <select className="field" style={{ width: '100%', padding: '6px 8px' }}
            value={workspaceId} onChange={e => { setWorkspaceId(e.target.value); setProjectId('') }}>
            <option value="global">🌐 Global</option>
            {workspaces.map(w => (
              <option key={w.id} value={w.id}>{w.name}</option>
            ))}
          </select>
        </div>

        {/* Project (when workspace is not global) */}
        {workspaceId !== 'global' && projects.length > 0 && (
          <div style={{ minWidth: 160 }}>
            <div className="sub-label">Project</div>
            <select className="field" style={{ width: '100%', padding: '6px 8px' }}
              value={projectId} onChange={e => setProjectId(e.target.value)}>
              <option value="">All Projects</option>
              {projects.map(p => (
                <option key={p.id} value={p.id}>{p.name}</option>
              ))}
            </select>
          </div>
        )}

        {/* Search */}
        <div style={{ flex: 1, minWidth: 160 }}>
          <div className="sub-label">Search</div>
          <input className="field" style={{ width: '100%' }} placeholder="Search facts…"
            value={query} onChange={e => setQuery(e.target.value)}
            onKeyDown={e => { if (e.key === 'Enter') { setExpandedId(null); load(0) } }}
          />
        </div>

        <div style={{ display: 'flex', alignItems: 'flex-end' }}>
          <button className="btn" style={{ height: 34 }} onClick={() => { setExpandedId(null); load(0) }} disabled={busy}>
            {busy ? '⟳' : '🔍'}
          </button>
        </div>
      </div>

      {/* ── Category filter chips ── */}
      <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', marginBottom: 12 }}>
        {CATEGORIES.map(c => (
          <button key={c.key}
            onClick={() => { setCategory(c.key === category ? '' : c.key); setExpandedId(null) }}
            style={{
              display: 'inline-flex', alignItems: 'center', gap: 4,
              padding: '3px 10px', borderRadius: 14, border: '1px solid var(--border)',
              background: c.key === category ? c.color + '20' : 'transparent',
              color: c.key === category ? c.color : 'var(--t3)',
              borderColor: c.key === category ? c.color + '60' : 'var(--border)',
              fontSize: '0.68rem', cursor: 'pointer', fontWeight: c.key === category ? 600 : 400,
              transition: 'all 0.15s',
            }}
          >{c.icon} {c.label}</button>
        ))}
        <button className="btn-ghost" style={{ fontSize: '0.68rem', padding: '3px 10px', borderRadius: 14 }}
          onClick={() => setShowAdd(!showAdd)}>
          {showAdd ? '✕ Cancel' : '+ Add Fact'}
        </button>
      </div>

      {/* ── Add Fact form ── */}
      {showAdd && (
        <div style={{
          background: 'var(--surface-hi)', border: '1px solid var(--accent-dim)', borderRadius: 8,
          padding: 14, marginBottom: 14,
        }}>
          <div style={{ fontSize: '0.78rem', fontWeight: 600, marginBottom: 10, color: 'var(--t1)' }}>✏️ Add Knowledge Fact</div>
          <textarea className="field" style={{ width: '100%', minHeight: 70, marginBottom: 8 }}
            placeholder="Enter a fact, tip, snippet, or known issue…"
            value={newFact} onChange={e => setNewFact(e.target.value)}
          />
          <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
            <div style={{ minWidth: 120 }}>
              <div className="sub-label">Category</div>
              <select className="field" style={{ width: '100%', padding: '4px 6px', fontSize: '0.7rem' }}
                value={newCat} onChange={e => setNewCat(e.target.value)}>
                {CATEGORIES.filter(c => c.key !== '').map(c => (
                  <option key={c.key} value={c.key}>{c.label}</option>
                ))}
              </select>
            </div>
            <div style={{ flex: 1, minWidth: 140 }}>
              <div className="sub-label">Themes (comma-separated)</div>
              <input className="field" style={{ width: '100%' }} placeholder="e.g. rust, axum, testing"
                value={newThemes} onChange={e => setNewThemes(e.target.value)}
              />
            </div>
            <div style={{ display: 'flex', alignItems: 'flex-end' }}>
              <button className="btn" style={{ height: 30, fontSize: '0.72rem' }}
                onClick={handleAddFact} disabled={addingFact || !newFact.trim()}>
                {addingFact ? 'Saving…' : 'Save Fact'}
              </button>
            </div>
          </div>
        </div>
      )}

      {error && <div className="msg-err">{error}</div>}

      {/* ── Stats bar ── */}
      <div style={{ marginBottom: 8, fontSize: '0.7rem', color: 'var(--t3)', display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
        <span>{total} facts {query || category || projectId ? '· filtered' : ''}</span>
        {totalPages > 1 && <span>Page {page + 1} of {totalPages}</span>}
      </div>

      {/* ── Facts list ── */}
      <div>
        {facts.length === 0 && !busy && (
          <div style={{ padding: '60px 20px', textAlign: 'center', color: 'var(--t3)' }}>
            <div style={{ fontSize: '2.5rem', marginBottom: 12 }}>📚</div>
            <div style={{ fontSize: '0.9rem', marginBottom: 6 }}>No facts yet</div>
            <div style={{ fontSize: '0.72rem' }}>
              Run <code>brainiak api</code> then <code>POST /api/v1/ops/knowledge/populate/projects</code>
            </div>
            <div style={{ fontSize: '0.72rem', marginTop: 4, color: 'var(--t3)' }}>
              or click <b>+ Add Fact</b> to manually contribute knowledge.
            </div>
          </div>
        )}
        {facts.map(renderFact)}
      </div>

      {/* ── Pagination ── */}
      {totalPages > 1 && (
        <div style={{ display: 'flex', justifyContent: 'center', gap: 6, marginTop: 20, marginBottom: 10 }}>
          <button className="btn-ghost" style={{ width: 32, justifyContent: 'center', padding: '4px 0' }}
            disabled={page === 0} onClick={() => goPage(page - 1)}>◀</button>
          {pages.map((pg, i) => pg === -1 ? (
            <span key={`el-${i}`} style={{ width: 32, textAlign: 'center', color: 'var(--t3)', paddingTop: 4 }}>…</span>
          ) : (
            <button key={pg}
              className={pg === page ? 'btn' : 'btn-ghost'}
              style={{ width: 32, justifyContent: 'center', padding: '4px 0' }}
              onClick={() => goPage(pg)}
            >{pg + 1}</button>
          ))}
          <button className="btn-ghost" style={{ width: 32, justifyContent: 'center', padding: '4px 0' }}
            disabled={page >= totalPages - 1} onClick={() => goPage(page + 1)}>▶</button>
        </div>
      )}

      {/* ── Fact detail modal ── */}
      {modalFact && (
        <div
          style={{ position: 'fixed', inset: 0, background: 'oklch(0% 0 0 / 0.78)', zIndex: 1100, display: 'flex', alignItems: 'center', justifyContent: 'center', padding: 20 }}
          onClick={() => setModalFact(null)}
        >
          <div
            style={{ background: 'var(--surface)', border: '1px solid var(--border)', borderRadius: 12, maxWidth: 760, width: '100%', maxHeight: '88vh', overflow: 'auto', padding: 28, display: 'flex', flexDirection: 'column' as const, gap: 16 }}
            onClick={e => e.stopPropagation()}
          >
            {/* Modal header */}
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start' }}>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' as const, alignItems: 'center' }}>
                {categoryBadge(modalFact.category, 'md')}
                {modalFact.language && <Bdg c="b">{modalFact.language}</Bdg>}
                {modalFact.sensitivity !== 'internal' && <Bdg c="r">{modalFact.sensitivity}</Bdg>}
              </div>
              <button className="btn-ghost" style={{ padding: '2px 10px' }} onClick={() => setModalFact(null)}>✕</button>
            </div>

            {/* Fact content — try to parse as JSON structured fact */}
            {(() => {
              let structured: { title?: string; summary?: string; description?: string; examples?: string[]; links?: string[] } | null = null
              try { structured = JSON.parse(modalFact.fact) } catch { /* plain text */ }
              if (structured && typeof structured === 'object' && (structured.title || structured.summary || structured.description)) {
                return (
                  <div>
                    {structured.title && <div style={{ fontSize: '1.1rem', fontWeight: 700, color: 'var(--t1)', marginBottom: 8 }}>{structured.title}</div>}
                    {structured.summary && <div style={{ fontSize: '0.88rem', color: 'var(--t2)', lineHeight: 1.65, marginBottom: 12 }}>{structured.summary}</div>}
                    {structured.description && (
                      <div style={{ fontSize: '0.83rem', color: 'var(--t2)', lineHeight: 1.7, whiteSpace: 'pre-wrap' as const }}>{structured.description}</div>
                    )}
                    {structured.examples && structured.examples.length > 0 && (
                      <div style={{ marginTop: 14 }}>
                        <div style={{ fontSize: '0.72rem', color: 'var(--t3)', marginBottom: 6, fontWeight: 600 }}>EXAMPLES</div>
                        {structured.examples.map((ex, i) => (
                          <pre key={i} style={{ background: 'oklch(10% 0.008 210)', borderRadius: 6, padding: '8px 12px', fontSize: '0.75rem', overflowX: 'auto', color: 'var(--t2)', marginBottom: 8 }}>{ex}</pre>
                        ))}
                      </div>
                    )}
                    {structured.links && structured.links.length > 0 && (
                      <div style={{ marginTop: 12 }}>
                        <div style={{ fontSize: '0.72rem', color: 'var(--t3)', marginBottom: 6, fontWeight: 600 }}>LINKS</div>
                        {structured.links.map((l, i) => (
                          <div key={i}><a href={l} target="_blank" rel="noopener noreferrer" style={{ color: 'var(--accent)', fontSize: '0.8rem' }}>{l}</a></div>
                        ))}
                      </div>
                    )}
                  </div>
                )
              }
              // Render plain markdown-ish text
              return (
                <div style={{ fontSize: '0.85rem', color: 'var(--t1)', lineHeight: 1.75 }}>
                  {renderMarkdown(modalFact.fact)}
                </div>
              )
            })()}

            {/* Metadata footer */}
            <div style={{ borderTop: '1px solid var(--border)', paddingTop: 12, display: 'grid', gridTemplateColumns: '100px 1fr', gap: '4px 10px', fontSize: '0.72rem' }}>
              {[['ID', modalFact.id], ['Workspace', modalFact.workspace_id], ['Category', modalFact.category], ['Themes', (modalFact.themes ?? []).join(', ') || '—'], ['Created', ts(modalFact.created_at)]].map(([k, v]) => (
                <>
                  <span style={{ color: 'var(--t3)' }}>{k}</span>
                  <span style={{ color: 'var(--t2)', fontFamily: "'JetBrains Mono', monospace", fontSize: '0.69rem' }}>{v}</span>
                </>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Navigation
// ---------------------------------------------------------------------------

const NAV_SECTIONS = [
  { heading: 'Core',         pages: ['Overview', 'Workspaces', 'Model Providers', 'Subagents'] },
  { heading: 'Intelligence', pages: ['Context Pack', 'Memory Browser', 'Graph', 'Projects', 'Conversations', 'Skills', 'Event Memory', 'Knowledge'] },
  { heading: 'Operations',   pages: ['Backup', 'Audit', 'Security', 'Settings'] },
] as const

type NavPage = 'Overview' | 'Workspaces' | 'Model Providers' | 'Subagents' | 'Context Pack' | 'Memory Browser' | 'Graph' | 'Projects' | 'Conversations' | 'Skills' | 'Event Memory' | 'Knowledge' | 'Backup' | 'Audit' | 'Security' | 'Settings'

function PageContent({ page, onApiKeySaved }: { page: NavPage; onApiKeySaved: () => void }) {
  // Only the active page is rendered — inactive pages are unmounted to free memory and stop effects.
  switch (page) {
    case 'Overview':       return <OverviewPage />
    case 'Workspaces':      return <WorkspacesPage />
    case 'Model Providers': return <ProvidersPage />
    case 'Subagents':       return <SubagentsPage />
    case 'Context Pack':    return <ContextPackPage />
    case 'Memory Browser':  return <MemoryBrowserPage />
    case 'Graph':           return <GraphPage />
    case 'Projects':        return <ProjectsPage />
    case 'Conversations':   return <ConversationsPage />
    case 'Skills':         return <SkillsPage />
    case 'Event Memory':    return <EventMemoryPage />
    case 'Knowledge':      return <KnowledgePage />
    case 'Backup':         return <BackupPage />
    case 'Audit':          return <AuditPage />
    case 'Security':       return <SecurityPage />
    case 'Settings':       return <SettingsPage onSaved={onApiKeySaved} />
  }
}

// ---------------------------------------------------------------------------
// Terminal Panel
// ---------------------------------------------------------------------------

function TerminalPanel() {
  const [expanded, setExpanded] = useState(false)
  const [logs, setLogs] = useState<string[]>([])
  const logRef = useRef<HTMLDivElement>(null)

  // Expose a global push function so command buttons can feed output here
  useEffect(() => {
    ;(window as unknown as Record<string, unknown>).__termPush = (line: string) => {
      setLogs(prev => [...prev.slice(-499), line])
    }
    return () => { delete (window as unknown as Record<string, unknown>).__termPush }
  }, [])

  useEffect(() => {
    if (expanded && logRef.current) {
      logRef.current.scrollTop = logRef.current.scrollHeight
    }
  }, [logs, expanded])

  const pill = (
    <div
      onClick={() => setExpanded(e => !e)}
      style={{
        position: 'fixed', bottom: 20, right: 24, zIndex: 9999,
        display: 'flex', alignItems: 'center', gap: 8,
        background: 'oklch(13% 0.015 220 / 0.96)',
        border: '1px solid var(--border)',
        borderRadius: 999, padding: '6px 14px',
        cursor: 'pointer', userSelect: 'none',
        boxShadow: '0 4px 18px oklch(0% 0 0 / 0.5)',
        backdropFilter: 'blur(12px)',
        transition: 'transform 0.12s, box-shadow 0.12s',
      }}
      onMouseEnter={e => { (e.currentTarget as HTMLElement).style.transform = 'scale(1.04)' }}
      onMouseLeave={e => { (e.currentTarget as HTMLElement).style.transform = 'scale(1)' }}
    >
      <span style={{ fontSize: '0.82rem' }}>⌨</span>
      <span style={{ fontSize: '0.75rem', color: 'var(--t2)', fontWeight: 600 }}>Terminal</span>
      {logs.length > 0 && (
        <span style={{
          background: 'var(--accent)', color: 'oklch(10% 0.01 210)',
          borderRadius: 999, fontSize: '0.62rem', fontWeight: 700,
          padding: '1px 6px', minWidth: 18, textAlign: 'center',
        }}>{logs.length}</span>
      )}
      <span style={{ fontSize: '0.72rem', color: 'var(--t3)' }}>{expanded ? '▼' : '▲'}</span>
    </div>
  )

  const panel = expanded && (
    <div style={{
      position: 'fixed', bottom: 60, right: 24, zIndex: 9998,
      width: 580, height: 360,
      background: 'oklch(9% 0.012 215)',
      border: '1px solid oklch(28% 0.04 220)',
      borderRadius: 10,
      boxShadow: '0 12px 50px oklch(0% 0 0 / 0.7)',
      display: 'flex', flexDirection: 'column',
      overflow: 'hidden',
      backdropFilter: 'blur(14px)',
      animation: 'fadeSlideUp 0.15s ease',
    }}>
      <div style={{
        display: 'flex', alignItems: 'center', justifyContent: 'space-between',
        padding: '8px 14px',
        borderBottom: '1px solid var(--border)',
        background: 'oklch(11% 0.012 215)',
      }}>
        <span style={{ fontSize: '0.76rem', fontWeight: 700, letterSpacing: '0.1em', color: 'var(--t2)' }}>OPERATIONS LOG</span>
        <div style={{ display: 'flex', gap: 8 }}>
          <button className="btn-ghost" onClick={() => setLogs([])} style={{ padding: '3px 8px', fontSize: '0.72rem' }}>Clear</button>
          <button className="btn-ghost" onClick={() => setExpanded(false)} style={{ padding: '3px 8px', fontSize: '0.72rem' }}>✕</button>
        </div>
      </div>
      <div
        ref={logRef}
        style={{
          flex: 1, overflowY: 'auto', padding: '10px 14px',
          fontFamily: "'JetBrains Mono', monospace", fontSize: '0.76rem',
          lineHeight: 1.8, color: 'var(--t2)',
          display: 'flex', flexDirection: 'column', gap: 0,
        }}
      >
        {logs.length === 0
          ? <span style={{ color: 'var(--t3)' }}>No output yet. Run Rebuild Index, Build Graph, or Doctor.</span>
          : logs.map((l, i) => (
            <span key={i} style={{ color: l.startsWith('✗') || l.startsWith('Error') ? 'var(--danger)' : l.startsWith('✓') ? 'var(--accent)' : 'var(--t2)' }}>
              {l}
            </span>
          ))
        }
      </div>
    </div>
  )

  return <>{panel}{pill}</>
}

// ---------------------------------------------------------------------------
// App shell
// ---------------------------------------------------------------------------

function App() {
  const [page, setPage] = usePersistedState<NavPage>('brainiak:page', 'Overview')
  const [hasKey, setHasKey] = useState(!!_apiKey)
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [current, setCurrent] = usePersistedState<string>('brainiak:currentWs', '')
  const [projects, setProjects] = useState<Project[]>([])

  const refreshProjects = useCallback(() => {
    api.workspaces.list().then((ws) => {
      setWorkspaces(ws)
      if (!current || !ws.some(w => w.id === current)) {
        if (ws.length > 0) setCurrent(ws[0].id)
      }
    }).catch(() => {})
  }, [])

  useEffect(() => { refreshProjects() }, [refreshProjects])

  // Load projects when current workspace changes
  useEffect(() => {
    if (!current) return
    api.projects.list(current).then((r: any) => setProjects(r.projects ?? [])).catch(() => setProjects([]))
  }, [current])

  // Sync the hasKey indicator once the key bootstrap promise settles.
  useEffect(() => { _keyInit.then(() => setHasKey(!!_apiKey)) }, [])

  const wsCtx: WsCtx = { workspaces, current, setCurrent, projects, refreshProjects }

  return (
    <WorkspaceContext.Provider value={wsCtx}>
    <div style={s.root}>
      <nav style={s.sidebar}>
        <div style={s.sidebarHead}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 5 }}>
            <BrainakMark />
            <span style={{ fontSize: '0.92rem', fontWeight: 700, letterSpacing: '0.13em', color: 'var(--accent)', textTransform: 'uppercase' as const }}>
              Brainiak
            </span>
          </div>
          <div style={{ fontSize: '0.59rem', color: 'var(--t3)', letterSpacing: '0.15em', textTransform: 'uppercase' as const, fontWeight: 500, paddingLeft: 32 }}>
            Memory System
          </div>
        </div>

        {/* Workspace Selector */}
        <div style={{ padding: '8px 12px' }}>
          <select className="field" style={{ width: '100%', fontSize: '0.72rem', padding: '4px 8px' }}
            value={current} onChange={e => setCurrent(e.target.value)}>
            {workspaces.length === 0 && <option value="">— no workspaces —</option>}
            {workspaces.map(w => <option key={w.id} value={w.id}>{w.name || w.id}</option>)}
          </select>
        </div>

        <div style={s.navScroll}>
          {NAV_SECTIONS.map(({ heading, pages }) => (
            <div key={heading}>
              <div style={{ padding: '10px 16px 3px', fontSize: '0.59rem', fontWeight: 600, letterSpacing: '0.13em', textTransform: 'uppercase' as const, color: 'var(--t3)' }}>
                {heading}
              </div>
              {pages.map(label => {
                const Ic = Icons[label]
                return (
                  <button
                    key={label}
                    type="button"
                    className={`nav-item${page === label ? ' active' : ''}`}
                    onClick={() => setPage(label as NavPage)}
                  >
                    {Ic && <Ic />}
                    {label}
                  </button>
                )
              })}
            </div>
          ))}
        </div>

        <div style={s.sidebarFoot}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 7, fontSize: '0.72rem', fontWeight: 500, color: hasKey ? 'var(--accent)' : 'var(--danger)', letterSpacing: '0.04em' }}>
            <span className={`dot ${hasKey ? 'dot-g dot-live' : 'dot-r'}`} />
            {hasKey ? 'API key active' : 'No API key'}
          </div>
          {!hasKey && (
            <div style={{ color: 'var(--t3)', fontSize: '0.67rem', marginTop: 3 }}>
              Configure in Settings
            </div>
          )}
        </div>
      </nav>

      <main style={s.main}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '6px 20px 6px 0', borderBottom: '1px solid var(--border)', marginBottom: 4 }}>
          <GlobalSearch />
          <div style={{ fontSize: '0.68rem', color: 'var(--t3)', fontFamily: "'JetBrains Mono', monospace" }}>
            {current ? `ws: ${current}` : 'no workspace'}
          </div>
        </div>
        <PageContent page={page} onApiKeySaved={() => setHasKey(!!_apiKey)} />
      </main>
      <TerminalPanel />
    </div>
    </WorkspaceContext.Provider>
  )
}

const rootEl = document.getElementById('root')
if (!rootEl) throw new Error('Root element #root not found')
createRoot(rootEl).render(
  <StrictMode>
    <App />
  </StrictMode>
)
