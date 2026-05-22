// ---------------------------------------------------------------------------
// API layer — all fetch calls go through apiFetch
// ---------------------------------------------------------------------------

const isTauri =
  typeof (window as Window & { __TAURI__?: unknown }).__TAURI__ !== 'undefined'

export const API_BASE = isTauri ? 'http://127.0.0.1:7748/api/v1' : '/api/v1'
let _apiKey: string = localStorage.getItem('brainiak_api_key') ?? ''

export function getApiKey(): string { return _apiKey }

export function setApiKey(key: string): void {
  _apiKey = key
  localStorage.setItem('brainiak_api_key', key)
}

export const _keyInit: Promise<void> = (() => {
  if (_apiKey) return Promise.resolve()
  if (isTauri) {
    return import('@tauri-apps/api/core')
      .then(({ invoke }) => invoke<string>('get_api_key'))
      .then(key => { if (key) setApiKey(key) })
      .catch(() => {})
  }
  return fetch('/api/v1/local-key')
    .then(r => r.ok ? r.json() as Promise<{ key?: string }> : null)
    .then(d => { if (d?.key) setApiKey(d.key) })
    .catch(() => {})
})()

export async function apiFetch(path: string, opts?: RequestInit): Promise<unknown> {
  await _keyInit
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

// Typed helpers
export const api = {
  health: () => apiFetch('/health') as Promise<{ status: string; version?: string }>,
  localKey: () => apiFetch('/local-key') as Promise<{ key: string }>,

  workspaces: {
    list: () => apiFetch('/workspaces') as Promise<import('./types').Workspace[]>,
    create: (w: import('./types').WorkspaceCreate) => apiFetch('/workspaces', { method: 'POST', body: JSON.stringify(w) }),
    delete: (id: string) => apiFetch(`/workspaces/${id}`, { method: 'DELETE' }),
  },

  providers: {
    list: () => apiFetch('/providers'),
    add: (p: unknown) => apiFetch('/providers', { method: 'POST', body: JSON.stringify(p) }),
    delete: (id: string) => apiFetch(`/providers/${id}`, { method: 'DELETE' }),
    test: (id: string) => apiFetch(`/providers/${id}/test`, { method: 'POST' }),
    models: (id: string) => apiFetch(`/providers/${id}/models`),
  },

  subagents: {
    list: () => apiFetch('/subagents'),
    create: (s: unknown) => apiFetch('/subagents', { method: 'POST', body: JSON.stringify(s) }),
    ideFiles: () => apiFetch('/subagents/ide-files') as Promise<{ files: import('./types').IdeAgentFile[] }>,
    readFile: (path: string) => apiFetch(`/subagents/ide-file?path=${encodeURIComponent(path)}`) as Promise<{ path: string; content: string }>,
    writeFile: (path: string, content: string) => apiFetch('/subagents/ide-file', { method: 'PUT', body: JSON.stringify({ path, content }) }),
  },

  context: {
    prepare: (workspaceId: string, task: string) =>
      apiFetch('/context/prepare', { method: 'POST', body: JSON.stringify({ workspace_id: workspaceId, task }) }),
    orientation: (id: string) => apiFetch(`/context/orientation/${id}`),
  },

  graph: {
    get: (wsId: string) => apiFetch(`/graph/${wsId}`) as Promise<import('./types').GraphData>,
  },

  ops: {
    indexRebuild: (wsId: string) => apiFetch(`/ops/index/${wsId}`, { method: 'POST' }) as Promise<{ ok: boolean; files: number; symbols: number }>,
    graphRebuild: (wsId: string) => apiFetch(`/ops/graph/${wsId}`, { method: 'POST' }) as Promise<{ ok: boolean; nodes: number; edges: number }>,
    doctor: () => apiFetch('/ops/doctor') as Promise<{ status: string; checks: Array<{ check: string; ok: boolean; detail: string }>; workspace_count: number }>,
  },

  backup: {
    run: (workspaceId: string) => apiFetch('/backup/run', { method: 'POST', body: JSON.stringify({ workspace_id: workspaceId }) }),
    list: (wsId: string) => apiFetch(`/backup/${wsId}/list`),
    restore: (wsId: string, backupId?: string) => apiFetch(`/backup/${wsId}/restore`, { method: 'POST', body: JSON.stringify({ backup_id: backupId }) }),
  },

  audit: {
    list: (wsId?: string) => apiFetch(wsId ? `/audit?workspace_id=${wsId}` : '/audit') as Promise<{ events: import('./types').AuditEvent[] }>,
  },

  memory: {
    list: (wsId: string, q?: string) => apiFetch(`/memory/${wsId}/episodes${q ? `?q=${encodeURIComponent(q)}` : ''}`) as Promise<{ episodes: import('./types').MemoryEpisode[] }>,
    record: (wsId: string, content: string, eventType?: string) =>
      apiFetch(`/memory/${wsId}/record`, { method: 'POST', body: JSON.stringify({ content, event_type: eventType ?? 'manual.entry' }) }),
  },

  settings: {
    get: () => apiFetch('/settings') as Promise<import('./types').Settings>,
    save: (s: import('./types').SettingsSave) => apiFetch('/settings', { method: 'PUT', body: JSON.stringify(s) }),
  },

  embedding: {
    configure: (providerId: string, model: string) =>
      apiFetch('/embedding/configure', { method: 'POST', body: JSON.stringify({ provider_id: providerId, model }) }),
  },
}
