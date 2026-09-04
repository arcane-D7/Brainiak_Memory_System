export type NavPage =
        | "Overview"
        | "Workspaces"
        | "Model Providers"
        | "Model Management"
        | "Subagents"
        | "Context Pack"
        | "Memory Browser"
        | "Code Galaxy"
        | "Projects"
        | "Conversations"
        | "Skills"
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
                        "Context Pack",
                        "Memory Browser",
                        "Code Galaxy",
                        "Projects",
                        "Conversations",
                        "Skills",
                        "Event Memory",
                        "Knowledge",
                        "Tech Stack",
                        "Approval Queue",
                ] as NavPage[],
        },
        {
                heading: "Operations",
                pages: ["Backup", "Audit", "Security", "Policy", "Gateway Metrics", "Settings"] as NavPage[],
        },
] as const;
