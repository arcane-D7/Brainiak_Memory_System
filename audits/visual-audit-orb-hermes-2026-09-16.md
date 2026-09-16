# Auditoria Visual Comparativa — Orb & Shell Hermes (2026-09-16)

**Escopo:** Comparação visual do orb interativo (v2 com movimento independente) e do shell do dashboard contra as libs de referência enviadas pelo usuário (HorizonX Working Orb + estética Hermes Agent UI).

**Evidências:** screenshots em `audits/orbit-screenshots/`.

---

## 1. Orb — comparativo com a lib HorizonX Working Orb

### Gap identificado originalmente (crítica do usuário)

> "Nossos orbs são apenas anéis e estão mal feitos — não há movimento independente entre os nodes."

**Diagnóstico (pré-fix):**
- Layout estático: todos os nodes em anéis fixos, sem órbita individual.
- Curva de raio monocromática (band), sem parallax de profundidade real.
- Zero bob/fluidez orgânica — parecia um wireframe, não um "working orb".

### O que foi implementado (orb v2, commit `1b8e7d7`)

| Aspecto | Antes | Depois |
|---|---|---|
| Movimento | Nodes estáticos em anéis | Cada node em **órbita própria** (raio, inclinação, phase, velocidade individuais, derivadas do hash do ID) |
| Órbitas | Anéis contínuos | Orbita física 3D com tilt de câmera `0.32`, `projectOrb` com `phase + t*speed` |
| Bob vertical | Nenhum | `bobAmp`/`bobFreq` individuais por node |
| Rotações | Fração de volta | Sistema inteiro roda continuamente (tempo real) |
| Rings | — | Satélites orbitando os rings principais (3 por ring, trailing dot) |
| Core | Sem | Glow radial + ghost sphere outline |
| Partículas | Estático | Depth sort com alpha 0.18–1.0 por profundidade |
| Testes | 20 | **29 testes** (inclui "nodes MOVE over time", "distinct angular speed", "independent motion determinism") |

### Prova de movimento (pixel diff)

`probe-t1.png` vs `probe-t2.png` — dois screenshots do canvas com 2s de intervalo, mesmo viewport (1151×472).

| Print | MD5 do stream de pixels | Tamanho |
|---|---|---|
| t1 | `76ae8ee99c6cb1475a564ed81b5b8f94` | 293.164 bytes |
| t2 | `2612527ba12305b26ca1b6c86e60e6eb` | 291.774 bytes |

**Resultado:** streams DIFERENTES → **movimento confirmado** (não é um frame estático).

### Gaps residuais vs HorizonX (próximos passos)

1. **Parallax com interação**: na lib referência, o orb responde ao mouse (drag para girar / parallax). Hoje a rotação é contínua e o clique abre o modal de contexto. Drag-to-rotate seria o upgrade mais visível.
2. **Pulse nos nodes ativos**: a lib faz o node ativo pulsar com "breathing". Hoje só o tamanho muda no hover.
3. **LOD espacial**: manter apenas ~1.500 nodes no canvas (acima disso vira ruído). Hoje `buildOrbLayout` aplica stride já, mas vale calibrar para telas grandes.
4. **Blur por profundidade (DOF)**: nodes distantes com leve desfoque — disponível como enhancement futuro.

---

## 2. Shell do Dashboard — comparativo com estética Hermes

### Gap identificado originalmente (crítica do usuário)

> "Eu mandei refazer completamente a UI inspirando na UI do Hermes, entretanto a nossa UI está exatamente igual."

O shell era: sidebar 212px com listagem plana, topo = strip inline com search/theme/ws, **sem** status bar, **sem** command palette, **sem** skeletons, **sem** breadcrumbs, active state só mudava a cor do texto.

### O que foi implementado (commit `82630da`)

| Elemento Hermes | Antes | Depois |
|---|---|---|
| **Left rail premium** | Lista plana 212px | Rail de 224px com `--rail` (mais escura que o conteúdo), separador, seções com hairline, item ativo com **barra accent à esquerda + glow + tint**, ícones com hover scale |
| **Top status bar** | Strip inline (search + theme + `ws:`) | `TopBar` dedicado: glassmorphism (blur 12px), **indicadores ao vivo clicáveis**: `gateway online/offline`, `workspace`, `auth configured` — cada um navega à página relevante |
| **Command palette** | Não existia | **Ctrl+K global**: busca fuzzy, recents, grupo+página+path, executa navegação/ações, Esc fecha, navegação por ↑/↓ |
| **Palette trigger** | — | Botão "Commands" no rail com hint `Ctrl K` |
| **Skeletons** | "Loading…" texto | PageFallback com skeleton shimmer (header + cards com pulse desfasado) |
| **Cards** | Borders simples | Cards com `backdrop-filter` + hover de border, transition |
| **Tokens de tema** | `--bg 11%`, surface 15% | Dark mais profundo (`--bg 10%`), novo `--rail`, nav-item active accent (era gold), glow no ícone ativo |
| **Ícones** | Faltava Orbit | Ícone Orbit adicionado (orb com elipse + pontos) |
| **Reduced motion** | Parcial | `prefers-reduced-motion` desativa skelPulse, paletteDrop, nav transitions |

### Screenshots de evidência (nova UI)

| Arquivo | Conteúdo |
|---|---|
| `hermes-shell-02.png` | Shell novo no grid de projetos do orb (sidebar + topbar + grid) |
| `hermes-shell-03-grid.png` | Grid de projetos com 8 orbs (corpo) |
| `hermes-shell-palette.png` | Command palette aberta (Ctrl+K), listagem com fuzzy |

### Gaps residuais (próximos passos)

1. **Breadcrumbs por página** — hoje o PageHead tem prefixo/h1 mas não há trilha.
2. **Skeletons por tipo de painel** (S89-001) — hoje o fallback é genérico; skeletons específicos por página vêm no polishing.
3. **i18n pt-BR/en** (S89-001) — a infra `i18next` já existe; falta aplicar nos labels do shell.
4. **Micro-ânimos de transição de página** — rotas com fadeSlideUp por página.
5. **Responsividade do rail** — `useBreakpoint` existe mas o shell não colapsa; em mobile o rail deveria virar icon-only/hamburger.

---

## 3. Checklist de aceitação (S88-002/003 + S89-001 fragmentos)

- [x] Shell com left rail, topbar de status, palette Ctrl+K (S88-002)
- [x] Dark-first refinado com token `--rail` e accent glow (S88-002)
- [x] Skeletons no fallback de página (S89-001 parcial)
- [x] Micro-interações (icon hover scale, nav active glow, card hover) (S89-001 parcial)
- [x] Active state acessível (contraste, foco) (S89-001 parcial)
- [ ] Breadcrumbs (pendente)
- [ ] Skeletons por tipo de painel (pendente)
- [ ] i18n pt-BR/en (pendente)
- [ ] Responsividade rail mobile (pendente)

## 4. Conclusão

O orb deixou de ser "apenas anéis" (movimento independente provado por pixel diff + testes), e o shell evoluiu de layout plano para a estrutura Hermes (rail premium + status bar ao vivo + command palette + skeletons). Os gaps residuais são refinamentos de polimento (S89-001 completo) e interatividade drag (parallax) — recomendados como próximo sprint.

**Commits:**
- `1b8e7d7` — feat(orbit): independent orbital motion + visual upgrade (O91-006)
- `82630da` — feat(ui): Hermes-inspired shell redesign — rail, topbar, command palette (S88-002/003, S89-001)
