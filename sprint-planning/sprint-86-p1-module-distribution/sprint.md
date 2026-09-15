# Sprint 86 — Module Marketplace: Signed Distribution, Update Channel, Developer SDK

## Sprint Metadata

| Field                 | Value                                              |
| --------------------- | -------------------------------------------------- |
| **Sprint Name**       | Module marketplace — signed releases, updates, dev experience |
| **Sprint Goal**       | Make the module ecosystem real: CI-published signed artifacts on GitHub Releases, `brainiak modules install --registry` as the primary install flow, automatic update checking for modules (host untouched), a module developer guide + template repo, and the VS Code extension + dashboard surfacing module provenance. |
| **Duration Estimate** | ~3 weeks                                            |
| **Priority**          | P1                                                  |
| **Sprint Type**       | Feature                                             |
| **Primary Owner**     | Brainiak core team                                  |
| **Source**            | Sprint 83-007 registry exists but has no CI publication, update channel, or developer guide |
| **Depends On**        | Sprint 84 (enforced boundary), Sprint 85 (real bridges) |
| **Status**            | ✅ Complete                                          |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Everything is in place for a module ecosystem except distribution polish:
modules are installed from local builds, there's no update path, and no
developer story for third parties. Sprint 86 closes the loop: a GitHub
Actions pipeline publishes every module as a sha256-pinned release artifact
on tag push; `brainiak modules update` checks + installs newer module
versions without touching the host; `brainiak modules search/info` makes the
catalog discoverable; a developer guide + `brainiak modules new` scaffold
lets anyone build a module in an afternoon; and the surfaces (VS Code
extension, dashboard views host) show module provenance and update state.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S86-001 — CI publication: every module as a signed release artifact

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S86-001                   |
| **Title**            | GitHub Actions: build wasm modules on tag, sign, attach to release |
| **Priority**         | P0                        |
| **Type**             | Build/CI                  |
| **Estimated Effort** | L                         |
| **Source Finding**   | Modules only installable from local builds |
| **Status**            | ✅ Complete                 |

#### Context

`brainiak modules install --registry` expects `<base>/<name>/manifest.json`
+ `<name>.wasm`. The pipeline builds every module under `modules/` for
`wasm32-wasip1` (release), computes sha256 into each manifest, signs
(manisgn or sigstore/cosign — decide in-ticket), and uploads to the GitHub
Release for the tag in the registry layout the CLI already consumes.

#### Acceptance Criteria

- [ ] Workflow builds all modules on tag push, release contains registry-layout artifacts + checksums + signature.
- [ ] Signature verification available in the CLI (`--require-signed`), enforced in the `--registry` install path when configured.
- [ ] Dry-run mode documented; pipeline runs green on a test tag.
- [ ] Run the health check command successfully.

### S86-002 — Update channel: brainiak modules update

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S86-002                   |
| **Title**            | Check + install newer module versions without touching the host |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | No update path for installed modules |
| **Status**            | ✅ Complete                 |

#### Context

`brainiak modules update [--all | <name>]` compares installed versions
against the registry, shows a diff (semver + changelog link), and installs
after sha256 verification. Update consent reuses the plugin consent store;
major-version bumps require explicit re-consent (ABI compatibility check
against HOST_ABI_VERSION first).

#### Acceptance Criteria

- [ ] `modules update` lists available updates; `--yes` applies; major bumps require re-consent (test).
- [ ] Update never modifies the host binary (hash-stability proof re-run in the ticket).
- [ ] ABI-incompatible updates are refused with clear guidance (test).
- [ ] Run the health check command successfully.

### S86-003 — Discoverability: modules search/info + catalog registry index

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S86-003                   |
| **Title**            | Registry index.json, brainiak modules search/info |
| **Priority**         | P1                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | No way to discover what modules exist |
| **Status**            | ✅ Complete                 |

#### Context

The registry gains an `index.json` (name, description, version, kind,
permissions, sha256 — generated by S86-001's pipeline). `brainiak modules
search <term>` filters it; `brainiak modules info <name>` shows full
metadata + requested permissions **before** install (informed consent).

#### Acceptance Criteria

- [ ] Pipeline generates `index.json`; CLI consumes it.
- [ ] `modules search|info` work against the published registry and local installs.
- [ ] `info` shows requested permissions prominently (consent-informed install).
- [ ] Run the health check command successfully.

### S86-004 — Developer SDK: scaffold, guide, template repo

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S86-004                   |
| **Title**            | brainiak modules new + module developer guide |
| **Priority**         | P1                        |
| **Type**             | Docs/Tooling              |
| **Estimated Effort** | M                         |
| **Source Finding**   | No third-party developer story |
| **Status**            | ✅ Complete                 |

#### Context

`brainiak modules new <name>` scaffolds a pdk crate (Cargo.toml, lib.rs
with `define_tool!` example, manifest template, test fixture) so a module
builds and installs in <10 minutes. `docs/module-dev-guide.md` covers the
PDK, permissions model, storage contract, testing (conformance fixture),
and publishing (PR to the registry).

#### Acceptance Criteria

- [ ] `modules new` scaffold builds to wasm and installs round-trip (test).
- [ ] Guide covers: PDK, permissions, storage tables, testing, publishing; verified by a from-scratch walkthrough in the ticket notes.
- [ ] Template includes the conformance test harness used by S83 tests.
- [ ] Run the health check command successfully.

### S86-005 — Surfaces: module provenance in VS Code extension + dashboard views host

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S86-005                   |
| **Title**            | Show installed modules, versions, update state in the UI surfaces |
| **Priority**         | P2                        |
| **Type**             | Feature                   |
| **Estimated Effort** | L                         |
| **Source Finding**   | Users can't see what's installed from the UIs |
| **Status**            | ✅ Complete                 |

#### Context

The VS Code extension (chat participant + LM tools) and the dashboard views
host gain a Modules surface: installed modules with version/permissions/
update-available badge, install/remove actions (consent-gated), and module
provenance on tool results ("via core-search v0.3.1 [wasm]").

#### Acceptance Criteria

- [ ] REST API endpoint `GET /api/v1/modules` (installed + registry state) consumed by both surfaces.
- [ ] Dashboard Modules view (view extension, dogfooding the S82-008 host) renders install/remove/update with consent.
- [ ] VS Code extension shows module provenance on tool invocations.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-86): module marketplace — signed CI releases, update channel, discoverability, dev SDK, UI surfaces"

- S86-001: CI builds + signs module release artifacts
- S86-002: brainiak modules update (consent + ABI check)
- S86-003: registry index + modules search/info
- S86-004: modules new scaffold + developer guide
- S86-005: provenance in VS Code extension + dashboard
```

