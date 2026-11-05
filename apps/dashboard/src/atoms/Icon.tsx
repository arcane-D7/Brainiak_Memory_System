import type React from "react";
import {
	LayoutDashboard,
	FolderTree,
	Server,
	Cpu,
	Network,
	Package,
	Brain,
	Archive,
	ScrollText,
	LayoutGrid,
	MessageSquare,
	ShieldCheck,
	Clock,
	BookOpen,
	Shield,
	Settings as SettingsIcon,
	Layers,
	ListChecks,
	FileCheck,
	LineChart,
	Orbit as OrbitIcon,
	Sparkles,
	Bot,
} from "lucide-react";

export type IconName =
  | "Chat"
  | "Overview"
  | "Workspaces"
  | "Model Providers"
  | "Model Management"
  | "Subagents"
  | "Context Pack"
  | "Memory Browser"
  | "Code Galaxy"
  | "Orbit"
  | "Backup"
  | "Audit"
  | "Projects"
  | "Conversations"
  | "Skills"
    | "Marketplace"
    | "Event Memory"
  | "Knowledge"
  | "Security"
  | "Settings"
  | "Tech Stack"
  | "Approval Queue"
  | "Policy"
  | "Gateway Metrics";

/**
 * S93-007 — lucide-react replaces the hand-written inline SVG paths. The
 * string-name API (`Icons["Overview"]`) is preserved for the S94 page waves;
 * new code should import lucide icons directly (tree-shaken).
 */
const LUCIDE: Record<string, React.ComponentType<{ size?: number; className?: string }>> = {
  Chat: MessageSquare,
  Overview: LayoutDashboard,
  Workspaces: FolderTree,
  "Model Providers": Server,
  "Model Management": Cpu,
  Subagents: Network,
  "Context Pack": Package,
  "Memory Browser": Brain,
  Backup: Archive,
  Audit: ScrollText,
  Projects: LayoutGrid,
  Conversations: MessageSquare,
  Skills: Sparkles,
    Marketplace: Package,
    "Event Memory": Clock,
  Knowledge: BookOpen,
  Security: Shield,
  Settings: SettingsIcon,
  "Tech Stack": Layers,
  "Approval Queue": ListChecks,
  Policy: FileCheck,
  "Gateway Metrics": LineChart,
  "Code Galaxy": Bot,
  Orbit: OrbitIcon,
};

type Ico = () => React.JSX.Element;

function mkIco(Comp: React.ComponentType<{ size?: number; className?: string }>): Ico {
  return () => <Comp size={13} />;
}

export const Icons: Record<string, Ico> = {};
for (const [key, comp] of Object.entries(LUCIDE)) {
  Icons[key] = mkIco(comp);
}

// Kept for backwards compatibility; lucide owns the geometry now.
export const iconPaths: Record<string, string> = {};

// Re-export the shield icon for consumers that referenced it by name.
export { ShieldCheck };
