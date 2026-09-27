# Technical Decisions

Current technical decisions that shape the repository. Historical proposals and
superseded alternatives live under `docs/deprecated/internal/` or dated audit
folders.

## UI system

- Tailwind CSS v4 + shadcn/ui is the single dashboard styling system.
- Hermes OKLCH tokens remain the product visual source and map to shadcn CSS
  variables in `apps/dashboard/src/styles/shadcn-theme.css`.
- Tailwind preflight is enabled. Dynamic/canvas inline styles are allowed only
  through the ratcheted guard in `scripts/check-inline-styles.ps1`.
- The desktop rail is persistent; below `md`, navigation uses shadcn `Sheet`.

## Component boundaries

- `apps/dashboard/src/components/ui/`: copy-in shadcn primitives.
- `apps/dashboard/src/atoms/`: brand asset and compatibility delegates only.
- `apps/dashboard/src/molecules/`: composite product surfaces.
- `apps/dashboard/src/organisms/`: application shell and feature surfaces.
- Plugin declarative views render on host primitives and may apply consent-gated
  theme tokens scoped to their own view root.

## Routing

- `/` is Chat and `/overview` is operational diagnosis.
- Legacy routes are intended to redirect to consolidated successor surfaces.
- Route definitions must be unique; route consolidation requires a route
  contract test before changes are accepted.

## Autonomy and approvals

- Chat modes are Ask, Plan, Build, and Autopilot.
- Autopilot requires an active policy and always-visible kill switch.
- Runtime cost/time/token budgets are still a product gap and must be enforced
  before Autopilot is considered production-complete.

## Data and telemetry

- Triage emits `EffortClass` labels directly, preserving `Complex` vs `Max`.
- Context compilation persists `context_profile` through gateway telemetry.
- Streaming TTFT/TPS telemetry is recorded at SSE completion; output tokens are
  estimated from delta characters because providers do not emit usage payloads
  in the current stream contract.
- Raw API keys and sensitive workspace content must not enter audit or telemetry
  payloads.

## Product compatibility contracts (S98)

- Package, bundle, installer/bootstrap, protocol, ABI, and storage schema
  versions are separate fields. A product release must not require unrelated
  product version bumps.
- `brainiak-storage` owns the main SQLite connection and migrations. The Memory
  product owns memory tables and ANN metadata; Gateway, MCP, Harness, Desktop,
  and plugins may consume those contracts but do not silently migrate them.
- ANN compatibility requires model ID, model checksum, vector dimension,
  normalization, metric, generation, and index-format identity. A mismatch is a
  hard compatibility error, not an automatic rebuild on the query path.
- Protocol envelopes carry schema/protocol versions, message and correlation
  IDs, sequence, idempotency key, event kind, capabilities, and payload.
  Cancellation, retry, ordering, deduplication, replay, and unsupported
  capability errors are explicit contract behavior.
- Artifact signature verification is separate from package authorization and
  user capability consent. Trust contracts record publisher, trust root, key,
  expiry, revocation epoch, manifest nonce, signer/builder provenance, and
  bootstrap minimum.
- The S98 resolver is deterministic: it selects compatible package versions by
  platform and bundle, rejects missing or conflicting dependencies before
  installation, and emits a lock containing exact versions, hashes, and
  signers. It never silently converts a complete bundle request into a
  core-only composition.

## Validation

Every implementation commit requires `scripts/health-check.ps1`. The health
check is the authoritative release gate; direct dashboard tests are useful for
iteration but do not replace the full workspace gate.
