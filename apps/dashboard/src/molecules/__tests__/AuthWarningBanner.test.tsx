import { render, screen, waitFor } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { AuthWarningBanner } from "../AuthWarningBanner";

describe("AuthWarningBanner", () => {
let fetchSpy: ReturnType<typeof vi.spyOn>;

beforeEach(() => {
fetchSpy = vi.spyOn(globalThis, "fetch");
});

afterEach(() => {
fetchSpy.mockRestore();
});

it("renders nothing when auth is enabled", async () => {
fetchSpy.mockResolvedValue({
ok: true,
json: async () => ({
mode: "local",
auth_enabled: true,
warnings: [],
}),
} as Response);

const { container } = render(<AuthWarningBanner />);
await waitFor(() => expect(container.firstChild).toBeNull());
});

it("renders warning banner when auth is disabled", async () => {
fetchSpy.mockResolvedValue({
ok: true,
json: async () => ({
mode: "local",
auth_enabled: false,
warnings: ["No API key configured."],
}),
} as Response);

render(<AuthWarningBanner />);
await screen.findByText(/Security Notice/i);
expect(screen.getByText(/without authentication/i)).toBeInTheDocument();
});

it("shows critical warning for online mode without auth", async () => {
fetchSpy.mockResolvedValue({
ok: true,
json: async () => ({
mode: "online",
auth_enabled: false,
warnings: [
"No API key configured.",
"CRITICAL: running in online mode without authentication.",
],
}),
} as Response);

render(<AuthWarningBanner />);
await screen.findByText(/Security Notice/i);
expect(screen.getByText(/online mode/)).toBeInTheDocument();
expect(screen.getByText(/CRITICAL/)).toBeInTheDocument();
});
});
