/** Shared graph data contract (GET /graph/{ws}). */
export interface G3Node {
  id: string;
  label: string;
  node_type: string;
  file_path?: string;
  metadata?: { edge_count?: number };
}

export interface G3Edge {
  source_id: string;
  target_id: string;
  edge_type?: string;
  weight?: number;
}
