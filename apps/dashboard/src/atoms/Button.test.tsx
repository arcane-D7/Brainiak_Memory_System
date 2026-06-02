import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Button } from "../atoms/Button";

describe("Button", () => {
	it("renders children text", () => {
		render(<Button>Click me</Button>);
		expect(screen.getByText("Click me")).toBeInTheDocument();
	});

	it("applies primary variant class by default", () => {
		render(<Button>Primary</Button>);
		const btn = screen.getByText("Primary");
		expect(btn.className).toContain("btn");
	});

	it("applies ghost variant class", () => {
		render(<Button variant="ghost">Ghost</Button>);
		const btn = screen.getByText("Ghost");
		expect(btn.className).toContain("btn-ghost");
	});

	it("applies danger variant class", () => {
		render(<Button variant="danger">Delete</Button>);
		const btn = screen.getByText("Delete");
		expect(btn.className).toContain("btn-danger");
	});

	it("applies sm size class", () => {
		render(<Button size="sm">Small</Button>);
		const btn = screen.getByText("Small");
		expect(btn.className).toContain("btn-sm");
	});

	it("passes extra props to button element", () => {
		render(<Button disabled>Disabled</Button>);
		expect(screen.getByText("Disabled")).toBeDisabled();
	});

	it("merges className prop", () => {
		render(<Button className="extra">With Class</Button>);
		const btn = screen.getByText("With Class");
		expect(btn.className).toContain("extra");
	});
});
