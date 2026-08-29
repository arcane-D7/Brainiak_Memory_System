import { render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const catalog = {
	schema_version: 1,
	catalog_revision: "test",
	entries: [
		{
			descriptor: {
				id: "embed-test",
				display_name: "Embedding Test Model",
				publisher: "Test",
				capabilities: ["embedding"],
				languages: ["en", "code"],
				supports_code: true,
				context_tokens: 1024,
				supported_dimensions: [384],
				pooling: "mean",
				normalization: "l2",
				quantization: "int8",
				license: "Apache-2.0",
				limitations: ["Synthetic test artifact"],
				test_levels: ["upstream_tested"],
			},
			recipes: [
				{
					id: "embed-test-onnx",
					model_id: "embed-test",
					format: "onnx",
					revision: "rev-1",
					runtime: { name: "onnxruntime" },
					execution_providers: ["cpu"],
					artifacts: [],
					download: { bytes: 10, provenance: "test" },
					installed: { bytes: 10, provenance: "test" },
					peak_ram: { bytes: 20, provenance: "test" },
					hardware: { cpu: true, gpu: false, npu: false, operating_systems: [], architectures: [] },
					test_levels: ["upstream_tested"],
				},
			],
		},
	],
};

vi.mock("../api", () => ({
	api: {
		models: {
			catalog: vi.fn().mockResolvedValue(catalog),
			installed: vi.fn().mockResolvedValue({ models: [], count: 0 }),
			stacks: vi.fn().mockResolvedValue({ stacks: [], count: 0 }),
			benchmarks: vi.fn().mockResolvedValue({ runs: [], count: 0 }),
			progress: vi.fn().mockResolvedValue({ event: null }),
			previewStack: vi.fn(),
			activateStack: vi.fn(),
			deactivateStack: vi.fn(),
			install: vi.fn(),
			update: vi.fn(),
			setEnabled: vi.fn(),
			runtime: vi.fn(),
			benchmark: vi.fn(),
			remove: vi.fn(),
		},
	},
}));

vi.mock("../stores/useDashboardStore", () => ({
	useDashboardStore: (selector: (state: { currentWorkspace: string }) => unknown) =>
		selector({ currentWorkspace: "" }),
}));

describe("ModelManagementPage", () => {
	beforeEach(() => {
		vi.clearAllMocks();
	});

	it("renders capability, recipe, and independent consent controls", async () => {
		const Page = (await import("../pages/ModelManagementPage")).default;
		render(<Page />);
		await waitFor(() => {
			expect(screen.getByText("Embedding Test Model")).toBeInTheDocument();
			expect(screen.getByText("embedding")).toBeInTheDocument();
			expect(screen.getByText("embed-test-onnx")).toBeInTheDocument();
		});
		expect(screen.getByLabelText("Allow model download")).toBeInTheDocument();
		expect(screen.getByLabelText("Accept model license")).toBeInTheDocument();
		expect(screen.getByLabelText("Consent to resident loading")).toBeInTheDocument();
	});

	it("keeps install unavailable until source, license, and download consent exist", async () => {
		const Page = (await import("../pages/ModelManagementPage")).default;
		render(<Page />);
		await waitFor(() => expect(screen.getByText("embed-test-onnx")).toBeInTheDocument());
		expect(screen.getByRole("button", { name: "Install" })).toBeDisabled();
	});
});
