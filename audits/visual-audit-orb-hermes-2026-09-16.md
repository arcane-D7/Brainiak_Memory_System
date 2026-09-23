# Auditoria Completa de Produto — Orb, Shell Hermes, Consolidação de Páginas e Reconstrução da UI (2026-09-16)

**Status:** auditoria documental e técnica, expandida com pesquisa competitiva de ferramentas agênticas. Nenhum código da aplicação foi alterado nesta etapa.

**Escopo:** auditoria do dashboard inteiro (22 rotas, jornada, REST/gateway, harness, acessibilidade, responsividade, performance, segurança, observabilidade, i18n, testes, documentação) **mais** uma investigação de como as principais ferramentas de fluxo agêntico do mercado organizam suas interfaces — [CC], Cursor Agent, OpenHands/Agent Canvas, Devin/Cascade (Windsurf), Manus e Copilot Workspace — com o objetivo de propor uma **UI completamente nova, construída do zero**, com consolidação, aglomeração e remoção de páginas.

**Evidências usadas:** inspeção estática de `apps/dashboard/src`, snapshot visual da home em `http://localhost:4174/`, testes existentes, documentação de harness/plugin ABI, screenshots em `audits/orbit-screenshots/` e documentação oficial de Cursor, OpenHands, Devin/Windsurf, [CC] e Manus (fontes citadas na seção 15).

**Conclusão executiva:** o dashboard está funcional como console local de administração e exploração de memória, mas ainda não é um produto conversacional e não está pronto para simplesmente trocar `/` por um chatbot. A home atual apresenta `System Status`, comandos técnicos e falha de índice (`Index: failed`, `Pending: 144366`) em vez de aceitar uma tarefa.

A recomendação central evoluiu nesta versão: **não basta trocar a home, é preciso reconstruir a UI em torno de uma única superfície de trabalho conversacional** (workspace de agente), consolidando as 22 páginas atuais em cerca de 6–8 superfícies, exatamente o padrão convergente que Cursor, OpenHands Agent Canvas, Devin/Cascade e [CC] Desktop adotaram de forma independente. O caminho recomendado é: manter compatibilidade temporária via redirecionamentos, construir o contrato de transporte de chat (gateway hoje, harness depois) e reconstruir cada superfície nova já consolidada, removendo páginas antigas quando sua substituição atingir paridade.

---

## 1. Decisões recomendadas

Estas decisões devem orientar o refactor inteiro:

1. `/` vira a entrada conversacional principal, sem exigir que o usuário configure todas as páginas antes de enviar a primeira tarefa.
2. `OverviewPage` permanece disponível em `/overview` como diagnóstico operacional, não como home.
3. `ConversationsPage` continua sendo histórico importado do VS Code. Sessões executadas pelo harness são um domínio diferente e não devem ser misturadas automaticamente.
4. Workspace, projeto, provider, modelo, esforço e permissões devem ter uma única fonte de verdade compartilhada pelo shell e pelo chat.
5. `ChatHome` depende de uma interface de transporte, não de um endpoint específico. O primeiro adapter pode usar o gateway existente; o segundo será o adapter do harness.
6. O shell não pode remontar o transcript após uma mutação. O `key={dataRevision}` em `<main>` precisa desaparecer antes do streaming.
7. O view-host/plugin deve ser tratado como uma migração arquitetural separada. O chat não deve ser acoplado a uma promessa de plugin que o `App` atual ainda não cumpre.

---

## 2. Achados críticos

| ID | Severidade | Achado | Impacto |
|---|---|---|---|
| P0-01 | P0 | A home atual é `System Status`, não uma tarefa conversacional | A primeira impressão é de painel técnico e não comunica o valor central do produto |
| P0-02 | P0 | Não existe cliente de chat, sessão, turno, stream SSE, cancelamento ou resume no dashboard | Não há caminho implementável para executar o harness pela UI |
| P0-03 | P0 | O shell continua importando todas as páginas diretamente | Contradiz o view-host/plugin declarado e torna a UI acoplada ao bundle do host |
| P0-04 | P0 | Workspace é selecionado em Zustand e também em hooks locais com chaves diferentes | Um turno pode usar contexto diferente do exibido no shell |
| P0-05 | P0 | O remount global de `<main>` é acionado por `dataRevision` após mutações | Streaming, foco, transcript, erros e estado de formulário podem ser destruídos |
| P0-06 | P0 | O status chamado `gateway` consulta o health da API REST | O usuário pode acreditar que o gateway está saudável quando apenas o backend REST respondeu |
| P1-01 | P1 | Erros HTTP perdem status, código, request ID, retry e detalhes estruturados | Retry, suporte, diagnóstico e correlação com o harness ficam frágeis |
| P1-02 | P1 | Requests não aceitam `AbortSignal` e não há cancelamento de operação | Cancelar no chat não interromperia provider, ferramenta ou consumo de rede |
| P1-03 | P1 | Retry automático de 401 repete a requisição original sem idempotência | Uma mutação pode ser executada duas vezes após refresh de credencial |
| P1-04 | P1 | A chave Bearer fica em `localStorage` | Qualquer XSS, extensão comprometida ou página local com acesso ao storage pode capturar a chave |
| P1-05 | P1 | A busca global cria deep-link para `/knowledge?q=...`, mas `KnowledgePage` não lê o parâmetro | O resultado de busca não é aplicado na página de destino |
| P1-06 | P1 | A home mostra falha de índice e muitos arquivos pendentes sem fluxo de recuperação orientado | O primeiro uso parece quebrado e não oferece uma ação guiada para ativação |
| P1-07 | P1 | O frontend não expõe seleção operacional de modelo/provider para um turno | O chatbot futuro não terá uma configuração explícita de execução |
| P1-08 | P1 | O contrato do harness documentado não tem adapter correspondente no dashboard | Outra branch não poderá ser integrada sem reescrever a tela principal |

---

## 3. Estado visual atual

### 3.1 Home observada

Na rota `/`, o snapshot visual mostrou:

- título `System Status`;
- `API Server: ok`;
- `Workspaces: 2`;
- `Version: 0.3.1`;
- `Mode: local`;
- `Index: failed`;
- `Pending: 144366`;
- `ANN: fallback`;
- `Graph: not configured`;
- sequência de inicialização com comandos CLI;
- nenhum composer, sessão, mensagem, tarefa sugerida ou ação conversacional.

Isso é um gap de ativação, não somente de layout. A home está otimizada para o operador que já conhece a infraestrutura, não para o usuário que quer pedir algo ao Brainiak.

### 3.2 Shell Hermes já entregue

O commit `82630da` melhorou visualmente o shell com rail, topbar, status e command palette. A mudança é válida como direção visual, mas não deve ser confundida com a entrega do view-host prometido nos sprints.

| Elemento | Estado atual |
|---|---|
| Rail premium | Entregue, com `--rail`, seções, ícones e active state com accent |
| Topbar | Entregue, porém o indicador `gateway` usa o health REST |
| Command palette | Entregue, com fuzzy match, recents, teclado e ações locais |
| Skeleton global | Entregue no fallback, mas ainda genérico |
| Breadcrumbs | Ausentes |
| Rail responsivo | Ausente, apesar de existir `useBreakpoint` |
| i18n real | Ausente, `resources: {}` |
| View registry | Existe em `src/shell`, mas não controla `App.tsx` |
| Consentimento por view | Parcial no renderer isolado, não no fluxo principal |

### 3.3 Evidências do orb

`probe-t1.png` e `probe-t2.png` foram capturados com 2s de intervalo no mesmo viewport, 1151×472.

| Print | MD5 do stream de pixels | Tamanho |
|---|---|---|
| `probe-t1.png` | `76ae8ee99c6cb1475a564ed81b5b8f94` | 293.164 bytes |
| `probe-t2.png` | `2612527ba12305b26ca1b6c86e60e6eb` | 291.774 bytes |

Os streams são diferentes, portanto o movimento do orb v2 está comprovado. O commit `1b8e7d7` também adicionou testes de velocidade angular distinta, movimento ao longo do tempo e determinismo.

---

## 4. Inventário completo das páginas

A implementação expõe 22 itens de navegação e 22 rotas nomeadas. A documentação de sprints fala em 20 ou 21 páginas, portanto o inventário precisa ser congelado antes da migração.

| Seção atual | Rota | Página | Papel recomendado após o refactor | Gap principal |
|---|---|---|---|---|
| Core | `/` | `OverviewPage` | `/overview`, diagnóstico operacional | Ocupa a home com comandos técnicos |
| Core | `/workspaces` | `WorkspacesPage` | Configuração de contexto | Fluxo separado do workspace global |
| Core | `/providers` | `ProvidersPage` | Configuração de providers | Capacidades são pouco tipadas |
| Core | `/models` | `ModelManagementPage` | Modelos e runtime | Não conectado a uma conversa |
| Core | `/subagents` | `SubagentsPage` | Perfis e arquivos IDE | Edição de arquivos precisa de proteção e contexto |
| Intelligence | `/context-pack` | `ContextPackPage` | Inspetor de contexto do chat | `overrideRedaction` é TODO |
| Intelligence | `/memory` | `MemoryBrowserPage` | Memória explícita | Usa selector local e não contexto global |
| Intelligence | `/galaxy` | `Graph3DPage` | Exploração visual | Loop RAF e custo alto |
| Intelligence | `/orbit` | `OrbitPage` | Exploração visual por projeto | Back/forward, cor e acessibilidade têm gaps |
| Intelligence | `/projects` | `ProjectsPage` | Descoberta e confirmação | Store de projetos pode ficar desatualizado após confirm |
| Intelligence | `/conversations` | `ConversationsPage` | Histórico importado | Não é um chat ativo |
| Intelligence | `/skills` | `SkillsPage` | Skills disponíveis | Filtro e carregamento precisam de estado explícito |
| Intelligence | `/event-memory` | `EventMemoryPage` | Eventos de execução | Linhas clicáveis não têm fluxo de teclado completo |
| Intelligence | `/knowledge` | `KnowledgePage` | Fatos persistentes | Não consome `q` do deep-link da busca |
| Intelligence | `/tech-stack` | `TechStackPage` | Contexto técnico | Erros de carregamento são pouco visíveis |
| Intelligence | `/approval-queue` | `ApprovalQueue` | Aprovações do agente | Polling de 2s e fluxo não integrado ao chat |
| Operations | `/backup` | `BackupPage` | Recuperação e exportação | Permite operação sem validar workspace em todos os caminhos |
| Operations | `/audit` | `AuditPage` | Diagnóstico e auditoria | Deduplicação destrutiva requer confirmação própria |
| Operations | `/security` | `SecurityPage` | Segurança local | Mensagens e falhas precisam de contrato estruturado |
| Operations | `/policy` | `PolicyPage` | Políticas e consentimento | Teste usa workspace fixo `all` |
| Operations | `/gateway-metrics` | `GatewayMetricsPage` | Observabilidade | `Promise.allSettled` pode esconder painéis obsoletos |
| Operations | `/settings` | `SettingsPage` | Configuração da aplicação | Chave e preferências ainda não têm fluxo de onboarding |

### 4.1 Inconsistências de identidade

- `sys.04` é usado por `ModelManagementPage` e `SubagentsPage`.
- `sys.08` é usado por `BackupPage` e `KnowledgePage`.
- `sys.16` é usado por `ApprovalQueue` e `PolicyPage`.
- `TechStackPage` usa `INTELLIGENCE`, enquanto as demais páginas usam códigos `sys.*`.
- O rótulo `Overview` aponta para `/`, mas `/` deverá significar Chat.
- O wildcard em `App.tsx` renderiza `OverviewPage` para qualquer URL desconhecida, mascarando links inválidos.

**Recomendação:** criar uma identidade de rota independente do título visual, com `id`, `route`, `section`, `title.i18n`, `icon`, `capabilities` e `source`.

---

## 5. Jornada atual do usuário

### 5.1 Fluxo atual

1. O usuário abre `/` e recebe uma tela de saúde operacional.
2. O shell carrega workspaces e projetos globalmente.
3. O usuário seleciona um workspace na Sidebar ou em um selector local da página.
4. Para trabalhar com código, precisa passar por `Projects`, `Context Pack`, `Memory`, `Knowledge`, `Orbit` ou `Galaxy` manualmente.
5. Para usar modelos, precisa instalar/configurar em `Model Management`.
6. Para usar histórico, acessa `Conversations`, que importa sessões do VS Code, mas não executa uma nova conversa.
7. Para aprovar ferramentas, acessa `Approval Queue`, fora do contexto da tarefa que gerou a aprovação.
8. Para diagnosticar uma falha, navega entre `Gateway Metrics`, `Audit`, `Security` e `Settings`.

### 5.2 Problemas da jornada

- Não há uma tarefa principal visível.
- A ativação depende de conhecimento de CLI e infraestrutura.
- A jornada de descoberta é fragmentada em várias páginas.
- O usuário não sabe qual provider/modelo/contexto será usado em uma ação.
- Aprovação, memória, contexto e ferramentas não aparecem no transcript.
- Erros não oferecem recuperação contextual.
- Histórico importado e conversa ativa não têm distinção semântica suficiente.
- A home não comunica quando o sistema está pronto para executar uma tarefa.

### 5.3 Jornada-alvo

1. O usuário abre `/` e encontra um composer de tarefa imediatamente utilizável.
2. O shell mostra workspace atual e projeto opcional, mas não bloqueia o primeiro prompt se o backend puder operar em modo global.
3. O usuário envia a tarefa.
4. O chat exibe conexão, thinking, contexto selecionado e eventos de ferramentas em tempo real.
5. Se uma ferramenta exigir consentimento, a aprovação aparece inline no turno.
6. O usuário pode cancelar, tentar novamente, continuar após erro ou retomar após reload.
7. O painel de contexto mostra fontes, memórias, redactions, tokens descartados, provider e modelo.
8. As páginas de exploração continuam acessíveis como superfícies profundas do mesmo contexto.

---

## 6. Auditoria de gaps por domínio

### 6.1 Produto e informação

**P0/P1**

- Falta definir o caso de uso primário do chatbot: programação, pesquisa na memória, manutenção do workspace ou operação geral.
- Falta definir o que significa “concluído” para uma tarefa: resposta textual, patch, comando executado, aprovação pendente ou sessão pausada.
- Não há modelo de sessão ativa versus histórico importado.
- Não há escolha explícita de escopo: workspace, projeto, arquivos, memórias ou skills.
- Não há indicação do que será lido, alterado ou executado antes da ação.
- A home técnica expõe detalhes de índice antes de oferecer valor ao usuário.

**Recomendação:** projetar o produto em torno de tarefa, contexto, evidência e ação. Cada turno deve responder claramente: “o que foi pedido?”, “que contexto foi usado?”, “que ações ocorreram?” e “qual é o próximo passo?”.

### 6.2 Chat e harness

Hoje `api.ts` tem endpoints de busca, contexto, memória, conversas importadas, modelos e operações, mas não tem endpoints para:

- criar ou listar sessões do harness;
- iniciar um turno;
- receber `stream_delta` ou `message_delta`;
- receber thinking e eventos de ferramenta;
- solicitar aprovação inline;
- cancelar uma execução;
- retomar uma sessão por sequence/event ID;
- consultar capabilities do harness;
- obter uso, custo, cache hit rate e esforço do turno.

O cliente também não possui tipos para sessão, mensagem ativa, evento ordenado, chamada de ferramenta, aprovação pendente, contexto ou erro recuperável.

### 6.3 Contexto de workspace e projeto

O shell usa `useDashboardStore`, enquanto várias páginas usam `useWorkspaceSelector` com chaves locais como `brainiak:backup:wsId`, `brainiak:cv:wsId`, `brainiak:em:wsId` e `brainiak:mb:wsId`.

Isso cria pelo menos quatro riscos:

1. o selector visual do shell mostra um workspace e a página executa em outro;
2. o projeto ativo não é uma parte do contexto global;
3. reload pode restaurar seletores diferentes;
4. um turno do chat pode não ser reproduzível depois.

**Recomendação:** uma estrutura global única com `workspaceId`, `projectId`, `providerId`, `modelId`, `effort`, `policyMode`, estados de loading/erro e uma função de validação de pertencimento projeto/workspace.

### 6.4 API e transporte

Gaps verificados em [api.ts](../apps/dashboard/src/api.ts):

- `apiFetch` usa `fetch` diretamente e não aceita `AbortSignal` próprio;
- a resposta de erro é reduzida a `Error(errorString)`;
- status HTTP, headers de correlação, código, detalhes e retry não são preservados;
- o refresh de chave repete qualquer método sem idempotency key;
- mutações chamam `markDataChanged`, causando remount global;
- `gatewayFetch` não expõe método, body, signal, timeout ou erro estruturado;
- `GATEWAY_BASE` aponta para o mesmo processo local usado pela UI, enquanto a documentação operacional diferencia REST e gateway;
- não existe parser SSE, backpressure, heartbeat, reconnect ou resume.

**Recomendação:** criar `ApiError`, `requestJson`, `requestStream` e `RequestContext` com `signal`, `requestId`, `idempotencyKey`, `timeout`, `retryPolicy` e `workspaceId` explícitos.

### 6.5 Estado e ciclo de vida

- `key={dataRevision}` em [App.tsx](../apps/dashboard/src/App.tsx) remonta a árvore de rotas após mutações.
- Estado de chat não pode depender de componentes de página desmontáveis.
- Flags locais `cancelled` impedem apenas `setState`; não cancelam o request.
- Polling de aprovação ocorre a cada 2 segundos.
- Métricas consultam vários endpoints a cada 10 segundos, mesmo sem visibilidade de painel.
- Não há sincronização de duas abas, deduplicação de eventos ou ordenação por sequence.
- Não há política para stream interrompido durante reload, mudança de workspace ou fechamento da janela.

### 6.6 Loading, erro e recuperação

- O fallback global agora tem skeleton, mas não informa qual etapa está carregando.
- Muitos `.catch(() => {})` descartam o erro ou substituem os dados por array vazio.
- `Promise.allSettled` pode manter dados antigos sem marcar cada painel como stale.
- O erro de índice aparece como texto operacional, sem “corrigir agora”, diagnóstico e retorno à tarefa.
- O renderer declarativo possui Retry, mas as ações podem falhar sem feedback no local.
- `ContextPackPage` tem `overrideRedaction` marcado como TODO, mas apresenta o botão `Override`.
- Não há estados padronizados para offline, unauthorized, consent denied, timeout, rate limit, partial data e backend unavailable.

**Recomendação:** padronizar `loading`, `empty`, `error`, `offline`, `stale`, `permissionDenied` e `retrying` por recurso, preservando request ID e ação de recuperação.

### 6.7 Acessibilidade

- Muitos campos dependem apenas de placeholder, sem label associado.
- Linhas clicáveis em `ConversationsPage` e `EventMemoryPage` não são controles de teclado equivalentes.
- O focus trap em [useFocusTrap.ts](../apps/dashboard/src/hooks/useFocusTrap.ts) não restaura o foco anterior.
- O modal de documento do orb pode ser aberto sobre outro modal, criando traps concorrentes.
- A lista de nodes do orb usa `tabIndex={-1}`, portanto não é alcançável por Tab.
- Não há navegação de setas completa na lista do orb, apesar da intenção declarada.
- O command palette precisa de foco restaurado ao trigger, live region para mudanças e tratamento de lista vazia.
- Estados de streaming precisam anunciar início, progresso, ferramenta, aprovação, erro e conclusão sem inundar leitor de tela.
- O `index.html` mantém `lang="en"`, mesmo com preferência de idioma configurável.

### 6.8 Responsividade

- O rail continua fixo em 224px.
- O `useBreakpoint` existente não governa o shell.
- `TerminalPanel` usa largura fixa de aproximadamente 580px.
- `SubagentsPage` contém painel fixo de aproximadamente 600px.
- Tabelas podem exigir scroll horizontal sem cabeçalho fixo ou indicação clara.
- O chatbot precisa ser utilizável a 360px: composer fixo, transcript rolável, contexto em drawer e aprovação sem overflow.
- O orb e o grafo pesado precisam de fallback para telas pequenas, touch e reduced motion.

### 6.9 Performance

- `OrbitCanvas` agenda RAF contínuo apesar do contrato declarar RAF on demand.
- O desenho ordena nodes por profundidade a cada frame, custo `O(N log N)`.
- `Graph3DPage` mantém loop RAF e polling de hover.
- Conversas e eventos podem ser carregados em volume alto no cliente, com paginação posterior ou limites amplos.
- Não há virtualização para transcript, tabelas grandes ou listas de eventos.
- O chat futuro precisa de streaming incremental, redução de renders, limite de buffer e compressão/restauração de outputs grandes.
- A fonte externa Google Fonts adiciona dependência de rede à inicialização visual.

### 6.10 Segurança e privacidade

- A chave Bearer é persistida em `localStorage`.
- Não há política CSP declarada no `index.html`.
- O renderer de view promete webview sandboxed e CSP restritiva, mas não está conectado ao `App` principal.
- Eventos de ferramenta, prompts e erros podem conter caminhos, conteúdo de arquivos ou PII, sem política de retenção visual definida.
- O botão de override de redaction expõe uma capacidade ainda não implementada.
- Deduplicação/merge altera fatos persistidos e deve ter confirmação específica, preview e audit trail.
- Aprovações são tratadas como fila global, não como consentimento associado ao turno e aos argumentos exatos.
- O retry de mutações sem idempotência é risco de integridade, não apenas de UX.
- O endpoint de leitura de arquivo falhou com `path not in allowed directories`, indicando que a fronteira de paths e a mensagem de recuperação precisam ser alinhadas entre sandbox, backend e UI.

### 6.11 Observabilidade

- Não há request ID, session ID, turn ID ou event sequence no frontend.
- O TerminalPanel recebe erros globais, mas não oferece correlação reproduzível.
- O TopBar não diferencia API REST, gateway, provider e harness.
- Não há métricas de latência, primeiro delta, tempo de ferramenta, cancelamento, retry, tokens, custo ou cache hit rate no cliente.
- O usuário não consegue exportar um diagnóstico completo de uma sessão sem copiar partes de várias páginas.

### 6.12 i18n e conteúdo

Em [src/i18n/index.ts](../apps/dashboard/src/i18n/index.ts), `resources` é vazio. Portanto:

- shell, páginas, erros, labels e status estão hardcoded em inglês;
- o idioma salvo não muda os textos reais;
- `index.html` não acompanha o idioma;
- manifests de view com `title.i18n` ainda não têm resolução real;
- mensagens do chatbot precisariam de categorias, consentimento e status traduzíveis.

### 6.13 View-host e plugins

O módulo [viewHost.ts](../apps/dashboard/src/shell/viewHost.ts) implementa tipos e `loadResolvedViews`, e [DeclarativeViewRenderer.tsx](../apps/dashboard/src/shell/DeclarativeViewRenderer.tsx) implementa parte do renderer. Porém:

- `App.tsx` continua importando todas as páginas concretas;
- `Sidebar.tsx` mantém mapa estático de labels para paths;
- `api.ts` não possui `views` como helper tipado;
- não há carregamento de `/api/v1/views` no boot;
- não há onboarding real quando nenhuma view está instalada;
- `chart` retorna “rendering pending”;
- `form` não é renderizado como formulário completo;
- ações declarativas falham sem feedback local;
- consentimento está baseado apenas no primeiro binding em vez de um escopo completo por view/action;
- a documentação do ABI fala em v1 no título e v2 na seção de views.

**Conclusão:** há uma fundação experimental de view-host, não um shell realmente desacoplado.

### 6.14 Testes e qualidade

Os testes atuais cobrem componentes e alguns fluxos de páginas, mas não cobrem a jornada que será crítica para o chatbot:

- roteamento `/` para Chat e `/overview` para diagnóstico;
- 404 real;
- reducer de eventos fora de ordem ou duplicados;
- stream com delta, thinking, ferramenta, approval e erro;
- cancelamento de browser e cancelamento de backend;
- retry idempotente;
- resume após reload;
- troca de workspace durante uma sessão;
- projeto que não pertence ao workspace;
- transcript grande e virtualização;
- acessibilidade de composer, palette, approval e focus restore;
- offline e backend indisponível;
- adapter gateway versus adapter harness.

---

## 7. Arquitetura recomendada para a nova home

### 7.1 Estrutura visual

Criar [ChatHomePage.tsx](../apps/dashboard/src/pages/ChatHomePage.tsx) como uma superfície de trabalho, não como um dashboard de métricas.

```text
ChatHome
├── ChatHeader
│   ├── session title / rename
│   ├── workspace + project context
│   ├── provider + model + effort
│   └── connection / harness status
├── SessionRail
│   ├── new session
│   ├── recent harness sessions
│   └── imported history link
├── Transcript
│   ├── user message
│   ├── assistant message
│   ├── thinking state
│   ├── tool activity
│   ├── approval inline
│   ├── error / retry
│   └── completion summary
├── ContextInspector
│   ├── sources
│   ├── memories
│   ├── files
│   ├── redactions
│   └── token budget
└── Composer
		├── task input
		├── attach / scope controls
		├── send
		└── cancel while running
```

O transcript deve ser a área dominante. O inspector de contexto pode virar drawer em telas menores. A rail existente pode continuar sendo a navegação global, enquanto a `SessionRail` representa apenas sessões de chat.

### 7.2 Contrato de transporte

Criar `src/chat/chatTypes.ts` com um contrato comum:

```ts
type ChatTransport = {
	capabilities(): Promise<ChatCapabilities>;
	createSession(input: CreateSessionInput): Promise<ChatSession>;
	listSessions(input: ListSessionsInput): Promise<ChatSessionSummary[]>;
	startTurn(input: StartTurnInput, signal?: AbortSignal): Promise<AsyncIterable<ChatEvent>>;
	resumeSession(input: ResumeSessionInput, signal?: AbortSignal): Promise<AsyncIterable<ChatEvent>>;
	cancelTurn(input: CancelTurnInput): Promise<void>;
	resolveApproval(input: ResolveApprovalInput): Promise<void>;
};
```

Eventos mínimos:

```text
session_started
turn_started
message_delta
thinking
context_prepared
tool_call_started
tool_call_progress
approval_required
tool_call_finished
message_completed
turn_completed
turn_failed
turn_cancelled
session_completed
```

Todo evento deve carregar `session_id`, `turn_id`, `sequence`, `request_id` e timestamp. O frontend deve rejeitar ou deduplicar sequence repetida e preservar eventos desconhecidos para compatibilidade futura.

### 7.3 Adapters

Criar dois adapters, mesmo que o segundo inicialmente seja um stub:

- `src/chat/adapters/gatewayChatAdapter.ts`: transporte atual, stream e capabilities disponíveis no backend presente.
- `src/chat/adapters/harnessChatAdapter.ts`: contrato para a branch do harness, com sessões persistentes, thinking, tool events, compaction, usage e resume.

`ChatHomePage` não deve importar nenhum endpoint diretamente. O adapter deve normalizar diferenças de protocolo para `ChatEvent`.

### 7.4 Estado do chat

Criar `src/chat/chatStore.ts` ou uma store equivalente com:

- `activeSessionId`;
- `sessionsById`;
- `messagesById`;
- `eventsBySequence`;
- `activeTurn`;
- `connectionState`;
- `pendingApproval`;
- `contextSnapshot`;
- `lastEventId`;
- `errorByTurn`.

`AbortController`, stream reader e callbacks não devem ser persistidos. Em `localStorage`, persistir somente preferências e referências pequenas: sessão ativa, workspace, projeto, modelo e idioma. O transcript deve vir do backend.

### 7.5 Contexto e segurança do turno

Cada turno deve enviar explicitamente:

```text
workspace_id
project_id
provider_id
model_id
effort
context_sources
memory_policy
redaction_policy
approval_mode
idempotency_key
```

O backend deve validar que `project_id` pertence a `workspace_id`. A UI deve mostrar antes e depois da execução:

- fontes usadas;
- memórias injetadas;
- arquivos incluídos e excluídos;
- PII redigida;
- tokens ou documentos descartados;
- ferramentas disponíveis e bloqueadas;
- provider/modelo/effort;
- aprovações concedidas.

Nenhuma mensagem deve virar memória persistente automaticamente sem consentimento ou regra de produto explícita.

---

## 8. Fluxos que precisam existir

### 8.1 Primeiro uso

- Sem workspace: permitir tarefa global ou orientar criação sem bloquear a tela.
- Sem provider/modelo: mostrar estado “não configurado” com ação contextual.
- Índice falho: explicar impacto, oferecer rebuild e permitir tarefas que não dependam dele.
- API offline: composer desabilitado com retry e diagnóstico, sem tela vazia.

### 8.2 Turno normal

- Enviar com Enter, nova linha com Shift+Enter.
- Mostrar estado de conexão e primeiro delta.
- Permitir copiar resposta, abrir fontes e salvar memória explicitamente.
- Exibir ferramenta em andamento sem esconder a mensagem do usuário.

### 8.3 Aprovação

- Mostrar ferramenta, argumentos normalizados, workspace/projeto e efeito esperado.
- Permitir aprovar uma vez, negar e lembrar a política somente quando essa escolha estiver documentada.
- Associar aprovação ao `turn_id` e aos argumentos exatos.
- Reabrir approval pendente após reload.

### 8.4 Cancelamento e erro

- Cancelar o stream imediatamente no browser.
- Enviar cancelamento ao backend se provider ou ferramenta já iniciou.
- Mostrar o que foi concluído antes do cancelamento.
- Retry deve gerar novo turno ou reutilizar idempotency conforme contrato, nunca duplicar efeitos.
- Error state deve incluir request ID, etapa, causa provável e ação recomendada.

### 8.5 Resume

- Reload durante stream deve recuperar a sessão.
- Eventos devem ser retomados a partir de `last_event_id` ou sequence.
- Duas abas devem evitar duas execuções concorrentes do mesmo turno.
- Sessão concluída deve manter resumo, artifacts, uso e ferramentas executadas.

---

## 9. IA recomendada após a home conversacional

A navegação atual por três grupos é operacional, mas não reflete a jornada do usuário. A recomendação é migrar gradualmente para:

| Grupo | Superfícies |
|---|---|
| **Chat** | Home, sessões, histórico importado |
| **Explore** | Memory, Knowledge, Context Pack, Orbit, Code Galaxy, Event Memory |
| **Build** | Projects, Skills, Tech Stack, Subagents |
| **Configure** | Providers, Models, Workspaces, Settings |
| **Operate** | Approval Queue, Policy, Audit, Security, Backup, Gateway Metrics |

Não é necessário renomear tudo no primeiro commit. Primeiro, corrigir a semântica de `/` e `/overview`, depois agrupar a navegação por tarefa.

### 9.1 Command palette

A palette deve evoluir de navegação local para comandos reais:

- New chat;
- Resume session;
- Change workspace;
- Change project;
- Select model;
- Toggle context inspector;
- Rebuild index;
- Open pending approval;
- Open imported history;
- Toggle theme/language;
- Copy session diagnostics.

Esses comandos devem ter capabilities, estado disabled e feedback de sucesso/erro. A ação não deve apenas navegar silenciosamente.

---

## 10. Plano de refactor por fases

| Fase | Trabalho | Dependências | Critérios de aceite |
|---|---|---|---|
| P0. Contrato | Congelar rotas, definir `/overview`, `ChatEvent`, `ChatTransport`, capabilities e identidade de workspace/projeto | Decisão de protocolo gateway/harness | Contrato TypeScript e fixtures versionados |
| P1. Home | Criar `ChatHomePage`, trocar `/`, mover Overview para `/overview`, corrigir wildcard 404 | P0 | Home aceita tarefa, estado vazio funciona, rotas antigas continuam acessíveis |
| P2. Estado | Criar store de chat, remover remount por `dataRevision`, centralizar contexto | P0/P1 | Mutação em outra página não desmonta chat; workspace é único |
| P3. Transporte | Implementar request JSON estruturado, SSE parser, delta, thinking, error, cancel e retry | Endpoint stream | Mock stream passa com eventos ordenados, duplicados e fora de ordem |
| P4. Sessões | Criar list/create/resume/delete, persistência de referência e sequence | P3 + backend | Reload retoma sessão; transcript não fica em localStorage |
| P5. Ferramentas | Tool activity, approval inline, contexto, redaction e artifacts | P3/P4 + policy | Aprovação é vinculada ao turno e argumentos; deny fecha o passo corretamente |
| P6. UX | Responsive rail, composer mobile, focus restore, labels, live regions, reduced motion | P1-P5 | Teclado e leitor de tela completam o fluxo; 360px sem overflow |
| P7. Integração harness | Implementar `harnessChatAdapter` na branch própria sem alterar a UI | Contrato estável | A mesma suíte de `ChatHome` passa com gateway mock e harness mock |
| P8. Plugin host | Migrar nav/páginas para views resolvidas, depois do chat estar estável | ABI e registry reais | App não importa páginas concretas; onboarding sem plugin; consentimento por view |

---

## 11. Arquivos e símbolos prioritários

### P0/P1

- [apps/dashboard/src/App.tsx](../apps/dashboard/src/App.tsx): `AppLayout`, rotas, `/`, `/overview`, 404 e remoção de `key={dataRevision}`.
- [apps/dashboard/src/api.ts](../apps/dashboard/src/api.ts): `apiFetch`, `gatewayFetch`, `ApiError`, AbortSignal, SSE, capabilities, sessões e chat.
- [apps/dashboard/src/types.ts](../apps/dashboard/src/types.ts): contexto, sessões, mensagens, eventos, aprovação e artifacts.
- `apps/dashboard/src/chat/chatTypes.ts`: contrato comum.
- `apps/dashboard/src/chat/chatStore.ts`: estado normalizado.
- `apps/dashboard/src/chat/useChatSession.ts`: ciclo de vida, stream, cancel, retry e resume.
- `apps/dashboard/src/chat/adapters/gatewayChatAdapter.ts`: primeiro transporte.
- `apps/dashboard/src/chat/adapters/harnessChatAdapter.ts`: integração futura.
- `apps/dashboard/src/pages/ChatHomePage.tsx`: nova home.

### Contexto e shell

- [apps/dashboard/src/stores/useDashboardStore.ts](../apps/dashboard/src/stores/useDashboardStore.ts): workspace/projeto/provider/modelo únicos.
- [apps/dashboard/src/hooks/useWorkspaceSelector.ts](../apps/dashboard/src/hooks/useWorkspaceSelector.ts): remover duplicação ou transformá-lo em fachada do store global.
- [apps/dashboard/src/hooks/useWorkspaceSync.ts](../apps/dashboard/src/hooks/useWorkspaceSync.ts): erros, seleção inicial e projetos.
- [apps/dashboard/src/organisms/Sidebar.tsx](../apps/dashboard/src/organisms/Sidebar.tsx): semântica Chat/Overview e origem declarativa futura.
- [apps/dashboard/src/organisms/TopBar.tsx](../apps/dashboard/src/organisms/TopBar.tsx): separar API REST, gateway, provider e harness.
- [apps/dashboard/src/organisms/CommandPalette.tsx](../apps/dashboard/src/organisms/CommandPalette.tsx): comandos com estado e feedback.

### Páginas e componentes com dívida concreta

- [apps/dashboard/src/molecules/GlobalSearch.tsx](../apps/dashboard/src/molecules/GlobalSearch.tsx) e [apps/dashboard/src/pages/KnowledgePage.tsx](../apps/dashboard/src/pages/KnowledgePage.tsx): deep-link.
- [apps/dashboard/src/pages/ProjectsPage.tsx](../apps/dashboard/src/pages/ProjectsPage.tsx): refresh do store após confirmação.
- [apps/dashboard/src/pages/ContextPackPage.tsx](../apps/dashboard/src/pages/ContextPackPage.tsx): TODO de redaction.
- [apps/dashboard/src/pages/ConversationsPage.tsx](../apps/dashboard/src/pages/ConversationsPage.tsx): separar import history de active chat.
- [apps/dashboard/src/pages/PolicyPage.tsx](../apps/dashboard/src/pages/PolicyPage.tsx): workspace de teste real.
- [apps/dashboard/src/pages/ApprovalQueue.tsx](../apps/dashboard/src/pages/ApprovalQueue.tsx): polling e approval inline.
- [apps/dashboard/src/orbit/OrbitCanvas.tsx](../apps/dashboard/src/orbit/OrbitCanvas.tsx), [apps/dashboard/src/orbit/useOrbitStore.ts](../apps/dashboard/src/orbit/useOrbitStore.ts) e [apps/dashboard/src/orbit/ProjectOrbGrid.tsx](../apps/dashboard/src/orbit/ProjectOrbGrid.tsx): RAF, forward, cor e teclado.
- [apps/dashboard/src/hooks/useFocusTrap.ts](../apps/dashboard/src/hooks/useFocusTrap.ts): restore focus e modal stack.
- [apps/dashboard/src/i18n/index.ts](../apps/dashboard/src/i18n/index.ts), [apps/dashboard/index.html](../apps/dashboard/index.html) e [apps/dashboard/src/main.tsx](../apps/dashboard/src/main.tsx): idioma, CSP, tokens e responsividade.
- [apps/dashboard/src/shell/viewHost.ts](../apps/dashboard/src/shell/viewHost.ts) e [apps/dashboard/src/shell/DeclarativeViewRenderer.tsx](../apps/dashboard/src/shell/DeclarativeViewRenderer.tsx): conectar ou marcar explicitamente como experimental.

### Documentação a alinhar

- [docs/dashboard-guide.md](../docs/dashboard-guide.md)
- [docs/harness.md](../docs/harness.md)
- [docs/harness-expansion-plan.md](../docs/harness-expansion-plan.md)
- [docs/plugin-abi.md](../docs/plugin-abi.md)
- [sprint-planning/sprint-88-p0-ui-shell-plugin/sprint.md](../sprint-planning/sprint-88-p0-ui-shell-plugin/sprint.md)
- [sprint-planning/sprint-89-p1-hermes-ui-official-plugins/sprint.md](../sprint-planning/sprint-89-p1-hermes-ui-official-plugins/sprint.md)
- [sprint-planning/sprint-91-p0-interactive-orb/sprint.md](../sprint-planning/sprint-91-p0-interactive-orb/sprint.md)

---

## 12. Matriz mínima de testes

### Produto e rotas

- `/` abre `ChatHome`.
- `/overview` abre diagnóstico.
- URL desconhecida mostra 404 recuperável.
- Todos os 22 destinos atuais continuam acessíveis.
- Refresh direto em cada rota mantém contexto válido.

### Chat

- Primeiro prompt sem workspace, com workspace e com projeto.
- Stream de deltas acumula texto sem perder caracteres.
- Thinking e tool events não duplicam após reconnect.
- Approval required bloqueia apenas o passo necessário.
- Cancel browser e cancel backend.
- Retry idempotente após timeout, 401 e disconnect.
- Resume após reload e após fechamento da janela.
- Sessão importada não é confundida com sessão do harness.

### Segurança

- Projeto fora do workspace é rejeitado.
- Ferramenta proibida por policy não executa.
- Approval exibe argumentos e escopo corretos.
- Redaction aparece no contexto e não pode ser contornada por botão sem endpoint.
- Erros não vazam segredo, token ou conteúdo sensível.

### UX e acessibilidade

- Fluxo completo por teclado.
- Focus restore em palette, modal e approval.
- `aria-live` para início, delta importante, approval, erro e conclusão.
- Labels reais para campos.
- 360px, 768px e desktop largo sem overflow incoerente.
- `prefers-reduced-motion` desativa movimento não essencial.

### Performance

- Transcript virtualizado com milhares de eventos.
- Limite de memória para stream e tool output.
- Sem polling quando a tela está oculta.
- Métricas de first delta, turn duration, tool duration e reconnect.
- Orb e grafo não degradam o chat quando estão fora da rota ativa.

---

## 13. Checklist de aceite do refactor

- [ ] `/` é um chatbot funcional e imediatamente utilizável.
- [ ] `/overview` preserva o diagnóstico operacional.
- [ ] O shell não perde o transcript após mutações.
- [ ] Workspace e projeto têm fonte única de verdade.
- [ ] O frontend tem adapter de transporte, parser de stream e eventos tipados.
- [ ] Cancelamento, retry, approval e resume funcionam.
- [ ] Histórico importado e sessões do harness são separados.
- [ ] Context inspector mostra fontes, memória, redaction e orçamento.
- [ ] A home funciona com gateway mock, backend offline e harness futuro.
- [ ] 404, loading, empty, stale, offline, unauthorized e error são estados explícitos.
- [ ] Teclado, leitor de tela, mobile e reduced motion são validados.
- [ ] A chave não fica exposta desnecessariamente no storage do navegador.
- [ ] Dashboard, harness, plugin ABI e sprints descrevem a mesma arquitetura.
- [ ] Health check completo passa antes do commit.

---

**Commits anteriores:**

- `1b8e7d7` — `feat(orbit): independent orbital motion + visual upgrade (O91-006)`
- `82630da` — `feat(ui): Hermes-inspired shell redesign — rail, topbar, command palette (S88-002/003, S89-001)`
- `8858b95` — `docs(audit): visual audit orb v2 vs HorizonX + Hermes shell redesign (2026-09-16)`

---

## 15. Pesquisa competitiva — como o mercado organiza UIs de agentes

Fontes primárias consultadas (documentação oficial, setembro de 2026):

- Cursor Agent: overview, tools, checkpoints, queued messages, plan mode, review — https://cursor.com/docs/agent/overview
- Cursor Plan Mode — https://cursor.com/docs/agent/planning
- Cursor Review — https://cursor.com/docs/agent/review
- OpenHands Agent Canvas overview — https://docs.openhands.dev/openhands/usage/agent-canvas/overview
- OpenHands Conversations (branching, goals, export, context meter) — https://docs.openhands.dev/openhands/usage/agent-canvas/conversations
- OpenHands Software Agent SDK — https://docs.openhands.dev/sdk/
- Devin Desktop Cascade — https://docs.devin.ai/desktop/cascade
- [CC] overview e common workflows — https://code.claude.com/docs/en/overview e https://code.claude.com/docs/en/common-workflows
- Manus context engineering (KV-cache, masking, filesystem-as-context, todo recitation, failure memory) — https://manus.im/blog/Context-Engineering-for-AI-Agents-Lessons-from-Building-Manus

### 15.1 O padrão convergente: uma superfície de trabalho, não 22 páginas

Todas as ferramentas maduras convergiram para a mesma estrutura, independentemente umas das outras:

| Ferramenta | Superfície principal | Estrutura |
|---|---|---|
| **Cursor Agent** | Side pane com chat + tools inline | Chat é o centro; diffs, terminal output e checkpoints aparecem **no transcript**, não em páginas separadas; Plan Mode (Shift+Tab) troca o modo do composer, não a rota |
| **OpenHands Agent Canvas** | Browser client com chat + overview panel + files drawer + commits drawer | Uma conversa = uma sessão com workspace, agent config, files, commits e automations; overview panel "peeks beside the chat"; contexto medido com meter no composer |
| **Devin/Cascade** | Painel lateral Code/Chat + terminal + workflows | Dois modos (Code executa, Chat pergunta); todo list dentro da conversa; checkpoints nomeados com revert; fila de mensagens; múltiplos agentes simultâneos |
| **[CC] Desktop** | App com Code tab + sessões lado a lado + diff visual | Mesmas sessões em CLI, IDE, desktop, web e mobile; `/resume`, branching, worktrees paralelos, background agents |
| **Manus** | Task thread com todo.md recitado + sandbox | Todo list reescrita a cada passo (atenção), filesystem como contexto, falhas mantidas no contexto, KV-cache como métrica #1 |
| **Copilot Workspace** | Task → plan → diff → PR | Plan review antes de executar; diff como artefato principal |

**A lição para o Brainiak:** nenhuma delas tem "página de memória", "página de contexto", "página de skills", "página de tech stack" e "página de eventos" como destinos separados. Tudo isso é **contexto visível dentro do workspace da conversa**: overview panel, context inspector, files drawer, commits drawer. O Brainiak tem hoje 22 páginas porque cada capacidade do backend virou uma página; o mercado prova que o caminho certo é cada capacidade virar um **painel, drawer ou seção do transcript** da superfície de trabalho.

### 15.2 Padrões concretos que o Brainiak deve copiar

1. **Composer com modos (Cursor Plan Mode, Cascade Code/Chat):** o modo troca o comportamento do turno (plan-only vs execute), não navega para outra página. O Brainiak deve ter `Plan` / `Build` / `Ask` no composer do ChatHome.
2. **Checkpoints com revert (Cursor, Cascade):** snapshot antes de mudanças significativas, restore por mensagem, separado do Git. O Brainiak já tem backup; falta o checkpoint por turno com restore inline.
3. **Fila de mensagens durante execução (Cursor, Cascade):** Enter enfileira, Cmd+Enter envia imediatamente / steer. O Brainiak deve implementar queue + steer, não apenas cancel.
4. **Branch from message (OpenHands, [CC]):** explorar outro caminho sem destruir o original; user message branch = edit-and-resend. O Brainiak deve implementar branch por mensagem.
5. **Context meter + compact manual (OpenHands):** medidor de janela de contexto no composer com preview de uso e compactação manual. O Brainiak deve mostrar tokens/contexto/usage por turno.
6. **Overview panel + files drawer + commits drawer (OpenHands):** workspace path, git state, skills, MCP servers e automations num painel ao lado do chat; arquivos em drawer com tabs; commits unificados com diff. O Brainiak deve fundir Projects/Context/Memory/Knowledge/Skills/TechStack/EventMemory nesses drawers.
7. **Todo/goal com judge (Cascade, OpenHands `/goal`):** plano visível e editável dentro da conversa, com status e score. O Brainiak deve ter goal mode com plano aprovável.
8. **Export transcript (OpenHands):** Markdown/HTML autocontido com tool details e timestamps opcionais, gerado localmente. O Brainiak deve exportar sessão para auditoria.
9. **Live activity chip (OpenHands):** "reading file…", "running command…", "Thinking" no composer durante execução. O Brainiak deve mostrar atividade atual, não apenas spinner.
10. **Approval como parte do turno (Cursor permission modes, Manus policy):** permitir/negar inline, nunca fila global separada. O ApprovalQueue atual deve virar approval inline + painel de políticas.
11. **Modos de autonomia no composer (Cursor auto-run, [CC] permission modes, OpenHands Yolo, Devin full-auto):** a liberdade do agente é um controle do turno, não uma configuração escondida. O Brainiak deve ter modos de autonomia por turno/sessão:
    - **Ask** — read-only; nenhuma mutação sem aprovação explícita.
    - **Plan** — lê e propõe plano; executa nada sem aprovação do plano.
    - **Build** — executa mutações, mas cada ação destrutiva (escrita fora do workspace, comando de terminal, rede, delete) exige approval inline; ações seguras fluem livres (allowlist por policy).
    - **Autopilot** — liberdade total dentro do escopo declarado: executa, itera em falhas e só pausa em hard-limits definidos pela policy (ex.: custo máximo, tempo máximo, arquivos fora do workspace, secrets). Sempre com: kill switch visível no composer, checkpoints automáticos antes de cada mutação, log completo no transcript e resumo de ações ao final do turno. A policy (`/policy`) é o guardrail: Autopilot sem policy configurada não pode ser ativado.
12. **Real-time awareness (Cascade):** "Continue" sem re-prompt; problemas do editor enviados ao chat. O Brainiak deve ter "attach current context" (arquivo aberto, erro do terminal, diff atual).
13. **Múltiplas sessões simultâneas (Cascade, [CC] worktrees/background agents):** dropdown de sessões paralelas com isolamento. O Brainiak deve suportar sessões paralelas por projeto/worktree.
14. **KV-cache discipline (Manus):** prefixo estável, append-only, breakpoints explícitos, tools mascaradas em vez de removidas, cache hit rate como métrica. O Brainiak já documenta isso no harness-expansion-plan; a UI deve exibir hit rate por sessão.
15. **Failure memory visível (Manus):** erros mantidos no contexto como evidência. A UI deve mostrar tentativas falhas como parte do transcript, nunca escondê-las.
16. **Skills como contexto carregado (OpenHands, Cascade memories, [CC] skills):** skills aparecem no overview panel como recursos carregados, não como página de catálogo. O Brainiak deve mostrar skills ativas por sessão.

### 15.3 O que os usuários mais valorizam e mais criticam (síntese da documentação)

O que aparece repetidamente como valorizado nas docs e changelogs:

- **Ver o agente trabalhar** (diff ao vivo, terminal output inline, activity chip) em vez de esperar um resultado final.
- **Interromper e redirecionar sem perder trabalho** (stop, steer, queue, checkpoints).
- **Revisar antes de executar** (plan mode, approval inline, diff review).
- **Retomar de onde parou** (resume, branch, sessions list, export).
- **Saber o que está no contexto** (context meter, overview de skills/MCP, workspace path visível).

O que aparece como crítica recorrente (e o Brainiak deve evitar):

- Configuração espalhada em N telas antes de poder usar (o Brainiak hoje exige Workspaces → Providers → Models → Subagents antes de qualquer tarefa).
- Aprovações fora de contexto (fila global sem ver o turno que gerou o pedido).
- Perda de estado ao navegar (exatamente o bug `key={dataRevision}`).
- Falta de visibilidade de custo/uso (sem tokens, sem cache hit rate, sem esforço).
- Histórico misturado: sessões ativas vs logs importados no mesmo lugar sem distinção.

---

## 16. Plano de consolidação das 22 páginas — reconstrução do zero

Princípio: **cada página atual deve morrer, fundir ou virar painel**. Nenhuma capacidade é perdida; todas são reposicionadas onde o usuário realmente precisa delas: dentro do workspace da conversa, em drawers, ou em superfícies de configuração/administração acessadas sob demanda.

### 16.1 Mapa de decisão página por página

| # | Página atual | Rota | Veredito | Destino na nova UI | Justificativa |
|---|---|---|---|---|---|
| 1 | System Status (Overview) | `/` | **MOVER** | `/overview` como diagnóstico; `/` vira Chat | Home técnica não pode ser a entrada do produto |
| 2 | Workspaces | `/workspaces` | **FUNDIR** | Seletor global no shell + seção em Settings/Configure | Workspace é contexto, não destino; nenhuma ferramenta de mercado tem "página de workspace" |
| 3 | Model Providers | `/providers` | **FUNDIR** | Aba "Providers" dentro da superfície **Models & Providers** (`/models`) | Provider sem modelo é detalhe de conexão; Cursor/OpenHands mostram LLM profiles num só lugar |
| 4 | Model Management | `/models` | **MANTER (reformulada)** | Superfície **Models & Providers**: catálogo, install, runtime, stack, benchmark + picker operacional para o turno | Precisa ganhar o picker de modelo/effort que alimenta o composer |
| 5 | Subagents | `/subagents` | **FUNDIR** | Aba "Agents" dentro da superfície **Automations & Agents** (com skills, hooks, schedules) + editor de arquivo como drawer | Perfis + IDE files + skills + hooks são o mesmo conceito: "capacidades do agente" |
| 6 | Context Pack | `/context-pack` | **VIRAR PAINEL** | **Context Inspector** (drawer/painel do ChatHome) | Contexto deve ser inspecionado por turno, não numa página separada; o TODO de override vira ação explícita do inspector |
| 7 | Memory Browser | `/memory` | **VIRAR PAINEL** | Aba "Memory" do Context Inspector + ação "salvar memória" no transcript | Memória é evidência do turno; OpenHands/Cascade mostram memórias como recursos carregados |
| 8 | Code Galaxy | `/galaxy` | **FUNDIR** | Modo de visualização dentro da superfície **Explore** (Galaxy / Orbit como tabs) | Duas páginas de grafo 3D separadas é redundância pura; o usuário escolhe a visualização, não a rota |
| 9 | Orbit | `/orbit` | **FUNDIR** | Modo de visualização dentro da superfície **Explore** + mini-orb como widget de contexto no chat | Manter o diferencial visual do orb, mas como visualização, não como página isolada |
| 10 | Projects | `/projects` | **VIRAR PAINEL** | Seletor de projeto no shell + seção "Projects" no overview da conversa | Projeto é escopo do turno; discover/confirm vira ação do seletor, não página |
| 11 | Conversations | `/conversations` | **RENOMEAR/REPOSICIONAR** | **History** (histórico importado do VS Code, somente leitura + busca) separada das sessões ativas | Nome atual colide com o chat; deve ficar claro que é arquivo, não conversa ativa |
| 12 | Skills | `/skills` | **FUNDIR** | Aba "Skills" em **Automations & Agents** + badge de skills carregadas no overview da conversa | Skills são recursos do turno, não destino de navegação |
| 13 | Event Memory | `/event-memory` | **VIRAR PAINEL** | Aba "Events" do Context Inspector / timeline do turno | Eventos são o log do turno; fora do turno perdem o sentido |
| 14 | Knowledge | `/knowledge` | **VIRAR PAINEL** | Aba "Knowledge" do Context Inspector + criação via ação do transcript | Fatos são evidência persistente; o deep-link da busca deve funcionar (hoje quebrado) |
| 15 | Tech Stack | `/tech-stack` | **VIRAR PAINEL** | Seção "Stack" no overview da conversa (linguagens, frameworks, deps) | Stack é contexto estático do projeto, não tarefa |
| 16 | Approval Queue | `/approval-queue` | **DISSOLVER** | Approval **inline no transcript** + regras em **Policy** | Fila global fora do turno é o anti-padrão que o mercado abandonou; aprovação pertence ao turno que a gerou |
| 17 | Backup | `/backup` | **FUNDIR** | Seção "Recovery" em **Operate** (backup + checkpoints por turno + restore) + checkpoint inline no transcript | Backup global + checkpoint por turno são o mesmo conceito em granularidades diferentes |
| 18 | Audit | `/audit` | **FUNDIR** | Aba "Diagnostics" em **Operate** (audit trail + doctor + dedup com confirmação + export CSV) | Auditoria e diagnóstico são a mesma tarefa: "o que aconteceu e está saudável?" |
| 19 | Security | `/security` | **FUNDIR** | Seção "Security" em **Operate** ou Settings (senha, protection levels, redaction policy) | Segurança local não justifica página própria; é configuração com status |
| 20 | Policy | `/policy` | **MANTER (reformulada)** | Superfície **Policy & Approvals**: regras, teste com workspace real, histórico de decisões por turno | É o trust boundary do produto; merece superfície própria, mas com teste real e decisões vinculadas a turnos |
| 21 | Gateway Metrics | `/gateway-metrics` | **FUNDIR** | Aba "Metrics" em **Operate** (requests, tools, routing, models, providers, redactions, errors, usage/custo por sessão) + usage inline no chat | Métricas são observabilidade da mesma operação; `Promise.allSettled` parcial vira painéis com estado stale explícito |
| 22 | Settings | `/settings` | **MANTER (reformulada)** | Superfície **Settings**: API key com onboarding, startup, tray, backup schedule, senha, telemetria, idioma, tema | Configuração global continua existindo, mas com onboarding guiado em vez de formulário solto |

### 16.2 A nova IA: 7 superfícies em vez de 22 páginas

| Superfície | Rota | Conteúdo consolidado | Páginas antigas absorvidas |
|---|---|---|---|
| **Chat** | `/` | Composer com modos (Ask/Plan/Build/Autopilot), transcript, thinking, tool activity, approval inline, checkpoints, branch, queue/steer, context inspector, session rail, history importada (link) | Conversations (ativa), Context Pack, Memory, Knowledge, Event Memory, Tech Stack (como painéis), Approval Queue (dissolvida no transcript) |
| **Explore** | `/explore` | Galaxy e Orbit como modos de visualização (tabs), busca global funcional, arquivos/símbolos com deep-link real | Code Galaxy, Orbit, parte de Knowledge (busca) |
| **Projects** | `/projects` | Seletor + discover/confirm + overview por projeto (stack, arquivos, sessões recentes) | Projects (reformulada como hub, não formulário) |
| **Automations & Agents** | `/agents` | Subagents, skills, hooks, schedules/routines, MCP servers, workflows | Subagents, Skills |
| **Models & Providers** | `/models` | Providers, catálogo, install, runtime, stacks, benchmarks + picker operacional | Model Providers, Model Management |
| **Policy & Approvals** | `/policy` | Regras, teste com workspace real, histórico de decisões por turno | Policy, Approval Queue (regras; aprovações viram inline) |
| **Operate** | `/operate` | System status (ex-Overview), diagnostics/doctor, audit trail, backup + checkpoints, security, metrics/usage | Overview, Audit, Backup, Security, Gateway Metrics |
| **Settings** | `/settings` | Key, startup, tray, backup schedule, senha, telemetria, idioma, tema, onboarding | Settings (com onboarding) |
| **History** | `/history` | Conversas importadas do VS Code (somente leitura, busca, export) | Conversations (renomeada, sem ambiguidade com chat) |

Total: **9 rotas** (incluindo `/history`), contra 22 atuais. Cada rota tem um propósito de tarefa distinto; nenhum par de rotas responde à mesma pergunta do usuário.

### 16.3 Regras de consolidação aplicadas

1. **Contexto não é destino.** Workspace, projeto, memória, knowledge, eventos, stack e skills vivem no turno, não em rotas.
2. **Configuração agrupa por decisão.** Providers+models, subagents+skills+hooks, backup+checkpoints, audit+doctor+metrics: o usuário decide uma coisa só em cada superfície.
3. **Aprovação pertence ao turno.** Nada de fila global; regras em Policy, decisões no transcript.
4. **Visualização é modo, não página.** Galaxy/Orbit são tabs do Explore e widgets do chat.
5. **Histórico importado não é sessão.** `/history` é arquivo; sessões ativas vivem no Chat.
6. **Toda superfície nova nasce com estados explícitos.** Loading por etapa, empty com ação, error com request ID e retry, offline, stale, unauthorized, permission denied.
7. **Toda remoção tem redirect.** Rotas antigas redirecionam para a superfície sucessora por pelo menos duas releases, com banner de migração.

### 16.4 O que pode ser apagado sem substituto

- **Approval Queue como página** (`ApprovalQueue.tsx`): conceito dissolvido; manter apenas o endpoint e o painel de regras.
- **Página separada de Tech Stack como destino**: vira seção estática do overview da conversa; a rota pode redirecionar para `/projects`.
- **Model Providers como rota isolada**: redireciona para `/models` (aba Providers).
- **Wildcard que renderiza Overview para qualquer URL**: substituído por 404 real com sugestões e link para o Chat.
- **Seletores locais de workspace duplicados** (`useWorkspaceSelector` com 4+ chaves): apagados quando o contexto global único existir; o hook vira fachada ou é removido.
- **Botão Override de redaction sem endpoint** (`ContextPackPage`): removido até o endpoint existir; nunca exibir ação sem backend.
- **Polling invisível** (2s approvals, 10s metrics, 1s model progress sem indicador): substituído por refresh sob demanda + SSE/polling visível com estado e pausa quando oculto.

---

## 17. Arquitetura da UI reconstruída do zero

### 17.1 Princípios (extraídos da pesquisa + gaps locais)

1. **Uma superfície de trabalho, painéis sob demanda.** Chat no centro; contexto, arquivos, commits, métricas e diagnósticos em drawers/painéis, nunca em rotas paralelas.
2. **Modo no composer, não na rota.** Ask / Plan / Build trocam o comportamento do turno (Cursor Plan Mode, Cascade Code/Chat).
3. **Tudo que o agente faz é visível no transcript.** Diffs, terminal, tool calls, thinking, erros, checkpoints, approvals (Cursor, OpenHands, Cascade).
4. **Nada se perde.** Checkpoints com revert, branch por mensagem, resume por sequence, export local (Cursor, OpenHands, Cascade, [CC]).
5. **Contexto é explícito e mensurável.** Meter de contexto, overview de skills/MCP, workspace path, hit rate de cache, uso por turno (OpenHands, Manus).
6. **Aprovação é decisão do turno.** Inline, com argumentos e escopo, vinculada a policy (Cursor, Manus).
7. **Falhas são evidência.** Mantidas no transcript, com retry e correção (Manus "Keep the Wrong Stuff In").
8. **Configuração antes do valor é fracasso de ativação.** Primeira tarefa em <60s, com estados degradados graciosos.
9. **Toda ação tem feedback e correlação.** Request ID, turno, sequência, retry idempotente, erro com recuperação.
10. **Acessibilidade e responsividade são estruturais.** Teclado completo, focus restore, live regions, 360px funcional, reduced motion real.

### 17.2 Layout da nova UI

```text
┌──────────────────────────────────────────────────────────────┐
│ TopBar: workspace · projeto · modelo/effort · harness status │
│         search · palette (Ctrl+K) · theme · user             │
├────────┬───────────────────────────────────┬─────────────────┤
│ Rail   │  Chat / superfície ativa          │ Inspector       │
│ (ícones│  (transcript dominante)           │ (drawer:        │
│ + labels│                                   │  contexto,      │
│ 7 surf.)│  Composer fixo (modos+anexos)     │  arquivos,      │
│        │                                   │  commits,       │
│ Sessions│                                  │  métricas)      │
│ (mini) │                                   │                 │
└────────┴───────────────────────────────────┴─────────────────┘
```

- **Rail esquerda:** 7–9 superfícies com ícones + labels, badge de approval pendente em Policy, status dot em Operate.
- **Coluna de sessões** (dentro do Chat ou colapsável): nova sessão, recentes, history importada, busca de sessões.
- **Transcript dominante:** mensagens, thinking colapsável, tool activity expansível, diffs inline, terminal output inline, checkpoints com revert, approvals inline, erros com retry, branch por mensagem, export.
- **Inspector direito (drawer):** tabs Contexto / Arquivos / Commits / Métricas do turno; em mobile vira bottom sheet.
- **Composer fixo:** textarea com @-mentions (arquivos, memórias, skills), seletor de modo, seletor de modelo, context meter, queue/steer, send/cancel.

### 17.3 Componentes novos necessários

| Componente | Origem da ideia | Substitui |
|---|---|---|
| `ChatWorkspace` (layout chat+inspector) | OpenHands Agent Canvas | `App.tsx` main genérico |
| `SessionRail` | Cascade, [CC] | Parte de ConversationsPage |
| `Transcript` virtualizado | OpenHands, Manus threads | Leitor de mensagens de ConversationsPage |
| `ThinkingBlock` colapsável | OpenHands, [CC] | Nada (novo) |
| `ToolActivity` expansível | Cursor, Cascade | Nada (novo) |
| `DiffBlock` inline | Cursor, OpenHands commits drawer | Nada (novo) |
| `TerminalBlock` inline | Cursor, Cascade terminal | TerminalPanel flutuante |
| `ApprovalCard` inline | Cursor permissions, Manus policy | ApprovalQueue.tsx |
| `CheckpointRow` com revert | Cursor, Cascade | Parte de BackupPage |
| `ContextMeter` | OpenHands context meter | Nada (novo) |
| `ContextInspector` (tabs) | OpenHands overview panel | ContextPack/Memory/Knowledge/Events/TechStack pages |
| `FilesDrawer` com tabs | OpenHands files view | Parte de SubagentsPage (IDE files) |
| `CommitsDrawer` unificado | OpenHands commits drawer | Nada (novo; usa git local) |
| `GoalPanel` (plano aprovável) | Cascade todos, OpenHands /goal | Nada (novo) |
| `QueueBar` (mensagens enfileiradas) | Cursor, Cascade | Nada (novo) |
| `BranchMenu` por mensagem | OpenHands, [CC] | Nada (novo) |
| `ExportMenu` (md/html) | OpenHands | Parte de AuditPage (CSV) |
| `ModelPicker` operacional | Cursor, Cascade, OpenHands LLM profiles | Parte de ModelManagementPage |
| `OnboardingWizard` | Lacuna local (P1-06) | Initialization Sequence do Overview |

### 17.4 Design tokens e sistema

> **STATUS (S95-005): IMPLEMENTADO em S92–S95** (commits `a984f35`…`02c14f8`,
> branch `main`). O mapa de tokens Hermes→shadcn vive em
> `apps/dashboard/src/styles/shadcn-theme.css`; a fronteira de componentes e o
> contrato de estilo estão em `docs/tailwind-migration.md`. Os tokens de turno
> (`--turn-*`), diff (`--diff-*`) e densidade são da fase de reconstrução do
> Chat (S96+) e ainda não existem.

- Manter OKLCH e o par `--bg`/`--surface`/`--rail` (já validado no redesign Hermes). ✅ mapeado para shadcn em S92-002.
- Adicionar tokens semânticos de turno: `--turn-user`, `--turn-assistant`, `--turn-tool`, `--turn-error`, `--turn-approval`, `--turn-thinking`.
- Adicionar tokens de diff: `--diff-add`, `--diff-del`, `--diff-hunk`.
- Adicionar densidade: `--density-comfortable` / `--density-compact` (transcript longo precisa de modo compacto).
- Tipografia: mono para código/diffs/terminal/IDs; sans para prosa; escala ≥1.25 entre níveis.
- Motion: ease-out exponencial, 120–200ms micro, 250–350ms drawers; tudo atrás de `prefers-reduced-motion`.
- Banhos absolutos (skill impeccable): sem side-stripe >1px como acento, sem gradient text, sem glass decorativo, sem hero-metric clichê, sem grids de cards idênticos, sem modal como primeira opção (approval inline, não modal).

### 17.5 Migração: strangler fig por superfície

1. Construir `ChatTransport` + fixtures mock primeiro (sem UI nova).
2. Construir Chat com adapter mock; rotas antigas intactas.
3. Migrar Explore (Galaxy+Orbit fundidos) com redirects de `/galaxy` e `/orbit`.
4. Migrar Models & Providers com redirect de `/providers`.
5. Migrar Automations & Agents com redirect de `/skills`.
6. Dissolver Approval Queue: approval inline + Policy reformulada.
7. Migrar Operate com redirects de `/audit`, `/backup`, `/security`, `/gateway-metrics` (mantém endpoints, muda a UI).
8. Renomear Conversations → History com redirect de `/conversations`.
9. Mover Overview → `/overview`, `/` vira Chat, wildcard vira 404.
10. Remover páginas antigas e seletores duplicados quando cada sucessora atingir paridade + testes.

Cada etapa: health check verde, testes da matriz (seção 12), redirect com banner, duas releases de compatibilidade.

---

## 18. Checklist de aceite da reconstrução (substitui a seção 13 para o escopo total)

- [ ] `/` é o workspace conversacional; `/overview` é diagnóstico; 404 real existe.
- [ ] 9 rotas no máximo; redirects das 13 rotas removidas/fundidas funcionam.
- [ ] Transcript mostra texto, thinking, tools, diffs, terminal, checkpoints, approvals, erros e branch.
- [ ] Composer tem modos Ask/Plan/Build/Autopilot, @-mentions, model picker, context meter, queue/steer, send/cancel.
- [ ] Autopilot só ativa com policy configurada; kill switch, checkpoint por mutação e log completo visíveis.
- [ ] Context inspector cobre fontes, memórias, knowledge, eventos, stack, redactions e orçamento.
- [ ] Approval é inline e vinculada a turno+argumentos+policy; fila global não existe como página.
- [ ] Checkpoints com revert por mensagem; branch por mensagem; resume por sequence; export md/html.
- [ ] Sessões paralelas isoladas; history importada separada e claramente rotulada.
- [ ] Workspace/projeto/modelo/effort únicos e validados; projeto fora do workspace é rejeitado.
- [ ] Erros estruturados com request ID, etapa, causa e recuperação; retry idempotente; cancel em duas camadas.
- [ ] Uso por turno (tokens, custo, cache hit rate, duração, first delta) visível e exportável.
- [ ] Teclado completo, focus restore, live regions, labels reais, 360px funcional, reduced motion.
- [ ] i18n pt-BR/en real no shell e nas superfícies novas; `lang` acompanha a preferência.
- [ ] Health check completo verde; matriz de testes da seção 12 passando.
- [ ] Docs (dashboard, harness, plugin ABI, sprints) descrevem a mesma arquitetura implementada.

---

## 19. Conclusão da reconstrução

O orb v2 resolveu o gap visual original de movimento independente e o shell Hermes melhorou a presença do produto. Mas a pesquisa competitiva deixa claro que o próximo salto não é cosmético nem incremental: **todas as ferramentas maduras reconstruíram suas UIs em torno de uma única superfície de trabalho conversacional**, e o Brainiak ainda organiza cada capacidade do backend como uma página isolada.

A reconstrução proposta reduz 22 páginas a 9 superfícies sem perder nenhuma capacidade: contexto vira inspector, aprovações viram inline, visualizações viram modos, configuração agrupa por decisão e histórico importado separa-se de sessão ativa. A ordem de execução protege o usuário em cada etapa — contrato, chat, estado único, transporte, sessões, ferramentas, UX, harness e só então o view-host — com redirects e duas releases de compatibilidade por superfície removida.

O resultado alvo é um produto onde a primeira tarefa leva menos de 60 segundos, todo turno mostra contexto, ferramentas, custo e aprovações, nada se perde (checkpoints, branch, resume, export) e a outra branch do harness pode ser conectada trocando apenas o adapter, sem reescrever a UI.

**Commits anteriores:**

- `1b8e7d7` — `feat(orbit): independent orbital motion + visual upgrade (O91-006)`
- `82630da` — `feat(ui): Hermes-inspired shell redesign — rail, topbar, command palette (S88-002/003, S89-001)`
- `8858b95` — `docs(audit): visual audit orb v2 vs HorizonX + Hermes shell redesign (2026-09-16)`
