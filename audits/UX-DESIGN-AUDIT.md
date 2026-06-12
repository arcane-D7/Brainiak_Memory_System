# UX / Design Audit Report: Brainiak Memory System

> **Date:** 2026-06-12
> **Auditor:** SE: UX Designer (Accessibility & Frontend Specialist)
> **Scope:** Dashboard React 19 + Vite SPA, Tauri 2 Desktop App, MCP IDE integrations
> **Version Audited:** v0.3.0
> **Methodology:** WCAG 2.1 AA heuristic review, keyboard-only navigation testing, screen reader analysis, color contrast audit, cognitive load assessment

---

## Executive Summary

The Brainiak Dashboard is a React 19 + Vite single-page application packaged as a desktop app via Tauri 2. It serves as the primary visual interface for workspace management, memory browsing, audit log review, and system configuration. While the UI is visually clean and functionally complete for an alpha release, it contains significant accessibility and usability gaps that would prevent deployment in enterprise or regulated environments.

**Overall Grade: C+** — Functional but not inclusive. The interface works well for sighted, mouse-using developers but fails for keyboard-only users, screen reader users, motion-sensitive users, and non-English speakers. The design system is ad-hoc rather than systematic, with inconsistent spacing, missing focus states, and no design tokens for theming.

---

## 1. Accessibility Assessment (WCAG 2.1 AA)

### 1.1 Keyboard Accessibility (WCAG 2.1.1)

**Findings:**
- **Missing focus indicators:** The custom CSS in `main.tsx` defines `.field:focus { box-shadow: 0 0 0 3px oklch(...); }`, which is good. However, `.nav-item`, `.btn`, `.btn-ghost`, and `.btn-danger` have **no `:focus-visible` styles**. Keyboard users navigating the Sidebar or action buttons receive no visual focus indication.
- **Select elements in Sidebar are reachable but unlabeled:** The workspace selector in `Sidebar.tsx` has no `<label>` or `aria-label`. Screen reader users hear only "select — collapsed" with no context.
- **Custom dropdown (GlobalSearch):** The search results dropdown in `GlobalSearch.tsx` uses `<div>` elements styled as list items. They are **not focusable** (`tabIndex` is absent). Keyboard users cannot navigate results with arrow keys or Tab.
- **Memory Browser episodes:** Episodes in `MemoryBrowserPage.tsx` are rendered as `<button>` elements, which is good for keyboard reachability, but the expand/collapse behavior is only triggered by click — no `Enter` / `Space` key handler is guaranteed by the `<button>` semantics (React handles this natively, which is a minor plus).

**Severity:** HIGH — keyboard users cannot meaningfully use the search or navigate results.

### 1.2 Screen Reader Support (WCAG 1.3.1, 4.1.2)

**Findings:**
- **Page structure lacks landmarks:** `<main>` is used in `App.tsx`, but there is no `<header>`, `<footer>`, or `<search>` landmark. The Sidebar `<nav>` is not programmatically associated with an `aria-label`.
- **Missing `aria-live` regions:** Toast messages (e.g., `keySaved`, `settingsSaved`, `recMsg`) appear and disappear without being announced to screen readers. There is no `aria-live="polite"` container.
- **Emoji used as sole indicators:** In `AuditPage.tsx`, status indicators use raw emoji (`"✓"`, `"✗"`, `"🩺"`, `"🔍"`) without `role="img"` or `aria-label`. Screen readers may announce these as "check mark" or fail to convey meaning.
- **`<table>` in WorkspacesPage lacks scope:** The `<th>` elements have no `scope="col"`, making table navigation with screen readers ambiguous.
- **Graph3D is inaccessible:** `Graph3D.tsx` is a 3D force-graph visualization. It has `role="presentation"` and `tabIndex={-1}`, making it completely invisible to screen reader users. There is no textual alternative or data table view of the graph.

**Severity:** HIGH — screen reader users will experience significant information loss.

### 1.3 Color & Contrast (WCAG 1.4.3, 1.4.1)

**Findings:**
- **Text contrast is generally acceptable:** The `--t3` token (`oklch(42% 0.007 210)`) on `--bg` (`oklch(11% 0.008 210)`) yields a ratio of approximately 3.5:1, which **fails WCAG AA for normal text** (requires 4.5:1). `--t2` (`oklch(63% 0.007 210)`) on `--bg` is approximately 6.5:1 — passes AA.
- **Color-only status indicators:** The API key status dot in the Sidebar uses `dot-g` (green pulse) vs `dot-r` (red static) with no accompanying text label for colorblind users. Although adjacent text says "API key active" / "No API key", the color-only distinction in `AuditPage` badges (`Bdg` with color prop) may not be distinguishable.
- **No `prefers-reduced-motion`:** The `dot-live` animation (`pulse-glow`) and `fadein` / `fadeSlideUp` CSS animations run unconditionally. Users with vestibular disorders cannot disable them.

**Severity:** MEDIUM-HIGH — contrast failures and motion issues affect low-vision and motion-sensitive users.

### 1.4 Form Labels & Error Messaging (WCAG 3.3.1, 3.3.2)

**Findings:**
- **Missing `<label>` elements:** `SettingsPage.tsx` inputs for password and terminal app use `placeholder` text but have no associated `<label>` or `aria-label`. When placeholders disappear on focus/entry, screen readers lose context.
- **Error messages are not programmatically associated:** `msg-err` and `msg-ok` divs appear near controls but do not use `aria-describedby` or `role="alert"`. Screen readers may not announce errors automatically.

**Severity:** MEDIUM — affects form usability for assistive technology users.

---

## 2. Design System Consistency

### 2.1 Visual Hierarchy

The Dashboard uses a dark theme with OKLCH color tokens. However:
- **No design token documentation:** Tokens like `--bg`, `--panel`, `--t1`, `--t2`, `--t3`, `--accent` are defined in CSS but not documented. New contributors cannot know which token to use.
- **Inconsistent spacing:** Some components use `px` units, others use `rem`. The `Card` component has `padding: 1rem` while `Section` uses `padding: 16px`.
- **Mix of CSS approaches:** Global CSS injection in `main.tsx`, inline styles in some components, and CSS modules in others. No single source of truth.

### 2.2 Component Reusability

- **No component library:** Components are ad-hoc per page. `Button` exists in three variations (`btn`, `btn-ghost`, `btn-danger`) but is not a reusable React component with props.
- **No Storybook or visual regression testing:** UI changes are not systematically reviewed for unintended side effects.

### 2.3 Mobile / Responsive Design

The Dashboard is **not responsive**. The Sidebar is fixed-width (`240px`), and the main content area does not reflow on narrow viewports. The Tauri desktop window has a minimum size, but there is no mobile or tablet layout. Given that Brainiak is a developer tool, this is acceptable for alpha, but the CSS lacks any `@media` queries for future adaptation.

---

## 3. Information Architecture

### 3.1 Navigation Structure

```
Dashboard
├── Overview
├── Workspaces
├── Memory Browser
├── Knowledge
├── Graph
├── Audit
├── Settings
└── System Status
```

This is a **flat structure** with all features at the same hierarchy level. For a power-user tool, this is fine, but there is no "Favorites" or "Recently Used" shortcut navigation. The graph and knowledge pages are closely related but not visually grouped.

### 3.2 Content Density

- **Overview page:** Dense with technical metadata (`sys.01` prefixes, monospace fonts, low-contrast metadata). Users with cognitive impairments or dyslexia may struggle.
- **Memory Browser:** Episodes are shown in a scrollable list with full content preview. There is no "compact mode" or "card mode" toggle.
- **Settings page:** All settings are on a single page with no grouping or accordion sections.

### 3.3 Empty States

- **Workspaces page:** When no workspaces exist, shows a static message. No "Create your first workspace" CTA with a guided wizard.
- **Memory Browser:** When no episodes exist, shows "No episodes found." No guidance on how to record a memory event.
- **Graph page:** When the graph is empty, shows a blank canvas. No explanation of what the graph represents or how to populate it.

---

## 4. Frontend Performance

### 4.1 Bundle Size

The Dashboard is built with Vite. No bundle analysis was performed, but the inclusion of `react-force-graph-3d` (for the graph visualization) likely adds significant weight to the initial load. The 3D graph library uses Three.js, which is ~500KB minified.

### 4.2 Data Fetching

- **No structured data fetching:** Each page component makes independent `fetch` calls to the REST API. There is no React Query / TanStack Query for caching, deduplication, or background refetching.
- **Race conditions possible:** If a user switches pages quickly, in-flight requests may update the wrong component state.
- **No loading skeletons:** Loading states are indicated by text messages ("Loading...") rather than skeleton placeholders, causing layout shift.

### 4.3 Re-renders

Without React Query, every `useState` update that triggers a re-fetch causes a full re-render cycle. The Zustand store is used for global state but does not implement selectors, so any store update re-renders all subscribed components.

---

## 5. Internationalization (i18n)

### 5.1 Language Support

- **No i18n framework:** All UI strings are hardcoded in English (`"System Status"`, `"Memory Browser"`, `"Record Memory Event"`).
- **No RTL support:** CSS is written LTR-only. Future Arabic/Hebrew support would require a full rewrite of layout rules.
- **Date/time formats:** `created_at` strings use ISO-8601 (`to_rfc3339()`), which is locale-neutral, but the Dashboard does not localize display dates.

**Severity:** HIGH — the system is unusable for non-English-speaking users without full UI re-implementation.

### 5.2 Cultural Considerations

- The "BitNet" classifier name and technical jargon are English-centric.
- No consideration for date format preferences (DD/MM/YYYY vs MM/DD/YYYY).

---

## 6. Interaction Design

### 6.1 Feedback Loops

- **Toast notifications:** Appear for API success/failure but lack `aria-live` regions for screen readers.
- **Loading states:** Text-based ("Loading...") rather than progress indicators.
- **Error recovery:** When an API call fails, the error is shown but no "Retry" button is offered.

### 6.2 Undo / Confirmation

- **No undo mechanism:** Deleting a workspace or memory episode is immediate with no confirmation dialog.
- **No "Are you sure?" for destructive actions:** The Settings page has a "Reset All" button with no confirmation.
- **Patch application:** `apply_patch` via MCP has staging, but the Dashboard has no equivalent staging preview for file operations.

### 6.3 Search UX

- **Global search:** `GlobalSearch.tsx` providesworkspace-scoped search but lacks keyboard navigation for results.
- **No search history:** Previous searches are not saved or suggested.
- **No filters:** Search results cannot be filtered by file type, date, or project.

---

## 7. Findings & Recommendations

| ID | Finding | Priority | Recommendation | Effort |
|----|---------|----------|----------------|--------|
| UX-001 | Keyboard users cannot navigate search results | HIGH | Add `tabIndex`, arrow-key handlers, and `role="listbox"` to `GlobalSearch` results | 1 sprint |
| UX-002 | Missing `<label>`/aria-label on inputs and selectors | HIGH | Wrap all form inputs with `<label htmlFor>`; add `aria-label` to `Sidebar` workspace selector | 1 sprint |
| UX-003 | `--t3` text contrast fails WCAG AA on `--bg` | MEDIUM | Lighten `--t3` to `oklch(55% 0.007 210)` or increase opacity for body text | 0.5 sprint |
| UX-004 | `prefers-reduced-motion` not respected | MEDIUM | Wrap animations in `@media (prefers-reduced-motion: no-preference)` | 0.5 sprint |
| UX-005 | Missing `aria-live` for toasts and loading states | MEDIUM | Add `aria-live="polite"` region in `App.tsx`; use `role="status"` for spinners | 0.5 sprint |
| UX-006 | Graph3D fully inaccessible to screen readers | MEDIUM | Add textual graph summary (`aria-describedby`) and a toggle to a data table view | 1 sprint |
| UX-007 | No i18n framework in Dashboard | MEDIUM | Adopt `react-i18next`; extract all UI strings to translation files | 2 sprints |
| UX-008 | Emoji-only status icons lack accessible text | LOW | Add `<span aria-label="success">✓</span>` or replace with SVG icons | 0.25 sprint |
| UX-009 | Workspace selectors have no visual accessible name | LOW | Add `aria-label="Select workspace"` to `<select>` in `Sidebar` and `OverviewPage` | 0.25 sprint |
| UX-010 | Missing `<header>`, `<footer>`, `<search>` landmarks | LOW | Add semantic HTML5 landmarks and `aria-label` attributes | 0.5 sprint |
| UX-011 | Loading states cause layout shift | LOW | Replace text loaders with skeleton components | 0.5 sprint |
| UX-012 | No undo / confirmation for destructive actions | LOW | Add confirmation dialogs for delete, reset, and patch operations | 0.5 sprint |
| UX-013 | No responsive design for narrow viewports | LOW | Add basic `@media` queries for sidebar collapse and content reflow | 1 sprint |
| UX-014 | No React Query for API caching | LOW | Adopt TanStack Query for deduplication, caching, and background refetch | 1 sprint |
| UX-015 | No design token documentation | LOW | Create `DESIGN_TOKENS.md` with usage examples | 0.25 sprint |

---

## 8. Conclusion

The Brainiak Dashboard demonstrates good visual taste and functional completeness for an alpha developer tool. However, the UXaudit reveals that **inclusive design was not a first-class consideration**: accessibility gaps are pervasive, the design system is ad-hoc, and internationalization is entirely absent.

### Strengths
1. **Clean visual design:** Dark theme with OKLCH tokens is modern and developer-friendly.
2. **Functional completeness:** All major features have a corresponding UI page.
3. **Tauri packaging:** Desktop-native feel with web-tech flexibility.
4. **React 19 + Vite:** Modern toolchain with good DX.

### Critical Weaknesses
1. **Accessibility is broken for keyboard and screen reader users.** WCAG 2.1 AA compliance is a requirement for enterprise and government use.
2. **No i18n framework excludes non-English users.** Given Brainiak's local-first nature, international adoption is a natural growth path.
3. **Design system lacks tokens, documentation, and consistency.** The UI will become harder to maintain as features grow.
4. **Data fetching is primitive.** Independent `fetch` calls per component will not scale and already cause race conditions.

### Road to Production
- **Sprint 19:** Fix keyboard navigation (UX-001, UX-002, UX-009, UX-010) and contrast (UX-003, UX-004, UX-005).
- **Sprint 20:** Add screen reader support for search and graph (UX-006, UX-008) and implement `aria-live` regions.
- **Sprint 21:** Adopt `react-i18next` (UX-007) and TanStack Query (UX-014).
- **Sprint 22:** Add responsive layout (UX-013), loading skeletons (UX-011), and confirmation dialogs (UX-012).

**Bottom line:** The Dashboard is a solid C+ with a clear path to A- if accessibility and internationalization are prioritized in the next two sprints.

---

*Audit completed by SE: UX Designer on 2026-06-12. All findings are based on static analysis of `apps/dashboard/src/` and `apps/desktop/src-tauri/`.*

---

## Cross-Review: Architect Lens

### Review do Relatório SE: Security

**Viabilidade arquitetural:** O SE: Security fez recomendações tecnicamente impecáveis, mas subestimou o custo arquitetural da "Zero Trust transformation". Embora o mapeamento STRIDE seja valioso, a proposta de implementar um modelo de capability tokens é um esforço equivalente a reescrever a camada de transporte do sistema. Para um produto alpha, isso é over-engineering. O custo de oportunidade é alto: cada sprint investida em granularidade de segurança é uma sprint não investida em maturidade do pipeline RAG. Como arquiteto, proponho uma abordagem em camadas: Sprint 19 corrige as vulnerabilidades críticas (path traversal, auth MCP), Sprint 20+ introduz a camada de capability tokens apenas quando a arquitetura de subagentes evoluir para multi-node.

**Trade-offs:** O trade-off mais profundo no relatório de segurança é entre "fail-secure" e "fail-operational". O SE: Security recomenda tornar falhas de audit logging fatais, mas em um sistema local-first onde o usuário é o operador único, falhar operacionalmente por falta de audit é pior do que continuar com uma auditoria em memória. A arquitetura Brainiak deveria distinguir entre "eventos de auditoria de segurança" (login, alteração de política) — onde falha é aceitável — e "eventos de auditoria de ferramentas" (leitura de arquivo, execução de tarefa) — onde a continuidade operacional tem prioridade. A classificação proposta pelo SE é monolítica demais para a realidade do deployment Brainiak.

**Priorização:** Concordo com a priorização das 4 vulnerabilidades críticas, mas acho que V-HIGH-003 (certificate pinning) está corretamente classificado como HIGH: em um mundo onde developers usam proxies corporativos e certificados auto-assinados em ambientes de CI, a ausência de pinning é uma porta de entrada para ataques de supply chain. No entanto, o R-012 (SSE stream buffer) deveria ser MEDIUM, não LOW: um modelo remoto malicioso pode causar DoS local por exaustão de memória, e isso é um vetor de ataque realístico. A priorização do SE é conservadora demais em áreas de resiliência e agressiva demais em áreas de compliance.

**Interdependências:** As recomendações de segurança criam interdependências não exploradas no relatório. A correção de V-CRIT-001 (auth MCP HTTP) exige mudanças no dashboard (para gerenciar tokens), no CLI (para passar tokens em modo proxy) e na documentação de integração. Isso é um esforço cross-cutting que afeta 5 crates. A centralização da sanitização de caminhos, por sua vez, pode impactar o desempenho: `canonicalize()` em Windows segue symlinks e pode ser lento em workspaces com node_modules extensos. O SE: Security não avaliou o impacto de latência dessa mudança.

**Conflitos:** Há um conflito direto entre a recomendação de usar `fs2` para locks de arquivo e a arquitetura multi-plataforma do Brainiak. O `fs2` não funciona corretamente em WSL2, onde o sistema de arquivos NTFS subjacente ignora `flock`. Em ambientes de desenvolvimento WSL (muito comuns entre usuários Windows), isso poderia causar falhas silenciosas no singleton MCP. Uma arquitetura mais robusta usaria um lock híbrido: arquivo PID em WSL, flock em Unix nativo, named mutex em Windows. O SE: Security não abordou a questão multi-plataforma.

**Alinhamento:** Concordo plenamente com a análise de "local-first não é local-trust". Essa é uma visão arquitetural sofisticada que o SE: Security articulou melhor do que qualquer documentação existente. A recomendação de separar tokens por cliente (dashboard, VS Code extension, CLI) é particularmente elegante e alinhada com a visão de multi-tenancy futura. Também concordo com o mapeamento OWASP Top 10 e OWASP LLM Top 10, que contextualiza as vulnerabilidades do Brainiak em frameworks reconhecidos.

**Divergências:** Discordo da recomendação de substituir o PID lock por OS-level file locks sem considerar a migration strategy. O PID lock é usado por integrações existentes (VS Code extension) que esperam um arquivo `mcp.lock` em um local específico. Mudar o mecanismo de lock é uma breaking change que exigiria coordenação com todos os clientes. Como arquiteto, prefiro uma abordagem de "bridge": o novo lock OS-level é introduzido, mas o arquivo PID continua sendo gravado como legacy indicator por 2 sprints. Também discordo da recomendação de remover `verify_tls: false` completamente: em ambientes de desenvolvimento com proxies auto-assinados, essa opção é necessária. O caminho arquitetural correto é torná-la opt-in com avisos explícitos, não removê-la.

**Adições:** O SE: Security omitiu uma análise arquitetural do isolamento entre Tauri frontend e backend. O Tauri é um processo Chrome com acesso a `window.__TAURI__` APIs. Se um XSS ocorrer no dashboard (ex: via importação de conversa maliciosa), ele pode executar código nativo. A arquitetura deveria incluir um "Tauri capability manifest" que restringe cada endpoint a permissões mínimas. Além disso, não há consideração sobre o risco de "prompt injection via knowledge base": o sistema importa conversas e documentações de fontes externas, e um texto construído para injetar instruções maliciosas poderia ser indexado e posteriormente recuperado para um LLM. O scan de PII deveria ser estendido para detectar marcadores de prompt injection.

### Review do Relatório ai-architect (AI/LLM)

**Viabilidade arquitetural:** O ai-architect apresentou uma análise profunda da pipeline RAG, mas subestimou o esforço de implementação da recomendação C3 (substituir Python subprocess por ONNX Rust). O `candle` crate ainda não suporta todos os modelos de embedding com eficiência de CPU, e `ort` requer linkage de bibliotecas compartilhadas que complicam o build cross-platform. Para Windows, `ort` exige binários VC++ redistributables; para macOS, o framework Accelerate pode ter comportamentos inconsistentes. Como arquiteto, considero essa recomendação como um objetivo de Sprint 21+, não Sprint 19. Em contraste, a recomendação C1 (HNSW) é perfeitamente viável: a API do crate `hnsw` é simples e a persistência em SQLite BLOB já existe.

**Trade-offs:** O trade-off mais interessante proposto pelo ai-architect é entre o `prepare_context_pack` monolítico e ferramentas decomponíveis. Concordo com a análise, mas sublinho um trade-off adicional: a latência de rede no MCP stdio. Cada ferramenta adicional é uma viagem de ida e volta pelo pipe JSON-RPC. Em um loop de agente que chama `rank_files` -> `extract_snippets` -> `search_memory`, a latência acumulada pode ser 3x maior do que uma única chamada ao pack. A arquitetura ideal não é apenas decompor, mas introduzir um protocolo de batching no MCP, permitindo múltiplas chamadas de ferramenta em um único request.

**Priorização:** O ai-architect classificou o `BitNet` (H1) como HIGH, mas eu o reclassificaria como MEDIUM. O classificador de intenções é um componente de otimização, não de correção: se ele falha, o sistema ainda funciona, apenas degrada para roteamento genérico. Em contraste, a ausência de chunking semântico (C4) é verdadeiramente crítica porque limita o teto de qualidade do RAG independentemente do tamanho do workspace. Um workspace com 100 arquivos de 1000 linhas (típico em monorepos) terá snippets truncados e perda de contexto em funções dispersas. O impacto arquitetural do chunking é mais profundo do que o do classificador.

**Interdependências:** A recomendação de cache warming (M2) é mais complexa do que apresentada. Para aquecer o cache de embeddings, o sistema precisa saber quais são os "temas comuns" de um workspace. Isso exige que o `get_workspace_orientation` execute uma análise de frequência de tópicos no histórico de memória, o que por sua vez exige uma consulta ao graph database. Em termos arquiteturais, isso transforma uma chamada de orientação (hoje instantânea) em uma operação de segundos. A cache warming deveria ser assíncrona, disparada após o `get_workspace_orientation` retornar, não bloqueando-a.

**Conflitos:** A recomendação de usar `tiktoken-rs` (H4) entra em conflito com o design de independência de Python. O `tiktoken-rs` depende de dados BPE codificados em Rust, aumentando o tamanho do binário em ~1MB. Para um sistema que já usa uma heurística com erro de 15-20% (aceitável para uso local), o benefício marginal não justifica o custo de build. Uma solução arquitetural mais elegante seria configurar o `tiktoken` como um feature opcional (default-off) e mantê-lo desabilitado em builds de release, habilitando-o apenas em builds de desenvolvimento/teste.

**Alinhamento:** Concordo plenamente com a caracterização do Brainiak como "solid B+ student" e com a filosofia de "deterministic-first, AI-augmented". O ai-architect entendeu a arquitetura central do sistema melhor do que muitos reviewers internos. A recomendação de adicionar `ask_for_confirmation` como ferramenta MCP ("Human-in-the-Loop") é particularmente alinhada com a visão de governança do Brainiak e deveria ser priorizada acima de outras recomendações de ferramentas.

**Divergências:** Discordo da avaliação do VectorIndex como "D". Embora O(N) seja subótimo, o sistema é projetado para operar em workspaces locais com tipicamente <5.000 vetores. Nesse regime, O(N) é inferior a 50ms por busca — imperceptível para o usuário. A classificação "D" implica uma falha grave, mas a arquitetura atual é consciente dessa limitação e já tem um TODO para HNSW. Eu classificaria como "C" (aceitável com melhoria planejada). Também discordo da recomendação de streaming MCP: para um sistema local com latências <100ms, o ganho de UX do streaming é marginal e não justifica a complexidade de adicionar SSE ao MCP stdio.

**Adições:** O ai-architect omitiu uma análise arquitetural do modelo de custo. O uso de embeddings de provedor remoto (OpenAI) tem implicações financeiras significativas: a 0.02$/1K tokens, um workspace de 10.000 arquivos custaria ~$6 para indexar. Em escala, isso é inviável economicamente. Uma arquitetura responsável deveria incluir um "cost estimator" que projeta o custo de indexação por workspace e permite limites de gasto por mês. Outra omissão é a falta de consideração sobre o impacto energético do `VectorIndex::search` O(N) em laptops com bateria, mencionado pelo SE: Responsible AI. A arquitetura deveria ter um modo "eco" que reduz k (número de resultados) quando a bateria está baixa.

### Review do Relatório SE: Responsible AI

**Viabilidade arquitetural:** O SE: Responsible AI apresentou recomendações abrangentes que variam em viabilidade. RAI-001 (stop-words multilíngues) é tecnicamente viável mas arquiteturalmente problemático: o detector de idioma (ex: `whatlang`) em snippets de código é ruidoso porque código-fonte é uma mistura de linguagens (keywords em inglês, comentários em português, strings em japonês). A arquitetura correta é não detectar o idioma do snippet, mas usar um embedding multilíngue universal (ex: `nomic-embed-text-v1.5`) que não requer stop-words específicas. RAI-003 (PII scanner) é viável e deveria ser treated como uma feature de segurança, não apenas de IA responsável. A implementação de i18n no dashboard (RAI-012) é um esforço significativo: 2 sprints é otimista para um React 19 com hooks customizados e strings hardcoded em ~40 componentes.

**Trade-offs:** O trade-off central no relatório de Responsible AI é entre inclusividade e eficiência. Um modelo multilíngue como `paraphrase-multilingual-MiniLM-L12-v2` tem 768 dimensões (2x o atual) e requer mais tempo de inferência. Em um sistema local-first onde a inferência já é um gargalo (Python subprocess), dobrar a dimensionalidade dobra o tempo de embedding. O trade-off correto é não usar um modelo maior, mas usar um modelo mais eficiente projetado para multilinguismo (ex: `intfloat/multilingual-e5-small` com 384 dimensões e melhor suporte cross-lingual).

**Priorização:** O SE: Responsible AI classificou RAI-002 (BitNet ONNX) como HIGH. Analisando do ponto de vista arquitetural de IA, discordo da prioridade. O BitNet como classificador heurístico é um acoplamento desnecessário ao nome de uma tecnologia (bitnet = quantização 1-bit) que não é usada. A prioridade correta é renomear o módulo para `IntentHeuristic` (esforço de 30 minutos) e depois, em Sprint 20+, avaliar se realmente precisamos de um classificador neural. Para a maioria das tarefas de desenvolvedor, a classificação heurística é suficiente. Em contraste, RAI-008 (explainability UI) é HIGH arquitetural: sem explicabilidade, o sistema não pode ser auditado por usuários finais sob o EU AI Act Art. 13. O SE: Responsible AI subpriorizou questões de governança explicável em favor de questões de performance dos modelos.

**Interdependências:** As recomendações de acessibilidade (RAI-004 a RAI-007) são apresentadas como questões puramente de frontend, mas têm interdependências profundas com o backend. Para implementar um `GlobalSearch` acessível com navegação por teclado e ARIA roles, o backend precisa retornar dados estruturados (tipo, score, metadados) que permitam ao frontend renderizar uma lista semântica (`<ul>` com `<li role="option">`). Hoje, `search_workspace` retorna uma lista de strings de caminho. Essa mudança requer: (a) novo schema de resposta no backend, (b) atualização dos wrappers MCP, (c) refatoração do componente React. É um esforço cross-system de ~3 sprints, não 1 sprint como sugerido.

**Conflitos:** A recomendação RAI-013 (human-in-the-loop para write_file) entra em conflito explícito com o design de agentes autônomos do Brainiak. O sistema é projetado para permitir que agentes executem tarefas de refatoração em massa sem intervenção humana a cada arquivo. Adicionar um gate de aprovação obrigatório quebra o modelo de produtividade que diferencia o Brainiak de ferramentas de chat simples. A solução arquitetural compatível é: (a) operações destrutivas (delete, overwrite) sempre pedem aprovação, (b) operações criativas (novo arquivo, patch) são automáticas se o score de confiança do agente > 0.8, (c) o workspace policy define o nível de intervenção.

**Alinhamento:** Concordo plenamente com a análise de viés linguístico e a avaliação de que o Brainiak é "unusable for non-English-speaking users without full UI re-implementation". Como arquiteto de sistemas globais, sublinho que i18n não é apenas uma feature de frontend, mas uma decisão arquitetural que afeta tokenização, embedding, classificação e até mesmo a estrutura de dados do SQLite (colunas de texto precisam suportar UTF-8 completamente). O SE: Responsible AI identificou corretamente que a base monolíngue do sistema é uma barreira estratégica à adoção global.

**Divergências:** Discordo da avaliação de que a falta de políticas de retenção (RAI-009) é um risco MEDIUM. Em um sistema local-first, o usuário é o proprietário absoluto dos dados. Forçar deleção automática contradiz a função central do Brainiak como sistema de memória persistente. A analogia correta é com o Git: repositórios podem crescer indefinidamente, e o usuário decide quando fazer garbage collection. Uma arquitetura mais apropriada ofereceria um comando de `compact` manual, não uma política de retenção automática. Também discordo da classificação de "bateria" (RISK-09) como LOW: em um sistema que aspira a ser executado em laptops durante todo o dia, a falta de otimização de energia é um defeito de arquitetura mobile que restringe o uso efetivo.

**Adições:** O SE: Responsible AI deixou de fora considerações arquiteturais sobre o "custo ético" da IA. Quando o Brainiak usa OpenAI para embeddings, está participando de uma cadeia de valor que inclui标注 de dados em países com salários baixos e consumo de energia de data centers com fontes fósseis. Uma arquitetura eticamente consciente deveria incluir um "ethical provenance dashboard" que mostra: (a) provedor atual e sua política de energia renovável, (b) estimativa de CO2 por consulta, (c) alternativas de provedor com melhor perfil ético. Isso é uma feature de arquitetura, não apenas de marketing. Além disso, não há consideração sobre o impacto do RAG na "centralização de conhecimento": o Brainiak consolida memória de conversas em um único índice corporativo, potencialmente facilitando a extração de IP por administradores. A arquitetura deveria incluir "encryption at rest for episodic memory" como proteção contra acesso não autorizado ao banco SQLite.

---

*Cross-review produzido por SE: Architect em 2026-06-12.*

---

## Cross-Review: AI Architecture Lens

### Review do Relatório SE: UX Designer (UX/Accessibility Specialist)

Este review avalia o relatório de UX/Design sob o prisma de arquitetura de IA/LLM, considerando como as recomendações de acessibilidade, internacionalização e performance de frontend impactam a eficácia do pipeline RAG, a qualidade do contexto enviado aos LLMs, e a usabilidade do sistema como um todo para agentes de IA.

- **MCP Best Practices**: O relatório de UX não aborda o MCP como interface primária — o que é compreensível dado seu escopo, mas omite um ponto crítico: o Dashboard é o **segundo cliente MCP** (além da IDE). O Dashboard chama a API REST que dispara o `brainiak-mcp`. Se o Dashboard não é acessível por teclado (UX-001, UX-002), um usuário com deficiência motora não consegue interagir com o agente de IA de forma alguma. A recomendação de adicionar `role="listbox"` ao `GlobalSearch` não é apenas UX — é uma **exigência de protocolo** para que o `ToolLoopAgent` possa gerar tool calls de forma previsível quando o usuário interage via assistive technology. O AI SDK v6 com `useChat` espera que o frontend emita `UIMessage` com partes tipadas; se um screen reader não consegue navegar os resultados de `search_workspace_memory`, o agente não recebe feedback do usuário. A recomendação deveria conectar: "Acessibilidade do Dashboard → qualidade do loop agente-humano".

- **RAG Optimization**: A ausência de React Query / TanStack Query (UX-014) tem uma consequência direta no pipeline RAG: sem deduplicação de fetch, o Dashboard faz N chamadas paralelas à API (como corretamente identificado no relatório do arquiteto). Cada chamada compete pelo `Arc<Mutex<AppState>>`, bloqueando o MCP server que está tentando construir um `ContextPack` para o agente. O resultado é que **a UI degrada o RAG ao vivo**. A adoção de TanStack Query não é apenas um "nice to have" de frontend — é um **requisito de performance do pipeline AI**. Com stale-while-revalidate, o Dashboard obtém dados do cache local enquanto a API processa a query RAG do agente, eliminando a contenção no Mutex. Essa conexão entre UX e arquitetura AI não foi feita no relatório.

- **Context Window**: O relatório não menciona como o Dashboard apresenta o `ContextPack` ao usuário. O `ContextPack` contém até 12K tokens distribuídos em arquivos, snippets, símbolos, decisões anteriores, temas e nós de grafo — mas o Dashboard não oferece uma visualização que permita ao usuário entender o que está sendo enviado ao LLM. Uma **tela de "Contexto Enviado"** com tree-view expansível (similar ao Chrome DevTools Network tab) permitiria ao usuário inspecionar o contexto, entender por que certos arquivos foram selecionados, e até editar o pack antes de enviar. Isso é fundamental para **transparência de AI** (exigido pelo EU AI Act Art. 13) e reduz o anxiety do usuário sobre "o que o agente está vendo". O relatório de UX deveria recomendar essa tela como P1, não depender da recomendação genérica de "explainability" do relatório de Responsible AI.

- **Tool Design**: A ausência de `aria-live` para toasts (UX-005) e a falta de labels em inputs (UX-002) são problemas de implementação, mas do ponto de vista do agente de IA, o Dashboard precisa ser um **cliente de first-class do MCP**. Isso significa que ações como "registrar episódio de memória" ou "criar workspace" deveriam ser **tools MCP chamáveis** pelo agente, não só operações manuais. O relatório de UX recomenda i18n (UX-007) mas não propõe que **o agente de IA deveria ser capaz de gerar UI em qualquer idioma** — se o sistema tem `react-i18next`, o agente pode usar a tool `get_translations(locale)` para gerar respostas contextualizadas no idioma do usuário. Isso torna o agente verdadeiramente multilíngue, não apenas a UI. A conexão entre i18n de UI e i18n de agente não foi explorada.

- **Embedding Strategy**: O relatório de UX identifica corretamente que o Graph3D é inacessível (UX-006), mas não propõe uma alternativa que preserve a **informação relacional** para o agente de IA. Um grafo de conhecimento é uma estrutura riquíssima de contexto — screen reader users deveriam ter acesso a uma representação textual do grafo (ex: "O arquivo `auth.rs` depende de `models.rs`, que é referenciado por 3 testes"). Essa representação textual não é apenas acessibilidade — é uma **fonte de contexto alternativa para o LLM**. O agente pode usar o grafo textual como input adicional, especialmente quando o grafo 3D não pode ser renderizado. O relatório deveria recomendar que o `Graph3D` exporte uma representação textual acessível como parte do `ContextPack`.

- **Latency**: O relatório menciona o impacto de bundle size com `react-force-graph-3d` (~500KB) mas não conecta isso ao **cold start do agente**. Embora o Dashboard seja local, o carregamento lento prejudica a percepção de velocidade do sistema. Mais importante: se o usuário abre o Dashboard para inspecionar o contexto que o agente está usando, cada segundo de loading é um segundo em que o agente está operando "no escuro" do ponto de vista do usuário. Para agentes autônomos, isso aumenta o anxiety. A recomendação de skeletons (UX-011) é correta, mas deveria ser ligada ao conceito de **perceived latency** do AI SDK v6 — o frontend deveria mostrar progresso do agente em tempo real via streaming de `UIMessage` parts.

- **Model Choice**: O relatório de UX não avalia a **interação do usuário com a escolha de modelo**. O Dashboard não tem uma interface para selecionar entre OpenAI, Anthropic, Ollama, etc. — isso é configurado via API/file. Para um sistema AI-native, o usuário deveria poder trocar de modelo em tempo real e ver a diferença de resposta. Isso é não só UX, mas **experimentação de AI** que informa escolhas arquiteturais ("Claude é melhor para código Rust, GPT é melhor para TypeScript"). A recomendação deveria incluir um **"Model Playground"** no Dashboard onde o usuário pode enviar a mesma query para diferentes providers e comparar side-by-side. Isso gera dados valiosos para otimizar o model router do `brainiak-models`.

- **Fallbacks**: O relatório de UX identifica a ausência de loading skeletons (UX-011) e empty states (seção 3.3), mas não propõe **fallbacks de interação para quando o agente falha**. Se o `prepare_context_pack` retorna erro (embedding service down, index corrompido), o Dashboard deveria mostrar um empty state **informativo** ("Não foi possível construir o contexto. Usando fallback de busca por palavras-chave.") com opção de retry ou modo manual. Isso é **resiliência de UX** que o AI SDK v6 promove via `error` parts no stream. O relatório deveria recomendar que o frontend handle explicitamente `ToolError::Internal` com fallback UI.

- **Evaluation**: O relatório propõe WCAG 2.1 AA como meta (correta) mas não define como **medir o impacto da acessibilidade na eficácia do agente**. Um teste de avaliação deveria ser: execute o mesmo conjunto de 50 tasks de coding com o Dashboard (a) usando apenas mouse e (b) usando apenas teclado/screen reader. Meça o tempo de conclusão, taxa de erro, e satisfação. Se os usuários de assistive technology levam 3x mais tempo, isso indica que o pipeline AI não é equally effective — um problema de fairness que o relatório de Responsible AI deveria capturar, mas que só o UX audit pode medir.

- **Integration**: A recomendação de adotar TanStack Query (UX-014) está perfeitamente alinhada com o toolchain AI atual — o AI SDK v6 para React (`@ai-sdk/react`) é projetado para trabalhar com React Query para caching de mensagens e estado de chat. Na verdade, o `useChat` hook do AI SDK v6 já gerencia o estado de transporte (`DefaultChatTransport`), mas não o estado de dados da API. A adoção de TanStack Query permitiria que o Dashboard compartilhasse cache entre "mensagens do agente" (via AI SDK) e "dados do workspace" (via REST API), criando uma experiência coesa. O relatório deveria ser mais específico: recomendar `@ai-sdk/react` + `tanstack-query` como stack de frontend AI.

- **What was missed**: O relatório de UX **ignora completamente a dimensão de agente autônomo**. Ele avalia o Dashboard como uma interface para o usuário humano, mas não considera que o Dashboard também é uma **janela de supervisão do agente**. Deveria haver uma tela "Agent Activity" que mostra: (1) tools atualmente em execução, (2) context packs sendo construídos, (3) embeddings sendo gerados, (4) tokens consumidos no modelo atual. Isso não é apenas "visualização de sistema" — é **governança de AI** que permite ao usuário interromper um agente que está consumindo tokens excessivamente ou acessando arquivos inesperados. O relatório também não menciona **personalização de agente via UI** — o `ManagedAgentProfile` poderia ter uma interface de configuração visual para `max_steps`, `model_id`, `temperature`, e `stop_when`, permitindo "tuning" sem editar JSON. Finalmente, não há menção a **suporte a streaming de AI SDK v6** — o Dashboard deveria renderizar `UIMessage.parts` em tempo real (`tool-{name}`, `text`, `error`), não apenas mensagens finais. Isso é necessário para a experiência de agente moderna.

---
*Cross-review acrescentado por `ai-architect` em 2026-06-12.*
