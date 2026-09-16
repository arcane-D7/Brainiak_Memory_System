import type React from "react";

export type IconName =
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
  | "Event Memory"
  | "Knowledge"
  | "Security"
  | "Settings"
  | "Tech Stack"
  | "Approval Queue"
  | "Policy"
  | "Gateway Metrics";

const ICONS: Record<string, string> = {
  Overview:
    '<rect x="1" y="1" width="6" height="6"/><rect x="9" y="1" width="6" height="6"/><rect x="1" y="9" width="6" height="6"/><rect x="9" y="9" width="6" height="6"/>',
  Workspaces: '<path d="M8 2L15 5.5L8 9L1 5.5L8 2z"/><path d="M1 9.5l7 3.5 7-3.5"/>',
  "Model Providers":
    '<rect x="4" y="4" width="8" height="8"/><line x1="1.5" y1="6" x2="4" y2="6"/><line x1="1.5" y1="10" x2="4" y2="10"/><line x1="12" y1="6" x2="14.5" y2="6"/><line x1="12" y1="10" x2="14.5" y2="10"/><line x1="6" y1="1.5" x2="6" y2="4"/><line x1="10" y1="1.5" x2="10" y2="4"/><line x1="6" y1="12" x2="6" y2="14.5"/><line x1="10" y1="12" x2="10" y2="14.5"/>',
  "Model Management":
    '<path d="M8 1.5l1.4 1.1 1.8-.2.7 1.7 1.6.9-.5 1.7.8 1.6-1.3 1.2-.1 1.8-1.8.3-1.1 1.5-1.6-.8-1.7.6-1-1.5-1.8-.4.1-1.8-1.2-1.3.8-1.6-.6-1.7 1.6-.8.7-1.7 1.8.2L8 1.5z"/><circle cx="8" cy="8" r="2.1"/>',
  Subagents:
    '<circle cx="8" cy="8" r="1.8"/><circle cx="2.5" cy="3.5" r="1.5"/><circle cx="13.5" cy="3.5" r="1.5"/><circle cx="2.5" cy="12.5" r="1.5"/><circle cx="13.5" cy="12.5" r="1.5"/><line x1="3.9" y1="4.9" x2="6.5" y2="6.8"/><line x1="12.1" y1="4.9" x2="9.5" y2="6.8"/><line x1="3.9" y1="11.1" x2="6.5" y2="9.2"/><line x1="12.1" y1="11.1" x2="9.5" y2="9.2"/>',
  "Context Pack":
    '<path d="M8 1L15 4.5V11.5L8 15L1 11.5V4.5L8 1z"/><line x1="8" y1="1" x2="8" y2="15"/><path d="M1 4.5L8 8L15 4.5"/>',
  "Memory Browser":
    '<path d="M5 2C5 2 11 3.5 11 8S5 14 5 14"/><path d="M11 2C11 2 5 3.5 5 8S11 14 11 14"/><line x1="4.5" y1="8" x2="11.5" y2="8"/>',
  Backup:
    '<rect x="1" y="3" width="14" height="3"/><path d="M2 6v7h12V6"/><line x1="6" y1="9.5" x2="10" y2="9.5"/>',
  Audit:
    '<rect x="3" y="1" width="10" height="14"/><line x1="5.5" y1="5" x2="10.5" y2="5"/><line x1="5.5" y1="8" x2="10.5" y2="8"/><line x1="5.5" y1="11" x2="8.5" y2="11"/>',
  Projects:
    '<rect x="1" y="2" width="6" height="5" rx="1"/><rect x="9" y="2" width="6" height="5" rx="1"/><rect x="1" y="9" width="6" height="5" rx="1"/><rect x="9" y="9" width="6" height="5" rx="1"/>',
  Conversations:
    '<path d="M2 3h12a1 1 0 011 1v6a1 1 0 01-1 1H6l-3 3V4a1 1 0 011-1z"/><line x1="5" y1="7" x2="9" y2="7"/><line x1="5" y1="10" x2="11" y2="10"/>',
  Skills:
    '<path d="M8 1L15 4.5V11.5L8 15L1 11.5V4.5L8 1z"/><circle cx="8" cy="8" r="2" fill="none"/><line x1="8" y1="6" x2="8" y2="10"/><line x1="6" y1="8" x2="10" y2="8"/>',
  "Event Memory":
    '<circle cx="8" cy="8" r="6"/><line x1="8" y1="3" x2="8" y2="8"/><line x1="8" y1="8" x2="11" y2="10"/><circle cx="8" cy="8" r="1.2"/>',
  Knowledge:
    '<path d="M2 3h5l3 3h4v8H2V3z"/><circle cx="11" cy="10" r="2.5"/><line x1="11" y1="8" x2="11" y2="12"/><line x1="9" y1="10" x2="13" y2="10"/>',
  Security: '<path d="M8 1L14 4v5c0 3.5-6 6-6 6S2 12.5 2 9V4L8 1z"/>',
  Settings:
    '<circle cx="8" cy="8" r="2.5"/><path d="M8 1.5V3M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M3.4 12.6l1.1-1.1M11.5 4.5l1.1-1.1"/>',
  "Tech Stack":
    '<rect x="2" y="2" width="12" height="2.5" rx="0.5"/><rect x="3.5" y="6" width="9" height="2.5" rx="0.5"/><rect x="5" y="10" width="6" height="2.5" rx="0.5"/>',
  "Approval Queue":
    '<rect x="2" y="2" width="5" height="12" rx="0.5"/><rect x="9" y="4" width="5" height="10" rx="0.5"/><path d="M3.5 6L5 7.5L7.5 5"/><line x1="10.5" y1="7" x2="12.5" y2="7"/><line x1="10.5" y1="10" x2="12.5" y2="10"/>',
  Policy: '<path d="M3 13V3a1 1 0 011-1h8a1 1 0 011 1v10l-5-2-5 2z"/><path d="M6 7l1.5 1.5L10 6"/>',
  "Gateway Metrics": '<polyline points="2 12 6 7 9 10 14 4"/><circle cx="14" cy="4" r="1.5"/>',
  "Code Galaxy":
    '<circle cx="8" cy="8" r="2"/><circle cx="3" cy="4" r="1"/><circle cx="13" cy="4" r="1"/><circle cx="3" cy="12" r="1"/><circle cx="13" cy="12" r="1"/><circle cx="8" cy="1.5" r="0.8"/><circle cx="8" cy="14.5" r="0.8"/><line x1="9.2" y1="6.7" x2="12.2" y2="4.6"/><line x1="6.8" y1="6.7" x2="3.8" y2="4.6"/><line x1="9.2" y1="9.3" x2="12.2" y2="11.4"/><line x1="6.8" y1="9.3" x2="3.8" y2="11.4"/><line x1="8" y1="5.9" x2="8" y2="2.4"/><line x1="8" y1="10.1" x2="8" y2="13.6"/>',
  Orbit:
    '<circle cx="8" cy="8" r="1.6"/><ellipse cx="8" cy="8" rx="6.2" ry="2.6" transform="rotate(-24 8 8)"/><circle cx="2.6" cy="4.9" r="1"/><circle cx="13.4" cy="11.1" r="0.7"/>',
};

type Ico = () => React.JSX.Element;

function mkIco(d: string): Ico {
  return () => (
    <svg
      width="13"
      height="13"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="square"
      strokeLinejoin="round"
      // biome-ignore lint/security/noDangerouslySetInnerHtml: trusted static icon paths
      dangerouslySetInnerHTML={{ __html: d }}
    />
  );
}

export const Icons: Record<string, Ico> = {};
for (const [key, path] of Object.entries(ICONS)) {
  Icons[key] = mkIco(path);
}

export const iconPaths = ICONS;
