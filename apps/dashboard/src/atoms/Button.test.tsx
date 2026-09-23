import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Button } from "../atoms/Button";

// S93-002: assertions now target the shadcn cva output classes, not the
// legacy .btn classes (which die in S94-009).
describe("Button", () => {
	it("renders children text", () => {
		render(<Button>Click me</Button>);
		expect(screen.getByText("Click me")).toBeInTheDocument();
	});

	it("applies primary variant (shadcn default) by default", () => {
		render(<Button>Primary</Button>);
		const btn = screen.getByText("Primary");
		expect(btn.className).toContain("bg-primary");
	});

	it("applies ghost variant class", () => {
		render(<Button variant="ghost">Ghost</Button>);
		const btn = screen.getByText("Ghost");
		expect(btn.className).toContain("hover:bg-accent");
	});

	it("applies danger variant (shadcn destructive) class", () => {
		render(<Button variant="danger">Delete</Button>);
		const btn = screen.getByText("Delete");
		expect(btn.className).toContain("bg-destructive");
	});

	it("applies sm size class", () => {
		render(<Button size="sm">Small</Button>);
		const btn = screen.getByText("Small");
		expect(btn.className).toContain("h-8");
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
