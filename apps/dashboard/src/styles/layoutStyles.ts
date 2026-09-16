import type React from "react";

export const layoutStyles = {
  root: {
    display: "flex",
    height: "100vh",
    overflow: "hidden",
  } as React.CSSProperties,

  sidebar: {
    width: 224,
    background: "var(--rail)",
    flexDirection: "column" as const,
    flexShrink: 0,
    overflow: "hidden",
    borderRight: "1px solid var(--border)",
  } as React.CSSProperties,

  sidebarHead: {
    padding: "20px 16px 16px",
    borderBottom: "1px solid var(--border)",
  } as React.CSSProperties,

  navScroll: {
    flex: 1,
    overflowY: "auto" as const,
    padding: "8px 0",
  } as React.CSSProperties,

  sidebarFoot: {
    borderTop: "1px solid var(--border)",
    padding: "12px 16px",
  } as React.CSSProperties,

  main: {
    flex: 1,
    overflow: "auto",
    padding: "28px 32px",
  } as React.CSSProperties,
} as const;

export type LayoutStyleKey = keyof typeof layoutStyles;
