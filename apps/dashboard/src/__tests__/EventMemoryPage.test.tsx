import { render, screen, waitFor } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";

// ── Mocks ──────────────────────────────────────────────────────────

const mockEvents = [
	{
		id: "evt-1",
		event_type: "memory_create",
		source: "user",
		project_id: "proj-1",
		sensitivity: "normal",
		payload_json: JSON.stringify({ content: "Test memory" }),
		event_id: "evt-1",
		created_at: "2025-01-01T00:00:00Z",
	},
	{
		id: "evt-2",
		event_type: "memory_query",
		source: "agent",
		project_id: "proj-2",
		sensitivity: "sensitive",
		payload_json: JSON.stringify({ query: "test" }),
		event_id: "evt-2",
		created_at: "2025-01-01T01:00:00Z",
	},
];

vi.mock("../api", () => ({
	api: {
		workspaces: {
			list: vi.fn().mockResolvedValue([
				{ id: "ws-1", name: "Main" },
				{ id: "ws-2", name: "Dev" },
			]),
		},
		events: {
			list: vi.fn().mockResolvedValue({ events: mockEvents }),
		},
	},
}));

// ── Tests ──────────────────────────────────────────────────────────

describe("EventMemoryPage", () => {
	beforeEach(() => {
		globalThis.localStorage?.clear();
		vi.clearAllMocks();
	});

	it("renders Event Memory heading", async () => {
		const EventMemoryPage = (await import("../pages/EventMemoryPage")).default;
		render(<EventMemoryPage />);
		await waitFor(() => {
			expect(screen.getByText("Event Memory")).toBeInTheDocument();
		});
	});

	it("renders workspace selector with options", async () => {
		const EventMemoryPage = (await import("../pages/EventMemoryPage")).default;
		render(<EventMemoryPage />);
		await waitFor(() => {
			expect(screen.getAllByRole("combobox").length).toBeGreaterThanOrEqual(1);
		});
	});

	it("renders event entries after loading", async () => {
		const EventMemoryPage = (await import("../pages/EventMemoryPage")).default;
		render(<EventMemoryPage />);
		await waitFor(() => {
			expect(screen.getByText("memory_create")).toBeInTheDocument();
			expect(screen.getByText("memory_query")).toBeInTheDocument();
		});
	});

	it("renders filter inputs", async () => {
		const EventMemoryPage = (await import("../pages/EventMemoryPage")).default;
		render(<EventMemoryPage />);
		await waitFor(() => {
			expect(
				screen.getByPlaceholderText("Search payload…"),
			).toBeInTheDocument();
		});
	});
});
