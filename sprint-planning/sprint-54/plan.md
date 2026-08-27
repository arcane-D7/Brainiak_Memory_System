# Sprint 54: DevOps & Distribution

> **Date:** 2026-07-03
> **Sprint:** 54
> **Theme:** Automate releases, add containerization, and prepare distribution channels for beta
> **Duration:** 1 week
> **Dependencies:** Sprint 53 (Performance & Scalability)
> **Status:** ✅ Complete — commit `487f354`
> **Audit Reference:** Pre-Beta Audit 2026-07-03 — DevOps/CI Findings

---

## 1. Executive Summary

The DevOps audit found a strong CI pipeline but **no release automation, no containerization, no dashboard tests, and version drift** across desktop configs. This sprint adds a GitHub Actions release workflow that builds CLI binaries and desktop installers for Windows/Linux/macOS, creates a Dockerfile for the API/gateway, adds `.env.example`, pins GitHub Actions by SHA, adds Dependabot, writes dashboard component tests, and aligns all version numbers.

---

## 2. Goals & Objectives

| #   | Goal                        | KPI                                       | Audit Gap Addressed   |
| --- | --------------------------- | ----------------------------------------- | --------------------- |
| G1  | Automated release artifacts | CLI + Desktop binaries on GitHub Releases | No release automation |
| G2  | Containerized API           | Dockerfile + docker-compose.yml           | No containerization   |
| G3  | Dashboard test coverage     | ≥10 component tests                       | No dashboard tests    |
| G4  | Version alignment           | All versions = 0.3.0                      | Version drift         |
| G5  | Dependency automation       | Dependabot enabled                        | No Dependabot         |

---

## 3. Tickets

### UX-5401: Create GitHub Actions Release Workflow

**Priority:** P0
**Type:** Build
**Files:**

- `.github/workflows/release.yml` (new)

**Description:**

Create a release workflow that triggers on `v*` tags and builds:

1. `brainiak` CLI binary for Windows (x86_64), Linux (x86_64), macOS (x86_64 + aarch64)
2. `brainiak-desktop` installers: MSI (Windows), AppImage (Linux), DMG (macOS)
3. `brainiak-terminal` binary for all platforms
4. Attach all artifacts to a GitHub Release with release notes from `CHANGELOG.md`

```yaml
name: Release
on:
  push:
    tags: ["v*"]

jobs:
  build-cli:
    strategy:
      matrix:
        include:
          - os: ubuntu-latest
            target: x86_64-unknown-linux-gnu
            artifact: brainiak-linux-amd64
          - os: windows-latest
            target: x86_64-pc-windows-msvc
            artifact: brainiak-windows-amd64.exe
          - os: macos-latest
            target: x86_64-apple-darwin
            artifact: brainiak-macos-amd64
          - os: macos-latest
            target: aarch64-apple-darwin
            artifact: brainiak-macos-arm64
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@<sha>
      - uses: dtolnay/rust-toolchain@<sha>
        with:
          targets: ${{ matrix.target }}
      - uses: Swatinem/rust-cache@<sha>
      - run: cargo build --release --target ${{ matrix.target }} -p brainiak-cli -p brainiak-terminal
      - uses: actions/upload-artifact@<sha>
        with:
          name: ${{ matrix.artifact }}
          path: target/${{ matrix.target }}/release/brainiak*

  build-desktop:
    # ... Tauri build for each platform

  release:
    needs: [build-cli, build-desktop]
    runs-on: ubuntu-latest
    steps:
      - uses: softprops/action-gh-release@<sha>
        with:
          generate_release_notes: true
          files: |
            brainiak-*
            *.msi
            *.AppImage
            *.dmg
```

**Acceptance Criteria:**

- Release workflow triggers on `v*` tags
- CLI binaries built for Windows, Linux, macOS (x86_64 + arm64)
- Desktop installers built (MSI, AppImage, DMG)
- All artifacts attached to GitHub Release
- Release notes generated from CHANGELOG.md
- All GitHub Actions pinned by SHA digest

---

### UX-5402: Add Dockerfile and docker-compose.yml

**Priority:** P1
**Type:** Build
**Files:**

- `Dockerfile` (new)
- `docker-compose.yml` (new)
- `.dockerignore` (new)

**Description:**

Create a Dockerfile for the Brainiak API/gateway server and a docker-compose.yml for local development.

```dockerfile
FROM rust:1.85-slim AS builder
WORKDIR /app
COPY . .
RUN cargo build --release -p brainiak-cli

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates libsqlite3-0 && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/brainiak /usr/local/bin/brainiak
COPY --from=builder /app/target/release/brainiak-terminal /usr/local/bin/brainiak-terminal
VOLUME ["/data"]
ENV BRAINIAK_DATA_DIR=/data
EXPOSE 7747
CMD ["brainiak", "api", "serve", "--host", "0.0.0.0", "--port", "7747"]
```

```yaml
# docker-compose.yml
version: "3.8"
services:
  brainiak-api:
    build: .
    ports:
      - "7747:7747"
    volumes:
      - brainiak-data:/data
      - ./brainiak.providers.yaml:/app/brainiak.providers.yaml:ro
    environment:
      - RUST_LOG=info
      - BRAINIAK_GATEWAY_TOKEN=${BRAINIAK_GATEWAY_TOKEN}
volumes:
  brainiak-data:
```

**Acceptance Criteria:**

- `Dockerfile` builds successfully (`docker build -t brainiak .`)
- Image size < 100MB
- `docker-compose up` starts the API server
- API accessible at `http://localhost:7747`
- `.dockerignore` excludes `target/`, `node_modules/`, `.git/`
- Health check endpoint responds inside container

---

### UX-5403: Write Dashboard Component Tests

**Priority:** P0
**Type:** Test
**Files:**

- `apps/dashboard/src/__tests__/App.test.tsx` (new)
- `apps/dashboard/src/__tests__/Sidebar.test.tsx` (new)
- `apps/dashboard/src/__tests__/HealthPage.test.tsx` (new)
- `apps/dashboard/src/__tests__/ProvidersPage.test.tsx` (new)
- `apps/dashboard/src/__tests__/MemoryPage.test.tsx` (new)
- `apps/dashboard/vitest.config.ts` (update if needed)

**Description:**

The dashboard has 31 component files but 0 tests. Write smoke tests for critical components.

Tests to write:

1. **App.test.tsx** — renders without crashing, sidebar visible, page switching works
2. **Sidebar.test.tsx** — all nav items present, click navigates to correct page
3. **HealthPage.test.tsx** — health status displayed, refresh button works
4. **ProvidersPage.test.tsx** — provider list rendered, add provider button present
5. **MemoryPage.test.tsx** — memory episodes listed, search input present

```tsx
import { render, screen } from "@testing-library/react";
import { describe, it, expect } from "vitest";
import App from "../App";

describe("App", () => {
  it("renders without crashing", () => {
    render(<App />);
    expect(screen.getByText(/brainiak/i)).toBeInTheDocument();
  });

  it("shows sidebar navigation", () => {
    render(<App />);
    expect(screen.getByRole("navigation")).toBeInTheDocument();
  });
});
```

**Acceptance Criteria:**

- ≥10 test cases across 5 test files
- `vitest run` passes all tests
- Tests cover: rendering, navigation, data display, user interactions
- `test:placeholder` script removed from package.json
- Coverage: at least 20% of components have tests

---

### UX-5404: Align All Version Numbers

**Priority:** P0
**Type:** Build
**Files:**

- `apps/desktop/src-tauri/tauri.conf.json`
- `apps/desktop/src-tauri/Cargo.toml`
- `build-meta.json`
- `scripts/release.ps1`

**Description:**

Version drift exists:

- Workspace `Cargo.toml`: 0.3.0
- `tauri.conf.json`: 0.2.0
- `apps/desktop/src-tauri/Cargo.toml`: 0.1.0

Fix:

1. Set `tauri.conf.json` version to `0.3.0`
2. Set `apps/desktop/src-tauri/Cargo.toml` version to `0.3.0`
3. Add a version consistency check to `scripts/release.ps1`:

   ```powershell
   function Assert-Version-Consistency {
       $workspace = (Get-Content Cargo.toml | Select-String 'version = "(.+)"').Matches[0].Groups[1].Value
       $tauri = (Get-Content apps/desktop/src-tauri/tauri.conf.json | ConvertFrom-Json).version
       $desktop = (Get-Content apps/desktop/src-tauri/Cargo.toml | Select-String 'version = "(.+)"').Matches[0].Groups[1].Value

       if ($workspace -ne $tauri -or $workspace -ne $desktop) {
           Write-Error "Version mismatch: workspace=$workspace tauri=$tauri desktop=$desktop"
           exit 1
       }
   }
   ```

**Acceptance Criteria:**

- All three version sources set to `0.3.0`
- `release.ps1` asserts version consistency before proceeding
- Test: changing one version and running release.ps1 fails with clear error
- All existing tests pass

---

### UX-5405: Add `.env.example` and Pin GitHub Actions

**Priority:** P1
**Type:** Build
**Files:**

- `.env.example` (new)
- `.github/workflows/ci.yml` (update)
- `.github/workflows/release.yml` (update)

**Description:**

1. Create `.env.example` with all required environment variables:

   ```env
   # Brainiak Configuration
   RUST_LOG=info

   # MCP Server
   BRAINIAK_MCP_TOKEN=your-secret-token-here

   # Gateway
   BRAINIAK_GATEWAY_TOKEN=your-gateway-token-here

   # Provider API Keys (optional — configure via brainiak.providers.yaml)
   # OPENAI_API_KEY=
   # ANTHROPIC_API_KEY=
   # GOOGLE_API_KEY=
   ```

2. Pin all GitHub Actions to SHA digests in `ci.yml` and `release.yml`:
   - `actions/checkout@<sha>` instead of `@v4`
   - `actions/cache@<sha>` instead of `@v4`
   - `actions/upload-artifact@<sha>` instead of `@v4`
   - `dtolnay/rust-toolchain@<sha>`
   - `Swatinem/rust-cache@<sha>`

**Acceptance Criteria:**

- `.env.example` exists with all required env vars documented
- All GitHub Actions pinned by SHA (no `@v*` tags)
- `.env.example` referenced in README setup instructions
- CI still passes after pinning

---

### UX-5406: Add Dependabot Configuration

**Priority:** P2
**Type:** Build
**Files:**

- `.github/dependabot.yml` (new)

**Description:**

Add Dependabot for automated dependency updates:

```yaml
version: 2
updates:
  - package-ecosystem: "cargo"
    directory: "/"
    schedule:
      interval: "weekly"
    open-pull-requests-limit: 5
    labels:
      - "dependencies"
      - "rust"

  - package-ecosystem: "npm"
    directory: "/apps/dashboard"
    schedule:
      interval: "weekly"
    open-pull-requests-limit: 5
    labels:
      - "dependencies"
      - "frontend"

  - package-ecosystem: "github-actions"
    directory: "/"
    schedule:
      interval: "weekly"
    open-pull-requests-limit: 3
    labels:
      - "dependencies"
      - "ci"
```

**Acceptance Criteria:**

- `.github/dependabot.yml` exists
- Configured for Cargo, npm, and GitHub Actions
- Weekly schedule with PR limits
- Labels applied for easy filtering

---

### UX-5407: Add Tauri Desktop Build to CI

**Priority:** P1
**Type:** Build
**Files:**

- `.github/workflows/ci.yml` (update)

**Description:**

The Tauri desktop build is only run locally via `health-check.ps1 -WithUI`. Add it to CI:

```yaml
desktop:
  runs-on: ${{ matrix.os }}
  strategy:
    matrix:
      include:
        - os: ubuntu-latest
        - os: windows-latest
  steps:
    - uses: actions/checkout@<sha>
    - uses: dtolnay/rust-toolchain@<sha>
    - uses: Swatinem/rust-cache@<sha>
    - run: cargo build -p brainiak-desktop
```

**Acceptance Criteria:**

- `cargo build -p brainiak-desktop` runs on every PR (Ubuntu + Windows)
- Desktop build failures block merge
- Build time < 5 minutes (with cache)

---

## 4. DevOps Scorecard

| Metric                | Before     | Target               |
| --------------------- | ---------- | -------------------- |
| Automated releases    | None       | CLI + Desktop on tag |
| Container support     | None       | Dockerfile + compose |
| Dashboard tests       | 0          | ≥10                  |
| Version drift         | 3 versions | All aligned          |
| GitHub Actions pinned | No         | Yes (SHA)            |
| Dependabot            | No         | Yes (weekly)         |
| Desktop in CI         | No         | Yes                  |

---

## 5. Acceptance Criteria

- [ ] UX-5401: Release workflow creates GitHub Releases with binaries
- [ ] UX-5402: Dockerfile builds and docker-compose works
- [ ] UX-5403: ≥10 dashboard component tests pass
- [ ] UX-5404: All versions aligned to 0.3.0
- [ ] UX-5405: .env.example created, Actions pinned by SHA
- [ ] UX-5406: Dependabot configured
- [ ] UX-5407: Tauri desktop build in CI
- [ ] All existing tests pass
- [ ] `cargo clippy --workspace -- -D warnings` passes
- [ ] `pwsh -File scripts/health-check.ps1` exits 0

---

## 6. Definition of Done

- [ ] UX-5401: GitHub Actions release workflow
- [ ] UX-5402: Dockerfile and docker-compose.yml
- [ ] UX-5403: Dashboard component tests
- [ ] UX-5404: Version alignment
- [ ] UX-5405: .env.example and pinned Actions
- [ ] UX-5406: Dependabot configuration
- [ ] UX-5407: Tauri build in CI
