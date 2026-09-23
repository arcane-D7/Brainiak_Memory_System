# Tailwind Migration Guide (S94-001)

Authoritative conversion reference for the shadcn/Tailwind migration (S92–S95).
Every UI file must comply with the app-wide guard below.

## App-wide rule (enforced)

`style={{` is **forbidden** in:

- `src/pages/**`
- `src/organisms/**`
- `src/components/**` (including `components/ui/**` — shadcn files already comply)
- `src/chat/**`
- `src/atoms/**`, `src/molecules/**`

**Allowlist (imperative rendering only):**

- `src/orbit/OrbitCanvas.tsx` — canvas 2D draw loop
- `src/pages/Graph3DPage.tsx` — three.js canvas body
- Color-map tables where the value is *semantic data*, not layout (e.g. the tone
  map in `src/atoms/Bdg.tsx`): allowed **only** for `background`/`color` driven by
  a lookup key, never for layout.

Run the guard locally:

```bash
npx biome check src   # wired via the health check
```

## Token → utility map

| Legacy token | Tailwind utility | Notes |
|---|---|---|
| `--bg` | `bg-background` | app background |
| `--surface` | `bg-card` | cards/panels |
| `--surface-hi` | `bg-muted` / `bg-secondary` | raised chrome |
| `--rail` | `bg-sidebar` | nav rail |
| `--border` | `border-border` | 1px borders |
| `--accent` | `bg-primary` / `text-primary` | brand green |
| `--gold` | `text-gold` / `bg-gold` | brand gold (badge `gold` variant) |
| `--danger` | `bg-destructive` / `text-destructive` | destructive |
| `--t1` | `text-foreground` | primary text |
| `--t2` | `text-muted-foreground` | secondary text |
| `--t3` | `text-[var(--t3)]` | tertiary text (no shadcn pair — use the token) |
| `--cyan` `--violet` `--amber` | `text-cyan` / `text-violet` / `text-amber` | semantic accents |

When a token has no Tailwind pair (rare), use the arbitrary form
`text-[var(--t3)]` — never inline `style`.

## Spacing / layout

| Legacy inline | Tailwind |
|---|---|
| `padding: "8px 12px"` | `px-3 py-2` |
| `display: "flex", gap: 8` | `flex gap-2` |
| `marginBottom: 16` | `mb-4` |
| `borderRadius: 8` | `rounded-lg` |
| `fontSize: "0.85rem"` | `text-sm` |
| `fontWeight: 600` | `font-semibold` |

Prefer the Tailwind scale (2/3/4/6/8/12) over arbitrary px. Arbitrary values are
acceptable only when matching an existing pixel-exact design (use `text-[0.78rem]`
style, as the shadcn components already do).

## Responsive

Mobile-first: base = 360px, `sm:` 640, `md:` 768, `lg:` 1024, `xl:` 1280.
The rail collapses at `md` (use `ui/sheet`); the inspector drawer uses `ui/sheet`
below `lg`.

## Do / Don't

**Do**

- Compose shadcn primitives (`ui/button`, `ui/card`, …) and pass `className`.
- Use `cn(...)` for conditional classes.
- Keep semantic tokens (`bg-card`) over raw colors.

**Don't**

- Don't add `style={{}}` for layout, spacing, or color that a utility covers.
- Don't fork shadcn primitives into `atoms/` copies — extend via `className`/variants.
- Don't hardcode hex/oklch in components; add a token instead.

## Plugin view styling contract (S94-010)

Plugin views consume the host design system — they do **not** bundle their own UI kit:

- The host exports its Tailwind theme (`@theme inline` variables in
  `src/styles/shadcn-theme.css`) and a shareable preset for plugin builds.
- Declarative panels (`stat | table | list | text | chart | form`) render through
  host primitives (`DeclarativeViewRenderer`), so plugin pages look native.
- A plugin may override theme tokens **scoped to its own view root** via
  `ui.views[].theme.tokens` (consent-gated). Overrides never leak to other
  surfaces.
- Webviews are sandboxed and get no host tokens by default; they may request the
  token bridge explicitly (consent).
