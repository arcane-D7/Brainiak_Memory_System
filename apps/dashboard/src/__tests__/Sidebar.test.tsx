import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { describe, it, expect, vi } from "vitest";
import { Sidebar } from "../organisms/Sidebar";

// ── Mocks ──────────────────────────────────────────────────────────

const mockStoreState = {
	page: "Overview" as const,
	setPage: vi.fn(),
	workspaces: [
		{ id: "ws-1", name: "Main Workspace" },
		{ id: "ws-2", name: "Dev Workspace" },
	],
	setWorkspaces: vi.fn(),
	currentWorkspace: "ws-1",
	setCurrentWorkspace: vi.fn(),
	projects: [],
	setProjects: vi.fn(),
	hasKey: true,
	setHasKey: vi.fn(),
	logs: [] as string[],
	pushLog: vi.fn(),
	clearLogs: vi.fn(),
};

vi.mock("../stores/useDashboardStore", () => ({
	useDashboardStore: Object.assign(
		(selector: (s: typeof mockStoreState) => unknown) => selector(mockStoreState),
		{ getState: () => mockStoreState },
	),
}));

// ── Tests ──────────────────────────────────────────────────────────

describe("Sidebar", () => {
	it("renders Brainiak heading", () => {
		render(
			<MemoryRouter>
				<Sidebar />
			</MemoryRouter>,
		);
		expect(screen.getByText("Brainiak")).toBeInTheDocument();
	});

	it("renders Memory System subtitle", () => {
		render(
			<MemoryRouter>
				<Sidebar />
			</MemoryRouter>,
		);
		expect(screen.getByText("Memory System")).toBeInTheDocument();
	});

	it("renders navigation section headings", () => {
		render(
			<MemoryRouter>
				<Sidebar />
			</MemoryRouter>,
		);
		expect(screen.getByText("Core")).toBeInTheDocument();
		expect(screen.getByText("Intelligence")).toBeInTheDocument();
		expect(screen.getByText("Operations")).toBeInTheDocument();
	});

	it("renders navigation items for each section", () => {
		render(
			<MemoryRouter>
				<Sidebar />
			</MemoryRouter>,
		);
		expect(screen.getByText("Overview")).toBeInTheDocument();
		expect(screen.getByText("Workspaces")).toBeInTheDocument();
		expect(screen.getByText("Model Providers")).toBeInTheDocument();
		expect(screen.getByText("Settings")).toBeInTheDocument();
	});

	it("shows API key status as active when hasKey is true", () => {
		render(
			<MemoryRouter>
				<Sidebar />
			</MemoryRouter>,
		);
		expect(screen.getByText("API key active")).toBeInTheDocument();
	});

	it("shows workspace selector with workspace options", () => {
		render(
			<MemoryRouter>
				<Sidebar />
			</MemoryRouter>,
		);
		const select = screen.getByLabelText("Select workspace");
		expect(select).toBeInTheDocument();
		expect(screen.getByText("Main Workspace")).toBeInTheDocument();
		expect(screen.getByText("Dev Workspace")).toBeInTheDocument();
	});
});
