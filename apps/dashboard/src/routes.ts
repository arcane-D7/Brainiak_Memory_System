export const CANONICAL_ROUTE_PATHS = [
  "/",
  "/overview",
  "/dev/theme",
  "/dev/gallery",
  "/workspaces",
  "/models",
  "/subagents",
  "/memory",
  "/galaxy",
  "/orbit",
  "/projects",
  "/conversations",
  "/skills",
  "/audit",
  "/policy",
  "/settings",
] as const;

export const LEGACY_REDIRECTS = [
  { from: "/providers", to: "/models" },
  { from: "/context-pack", to: "/memory" },
  { from: "/event-memory", to: "/memory" },
  { from: "/knowledge", to: "/memory" },
  { from: "/tech-stack", to: "/projects" },
  { from: "/approval-queue", to: "/policy" },
  { from: "/backup", to: "/audit" },
  { from: "/security", to: "/audit" },
  { from: "/gateway-metrics", to: "/audit" },
] as const;

export type LegacyRedirect = (typeof LEGACY_REDIRECTS)[number];
