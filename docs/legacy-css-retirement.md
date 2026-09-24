# Legacy CSS Retirement (S96)

Status: complete, September 24, 2026.

## Scope

The legacy CSS string previously injected by `apps/dashboard/src/main.tsx` was
retired. The 30 affected TSX files were converted with the AST-backed
`scripts/codemod-legacy-classes.mjs` codemod, which uses TypeScript parse
validation before writing changes.

The migrated legacy classes measured to zero in source:

- `.card`, `.card-title`
- `.btn`, `.btn-ghost`, `.btn-danger`
- `.field`, `.tbl`, `.bdg`
- `.msg-*`, `.stat-*`, `.frow`, `.fg1`, `.fg2`
- `.check-row`, `.sub-label`, `.snippet`, `.tag-row`, `.nav-item`, `.dot-*`

The remaining dynamic/canvas inline styles stay within the documented allowlist
and are enforced by `scripts/check-inline-styles.ps1`.

## Runtime changes

- Hermes tokens, app background, scrollbars, code styles, and shared keyframes
  moved to `apps/dashboard/src/styles/hermes-tokens.css`.
- `apps/dashboard/src/index.css` now imports full Tailwind v4, enabling preflight.
- `main.tsx` is now application bootstrap only; it no longer injects a CSS string.
- The orphaned `styles/layoutStyles.ts` module was deleted.
- `field-row` was replaced with explicit Tailwind layout in `PolicyPage`.

## Verification

- `npx tsc --noEmit`: pass.
- `npx vitest run --pool=threads`: 17 files, 91 tests passed.
- Browser smoke check: shell, Policy, Settings rendered in dark and light mode
  with the API intentionally offline; expected API requests returned 502, but
  no UI/runtime exception was introduced.
- Full workspace health check is the release gate for the S96 commit.
