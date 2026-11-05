export type NavPage =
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
  | "Projects"
  | "Conversations"
  | "Skills"
  | "Marketplace"
  | "Event Memory"
  | "Knowledge"
  | "Tech Stack"
  | "Approval Queue"
  | "Backup"
  | "Audit"
  | "Security"
  | "Policy"
  | "Gateway Metrics"
  | "Settings";

export const NAV_SECTIONS = [
  {
    heading: "Core",
    pages: [
      "Chat",
      "Overview",
      "Workspaces",
      "Model Providers",
      "Model Management",
      "Subagents",
    ] as NavPage[],
  },
  {
    heading: "Intelligence",
    pages: [
      "Memory Browser",
      "Code Galaxy",
      "Orbit",
      "Projects",
      "Conversations",
      "Skills",
      "Marketplace",
    ] as NavPage[],
  },
  {
    heading: "Operations",
    pages: ["Audit", "Policy", "Settings"] as NavPage[],
  },
] as const;

/**
 * S89-001 — display labels are translated at render time. The `NavPage` value
 * itself stays an untranslated store key (routing, persistence); only the
 * visible text is localized. Unmapped pages fall back to their English label.
 */
const NAV_LABEL_KEY: Partial<Record<NavPage, string>> = {
  Chat: "nav.chat",
  Overview: "nav.overview",
  Workspaces: "nav.workspaces",
  "Model Providers": "nav.providers",
  "Model Management": "nav.models",
  Subagents: "nav.subagents",
  "Memory Browser": "nav.memory",
  "Code Galaxy": "nav.galaxy",
  Orbit: "nav.orbit",
  Projects: "nav.projects",
  Conversations: "nav.conversations",
  Skills: "nav.skills",
  Marketplace: "nav.marketplace",
  Audit: "nav.audit",
  Policy: "nav.policy",
  Settings: "nav.settings",
};

export function navLabelKey(label: NavPage): string | undefined {
  return NAV_LABEL_KEY[label];
}

export function navSectionKey(heading: string): string {
  return `nav.sections.${heading.toLowerCase()}`;
}
