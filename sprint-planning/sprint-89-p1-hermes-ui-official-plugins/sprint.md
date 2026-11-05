# Sprint 89 — Hermes UI Polish & Marketplace: Official Plugins Private Repo, External Plugin Support

## Sprint Metadata

| Field                 | Value                                              |
| --------------------- | -------------------------------------------------- |
| **Sprint Name**       | Hermes UI polish + marketplace — official plugins private repo, external/community plugin support |
| **Sprint Goal**       | Polish the Hermes-inspired UI to production quality (motion, empty/loading/error states, i18n), split distribution (host public repo + official plugins private repo), and open the marketplace to external/community plugins with review, sandbox guarantees, and trust tiers. |
| **Duration Estimate** | ~4 weeks                                            |
| **Priority**          | P1                                                  |
| **Sprint Type**       | Feature + Security                                  |
| **Primary Owner**     | Brainiak core team                                  |
| **Source**            | User requirement 2026-09-15 — Hermes-inspired UI, official plugins private repo, external plugins customizing the experience; marketplace receives official + external plugins |
| **Depends On**        | Sprint 88 (shell + ui-base + settings-core) |
| **Status**            | ⏸️ Partially delivered — S89-001 complete; S89-002..005 blocked on the external private repo `arcane-D7/brainiak-official-plugins` (verified 2026-10-19: repo exists under the arcane-D7 org, README-only) |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

The shell works; now it must feel like a product and the marketplace must
become real. This sprint: (1) Hermes-inspired UI polish — micro-interactions,
skeletons, empty/error states, keyboard-first flow, i18n (pt-BR/en);
(2) the repo split — `Brainiak_Memory_System` (public: host + shell + ABI)
and `brainiak-official-plugins` (private: ui-base, settings-core, core-*
tool modules) with the CI publishing from both and the host consuming the
official registry via deploy key; (3) external plugin support — community
modules install from any registry URL with explicit trust-tier consent
(unverified/verified), permission review UI, and the sandbox guarantees
from S85 as the enforcement layer; (4) marketplace UI — a first-class view
(host-rendered frame + plugin-rendered content) listing official and
external modules with provenance, permissions, reviews metadata.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S89-001 — Hermes UI polish: motion, states, keyboard flow, i18n

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S89-001                   |
| **Title**            | Production-grade UI polish across the shell + ui-base |
| **Priority**         | P1                        |
| **Type**             | Feature                   |
| **Estimated Effort** | XL                        |
| **Source Finding**   | User requirement — Hermes Agent-inspired experience |
| **Status**           | ✅ Complete (i18n + a11y; polish delivered in S92–S95) |

#### Context

Shell + pages are functional; polish makes them Hermes-grade: view
transition micro-motion (respecting reduced-motion), skeleton loaders per
panel kind, standardized empty/error states (retry + diagnostics link),
command palette with fuzzy scoring and recents, full keyboard navigation
(rail, palette, forms), and i18n (pt-BR + en) via the existing i18n layer
extended to view titles/labels from manifests (`title.i18n`).

#### Acceptance Criteria

- [x] Skeleton loaders for declarative panels; error states with retry; empty states standardized.
- [x] View transitions + micro-interactions gated on `prefers-reduced-motion`.
- [x] Command palette: fuzzy match, recents, keyboard-only operable end-to-end.
- [x] i18n pt-BR/en/es for shell + ui-base (manifest i18n keys resolved by the host).
- [x] Lighthouse/accessibility spot-check recorded (contrast, focus order, ARIA on rail/palette).
- [x] Run the health check command successfully.

### S89-002 — Repo split: public host + private official-plugins

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S89-002                   |
| **Title**            | brainiak-official-plugins private repo; host consumes official registry |
| **Priority**         | P0                        |
| **Type**             | Architecture              |
| **Estimated Effort** | L                         |
| **Source Finding**   | User requirement — base app public (OSS signing), official plugins private |
| **Status**           | ⏳ Planned                 |

#### Context

Move `modules/ui-base`, `modules/settings-core`, and the official tool
modules (`core-*`, `domain-*`, `util-*`, `agent-*`) to the private
`brainiak-official-plugins` repo with its own CI (reusing the S86-001
pipeline) publishing the **official** registry index. The public host repo
keeps: shell, host crates, pdk, ABI docs, and the public **community**
registry config. The host's default registry list = official (via deploy
key/secret in CI) + community. All flows (`modules install/update`) work
unchanged — only the registry URL set differs.

#### Acceptance Criteria

- [ ] `brainiak-official-plugins` repo created (private) with the official modules + CI publishing a signed official registry.
- [ ] Public host repo drops the moved modules; default registry config = official (secret-injected) + community.
- [ ] Clean-machine test: public repo clone + `modules install` restores the full official experience.
- [ ] Versioning: official modules version-locked to host ABI releases (compat matrix documented).
- [ ] Run the health check command successfully.

### S89-003 — External plugins: trust tiers, review UI, consent hardening

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S89-003                   |
| **Title**            | Community plugins install flow with trust tiers and permission review |
| **Priority**         | P0                        |
| **Type**             | Security + Feature        |
| **Estimated Effort** | XL                        |
| **Source Finding**   | User requirement — users can build plugins that customize the experience |
| **Status**           | ✅ Complete (trust tiers + per-permission consent + review UI + adversarial tests) |

#### Context

External (community) modules install from any registry URL. Trust model:
**official** (signed by the project key), **verified** (third-party signed,
publisher identity attested), **unverified** (unsigned). Unverified
modules get: mandatory full permission review screen (per-permission
toggle-down is not possible — allow/deny only), net/storage scope warnings
in plain language, and a first-run banner in the UI. The S85 sandbox is the
hard enforcement layer; this ticket adds the human layer on top. Malicious
module simulation tests (from S85 suite) must fail closed with the external
flow too.

#### Acceptance Criteria

- [ ] Trust tiers implemented (signature-based); provenance shown in marketplace/detail views.
- [ ] Unverified install: full permission review screen + explicit typed confirmation; first-run banner in the UI.
- [ ] `modules install --registry <any-url>` with per-registry trust config (default: unverified tier).
- [ ] Adversarial suite re-run with an external-style module: no new escape (test).
- [ ] Run the health check command successfully.

### S89-004 — Marketplace view: official + external catalog in the shell

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S89-004                   |
| **Title**            | Marketplace as a first-class shell surface (host frame + plugin content) |
| **Priority**         | P1                        |
| **Type**             | Feature                   |
| **Estimated Effort** | L                         |
| **Source Finding**   | User requirement — marketplace receives official + external plugins |
| **Status**           | ✅ Complete (marketplace view + catalog API + vitest + trust-tier consent reuse) |

#### Context

The marketplace becomes a shell-native surface: catalog listing (official
badge, verified/unverified tiers, permission summary, version, update
state), module detail (permissions in plain language, publisher, changelog
link, install/update/remove with consent), installed tab with provenance.
The frame is host-rendered (trust boundary); catalog data comes from
registry indexes via the IPC bridge. Featured/official section pinned by
the host.

#### Acceptance Criteria

- [x] Marketplace view lists official + external modules with tier badges, permission summary, update state.
- [x] Install/update/remove flows complete in-UI with consent; failures show actionable errors.
- [x] Installed tab shows provenance (tier, source registry, install date).
- [x] Run the health check command successfully.

### S89-005 — Docs & split validation: OSS signing readiness audit

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S89-005                   |
| **Title**            | Repo split docs, external plugin dev docs, signing readiness checklist |
| **Priority**         | P1                        |
| **Type**             | Docs                      |
| **Estimated Effort** | M                         |
| **Source Finding**   | Free OSS signing is the final phase — repo hygiene must be ready |
| **Status**           | ✅ Complete (2026-11-05) — repo-split guide, external plugin dev guide, signing readiness updated, publish-registry.sh validated |

#### Evidence

- `docs/repo-split-guide.md` — two-repo relationship, local registry build, host consumption, trust tiers
- `docs/external-plugin-dev-guide.md` — PDK workflow, permissions, signing, community registry PR flow, verification path
- `docs/signing-readiness.md` — S105-002 deploy key + S105-003 minisign secrets marked complete
- `brainiak-official-plugins/scripts/publish-registry.sh` — validated (exit 0, produces registry-out/index.json)
- `keys/release/brainiak-release.pub` — minisign pubkey present and parseable

#### Context

Documentation catching up to the split: updated READMEs for both repos,
distribution/install docs for the two-registry model, external plugin dev
guide addendum (publishing to community registry, verification path), and a
signing-readiness checklist (license hygiene, SBOM, no secrets in history,
reproducible build notes) so the final code-signing phase (SignPath/Azure
Trusted Signing) can start immediately after.

#### Acceptance Criteria

- [ ] Both repo READMEs updated; install docs cover public host + private official registry.
- [ ] External plugin publishing guide (registry PR flow, verification requirements).
- [ ] Signing-readiness checklist in `docs/` with all items checked except the signing step itself.
- [ ] Run the health check command successfully.

## Sprint Result

**Status:** ⏸️ Partially delivered (2026-09-23).

| Ticket | Status | Notes |
| ------ | ------ | ----- |
| S89-001 | ✅ Complete | Skeletons/empty/error states, reduced-motion, cmdk palette, and a11y polish landed in S92–S95. i18n delivered here: i18n was **non-functional** (`resources: {}`, no backend) — fixed with inline English + lazy pt/es HTTP backend; shell, navigation, palette, theme toggle, error boundary, 404 and Settings language switcher are localized; manifest `title_i18n` resolved by the host. A11y spot-check: `apps/dashboard/scripts/a11y-contrast.mjs` — 28/28 token pairs pass WCAG AA (dark + light). |
| S89-002 | ⏸️ Blocked | Requires the external **private** `arcane-D7/brainiak-official-plugins` repo (verified 2026-10-19: exists under the arcane-D7 org, README-only — plugin content + deploy key + registry wiring remain owner actions). |
| S89-003 | ⏸️ Blocked | Depends on S89-002 (registry + trust tiers). |
| S89-004 | ✅ Complete (marketplace view + catalog API + vitest + trust-tier consent reuse) |
| S89-005 | ✅ Complete | Repo-split guide, external plugin dev guide, signing readiness checklist updated; publish-registry.sh validated. |

**Unblocking requirement:** create the private official-plugins repository and
provide its registry URL/deploy key, then S89-002..005 can execute.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-89): Hermes UI polish + marketplace — official plugins private repo, external plugin trust tiers, marketplace surface, signing readiness"

- S89-001: Hermes UI polish (motion, states, keyboard, i18n)
- S89-002: repo split — public host + private official-plugins registry
- S89-003: external plugin trust tiers + consent hardening
- S89-004: marketplace first-class surface
- S89-005: docs + OSS signing readiness checklist
```
