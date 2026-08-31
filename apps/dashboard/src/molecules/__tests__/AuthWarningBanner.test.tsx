import { render, screen, waitFor } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { AuthWarningBanner, _resetAuthStatusCacheForTests } from "../AuthWarningBanner";
import { api } from "../../api";

// The banner now goes through api.authStatus (apiFetch with Bearer + retry),
// so mock the api module instead of global fetch.
vi.mock("../../api", () => ({
  api: {
    authStatus: {
      get: vi.fn(),
    },
  },
}));

const mockedGet = vi.mocked(api.authStatus.get);

describe("AuthWarningBanner", () => {
  beforeEach(() => {
    _resetAuthStatusCacheForTests();
    mockedGet.mockReset();
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("renders nothing when auth is enabled", async () => {
    mockedGet.mockResolvedValue({
      mode: "local",
      auth_enabled: true,
      warnings: [],
    });

    const { container } = render(<AuthWarningBanner />);
    await waitFor(() => expect(container.firstChild).toBeNull());
  });

  it("renders warning banner when auth is disabled", async () => {
    mockedGet.mockResolvedValue({
      mode: "local",
      auth_enabled: false,
      warnings: ["No API key configured."],
    });

    render(<AuthWarningBanner />);
    await waitFor(() => expect(screen.getByText("Security Notice")).toBeInTheDocument());
    expect(screen.getByText(/without authentication/)).toBeInTheDocument();
  });

  it("renders critical warning when a CRITICAL warning is present", async () => {
    mockedGet.mockResolvedValue({
      mode: "local",
      auth_enabled: true,
      warnings: ["CRITICAL: key strength compromised"],
    });

    render(<AuthWarningBanner />);
    await waitFor(() => expect(screen.getByText("Security Notice")).toBeInTheDocument());
    expect(screen.getByText(/CRITICAL: key strength compromised/)).toBeInTheDocument();
  });

  it("renders nothing when auth-status request fails", async () => {
    mockedGet.mockRejectedValue(new Error("401"));
    const { container } = render(<AuthWarningBanner />);
    await waitFor(() => expect(container.firstChild).toBeNull());
  });
});
