import { render, screen } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";

// ── Mocks ──────────────────────────────────────────────────────────

const mockStoreState = {
  page: "Overview" as const,
  setPage: vi.fn(),
  workspaces: [] as { id: string; name: string }[],
  setWorkspaces: vi.fn(),
  currentWorkspace: "",
  setCurrentWorkspace: vi.fn(),
  projects: [],
  setProjects: vi.fn(),
  hasKey: false,
  setHasKey: vi.fn(),
  logs: [] as string[],
  pushLog: vi.fn(),
  clearLogs: vi.fn(),
};

vi.mock("../hooks/usePersistedState", () => ({
  usePersistedState: () => ["Overview", vi.fn()],
}));

vi.mock("../hooks/useWorkspaceSync", () => ({
  useWorkspaceSync: vi.fn(() => ({
    workspaces: [],
    currentWorkspace: "",
    projects: [],
    refreshWorkspaces: vi.fn(),
    error: "",
  })),
}));

vi.mock("../stores/useDashboardStore", () => ({
  useDashboardStore: Object.assign(
    (selector: (s: typeof mockStoreState) => unknown) => selector(mockStoreState),
    { getState: () => mockStoreState },
  ),
}));

vi.mock("../api", () => ({
  _apiKey: "",
  _keyInit: Promise.resolve(),
  apiFetch: vi.fn(),
  gatewayFetch: vi.fn(),
  getApiKey: () => "",
  setApiKey: vi.fn(),
  API_BASE: "/api/v1",
  api: {
    health: vi.fn(),
    authStatus: {
      get: vi.fn().mockResolvedValue({ mode: "local", auth_enabled: true, warnings: [] }),
    },
    search: {
      symbol: vi.fn().mockResolvedValue({ matches: [] }),
      files: vi.fn().mockResolvedValue({ files: [] }),
    },
    workspaces: { list: vi.fn().mockResolvedValue([]) },
  },
}));

// Lazy page components are auto‑mocked by vitest – they render nothing
// so they fall through to the Suspense fallback. That's fine.

// ── Tests ──────────────────────────────────────────────────────────

describe("App", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders without crashing", async () => {
    const App = (await import("../App")).default;
    const { container } = render(<App />);
    expect(container.firstChild).toBeTruthy();
  });

  it("shows Brainiak branding from Sidebar", async () => {
    const App = (await import("../App")).default;
    render(<App />);
    expect(screen.getByText("Brainiak")).toBeInTheDocument();
  });

  it("shows the Memory System subtitle", async () => {
    const App = (await import("../App")).default;
    render(<App />);
    expect(screen.getByText("Memory System")).toBeInTheDocument();
  });
});
