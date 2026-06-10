# 🧠 Brainiak MCP: Evolução para um "Agentic Control Plane" de Classe Empresarial

**Documento de Arquitetura e Visão Estratégica (Estado da Arte: 2024-2026)**
**Propósito:** Mapear a transição do Brainiak de um automatizador básico de I/O para um Servidor de Contexto Estrutural e Semântico Determinístico.

---

## 🚀 Sumário Executivo

A atual geração de Agentes Autônomos de Software (como Devin, SWE-Agent, Aider e extensões avançadas do VS Code) expôs um gargalo crítico na forma como Modelos de Linguagem (LLMs) interagem com codebases locais: **LLMs são excelentes em raciocinar sobre código, mas terríveis em manipular texto puro e terminais não-estruturados.**

Atualmente, o Brainiak provou o seu valor dividindo tarefas entre *Explorer*, *Coder* e *Troubleshooter*. No entanto, as ferramentas underlying (diffs de texto, buscas vetoriais, leitura de terminal cru) impõem uma "Barreira de Fricção Cognitiva" aos LLMs. 

Para elevar o Brainiak à categoria de **Control Plane SOTA (State of the Art)**, a arquitetura deve evoluir para uma **Agent-Computer Interface (ACI)** estruturada. O agente não deve interagir com "texto", mas sim com a Árvore de Sintaxe (AST) e o Grafo do Compilador (LSP/LSIF).

---

## 🛠️ 1. Edição de Código Baseada em AST (Fim dos Unified Diffs)

### 🔴 O Problema: Falência Espacial dos LLMs
Atualmente, as ferramentas exigem que o agente submeta *Unified Diffs* ou substituições exatas via string (Regex/Grep). LLMs operam sobre *tokens* (sub-palavras) unidimensionais e não possuem percepção espacial precisa. Ficam confusos com espaços em branco invisíveis, CRLF vs LF, e frequentemente perdem a conta de linhas em ficheiros grandes.
Isto gera loops infinitos de `File edit failed: context mismatch`.

### 🟢 A Solução MCP: ACI Orientada a Nós (Node-Oriented Patching)
O Brainiak MCP deve implementar manipulação via **Árvore de Sintaxe Abstrata (AST)** usando a biblioteca Rust [tree-sitter](https://tree-sitter.github.io/tree-sitter/).
Em vez de pedir para mudar linhas, o Brainiak expõe ferramentas estruturais:
*   `replace_ast_node(file_path, node_type="function_declaration", node_name="authenticate", new_code="..." )`
*   `insert_class_method(file_path, class_name="UserController", method_code="..." )`

O Brainiak (usando Rust) encarrega-se da análise sintática, localiza o nó exato e faz o "splice" no código, mantendo a formatação original do repositório.

### 📚 Estado da Arte & Referências Científicas
*   **SWE-Agent (Princeton University, 2024):** O artigo revolucionário *"SWE-agent: Agent-Computer Interfaces for Software Engineering"* prova matematicamente que retirar a obrigação do LLM de calcular linhas e dar-lhes uma "ACI estrutural" elevou o sucesso nos benchmarks de repositórios reais (SWE-bench) de 3% para 12.4%.
*   **GritQL / AST-Grep:** [ast-grep](https://ast-grep.github.io/) (uma CLI escrita em Rust) é o padrão ouro atual. O Brainiak poderia encapsular o motor do `ast-grep` por trás de ferramentas MCP.

---

## 🗺️ 2. "Skeletonization" e Contexto Holográfico (Mapas de Repositório)

### 🔴 O Problema: Lotação de Janela de Contexto (*Lost in the Middle*)
Para um agente entender como interagir com um módulo de 5.000 linhas, ele atualmente usa o `read_file`. O LLM é obrigado a ingerir lógica de negócio irrelevante, o que consome tokens, aumenta custos exponencialmente, e degrada a capacidade do modelo de seguir as *system instructions* (efeito de diluição de atenção).

### 🟢 A Solução MCP: Visão Raio-X por Demanda
O Brainiak deve gerar "Mapas de Repositório" e "Esqueletos de Código".
Usando `tree-sitter`, a tool `outline_module(file_path)` retornaria apenas:
1.  Imports
2.  Assinaturas de Classes (Propriedades e Nomes)
3.  Assinaturas de Funções + JSDoc/Docstrings (sem o bloco de execução).
*Módulos gigantes tornam-se mapas de 100 linhas perfeitamente compreensíveis.*

### 📚 Estado da Arte & Referências Científicas
*   **Aider (Repo Map):** O [Aider](https://aider.chat/) (um dos mais famosos AI coding assistants de terminal) usa "Repository Maps" baseados em grafos de tags e *tree-sitter*. É o segredo da sua capacidade de refatoração em larga escala.
*   **RepoCoder (Microsoft Research):** O artigo *"RepoCoder: Repository-Level Code Completion Through Iterative Retrieval and Generation"* valida que fornecer ao LLM "esqueletos" iterativamente supera o RAG clássico empilhado.

---

## 🕸️ 3. Navegação Determinística: LSIF e SCIP (Além do Semantic Search)

### 🔴 O Problema: Alucinações do Semantic/Vector RAG em Código
Atualmente, o `semantic_search` do Brainiak procura código pelo seu *embedding* (significado semântico). Em código, isto é perigoso: nomes similares geram falsos positivos, enquanto dependências ocultas não partilham embeddings próximos. O código não é literatura semântica; é um **Grafo Direcionado Determinístico**.

### 🟢 A Solução MCP: Inteligência de Compilador (SCIP / LSIF)
O Brainiak MCP deve adotar o protocolo SCIP (Semantic Code Intelligence Protocol) ou LSIF. Implementando um backend baseado em LSP (Language Server Protocol), o Brainiak ganha inteligência de compilador nativa e exporta as ferramentas:
*   `find_symbol_references(symbol_uri)`: "Diga-me exatemente todas as vezes que esta função é chamada em TODO o projeto".
*   `get_type_definition(symbol)`: "Aonde esta Interface está tipada?"

### 📚 Estado da Arte & Referências Científicas
*   **Sourcegraph SCIP:** [Semantic Code Intelligence Protocol (SCIP)](https://github.com/sourcegraph/scip). É o motor por trás do Sourcegraph Cody, garantindo 100% de exatidão nas referências cruzadas sem "adivinhação de LLM".
*   **GraphRAG para Código:** Estudos sobre `Code Property Graphs (CPGs)` aplicados a LLMs demonstram que as soluções limitadas apenas a vetores têm falha inerente na compreensão de Herança e Interfaces.

---

## 🔄 4. Ciclo "Self-Healing": Feedback Estruturado (Reflexion Model)

### 🔴 O Problema: A Parede de Ruído do Terminal
Quando o `Brainiak Troubleshooter` executa testes testando um patch recém-aplicado, o `run_in_terminal` ou execuções via subprocesso do Rust devolvem *streams de texto* massivos. Códigos ANSI (cores), barras de progresso, e warnings emaranhados sufocam o raciocínio do modelo.

### 🟢 A Solução MCP: Parsers Nativos para Feedback de Compilador
O Brainiak deve interceptar as chamadas a ferramentas de *Health Checks* (ex: O linter, cargo, tsc, pytest) ativando flags JSON (ex: `cargo check --message-format=json`, `tsc --build --json`), limpar os payloads inúteis e entregar ao LLM apenas diagnósticos estrurados:
```json
// O LLM Recebe isto diretamente no `run_health_checks`
{
  "status": "failed",
  "diagnostics": [
    {"file": "src/auth.ts", "line": 56, "severity": "error", "message": "Property 'jwt' does not exist on type 'User'"}
  ]
}
```

### 📚 Estado da Arte & Referências Científicas
*   **Framework Reflexion:** (Shinn et al.). Agentes só conseguem atingir autonomia (Self-Healing) com elevada taxa de sucesso se tiverem "Verbal Reinforcement" preciso. Sem parsers, a reflexão perde-se nos logs do terminal. [Reflexion Paper (arXiv)](https://arxiv.org/abs/2303.11366)

---

## 🎯 Conclusão e Roadmap Recomendado (MVP Focado em Rust)

O servidor Brainiak MCP deve focar os próximos esforços de Rust em abraçar a **Crate `tree-sitter`**. 

**Milestone 1:**
1. Integrar bindings Rust do `tree-sitter` para a linguagem primária do repositório alvo do usuário (TS/JS, Python etc).
2. Lançar o **AST Outline Tool**: Primeira vitória colossal que economizará 80% do token budget do Brainiak Explorer.
3. Lançar o **AST Replacement Patch Tool**: Eliminar a dor dos diffs quebrados do Brainiak Coder.

**Milestone 2:**
1. Wrapper do LSIF/SCIP indexer (Rodar um CLI do SCIP por baixo do Brainiak).
2. Construir APIs MCP de `find_references` reais substituindo as buscas string-matching primitivas.

Implementar estas diretrizes posicionará o protocolo MCP do Brainiak e a experiência de agentes locais do VS Code na fronteira da evolução tecnológica global.