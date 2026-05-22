// ---------------------------------------------------------------------------
// Shared TypeScript types
// ---------------------------------------------------------------------------

export interface Workspace {
  id: string
  name: string
  roots: string[]
  created_at?: string
  provider_id?: string
  embedding_model?: string
}

export interface WorkspaceCreate {
  name: string
  roots: string[]
  provider_id?: string
  embedding_model?: string
}

export interface IdeAgentFile {
  path: string
  name: string
  dir: string
  size: number
  ide: string
}

export interface GraphData {
  nodes: GraphNode[]
  edges: GraphEdge[]
  workspace_id: string
}

export interface GraphNode {
  id: string
  label: string
  node_type: string
  summary?: string
  file_path?: string
  metadata?: string
}

export interface GraphEdge {
  source_id: string
  target_id: string
  edge_type: string
  weight?: number
}

export interface AuditEvent {
  id: string
  workspace_id?: string
  event_type: string
  detail?: string
  timestamp: string
}

export interface MemoryEpisode {
  id: string
  workspace_id: string
  summary: string
  timestamp: string
  facts?: string[]
  importance?: number
}

export interface Settings {
  startup_mode?: string
  terminal_app?: string
  theme?: string
  backup_schedule?: string
  tray_enabled?: string
  password_set?: boolean
}

export interface SettingsSave {
  startup_mode?: string
  terminal_app?: string
  backup_schedule?: string
  tray_enabled?: boolean
  new_password?: string
  current_password?: string
}
