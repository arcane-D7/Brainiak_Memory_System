import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Icons } from "../atoms/Icon";

describe("Icons", () => {
	it("renders an SVG element for Overview icon", () => {
		const OverviewIcon = Icons.Overview;
		render(<OverviewIcon />);
		const svg = document.querySelector("svg");
		expect(svg).toBeTruthy();
	});

	it("renders an SVG element for Backup icon", () => {
		const BackupIcon = Icons.Backup;
		render(<BackupIcon />);
		const svg = document.querySelector("svg");
		expect(svg).toBeTruthy();
	});

	it("renders different icon paths for different names", () => {
		const { container: c1 } = render(<Icons.Overview />);
		const svg1 = c1.querySelector("svg")?.innerHTML;

		const { container: c2 } = render(<Icons.Backup />);
		const svg2 = c2.querySelector("svg")?.innerHTML;

		expect(svg1).not.toBe(svg2);
	});

	it("all icon names have a corresponding component", () => {
		const iconNames = [
			"Overview",
			"Workspaces",
			"Model Providers",
			"Subagents",
			"Context Pack",
			"Memory Browser",
			"Backup",
			"Backup",
			"Audit",
			"Projects",
			"Conversations",
			"Skills",
			"Event Memory",
			"Knowledge",
			"Security",
			"Settings",
		];
		for (const name of iconNames) {
			expect(Icons[name]).toBeDefined();
		}
	});
});
