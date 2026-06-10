# 🧠 Brainiak MCP: Master Implementation & Priority Roadmap (v0.x)

**Data**: 2026-06-10
**Propósito**: Consolidar o planeamento atual de desenvolvimento (das Sprints 13 a 18) com a visão *State of the Art (SOTA)* de um "Agentic Control Plane" focado em AST e Grafos (LSIF). 

Este roadmap alinha melhorias de robustez sistémica e de segurança da aplicação base (Rust) com a criação de ferramentas modernas, que resolvem os gargalos cognitivos intrínsecos dos LLMs.

---

## 🎯 Abordagem de Reestruturação das Prioridades

A integração da infraestrutura de "Skeletonization" (Mapas de Esqueletos), edições com Árvore de Sintaxe Abstrata (AST) e "Reflexion Feedback" redefine o que é primário no desenvolvimento. A fundação deve suportar essas Interfaces Computacionais para Agentes (ACI) antes das evoluções periféricas.

---

## 🚀 O Roadmap Priorizado

### 🔴 FASE 1: O Núcleo SOTA Agentic & LSIF (Novo Core - Prioridade Máxima)
*Esta fase incorpora os vetores de vanguarda que vão eliminar falhas de LLMs baseados em processamento de "unified diffs", adotando ferramentas de refatoração estrutural com árvore semântica.*

*   **1.1 Integração de AST (`tree-sitter`):**
    *   Fazer bind do `tree-sitter` em Rust para a linguagem principal dos workspaces do usuário.
    *   **Criar nova tool `outline_module`** (Skeletonization): Retornar assinaturas e interfaces (omite implementações) em vez da tool antiga clássica de `read_file` pura, mitigando a inflação de contexto ("Lost in the Middle").
*   **1.2 AST-Node Patching Engine (O Fim dos Unified Diffs):**
    *   Criar ferramentas avançadas para aplicação de alterações diretas: `replace_ast_node`, `insert_class_method`.
    *   O agente aponta a modificação pelo "Nó lógico" e não pelas linhas instáveis.
*   **1.3 Parsers JSON para Ciclo Reflexivo (Self-Healing):**
    *   Capturar resultados de formatters, tests e compiladores via CLI e converter o stream ANSI não-estruturado para JSON de diagnóstico que o `Brainiak Troubleshooter` consiga ingerir e reparar nativamente.
*   **1.4 Navegação via Compilador (SCIP / LSIF):**
    *   Introduzir a geração de grafos de dependência e ferramentas LSP como `find_symbol_references()`, exterminando a imprecisão semântica de falsos-positivos provocada hoje em dia por RAG e buscas textuais.
*   **1.5 File-Watcher Watchdog & Indexação Incremental em Real-Time:**
    *   Substituir a re-indexação de workspace "all-or-nothing". O Brainiak deve usar um *filesystem watcher* (crate `notify`) ou escutar eventos do LSP `textDocument/didChange`.
    *   A beleza da Árvore de Sintaxe (`tree-sitter`) é que ela tem **parsing incremental em milissegundos**. O Brainiak apenas invalida e reconstrói o nó do índice AST e SCIP exato que sofreu a modificação. O Agente e o Workspace Index mantêm-se **sempre sincronizados sem onerações de CPU**.
*   **1.6 Output 100% JSON (Universal Agent-First Responses):**
    *   Mapear **todas** as respostas das ferramentas do Brainiak (Search, Read, Patch, Orientations, etc.) para devolverem *estritamente* cargas úteis em formato JSON. Para os modelos LLM que operam as tools, fazer parsing de um payload `{ "status": "success", "data": [...] }` extermina as alucinações e os erros de leitura sobre plain text.

---

### 🟡 FASE 2: Modularização, Branch-Aware Delta Indexing & Security (Base das Sprints 13 e 14)
*Preparar a casa de máquina na conversão do código em Rust.*

*   **2.1 Modularização do God Crate (`Sprint 13`):**
    *   Partir o `lib.rs` (com 22 tools alocadas em match patterns) usando uma tipologia de `ToolRegistry`.
*   **2.1.B Hierarquia "Git-Branch Aware" c/ Deduplicação e Delta Nodes:**
    *   A database SQLite precisa isolar grafos LSIF AST numa hierarquia de schema: `(workspace_id, project_id, branch_name)`.
    *   **A Abordagem Otimizada:** Como 99% dos arquivos são iguais entre branches, o index **não duplica** os nodes. O sistema reutiliza blocos AST (Conceptos de Content-Addressable Storage, como o Git faz internamente baseando-se por Hash). Os "Nós" ganham "Tags" com os nomes das branches em que são válidos.
    *   **Deltas:** A *branch principal* (`main`) é sempre o Node Base ("Source of Truth"). Somente as divergências (deltas) criam nós derivados nas *feature-branches*. Isso salva **fração extrema de I/O, storage no Disco** e agiliza massivamente o recálculo do Watchdog.
*   **2.2 Stdio Authentication (`Sprint 14`):**
    *   Adicionar chaves de proteção na layer Stdio para barrar a invocação externa dos novos agentes locais, prevenindo abuso das chaves BYOK de forma silenciosa e protegendo os prompts.
*   **2.3 Content Egress Gateway & Sanitização (`Sprint 14`):**
    *   Implementação de filtros Regex avançados e detecção PII para blindar dados antes que ferramentas como o `prepare_context_pack` transportem dados para os brokers remotos abertos.

---

### 🟢 FASE 3: AI Infra & Data Governance (Base das Sprints 15 e 16)
*Lidar com a maturação e integridade dos vetores, memória interativa e segurança de dados do repositório.*

*   **3.1 Implementação Rápida de ONNX Embeddings (`Sprint 16`):**
    *   Descartar definitivamente os "Stubs" de Vetores/bitNet e ligar processos ANN Vector Indexs para suportar eficientemente as conexões persistentes de memória através do Workspace. Fazer enforcement numétrico e restrito do *Token Budget*.
*   **3.2 Camada de Governança (`Sprint 15`):**
    *   Introduzir tipagem para Níveis de Sensibilidade (`SensitivityLevel`).
    *   Aplicar ciclo de Retenção de Memória Persistente e "Consent Flow" onde necessário de forma transparente na Base de Dados interna.

---

### 🔵 FASE 4: Documentação Estrutural (Base da Sprint 18)
*Nivelamento do produto local.*

*   **4.1 Versionamento e Documentação Técnica (`Sprint 18`):**
    *   Com a nova ACI, as 22+ ferramentas modulares baseadas em AST precisam ver as suas `schemas` output refletidas em Rust doc e `CHANGELOG`.
    *   Normalizar as discrepâncias entre a versão "Alpha.1" esquecida em headers da base do repositório e o status atual da v0.3.x.
    *   Elaborar documentação de APIs baseados na API REST / JsonRpc atualizados.

---

## 📈 Tese de Alocação (Next Steps)
Para a equipa executar, recomendamos **bloquear a refatoração do diff engine imediatamente** e começar com a integração do `tree-sitter` (A Fase 1 deste doc). Uma vez que as tools `outline` e `node patch` funcionem de facto, tudo o que o Brainiak faz saltará de eficácia de um Agente Junior de IA para um **Arquiteto Automático**. Paralelamente, o time dividirá o peso com a Fase 2, desacoplando e limpando o roteamento modular (`Sprint 13`) em Rust.