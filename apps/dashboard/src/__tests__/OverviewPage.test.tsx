import { render, screen, waitFor } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

// ── Mocks ──────────────────────────────────────────────────────────

const mockHealth = { status: "ok", version: "1.0.0" };
let healthMock = vi.fn().mockResolvedValue(mockHealth);

vi.mock("../api", () => ({
	api: {
		health: (...args: unknown[]) => healthMock(...args),
		ops: {
			doctor: vi.fn(),
			indexRebuild: vi.fn(),
			indexStatus: vi.fn().mockResolvedValue({
				freshness: "fresh",
				revision: 1,
				pending_files: 0,
				ann_ready: false,
				graph_pending: false,
				graph_ready: true,
			}),
			graphRebuild: vi.fn(),
		},
		workspaces: { list: vi.fn().mockResolvedValue([]) },
	},
}));

vi.mock("../stores/useDashboardStore", () => ({
	useDashboardStore: (selector: (s: unknown) => unknown) =>
		selector({
			workspaces: [{ id: "workspace", name: "Workspace" }],
			currentWorkspace: "workspace",
			setCurrentWorkspace: vi.fn(),
		}),
}));

// ── Tests ──────────────────────────────────────────────────────────

describe("OverviewPage", () => {
	beforeEach(() => {
		healthMock = vi.fn().mockResolvedValue(mockHealth);
	});

	afterEach(() => {
		vi.clearAllMocks();
	});

	it("renders system status page heading", async () => {
		const OverviewPage = (await import("../pages/OverviewPage")).default;
		render(<OverviewPage />);
		await waitFor(() => {
			expect(screen.getByText("System Status")).toBeInTheDocument();
		});
	});

	it("displays API health status after loading", async () => {
		const OverviewPage = (await import("../pages/OverviewPage")).default;
		render(<OverviewPage />);
		await waitFor(() => {
			expect(screen.getByText("ok")).toBeInTheDocument();
		});
	});

	it("displays Quick Actions card", async () => {
		const OverviewPage = (await import("../pages/OverviewPage")).default;
		render(<OverviewPage />);
		await waitFor(() => {
			expect(screen.getByText("Quick Actions")).toBeInTheDocument();
		});
	});

	it("displays graph readiness in index status", async () => {
		const OverviewPage = (await import("../pages/OverviewPage")).default;
		render(<OverviewPage />);
		await waitFor(() => {
			expect(screen.getByText(/Graph: ready/)).toBeInTheDocument();
		});
	});

	it("shows unreachable status on fetch failure", async () => {
		healthMock = vi.fn().mockRejectedValue(new Error("network error"));
		const OverviewPage = (await import("../pages/OverviewPage")).default;
		render(<OverviewPage />);
		await waitFor(() => {
			expect(screen.getByText("unreachable")).toBeInTheDocument();
		});
	});
});
