import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { PageHead } from "../atoms/PageHead";

describe("PageHead", () => {
	it("renders prefix and title", () => {
		render(<PageHead prefix="nav" title="Overview" />);
		expect(screen.getByText("nav")).toBeInTheDocument();
		expect(screen.getByText("Overview")).toBeInTheDocument();
	});

	it("renders prefix in uppercase style", () => {
		render(<PageHead prefix="nav" title="Test" />);
		const prefix = screen.getByText("nav");
		expect(prefix.tagName).toBe("SPAN");
	});

	it("renders title as h1", () => {
		render(<PageHead prefix="nav" title="Settings" />);
		const heading = screen.getByRole("heading", { level: 1 });
		expect(heading.textContent).toBe("Settings");
	});
});
