# Sprint 96 — Retire Legacy CSS String

## Metadata

| Field | Value |
|---|---|
| Goal | Complete the Tailwind/shadcn transition by removing the legacy CSS string and enabling preflight |
| Status | ✅ Complete |
| Date | September 24, 2026 |
| Depends on | S92–S95 |

## Ticket S96-001 — Replace legacy class call sites

- [x] Replace legacy class call sites with Tailwind utilities and shadcn primitives.
- [x] AST-backed codemod validates transformed TSX before writing.
- [x] Main legacy classes measure to zero in `src/**/*.tsx`.
- [x] Move Hermes tokens, app background, and keyframes to static CSS.
- [x] Delete the CSS injection from `main.tsx`.
- [x] Enable Tailwind preflight globally.
- [x] Delete orphan `layoutStyles.ts` and dead `field-row` usage.
- [x] Dark/light browser smoke check completed.
- [x] Full health check passed.

## Result

The dashboard now has one styling path: Tailwind v4 + shadcn/ui. The only
remaining inline styles are the documented dynamic/canvas exceptions enforced by
the inline-style ratchet.
