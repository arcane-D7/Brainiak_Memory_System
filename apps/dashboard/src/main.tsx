import { StrictMode, useState, useEffect, useCallback } from 'react'
import { createRoot } from 'react-dom/client'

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
// API
// ---------------------------------------------------------------------------

// In the Tauri desktop app the WebView is served from the Tauri asset protocol
// (tauri://localhost), so relative URLs don't reach the brainiak REST API.
// Detect Tauri by checking window.__TAURI__ and point directly at the local
// API server.  In the web/browser mode the combined server serves both the
// SPA and the API on the same origin, so a relative path is correct.
const isTauri =
  typeof (window as Window & { __TAURI__?: unknown }).__TAURI__ !== 'undefined'

const API_BASE = isTauri ? 'http://127.0.0.1:7747/api/v1' : '/api/v1'
let _apiKey: string = localStorage.getItem('brainiak_api_key') ?? ''

export function setApiKey(key: string): void {
  _apiKey = key
  localStorage.setItem('brainiak_api_key', key)
}

// In Tauri mode, fetch the bearer key from the Rust backend automatically so
// the user never has to copy-paste it.
if (isTauri && !_apiKey) {
  ;(async () => {
    try {
      const { invoke } = await import('@tauri-apps/api/core')
      const key: string = await invoke('get_api_key')
      if (key) setApiKey(key)
    } catch {
      // tauri-apps/api not bundled or invoke failed — key must be set manually
    }
  })()
}

async function apiFetch(path: string, opts?: RequestInit) {
  const headers: HeadersInit = {
    'Content-Type': 'application/json',
    ...(_apiKey ? { 'Authorization': `Bearer ${_apiKey}` } : {}),
    ...opts?.headers,
  }
  const res = await fetch(`${API_BASE}${path}`, { ...opts, headers })
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: res.statusText }))
    throw new Error((err as { error?: string }).error ?? res.statusText)
  }
  return res.json()
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------
interface Workspace { id: string; name: string; roots: string[]; storage_mode: string; runtime_mode: string }
interface Provider { id: string; kind: string; base_url: string; default_model?: string }
interface SubagentProfile { id: string; profile: string; provider: string; workspace: string; provider_kind: string }
interface AuditEvent { id?: string; workspace_id: string; event_type: string; detail: string; created_at?: string }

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

type BdgColor = 'g' | 'b' | 'p' | 'a' | 'r' | 'm'
const BDG: Record<BdgColor, React.CSSProperties> = {
  g: { background: 'oklch(68% 0.11 152 / 0.13)', color: 'oklch(68% 0.10 152)' },  // sage-mineral
  b: { background: 'oklch(72% 0.12 198 / 0.12)', color: 'oklch(70% 0.10 198)' },  // Brainiac crystal
  p: { background: 'oklch(63% 0.12 282 / 0.12)', color: 'oklch(62% 0.10 282)' },  // cold violet
  a: { background: 'oklch(74% 0.14 80  / 0.13)', color: 'oklch(72% 0.12  80)' },  // Iron Man gold
  r: { background: 'oklch(63% 0.12 15  / 0.12)', color: 'oklch(61% 0.11  15)' },  // rose-red
  m: { background: 'oklch(22% 0.008 210)',        color: 'var(--t3)' },             // muted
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
  const [health, setHealth] = useState<{ status: string } | null>(null)
  const [wsCount, setWsCount] = useState<number | null>(null)
  useEffect(() => {
    apiFetch('/health').then(setHealth).catch(() => setHealth({ status: 'unreachable' }))
    apiFetch('/workspaces').then((d: unknown) => setWsCount((d as Workspace[]).length)).catch(() => setWsCount(0))
  }, [])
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
          <div className="stat-value">{wsCount ?? '—'}</div>
        </div>
        <div className="stat-cell">
          <div className="stat-label">Runtime</div>
          <div className="stat-value" style={{ color: 'var(--t3)' }}>—</div>
        </div>
        <div className="stat-cell">
          <div className="stat-label">Index</div>
          <div className="stat-value" style={{ color: 'var(--t3)' }}>—</div>
        </div>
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
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [error, setError] = useState('')
  const [form, setForm] = useState({ id: '', name: '', root: '', storage_mode: 'local_only', runtime_mode: 'external_ide_subagent' })

  const load = useCallback(() => {
    apiFetch('/workspaces').then((d: unknown) => setWorkspaces(d as Workspace[])).catch(e => setError(String(e)))
  }, [])
  useEffect(() => { load() }, [load])

  const create = async () => {
    try {
      await apiFetch('/workspaces', {
        method: 'POST',
        body: JSON.stringify({ id: form.id, name: form.name, roots: [form.root], storage_mode: form.storage_mode, runtime_mode: form.runtime_mode, created_at: new Date().toISOString() }),
      })
      setForm({ id: '', name: '', root: '', storage_mode: 'local_only', runtime_mode: 'external_ide_subagent' })
      load()
    } catch (e) { setError(String(e)) }
  }

  const remove = async (id: string) => {
    try { await apiFetch(`/workspaces/${id}`, { method: 'DELETE' }); load() }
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
    apiFetch('/providers').then((d: unknown) => setProviders(d as Provider[])).catch(e => setError(String(e)))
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
      await apiFetch('/providers', { method: 'POST', body: JSON.stringify(body) })
      setForm({ id: '', kind: 'open_ai_compatible', base_url: '', api_key_env: '', default_model: '' })
      load()
    } catch (e) { setError(String(e)) }
  }

  const test = async (id: string) => {
    setTesting(t => ({ ...t, [id]: 'testing...' }))
    try {
      const result = await apiFetch(`/providers/${id}/test`, { method: 'POST' })
      setTesting(t => ({ ...t, [id]: result.ok ? 'online' : `${result.message}` }))
    } catch (e) { setTesting(t => ({ ...t, [id]: `error: ${e}` })) }
  }

  const remove = async (id: string) => {
    try { await apiFetch(`/providers/${id}`, { method: 'DELETE' }); load() }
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
  const [agents, setAgents] = useState<SubagentProfile[]>([])
  const [error, setError] = useState('')
  const [form, setForm] = useState({ profile: 'context-librarian', provider: 'copilot', workspace: '', install: false })

  const load = useCallback(() => {
    apiFetch('/subagents').then((d: unknown) => setAgents(d as SubagentProfile[])).catch(e => setError(String(e)))
  }, [])
  useEffect(() => { load() }, [load])

  const create = async () => {
    try {
      await apiFetch('/subagents', { method: 'POST', body: JSON.stringify(form) })
      setForm({ profile: 'context-librarian', provider: 'copilot', workspace: '', install: false })
      load()
    } catch (e) { setError(String(e)) }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.04" title="Subagents" />
      {error && <div className="msg-err">{error}</div>}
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
          <thead>
            <tr><th>ID</th><th>Profile</th><th>Provider</th><th>Workspace</th><th>Kind</th></tr>
          </thead>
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
    </div>
  )
}

function AuditPage() {
  const [events, setEvents] = useState<AuditEvent[]>([])
  const [error, setError] = useState('')
  useEffect(() => {
    apiFetch('/audit').then((d: { events: AuditEvent[] }) => setEvents(d.events ?? [])).catch(e => setError(String(e)))
  }, [])
  return (
    <div className="page">
      <PageHead prefix="sys.09" title="Audit Log" />
      {error && <div className="msg-err">{error}</div>}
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
  const [workspaceId, setWorkspaceId] = useState('')
  const [result, setResult] = useState('')
  const [error, setError] = useState('')
  const [backups, setBackups] = useState<{ id: string; created_at?: string }[]>([])

  const runBackup = async () => {
    setError(''); setResult('')
    try {
      const res = await apiFetch('/backup/run', { method: 'POST', body: JSON.stringify({ workspace_id: workspaceId }) })
      setResult(`Backup created: ${res.backup_id}`)
      listBackups()
    } catch (e) { setError(String(e)) }
  }

  const listBackups = async () => {
    if (!workspaceId) return
    try {
      const res = await apiFetch(`/backup/${workspaceId}/list`) as { backups?: { id: string; created_at?: string }[] }
      setBackups(res.backups ?? [])
    } catch (_) { /* ignore */ }
  }

  const restoreBackup = async (backupId?: string) => {
    setError(''); setResult('')
    try {
      const res = await apiFetch(`/backup/${workspaceId}/restore`, {
        method: 'POST',
        body: JSON.stringify({ backup_id: backupId }),
      })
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
    </div>
  )
}

function SecurityPage() {
  return (
    <div className="page">
      <PageHead prefix="sys.10" title="Security" />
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
  const [saved, setSaved] = useState(false)

  const save = () => {
    setApiKey(key.trim())
    setSaved(true)
    onSaved?.()
    setTimeout(() => setSaved(false), 2000)
  }

  return (
    <div className="page">
      <PageHead prefix="sys.11" title="Settings" />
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
            onKeyDown={e => e.key === 'Enter' && save()}
          />
          <button type="button" className="btn" onClick={save}>Save</button>
        </div>
        {saved && <div className="msg-ok">Saved — key active.</div>}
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
interface ContextSnippet { file: string; reason: string; content: string }
interface ExcludedItem { path: string; reason: string }
interface ContextPack {
  id: string; workspace_id: string; task: string; intent: string; confidence: number;
  estimated_tokens: number; files: string[]; symbols: string[]; snippets: ContextSnippet[];
  tests_to_run: string[]; prior_decisions: string[]; risks: string[]; excluded: ExcludedItem[];
  themes: string[]; related_graph_nodes: string[]; policy_notes: string[];
  provider_constraints: string[]; redacted: boolean;
}

function ContextPackPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [wsId, setWsId] = useState('')
  const [task, setTask] = useState('')
  const [result, setResult] = useState<ContextPack | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    apiFetch('/workspaces').then((d: unknown) => {
      const ws = d as Workspace[]
      setWorkspaces(ws)
      if (ws.length > 0) setWsId(ws[0].id)
    }).catch(() => {})
  }, [])

  const prepare = async () => {
    if (!wsId || !task.trim()) { setError('Select a workspace and enter a task.'); return }
    setLoading(true); setError(''); setResult(null)
    try {
      setResult(await apiFetch('/context/prepare', { method: 'POST', body: JSON.stringify({ workspace_id: wsId, task }) }) as ContextPack)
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
interface MemoryEpisode { id?: string; kind?: string; content: string; created_at?: string; workspace_id?: string; tags?: string[] }

function MemoryBrowserPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [wsId, setWsId] = useState('')
  const [episodes, setEpisodes] = useState<MemoryEpisode[]>([])
  const [query, setQuery] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    apiFetch('/workspaces').then((d: unknown) => {
      const ws = d as Workspace[]
      setWorkspaces(ws)
      if (ws.length > 0) setWsId(ws[0].id)
    }).catch(() => {})
  }, [])

  const search = async () => {
    if (!wsId) { setError('Select a workspace first.'); return }
    setLoading(true); setError('')
    try {
      const r = await apiFetch(`/memory/${wsId}/episodes?q=${encodeURIComponent(query)}`) as { episodes?: MemoryEpisode[] }
      const fetched: MemoryEpisode[] = (r.episodes ?? []).map(ep => ({
        ...ep,
        content: (ep as unknown as { summary?: string }).summary ?? (ep as unknown as { title?: string }).title ?? ep.content ?? '',
      }))
      setEpisodes(fetched.length > 0 ? fetched : [{ content: 'No memory episodes found for this workspace.', kind: 'empty' }])
    } catch (e) { setError(String(e)) } finally { setLoading(false) }
  }

  return (
    <div className="page">
      <PageHead prefix="sys.06" title="Memory Browser" />
      <div className="card">
        <div className="frow">
          <select className="field" style={{ width: 'auto', minWidth: 160 }} value={wsId} onChange={e => setWsId(e.target.value)}>
            {workspaces.map(w => <option key={w.id} value={w.id}>{w.name || w.id}</option>)}
          </select>
          <input
            className="field" style={{ flex: 1, minWidth: 180 }}
            placeholder="Search memory — leave empty for all"
            value={query} onChange={e => setQuery(e.target.value)}
            onKeyDown={e => e.key === 'Enter' && search()}
          />
          <button type="button" className="btn" onClick={search} disabled={loading}>
            {loading ? 'Searching…' : 'Search'}
          </button>
        </div>
        {error && <div className="msg-err" style={{ marginTop: 8 }}>{error}</div>}
      </div>
      {episodes.length > 0 && (
        <div>
          {episodes.map((ep, i) => (
            <div key={i} className="card">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
                <Bdg c="g">{ep.kind ?? 'episode'}</Bdg>
                {ep.created_at && (
                  <span style={{ color: 'var(--t3)', fontSize: '0.73rem', fontFamily: "'JetBrains Mono', monospace" }}>
                    {ep.created_at}
                  </span>
                )}
              </div>
              <pre style={{ fontSize: '0.82rem', color: 'var(--t2)', whiteSpace: 'pre-wrap', overflowWrap: 'break-word', fontFamily: 'inherit', lineHeight: 1.6 }}>
                {ep.content}
              </pre>
              {ep.tags && ep.tags.length > 0 && (
                <div className="tag-row">
                  {ep.tags.map(t => <Bdg key={t} c="b">{t}</Bdg>)}
                </div>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Knowledge Graph
// ---------------------------------------------------------------------------
interface GraphNode { id: string; label: string; kind: string; path?: string; edge_count?: number }
interface GraphEdge { from: string; to: string; kind: string }
interface GraphData { nodes?: GraphNode[]; edges?: GraphEdge[]; workspace_id?: string }

const KIND_COLOR: Record<string, BdgColor> = { file: 'b', function: 'g', class: 'p', module: 'a', type: 'r' }

function GraphPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [wsId, setWsId] = useState('')
  const [graph, setGraph] = useState<GraphData | null>(null)
  const [filter, setFilter] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    apiFetch('/workspaces').then((d: unknown) => {
      const ws = d as Workspace[]
      setWorkspaces(ws)
      if (ws.length > 0) setWsId(ws[0].id)
    }).catch(() => {})
  }, [])

  const load = async () => {
    if (!wsId) { setError('Select a workspace first.'); return }
    setLoading(true); setError('')
    try {
      setGraph(await apiFetch(`/graph/${wsId}`) as GraphData)
    } catch (e) { setError(String(e)) } finally { setLoading(false) }
  }

  const filtered = graph?.nodes?.filter(n =>
    !filter || n.label.toLowerCase().includes(filter.toLowerCase()) || n.kind.toLowerCase().includes(filter.toLowerCase())
  ) ?? []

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
          {(graph.edges ?? []).length > 0 && (
            <div className="card">
              <div className="card-title">Edges (first 100)</div>
              <table className="tbl">
                <thead><tr><th>From</th><th>Relation</th><th>To</th></tr></thead>
                <tbody>
                  {(graph.edges ?? []).slice(0, 100).map((e, i) => (
                    <tr key={i}>
                      <td style={{ fontFamily: "'JetBrains Mono', monospace", fontSize: '0.75rem', color: 'var(--blue)' }}>{e.from}</td>
                      <td><Bdg c="a">{e.kind}</Bdg></td>
                      <td style={{ fontFamily: "'JetBrains Mono', monospace", fontSize: '0.75rem', color: 'var(--purple)' }}>{e.to}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Navigation
// ---------------------------------------------------------------------------

const NAV_SECTIONS = [
  { heading: 'Core',         pages: ['Overview', 'Workspaces', 'Model Providers', 'Subagents'] },
  { heading: 'Intelligence', pages: ['Context Pack', 'Memory Browser', 'Graph'] },
  { heading: 'Operations',   pages: ['Backup', 'Audit', 'Security', 'Settings'] },
] as const

type NavPage = 'Overview' | 'Workspaces' | 'Model Providers' | 'Subagents' | 'Context Pack' | 'Memory Browser' | 'Graph' | 'Backup' | 'Audit' | 'Security' | 'Settings'

function PageContent({ page, onApiKeySaved }: { page: NavPage; onApiKeySaved: () => void }) {
  switch (page) {
    case 'Overview':        return <OverviewPage />
    case 'Workspaces':      return <WorkspacesPage />
    case 'Model Providers': return <ProvidersPage />
    case 'Subagents':       return <SubagentsPage />
    case 'Context Pack':    return <ContextPackPage />
    case 'Memory Browser':  return <MemoryBrowserPage />
    case 'Graph':           return <GraphPage />
    case 'Backup':          return <BackupPage />
    case 'Audit':           return <AuditPage />
    case 'Security':        return <SecurityPage />
    case 'Settings':        return <SettingsPage onSaved={onApiKeySaved} />
    default:                return <div style={{ color: 'var(--t3)' }}>Page not found</div>
  }
}

// ---------------------------------------------------------------------------
// App shell
// ---------------------------------------------------------------------------

function App() {
  const [page, setPage] = useState<NavPage>('Overview')
  const [hasKey, setHasKey] = useState(!!_apiKey)

  return (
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
        <PageContent key={page} page={page} onApiKeySaved={() => setHasKey(!!_apiKey)} />
      </main>
    </div>
  )
}

const rootEl = document.getElementById('root')
if (!rootEl) throw new Error('Root element #root not found')
createRoot(rootEl).render(
  <StrictMode>
    <App />
  </StrictMode>
)
