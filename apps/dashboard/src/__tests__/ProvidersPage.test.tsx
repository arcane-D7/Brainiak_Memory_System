import { render, screen, waitFor } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";

// ── Mocks ──────────────────────────────────────────────────────────

const mockProviders = [
	{
		id: "openai",
		kind: "open_ai_compatible",
		base_url: "https://api.openai.com/v1",
		default_model: "gpt-4",
	},
	{
		id: "anthropic",
		kind: "open_ai_compatible",
		base_url: "https://api.anthropic.com",
		default_model: "claude-3",
	},
];

vi.mock("../api", () => ({
	api: {
		providers: {
			list: vi.fn().mockResolvedValue(mockProviders),
			add: vi.fn(),
			delete: vi.fn(),
			test: vi.fn(),
		},
	},
}));

// ── Tests ──────────────────────────────────────────────────────────

describe("ProvidersPage", () => {
	beforeEach(() => {
		vi.clearAllMocks();
	});

	it("renders Model Providers heading", async () => {
		const ProvidersPage = (await import("../pages/ProvidersPage")).default;
		render(<ProvidersPage />);
		await waitFor(() => {
			expect(screen.getByText("Model Providers")).toBeInTheDocument();
		});
	});

	it("renders Register Provider form card", async () => {
		const ProvidersPage = (await import("../pages/ProvidersPage")).default;
		render(<ProvidersPage />);
		await waitFor(() => {
			expect(screen.getByText("Register Provider")).toBeInTheDocument();
		});
	});

	it("renders a list of provider IDs", async () => {
		const ProvidersPage = (await import("../pages/ProvidersPage")).default;
		render(<ProvidersPage />);
		await waitFor(() => {
			expect(screen.getByText("openai")).toBeInTheDocument();
			expect(screen.getByText("anthropic")).toBeInTheDocument();
		});
	});

	it("renders Provider ID input field", async () => {
		const ProvidersPage = (await import("../pages/ProvidersPage")).default;
		render(<ProvidersPage />);
		await waitFor(() => {
			expect(
				screen.getByPlaceholderText("Provider ID"),
			).toBeInTheDocument();
		});
	});
});
