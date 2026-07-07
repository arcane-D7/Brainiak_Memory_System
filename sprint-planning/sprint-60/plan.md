# Sprint 60: MCP Tools 5-Star Quality — Compiler Parser, Search Richness & Memory Optimization

> **Date:** 2026-07-07
> **Sprint:** 60
> **Theme:** Levar todas as 25 MCP tools de 3.5/5 para 5/5 estrelas + resolver o pico de 12GB RAM durante indexação
> **Duration:** 3 weeks
> **Dependencies:** Sprint 59 (MCP Tools Quality — Serialization, Indexing & Persistence)
> **Status:** 📌 Active
> **Audit Reference:** `audits/mcp-tools-quality-report.md`

---

## 1. Executive Summary

O quality report de 2026-07-07 testou todas as 25 MCP tools registradas e encontrou:
- **10 tools** com qualidade Excellent (⭐⭐⭐⭐⭐)
- **8 tools** com qualidade Good (⭐⭐⭐⭐)
- **5 tools** com qualidade Needs Improvement (⭐⭐⭐)
- **2 tools** com qualidade Poor (⭐⭐)

Score geral: **3.5/5**. Meta deste sprint: **5.0/5**.

Além disso, durante a execução dos testes o VS Code travou completamente. O MCP server atingiu **12GB de RAM e 20% de CPU**. A investigação identificou:

1. **Index de 11.19 MB** serializado/desserializado por JSON (sem bincode/msgpack)
2. **`read_to_string()` sem limite de tamanho** — arquivos de 100MB+ são carregados inteiros na memória
3. **Mutex lock por arquivo** durante indexação paralela — serializa rayon workers
4. **`file_hashes.json` de 8.7 MB** — cache de hashes + símbolos + imports em JSON texto
5. **Clones desnecessários** — `path.clone()` e `file_symbols.clone()` em cada iteração
6. **`search_workspace`** constrói `all_docs: Vec` do zero a cada chamada (BM25 cache morto)
7. **`compute_embeddings()`** lê todos os arquivos novamente (quando habilitado)

Este sprint resolve **ambos** os problemas: qualidade das tools E performance/memória.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Gap |
|---|------|-----|-----------|
| 1 | `parse_compiler_output` extrai file/line/column do Rust | 100% dos diagnósticos com file+line+column preenchidos | P0 Critical |
| 2 | `search_workspace` retorna campos completos | `query`, `elapsed_ms`, `results_truncated`, `match_preview`, `line` | P0 Critical |
| 3 | `find_symbol_references` encontra call sites reais | >0 referências além da definição | P0 Critical |
| 4 | `search_global_knowledge` retorna resultados | `query`, `total`, `search_method` preenchidos | P0 Critical |
| 5 | `get_related_tests` count correto + matching tighter | `test_count` == `test_functions.len()` | P0 Critical |
| 6 | `search_workspace_memory` summary como objeto | `summary` é JSON object, não string | P1 Medium |
| 7 | `list_subagents` profile populado | `profile` contém model, tools, system_prompt | P1 Medium |
| 8 | `get_workspace_orientation` language detectado | `language` preenchido por projeto | P1 Medium |
| 9 | `find_file_by_intent` scores diferenciados + snippets | Scores variam, snippet não-null | P1 Medium |
| 10 | UNC path cleanup em todas as tools | Paths sem `\\?\` prefix | P1 Medium |
| 11 | `terminal_list` data como objeto | `{ sessions: [...] }` | P2 Consistency |
| 12 | Parameter naming consistente | `file_path` em todo lugar | P2 Consistency |
| 13 | Reduzir pico de RAM de 12GB para <2GB | Memory profiling antes/depois | Performance |
| 14 | Index serialization binária (bincode) | index.json → index.bin (bincode) | Performance |
| 15 | BM25 cache reativado | `search_workspace` reusa cache em memória | Performance |

---

## 3. Technical Specs

---

### QT-6001: Rewrite `parse_compiler_output` Rust parser

**Files:** `crates/brainiak-mcp/src/tools/tasks.rs`
**Problem:** O parser não extrai file/line/column do output do rustc/cargo. O regex `^\s*-->\s+(.+):(\d+):(\d+)` só olha `lines[i+1]`, mas o Rust coloca uma linha `|` entre o header e o `-->`. O `tool` é "unknown" porque o auto-detect não identifica rustc.
**Solution:**

1. **Auto-detect tool type**: Checar se o output contém `cargo` ou `rustc` ou `error[E`:
```rust
fn detect_tool(output: &str) -> &str {
    if output.contains("cargo") || output.contains("rustc") || output.contains("error[E") {
        "cargo"
    } else if output.contains("TS") && output.contains("error") {
        "tsc"
    } else if output.contains("eslint") {
        "eslint"
    } else {
        "unknown"
    }
}
```

2. **Fix location regex scanning**: Em vez de só olhar `lines[i+1]`, escanear até 3 linhas à frente procurando pelo pattern `-->`:
```rust
// Look ahead up to 3 lines for the location
for offset in 1..=3 {
    if i + offset < lines.len() {
        if let Some(loc_caps) = location_re.captures(lines[i + offset]) {
            file = Some(loc_caps[1].to_string());
            line = loc_caps[2].parse().ok();
            column = loc_caps[3].parse().ok();
            break;
        }
        // Stop if we hit another severity line
        if severity_re.is_match(lines[i + offset]) {
            break;
        }
    }
}
```

3. **Fix ANSI stripping**: Usar regex mais completa que cobre todos os escape sequences:
```rust
fn strip_ansi(s: &str) -> String {
    // Strip all ANSI escape sequences: SGR, cursor movement, erase, etc.
    let re = regex::Regex::new(r"\x1B\[[0-9;?]*[a-zA-Z]").unwrap();
    re.replace_all(s, "").to_string()
}
```

4. **Fix multi-line message collection**: Não quebrar em blank lines — só quebrar quando encontrar a próxima severity line:
```rust
// Collect continuation lines until next diagnostic header
let mut msg_lines = vec![message.clone()];
i += 1;
while i < lines.len() {
    if severity_re.is_match(lines[i]) {
        break;  // Next diagnostic
    }
    let trimmed = lines[i].trim();
    if !trimmed.is_empty() && !trimmed.starts_with('|') && !trimmed.starts_with("-->") {
        msg_lines.push(trimmed.to_string());
    }
    i += 1;
}
```

**Acceptance:**
- [ ] `tool` detecta "cargo" automaticamente
- [ ] `file`, `line`, `column` preenchidos para erros Rust
- [ ] ANSI codes completamente removidos
- [ ] Multi-line messages preservadas
- [ ] Test unitário com output real do `cargo check`

**Complexity:** M
**Dependencies:** None

---

### QT-6002: Enrich `search_workspace` response fields

**Files:** `crates/brainiak-mcp/src/tools/search.rs`
**Problem:** `query`, `elapsed_ms`, `results_truncated` nunca são setados. Results não têm `match_preview` ou `line`.
**Solution:**

1. **Add timing**:
```rust
let start = std::time::Instant::now();
// ... existing search logic ...
let elapsed_ms = start.elapsed().as_millis();
```

2. **Add query echo**:
```rust
"query": query_raw,
```

3. **Add results_truncated**:
```rust
let total_found = ranked.len();
let results_truncated = total_found > limit;
let results: Vec<_> = ranked.into_iter().take(limit).collect();
```

4. **Add match_preview and line to results**: Para cada resultado, extrair a linha do arquivo onde o match foi encontrado:
```rust
fn extract_match_preview(file_path: &str, symbol_name: &str) -> Option<(String, usize)> {
    let content = std::fs::read_to_string(file_path).ok()?;
    for (idx, line) in content.lines().enumerate() {
        if line.contains(symbol_name) {
            let preview = line.trim().chars().take(120).collect::<String>();
            return Some((preview, idx + 1));
        }
    }
    None
}
```

5. **Reactivate BM25 cache**: O `Bm25Cache` struct (linha 30) está morto. Reativar para evitar reconstruir `all_docs` a cada chamada:
```rust
static BM25_CACHE: OnceLock<RwLock<HashMap<String, Bm25Cache>>> = OnceLock::new();
```

**Acceptance:**
- [ ] `query` echo do termo buscado
- [ ] `elapsed_ms` com tempo real
- [ ] `results_truncated` boolean correto
- [ ] `match_preview` com snippet do código
- [ ] `line` com número da linha
- [ ] BM25 cache reutilizado entre chamadas

**Complexity:** M
**Dependencies:** None

---

### QT-6003: Implement text-based reference scanning in `find_symbol_references`

**Files:** `crates/brainiak-indexer/src/lib.rs` (lines 484-540)
**Problem:** Só usa import_graph (module-level imports). Não faz text scanning para encontrar call sites.
**Solution:**

1. **Add text-based reference scanning**: Após encontrar a definição, escanear todos os arquivos do índice procurando pelo nome do símbolo como texto:
```rust
// Phase 2: Text-based reference scanning
for file_info in &index.file_infos {
    if file_info.path == def_file {
        continue;  // Skip the definition file
    }
    if let Ok(content) = std::fs::read_to_string(&file_info.path) {
        for (line_num, line) in content.lines().enumerate() {
            // Word-boundary match to avoid false positives
            if line.contains(symbol_name) {
                // Check it's not in a comment or string (basic heuristic)
                let trimmed = line.trim();
                if trimmed.starts_with("//") || trimmed.starts_with("/*") {
                    continue;
                }
                references.push(ReferenceInfo {
                    file: file_info.path.clone(),
                    line: line_num + 1,
                    column: line.find(symbol_name).map(|p| p + 1).unwrap_or(0),
                    kind: "reference".to_string(),
                    symbol: symbol_name.to_string(),
                });
            }
        }
    }
}
```

2. **Limit results**: Adicionar `max_results` parameter (default 50) para evitar explosão em projetos grandes.

3. **Fix column extraction**: Substituir o `// TODO: extract precise column` por `line.find(symbol_name)`.

**Acceptance:**
- [ ] Retorna call sites reais além da definição
- [ ] `column` preenchido com posição real
- [ ] `kind: "reference"` para call sites vs `"definition"`
- [ ] Limite de resultados configurável
- [ ] Não retorna matches em comentários

**Complexity:** M
**Dependencies:** None

---

### QT-6004: Fix `search_global_knowledge` — db_path forwarding + metadata

**Files:** `crates/brainiak-mcp/src/tools/memory.rs` (line 86), `crates/brainiak-mcp/src/lib.rs` (handle_tool)
**Problem:** O handler ignora `_db_path` e lê de `request.args.get("db_path")` que nunca é injetado. Resulta em fallback para flat-file mode que retorna vazio.
**Solution:**

1. **Use the db_path parameter**: Em vez de ler de `request.args`, usar o parâmetro `db_path` que é passado pelo registry:
```rust
pub async fn search_global_knowledge_tool(
    request: Arc<ToolRequest>,
    _index: Arc<IndexOutput>,
    _project_id: Option<String>,
    db_path: String,
) -> Result<ToolResponse> {
    // Use db_path directly instead of request.args.get("db_path")
    let storage = Storage::open(&db_path)?;
    let results = search_global_knowledge_db(&storage, "global", query, limit)?;
    // ...
}
```

2. **Add metadata fields**: Adicionar `query`, `total`, `search_method`:
```rust
Ok(ToolResponse {
    ok: true,
    output: serde_json::json!({
        "results": results,
        "total": results.len(),
        "query": query,
        "search_method": "bm25",
    }),
})
```

3. **Fix workspace_id propagation**: Garantir que `workspace_id` do metadata seja o do request, não "brainiak-test".

**Acceptance:**
- [ ] Retorna resultados quando há dados no DB
- [ ] `query`, `total`, `search_method` preenchidos
- [ ] `workspace_id` correto no metadata
- [ ] Mensagem clara quando knowledge base está vazia

**Complexity:** S
**Dependencies:** None

---

### QT-6005: Fix `get_related_tests` count mismatch + tighter matching

**Files:** `crates/brainiak-mcp/src/tools/search.rs` (line 310), `crates/brainiak-indexer/src/lib.rs`
**Problem:** `test_count` conta arquivos, `function_count` conta funções. Matching muito loose.
**Solution:**

1. **Fix count semantics**: Renomear para clareza:
```rust
"test_file_count": test_files.len(),      // Number of test files
"test_function_count": test_functions.len(), // Number of test functions
"total_tests": test_functions.len(),        // Alias for backward compat
```

2. **Tighten matching heuristic**: Em vez de só comparar file stems, usar um score de relevância:
```rust
fn relevance_score(source_stem: &str, test_path: &str) -> f64 {
    let test_stem = Path::new(test_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    
    // Exact match (e.g., projects.rs → projects_test.rs)
    if test_stem.starts_with(&format!("{}_test", source_stem)) 
        || test_stem.starts_with(&format!("test_{}", source_stem)) {
        return 1.0;
    }
    // Same module path
    if test_stem.contains(source_stem) {
        return 0.7;
    }
    // Same crate (check if in same parent directory)
    if same_crate(source_stem, test_path) {
        return 0.3;
    }
    0.0
}
```

3. **Filter by threshold**: Só retornar testes com score > 0.3.

**Acceptance:**
- [ ] `test_file_count` e `test_function_count` corretos
- [ ] Não retorna testes de crates não relacionados
- [ ] Score de relevância incluído em cada resultado

**Complexity:** M
**Dependencies:** None

---

### QT-6006: Parse `search_workspace_memory` summary as JSON object

**Files:** `crates/brainiak-mcp/src/tools/memory.rs` (line 22), `crates/brainiak-memory/src/lib.rs`
**Problem:** `summary` é uma string JSON-encoded em vez de um objeto parsed.
**Solution:**

1. **Parse summary on read**: Ao retornar episodes, tentar parsear o summary como JSON:
```rust
let parsed_summary: serde_json::Value = serde_json::from_str(&se.episode.summary)
    .unwrap_or(serde_json::json!({"raw": se.episode.summary}));
```

2. **Store structured**: Ao gravar eventos, armazenar o payload como JSON estruturado em vez de string:
```rust
// In record_memory_event_tool:
let payload = serde_json::json!({
    "content": scrubbed_content,
    "themes": themes,
    "title": title,
});
// Store as JSON object, not string
```

3. **Extract themes properly**: Em vez de sempre `["auto"]`, extrair temas do conteúdo:
```rust
fn extract_themes(content: &str) -> Vec<String> {
    // Simple keyword extraction
    let keywords = ["fix", "bug", "feature", "refactor", "test", "security", "performance"];
    content.to_lowercase()
        .split_whitespace()
        .filter(|w| keywords.contains(w))
        .map(|w| w.to_string())
        .collect()
}
```

**Acceptance:**
- [ ] `summary` é um JSON object, não string
- [ ] `themes` contém palavras-chave reais
- [ ] `title` é descritivo do conteúdo

**Complexity:** M
**Dependencies:** None

---

### QT-6007: Populate `list_subagents` profile field

**Files:** `crates/brainiak-mcp/src/tools/audit.rs` (line 110), `crates/brainiak-storage/src/subagent_profiles.rs`
**Problem:** `profile` é sempre `{}` porque `profile_json` é armazenado como string vazia.
**Solution:**

1. **Define a structured profile schema**:
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentProfile {
    pub model: Option<String>,
    pub system_prompt: Option<String>,
    pub tools: Vec<String>,
    pub max_turns: Option<u32>,
    pub temperature: Option<f32>,
}
```

2. **Populate on creation**: Quando `configure_subagent` cria um profile, gerar um profile padrão se nenhum for fornecido:
```rust
let default_profile = SubagentProfile {
    model: Some("copilot".to_string()),
    system_prompt: Some(format!("You are a {} subagent.", provider_kind)),
    tools: vec![],
    max_turns: Some(10),
    temperature: Some(0.7),
};
let profile_json = serde_json::to_string(&default_profile)?;
```

3. **Return parsed profile**:
```rust
"profile": serde_json::from_str::<SubagentProfile>(&p.profile_json)
    .unwrap_or_default(),
```

**Acceptance:**
- [ ] `profile` contém model, system_prompt, tools, max_turns
- [ ] Profile padrão gerado na criação
- [ ] Profile persistido corretamente no DB

**Complexity:** M
**Dependencies:** None

---

### QT-6008: Detect and populate `language` in `get_workspace_orientation`

**Files:** `crates/brainiak-mcp/src/lib.rs` (line 1101), `crates/brainiak-storage/src/projects.rs`
**Problem:** `language_stack_json` é vazio para todos os projetos.
**Solution:**

1. **Detect language from file extensions**: Ao criar/registrar um projeto, escanear os arquivos para detectar linguagens dominantes:
```rust
fn detect_project_languages(root_path: &str) -> Vec<String> {
    let mut lang_counts: HashMap<String, usize> = HashMap::new();
    let walker = ignore::WalkBuilder::new(root_path)
        .hidden(true)
        .git_ignore(true)
        .build();
    
    for entry in walker.flatten() {
        if !entry.file_type().map(|f| f.is_file()).unwrap_or(false) {
            continue;
        }
        if let Some(lang) = detect_language(entry.path().to_str().unwrap_or("")) {
            if !lang.is_empty() {
                *lang_counts.entry(lang).or_default() += 1;
            }
        }
    }
    
    let mut sorted: Vec<_> = lang_counts.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1));
    sorted.into_iter().take(5).map(|(lang, _)| lang).collect()
}
```

2. **Store in projects table**: Atualizar `language_stack_json` ao criar o projeto:
```rust
let languages = detect_project_languages(&project.root_path);
let lang_json = serde_json::to_string(&languages)?;
storage.update_project_languages(&project.id, &lang_json)?;
```

3. **Return in orientation**: Já retorna `p.language_stack_json`, mas garantir que é um array parsed:
```rust
"language": serde_json::from_str::<Vec<String>>(&p.language_stack_json)
    .unwrap_or_default(),
```

**Acceptance:**
- [ ] `language` preenchido com linguagens detectadas (rust, typescript, etc.)
- [ ] Detecção roda na criação do projeto
- [ ] Top 5 linguagens por contagem de arquivos

**Complexity:** M
**Dependencies:** None

---

### QT-6009: Improve `find_file_by_intent` scoring + snippets

**Files:** `crates/brainiak-indexer/src/lib.rs` (line 347)
**Problem:** Score é sempre `matched_terms / total_terms` baseado apenas no path. Sem snippet.
**Solution:**

1. **Multi-factor scoring**: Combinar path match + symbol match + content match:
```rust
let path_score = matched_terms.len() as f64 / terms.len() as f64;
let symbol_score = matched_symbols.len() as f64 / 10.0; // Normalize to 0-1
let content_score = if has_content_match { 0.3 } else { 0.0 };
let total_score = (path_score * 0.4 + symbol_score * 0.4 + content_score * 0.2).min(1.0);
```

2. **Add snippet extraction**: Para cada resultado, extrair as primeiras linhas relevantes:
```rust
fn extract_snippet(file_path: &str, matched_terms: &[String]) -> Option<String> {
    let content = std::fs::read_to_string(file_path).ok()?;
    for line in content.lines().take(50) {
        let lower = line.to_lowercase();
        if matched_terms.iter().any(|t| lower.contains(t)) {
            return Some(line.trim().chars().take(200).collect());
        }
    }
    // Fallback: first non-empty line
    content.lines().find(|l| !l.trim().is_empty())
        .map(|l| l.trim().chars().take(200).collect())
}
```

3. **Filter matched_symbols**: Só incluir símbolos que contêm um term da intent:
```rust
let matched_symbols: Vec<_> = file_symbols
    .iter()
    .filter(|s| {
        let name_lower = s.name.to_lowercase();
        terms.iter().any(|t| name_lower.contains(t))
    })
    .take(10)  // Limit to 10
    .collect();
```

**Acceptance:**
- [ ] Scores variam entre resultados (não todos 0.4)
- [ ] `snippet` contém preview do código
- [ ] `matched_symbols` filtrado e limitado

**Complexity:** M
**Dependencies:** None

---

### QT-6010: UNC path cleanup — add `dunce` crate

**Files:** `crates/brainiak-mcp/src/tools/files.rs`, `crates/brainiak-mcp/Cargo.toml`
**Problem:** `std::fs::canonicalize()` no Windows retorna paths com prefixo `\\?\`.
**Solution:**

1. **Add `dunce` dependency** in `crates/brainiak-mcp/Cargo.toml`:
```toml
dunce = "1.0"
```

2. **Replace all `canonicalize()` calls** with `dunce::canonicalize()`:
```rust
// Before:
let canonical = workspace_root.canonicalize()?;

// After:
let canonical = dunce::canonicalize(workspace_root)?;
```

3. **Add a path cleanup helper** for paths that come from other sources:
```rust
fn clean_path(path: &Path) -> PathBuf {
    // Strip \\?\ prefix if present
    let s = path.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}
```

4. **Apply to all tool responses**: Antes de retornar file_path em qualquer tool, limpar o path.

**Acceptance:**
- [ ] Nenhum path retornado contém `\\?\`
- [ ] `dunce::canonicalize()` usado em todo lugar
- [ ] Paths consistentes entre tools

**Complexity:** S
**Dependencies:** None

---

### QT-6011: Fix `terminal_list` response structure

**Files:** `crates/brainiak-mcp/src/tools/terminal.rs` (line 240)
**Problem:** `data` é um array direto em vez de `{ sessions: [...] }`.
**Solution:**

1. **Wrap in object**:
```rust
Ok(ToolResponse {
    ok: true,
    output: serde_json::json!({
        "sessions": sessions,
        "count": sessions.len(),
    }),
})
```

2. **Populate exit_code**: O `brainiak-terminal` binary deve retornar `exit_code` para sessões completadas. Se não retornar, inferir do log:
```rust
fn infer_exit_code(log_path: &str) -> Option<i32> {
    let content = std::fs::read_to_string(log_path).ok()?;
    // Look for "SESSION ENDED: exit_code=Some(N)" in the log
    let re = regex::Regex::new(r"exit_code=Some\((\d+)\)").ok()?;
    re.captures(&content).and_then(|c| c[1].parse().ok())
}
```

**Acceptance:**
- [ ] `data` é `{ sessions: [...], count: N }`
- [ ] `exit_code` preenchido para sessões completadas
- [ ] Backward compat: `sessions` array contém os mesmos dados

**Complexity:** S
**Dependencies:** None

---

### QT-6012: Standardize parameter naming

**Files:** `crates/brainiak-mcp/src/lib.rs` (tool registration schemas)
**Problem:** `file` vs `file_path` vs `target`; `intent` vs `query`; `method_code` vs `content`; `node_kind`/`node_name` vs `kind`/`name`.
**Solution:**

1. **Rename parameters in schemas** (backward-compatible with aliases):
   - `get_related_tests`: `target` → `file_path` (keep `target` as alias)
   - `find_file_by_intent`: `intent` → `query` (keep `intent` as alias)
   - `insert_class_method`: `method_code` → `method_content` (keep alias)
   - `replace_ast_node`: `node_kind` → `kind`, `node_name` → `name` (keep aliases)

2. **Add alias support** in parameter resolution:
```rust
fn get_str_param(request: &ToolRequest, key: &str) -> Result<String> {
    request.args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow::anyhow!("missing required parameter: {}", key))
}

fn get_str_param_aliases(request: &ToolRequest, primary: &str, aliases: &[&str]) -> Result<String> {
    if let Some(v) = request.args.get(primary).and_then(|v| v.as_str()) {
        return Ok(v.to_string());
    }
    for alias in aliases {
        if let Some(v) = request.args.get(alias).and_then(|v| v.as_str()) {
            return Ok(v.to_string());
        }
    }
    Err(anyhow::anyhow!("missing required parameter: {}", primary))
}
```

**Acceptance:**
- [ ] Parâmetros primários usam nomes consistentes
- [ ] Aliases mantêm backward compatibility
- [ ] Schemas atualizados com novos nomes

**Complexity:** S
**Dependencies:** None

---

### PERF-6013: Index serialization — switch to bincode

**Files:** `crates/brainiak-mcp/src/cache.rs`, `crates/brainiak-indexer/src/lib.rs`, `crates/brainiak-indexer/Cargo.toml`
**Problem:** Index de 11.19 MB é serializado como JSON texto. Desserialização é lenta e usa muita memória.
**Solution:**

1. **Add bincode dependency**:
```toml
# crates/brainiak-indexer/Cargo.toml
bincode = "1.3"
```

2. **Dual-format save**: Salvar como `index.bin` (bincode) + manter `index.json` para debug:
```rust
fn save_index(index: &IndexOutput, path: &Path) {
    // Binary format (fast, compact)
    let bin_path = path.with_extension("bin");
    if let Ok(data) = bincode::serialize(index) {
        let _ = std::fs::write(&bin_path, data);
    }
    // JSON format (debug, backward compat)
    let json = serde_json::json!({ "index": index });
    if let Ok(json) = serde_json::to_vec_pretty(&json) {
        let _ = std::fs::write(path, json);
    }
}
```

3. **Load binary first**:
```rust
fn load_index(path: &Path) -> Option<IndexOutput> {
    // Try binary first (10x faster, 3x smaller)
    let bin_path = path.with_extension("bin");
    if let Ok(data) = std::fs::read(&bin_path) {
        if let Ok(index) = bincode::deserialize(&data) {
            return Some(index);
        }
    }
    // Fallback to JSON
    std::fs::read_to_string(path).ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .and_then(|v: serde_json::Value| serde_json::from_value(v["index"].clone()).ok())
}
```

**Expected impact**: 11.19 MB JSON → ~3 MB bincode. Load time ~10x faster.

**Acceptance:**
- [ ] `index.bin` criado ao salvar
- [ ] Carregamento binário funciona
- [ ] Fallback para JSON mantido
- [ ] Memória reduzida durante load

**Complexity:** M
**Dependencies:** None

---

### PERF-6014: Memory-safe indexer — file size limits + streaming

**Files:** `crates/brainiak-indexer/src/lib.rs`
**Problem:** `read_to_string()` sem limite carrega arquivos grandes na memória. Mutex lock por arquivo serializa rayon.
**Solution:**

1. **File size limit**: Pular arquivos maiores que 1MB para symbol extraction:
```rust
const MAX_FILE_SIZE_FOR_PARSING: u64 = 1_048_576; // 1 MB

if size_bytes > MAX_FILE_SIZE_FOR_PARSING {
    // Skip symbol extraction for large files, just record metadata
    return Some((path, file_info, vec![], vec![], is_test));
}
```

2. **Remove per-file Mutex lock**: Em vez de lock+unlock por arquivo, coletar resultados e atualizar cache uma vez no final:
```rust
// Before: lock per file (serializes rayon)
let mut cache = cached.lock().unwrap();
cache.entries.insert(path.clone(), hash.clone());
drop(cache);

// After: collect results, update cache once
let results: Vec<_> = all_entries
    .par_iter()
    .filter_map(|entry_path| {
        // No lock here — just compute
        let hash = hash_file(entry_path).unwrap_or_default();
        let content = std::fs::read_to_string(entry_path).ok()?;
        let symbols = extract_symbols(&content, &path, &symbol_re);
        let imports = extract_imports(&content, &import_re_js, &use_re_rs);
        Some((path, hash, symbols, imports, file_info, is_test))
    })
    .collect();

// Update cache once (single lock)
let mut cache = cached.lock().unwrap();
for (path, hash, symbols, imports, ..) in &results {
    cache.entries.insert(path.clone(), hash.clone());
    cache.symbols.insert(path.clone(), symbols.clone());
    if !imports.is_empty() {
        cache.imports.insert(path.clone(), imports.clone());
    }
}
drop(cache);
```

3. **Avoid cloning symbols/imports**: Usar `Cow` ou mover em vez de clonar:
```rust
// Before: clones entire vec
cache.symbols.insert(path.clone(), file_symbols.clone());

// After: move (symbols are not needed after this)
cache.symbols.insert(path.clone(), file_symbols);
```

4. **Streaming file read for snippets**: Em `extract_snippet()`, usar `BufReader` com limite de linhas:
```rust
fn extract_snippet(file_path: &str, max_lines: usize) -> Option<String> {
    use std::io::{BufRead, BufReader};
    let file = std::fs::File::open(file_path).ok()?;
    let reader = BufReader::new(file);
    let snippet: Vec<String> = reader.lines()
        .take(max_lines)
        .filter_map(|l| l.ok())
        .collect();
    if snippet.is_empty() { None } else { Some(snippet.join("\n")) }
}
```

**Expected impact**: Reduzir pico de RAM de ~12GB para <2GB. CPU usage reduzido por menos lock contention.

**Acceptance:**
- [ ] Arquivos >1MB não são parseados para símbolos
- [ ] Mutex lock uma vez por indexação (não por arquivo)
- [ ] Clones desnecessários eliminados
- [ ] Snippets usam streaming
- [ ] Pico de RAM < 2GB durante indexação

**Complexity:** L
**Dependencies:** None

---

### PERF-6015: Reactivate BM25 cache for `search_workspace`

**Files:** `crates/brainiak-mcp/src/tools/search.rs` (line 30)
**Problem:** `Bm25Cache` struct está marcado `#[allow(dead_code)]`. `search_workspace()` reconstrói `all_docs` do zero a cada chamada.
**Solution:**

1. **Implement BM25 cache with TTL**:
```rust
struct Bm25Cache {
    docs: Vec<(String, Vec<String>)>,  // (file_path, tokens)
    built_at: Instant,
}

impl Bm25Cache {
    fn is_stale(&self) -> bool {
        self.built_at.elapsed() > Duration::from_secs(300) // 5 min TTL
    }
}

static BM25_CACHE: OnceLock<RwLock<HashMap<String, Bm25Cache>>> = OnceLock::new();

fn get_or_build_bm25(workspace_id: &str, index: &IndexOutput) -> Bm25Cache {
    let cache = BM25_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    
    // Try read lock (fast path)
    if let Ok(read) = cache.read() {
        if let Some(c) = read.get(workspace_id) {
            if !c.is_stale() {
                return /* clone or reference */;
            }
        }
    }
    
    // Build new cache (slow path)
    let docs: Vec<_> = index.file_infos.iter()
        .filter_map(|f| {
            let content = std::fs::read_to_string(&f.path).ok()?;
            let tokens: Vec<String> = content.split_whitespace()
                .map(|s| s.to_lowercase())
                .collect();
            Some((f.path.clone(), tokens))
        })
        .collect();
    
    let new_cache = Bm25Cache { docs, built_at: Instant::now() };
    
    // Write to cache
    if let Ok(mut write) = cache.write() {
        write.insert(workspace_id.to_string(), new_cache);
    }
}
```

2. **Invalidate on index change**: Quando `invalidate_index()` é chamado, também invalidar BM25 cache.

**Expected impact**: `search_workspace` de ~500ms para <50ms em chamadas subsequentes.

**Acceptance:**
- [ ] BM25 cache reutilizado entre chamadas
- [ ] TTL de 5 minutos
- [ ] Invalidado quando index muda
- [ ] Tempo de resposta <50ms em cache hit

**Complexity:** M
**Dependencies:** PERF-6014 (memory-safe indexer)

---

### IDX-6016: Activate incremental indexing with file watcher integration

**Files:** `crates/brainiak-indexer/src/lib.rs` (lines 751-835), `crates/brainiak-mcp/src/cache.rs`, `crates/brainiak-mcp/src/core.rs`
**Problem:** O file watcher existe (`start_watching()`) mas está **desativado por padrão** — só funciona se `BRAINIAK_FILE_WATCHER=1`. Mesmo quando ativado, o callback `on_change` não está conectado ao `invalidate_index()`. O index só é atualizado quando alguém chama `ops_rebuild_index` manualmente ou quando o cache em memória é invalidado e `load_or_build_index` faz um rebuild completo.

**Current state (broken chain):**
```
start_watching() → on_change callback → ??? (nobody listens)

load_or_build_index() → reads index.json OR rebuilds everything from scratch
invalidate_index() → removes from INDEX_CACHE → next call rebuilds EVERYTHING
```

**Solution — true incremental indexing pipeline:**

1. **Activate watcher by default** (remove env var gate, or default to true):
```rust
pub fn start_watching<F>(workspace_root: &str, mut on_change: F) -> Result<WatchGuard>
where
    F: FnMut(FileChangeEvent) + Send + 'static,
{
    // Default to enabled — can be disabled via BRAINIAK_FILE_WATCHER=0
    let disabled = std::env::var("BRAINIAK_FILE_WATCHER")
        .map(|v| v == "0" || v.eq_ignore_ascii_case("false"))
        .unwrap_or(false);

    if disabled {
        return Ok(WatchGuard::no_op());
    }
    // ... rest of watcher logic
}
```

2. **Connect watcher to incremental index update**: Quando um arquivo muda, atualizar apenas esse arquivo no index em vez de reconstruir tudo:
```rust
/// Incrementally update the index for a single changed file.
/// This avoids a full rebuild — only the changed file is re-parsed.
pub fn update_index_for_file(
    index: &mut IndexOutput,
    cache: &mut CachedHashes,
    file_path: &str,
) -> Result<()> {
    let path = Path::new(file_path);
    let hash = hash_file(path)?;
    let language = detect_language(file_path);
    let is_test = is_test_path(file_path);
    let size_bytes = std::fs::metadata(path)?.len();

    // Check if file was deleted
    if !path.exists() {
        // Remove from index
        index.files.retain(|f| f != file_path);
        index.tests.retain(|f| f != file_path);
        index.file_infos.retain(|f| f.path != file_path);
        index.symbols.retain(|s| s.file != file_path);
        index.import_graph.remove(file_path);
        cache.entries.remove(file_path);
        cache.symbols.remove(file_path);
        cache.imports.remove(file_path);
        return Ok(());
    }

    // Check if file actually changed (hash comparison)
    if let Some(old_hash) = cache.entries.get(file_path) {
        if old_hash == &hash {
            return Ok(()); // No change
        }
    }

    // Remove old symbols/imports for this file
    index.symbols.retain(|s| s.file != file_path);
    index.import_graph.remove(file_path);

    // Skip large files for symbol extraction
    if size_bytes > MAX_FILE_SIZE_FOR_PARSING {
        // Update file_info only
        if let Some(fi) = index.file_infos.iter_mut().find(|f| f.path == file_path) {
            fi.hash_sha256 = hash.clone();
            fi.size_bytes = size_bytes;
        }
        cache.entries.insert(file_path.to_string(), hash);
        return Ok(());
    }

    // Re-parse the single file
    let content = std::fs::read_to_string(path)?;
    let symbol_re = Regex::new(
        r"^(?:export\s+)?(function|class|const|let|type|interface|fn|struct|enum|impl|pub fn|pub struct|pub enum|pub trait)\s+([A-Za-z_][A-Za-z0-9_]*)",
    )?;
    let import_re_js = Regex::new(r#"^\s*import .* from ['\"]([^'\"]+)['\"]"#)?;
    let use_re_rs = Regex::new(r"^\s*use\s+([a-zA-Z_][a-zA-Z0-9_:]*)")?;

    let mut new_symbols = vec![];
    let mut new_imports = vec![];
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(caps) = symbol_re.captures(trimmed) {
            let exported = trimmed.starts_with("export ") || trimmed.starts_with("pub ");
            new_symbols.push(SymbolInfo {
                kind: caps[1].to_string(),
                name: caps[2].to_string(),
                file: file_path.to_string(),
                line: idx + 1,
                exported,
            });
        }
        if let Some(caps) = import_re_js.captures(line) {
            new_imports.push(caps[1].to_string());
        } else if let Some(caps) = use_re_rs.captures(line) {
            new_imports.push(caps[1].to_string());
        }
    }

    // Update index
    index.symbols.extend(new_symbols.clone());
    if !new_imports.is_empty() {
        index.import_graph.insert(file_path.to_string(), new_imports.clone());
    }

    // Update cache
    cache.entries.insert(file_path.to_string(), hash);
    cache.symbols.insert(file_path.to_string(), new_symbols);
    if !new_imports.is_empty() {
        cache.imports.insert(file_path.to_string(), new_imports);
    } else {
        cache.imports.remove(file_path);
    }

    // Rebuild symbol_index (O(n) but fast — only on change)
    index.symbol_index.clear();
    for (i, sym) in index.symbols.iter().enumerate() {
        let key = sym.name.to_lowercase();
        index.symbol_index.entry(key).or_default().push(i);
    }

    Ok(())
}
```

3. **Wire watcher to MCP cache**: No MCP server startup, iniciar o watcher para cada workspace registrado:
```rust
// In brainiak-mcp/src/core.rs or lib.rs startup
fn start_workspace_watchers(base_dir: &str) -> Vec<WatchGuard> {
    let storage = Storage::open(&format!("{}/auth.db", base_dir)).ok();
    let workspaces = storage.list_workspaces().unwrap_or_default();
    let mut guards = vec![];
    for ws in workspaces {
        for root in &ws.roots {
            let base_dir = base_dir.to_string();
            let ws_id = ws.id.clone();
            let guard = start_watching(root, move |evt| {
                // Incrementally update the cached index
                if let Ok(index_arc) = get_or_load_index(&base_dir, &ws_id) {
                    // Get mutable access — need to rebuild from disk
                    // or use Arc<RwLock<IndexOutput>> instead of Arc<IndexOutput>
                    invalidate_index(&ws_id);
                    // The next get_or_load_index will rebuild incrementally
                    // using the hash cache to skip unchanged files
                }
            }).ok();
            if let Some(g) = guard {
                guards.push(g);
            }
        }
    }
    guards
}
```

4. **Hash-based skip in `build_index_with_options`**: O cache de hashes já existe (`CachedHashes`) e já é usado para pular arquivos não modificados. Garantir que o `load_or_build_index` sempre passe `cache_path` para que o rebuild incremental use o cache:
```rust
// Already done in cache.rs line 50-55:
let cache_path = std::path::Path::new(base_dir)
    .join("workspaces")
    .join(workspace_id)
    .join("file_hashes.json");
let opts = brainiak_indexer::IndexOptions {
    cache_path: Some(cache_path), // ← This enables incremental skip
    brainiak_ignore: true,
};
```

**Key insight**: O incremental indexing já funciona parcialmente — o `CachedHashes` compara hashes e pula arquivos não modificados. O problema é que:
1. O watcher está desativado por padrão
2. Mesmo quando ativado, o callback não invalida o cache
3. Quando o cache é invalidado, o rebuild é completo (lê todos os arquivos para hash), não incremental (só o arquivo modificado)

**Acceptance:**
- [ ] File watcher ativo por padrão (sem precisar de env var)
- [ ] Mudança em arquivo invalida apenas o cache em memória
- [ ] Rebuild usa hash cache para pular arquivos não modificados
- [ ] `update_index_for_file()` permite atualização single-file sem rebuild completo
- [ ] Latência de atualização <1s para um arquivo modificado

**Complexity:** L
**Dependencies:** PERF-6014 (memory-safe indexer — needs the single-lock pattern)

---

### IDX-6017: Replace polling watcher with `notify` crate (OS-level events)

**Files:** `crates/brainiak-indexer/src/lib.rs` (lines 751-835), `crates/brainiak-indexer/Cargo.toml`
**Problem:** O watcher atual usa polling a cada 5 segundos — escaneia toda a árvore de diretórios comparando mtimes. Para 6208 arquivos, cada scan leva ~200ms e consome I/O desnecessário.
**Solution:**

1. **Add `notify` dependency** (v8.1+):
```toml
# crates/brainiak-indexer/Cargo.toml
notify = "8.1"
```

2. **Replace `start_watching()` implementation** with `notify::RecommendedWatcher`:
```rust
use notify::{Watcher, RecursiveMode, EventKind, RecommendedWatcher, Config};

pub fn start_watching<F>(workspace_root: &str, mut on_change: F) -> Result<WatchGuard>
where
    F: FnMut(FileChangeEvent) + Send + 'static,
{
    let disabled = std::env::var("BRAINIAK_FILE_WATCHER")
        .map(|v| v == "0" || v.eq_ignore_ascii_case("false"))
        .unwrap_or(false);

    if disabled {
        return Ok(WatchGuard::no_op());
    }

    let root = PathBuf::from(workspace_root);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = stop.clone();

    let (tx, rx) = std::sync::mpsc::channel();
    let mut watcher = RecommendedWatcher::new(tx, Config::default())?;
    watcher.watch(&root, RecursiveMode::Recursive)?;

    let handle = std::thread::spawn(move || {
        let debounce = Duration::from_millis(500);
        let mut pending: HashMap<PathBuf, SystemTime> = HashMap::new();

        for result in rx {
            if stop_clone.load(Ordering::SeqCst) {
                break;
            }
            match result {
                Ok(event) => {
                    if matches!(event.kind,
                        EventKind::Modify(_) |
                        EventKind::Create(_) |
                        EventKind::Remove(_)
                    ) {
                        for path in event.paths {
                            let now = SystemTime::now();
                            let should_fire = pending
                                .get(&path)
                                .map(|last| now.duration_since(*last)
                                    .map(|d| d > debounce)
                                    .unwrap_or(true))
                                .unwrap_or(true);
                            if should_fire {
                                pending.insert(path.clone(), now);
                                on_change(FileChangeEvent {
                                    path,
                                    changed_at: now,
                                });
                            }
                        }
                    }
                }
                Err(e) => eprintln!("brainiak-indexer: watcher error: {e}"),
            }
        }
    });

    // Keep watcher alive — store in guard
    Ok(WatchGuard { stop, handle: Some(handle) })
}
```

3. **Platform-specific backends** (automatic via `RecommendedWatcher`):
   - **Linux**: inotify (kernel-level, ~0 latency)
   - **macOS**: FSEvents (kernel-level, ~0 latency)
   - **Windows**: ReadDirectoryChangesW (kernel-level, ~0 latency)

4. **Handle known limitations**:
   - Network filesystems (NFS, WSL): Fall back to PollWatcher if `RecommendedWatcher` fails
   - Large directories: inotify has `max_user_watches` limit — catch error and fall back
   - Editor save patterns (truncate-and-replace): Handle both `Create` and `Modify` events

**Research basis**: The `notify` crate (v8.1) is the de facto standard for Rust file watching, used by ripgrep, rust-analyzer, and cargo-watch. It provides cross-platform OS-level events with <1ms latency vs 5s polling. The inotify man page confirms kernel-level monitoring with `IN_MODIFY`, `IN_CREATE`, `IN_DELETE` events. The `notify` docs warn about network filesystems and large directories, recommending `PollWatcher` as fallback.

**Acceptance:**
- [ ] `notify` crate substitui polling
- [ ] Latência <100ms para detectar mudanças (vs 5s atual)
- [ ] Debounce de 500ms mantido
- [ ] Fallback para PollWatcher em network filesystems
- [ ] Cross-platform (Windows, macOS, Linux)
- [ ] `max_user_watches` error tratado graciosamente

**Complexity:** M
**Dependencies:** IDX-6016 (incremental indexing — watcher must be connected first)

---

### CACHE-6018: Implement unified KV cache layer with `moka`

**Files:** New crate `crates/brainiak-cache/`, `crates/brainiak-mcp/src/cache.rs`, `crates/brainiak-mcp/src/tools/search.rs`, `crates/brainiak-mcp/Cargo.toml`
**Problem:** Atualmente existem múltiplos caches ad-hoc:
1. `INDEX_CACHE` — `OnceLock<RwLock<HashMap<String, Arc<IndexOutput>>>>` (index em memória)
2. `BM25_CACHE` (planejado em PERF-6015) — `OnceLock<RwLock<HashMap<String, Bm25Cache>>>` (BM25 docs)
3. `CachedHashes` — `HashMap<String, String>` para hashes + symbols + imports
4. Sem cache para: `find_symbol_references`, `get_related_tests`, `find_file_by_intent`, `extract_snippet`

Cada cache tem sua própria lógica de invalidação, TTL, e estrutura. Não há eviction policy — caches crescem sem limite.
**Solution — unified KV cache using `moka::sync::Cache`:**

1. **Add `moka` dependency**:
```toml
# crates/brainiak-mcp/Cargo.toml
moka = { version = "0.12", features = ["sync"] }
```

2. **Create a unified cache module** (`crates/brainiak-mcp/src/kv_cache.rs`):
```rust
use moka::sync::Cache;
use std::sync::Arc;
use std::time::Duration;

/// Unified KV cache for Brainiak MCP tools.
/// Uses TinyLFU admission + LRU eviction for near-optimal hit ratio.
/// Supports per-entry TTL and size-based eviction.
pub struct KvCache {
    /// General-purpose cache for tool results.
    /// Key: "{workspace_id}:{tool_name}:{params_hash}"
    /// Value: serialized tool response (Arc<serde_json::Value>)
    tool_results: Cache<String, Arc<serde_json::Value>>,

    /// BM25 document cache per workspace.
    /// Key: "bm25:{workspace_id}"
    /// Value: Vec<(file_path, tokens)>
    bm25_docs: Cache<String, Vec<(String, Vec<String>)>>,

    /// File content cache (for snippet extraction, reference scanning).
    /// Key: file_path
    /// Value: Arc<String> (file content, capped at 1MB)
    file_content: Cache<String, Arc<String>>,

    /// Symbol lookup cache.
    /// Key: "{workspace_id}:symbol:{name_lowercase}"
    /// Value: Vec<(file, line, kind)>
    symbols: Cache<String, Vec<(String, usize, String)>>,
}

impl KvCache {
    pub fn new() -> Self {
        Self {
            // Tool results: 10K entries, 5 min TTL, 10 min TTI
            tool_results: Cache::builder()
                .max_capacity(10_000)
                .time_to_live(Duration::from_secs(300))      // 5 min TTL
                .time_to_idle(Duration::from_secs(600))      // 10 min TTI
                .name("tool_results")
                .build(),

            // BM25 docs: 50 workspaces, 5 min TTL
            bm25_docs: Cache::builder()
                .max_capacity(50)
                .time_to_live(Duration::from_secs(300))
                .name("bm25_docs")
                .build(),

            // File content: 5K files, 2 min TTI (files don't change often)
            file_content: Cache::builder()
                .max_capacity(5_000)
                .time_to_idle(Duration::from_secs(120))
                .weigher(|_key: &String, value: &Arc<String>| {
                    // Weight by string length (1 unit per 4 bytes)
                    (value.len() / 4).try_into().unwrap_or(u32::MAX)
                })
                .max_capacity(50 * 1024 * 1024) // 50 MB total
                .name("file_content")
                .build(),

            // Symbols: 100K entries, 10 min TTL
            symbols: Cache::builder()
                .max_capacity(100_000)
                .time_to_live(Duration::from_secs(600))
                .name("symbols")
                .build(),
        }
    }

    /// Invalidate all caches for a workspace (called when index changes).
    pub fn invalidate_workspace(&self, workspace_id: &str) {
        // moka doesn't support prefix invalidation directly,
        // so we use invalidate_entries_if with a predicate
        let prefix = format!("{}:", workspace_id);
        let _ = self.tool_results.invalidate_entries_if(
            move |k: &String, _| k.starts_with(&prefix)
        );
        let _ = self.bm25_docs.invalidate(&format!("bm25:{}", workspace_id));
        let prefix2 = format!("{}:symbol:", workspace_id);
        let _ = self.symbols.invalidate_entries_if(
            move |k: &String, _| k.starts_with(&prefix2)
        );
    }

    /// Get cached tool result.
    pub fn get_tool_result(&self, key: &str) -> Option<Arc<serde_json::Value>> {
        self.tool_results.get(key)
    }

    /// Store tool result.
    pub fn insert_tool_result(&self, key: &str, value: serde_json::Value) {
        self.tool_results.insert(key.to_string(), Arc::new(value));
    }

    /// Get cached file content (for snippet extraction).
    pub fn get_file_content(&self, path: &str) -> Option<Arc<String>> {
        self.file_content.get(path)
    }

    /// Store file content (capped at 1MB).
    pub fn insert_file_content(&self, path: &str, content: String) {
        if content.len() <= 1_048_576 {
            self.file_content.insert(path.to_string(), Arc::new(content));
        }
    }
}

// Global instance
static KV_CACHE: OnceLock<KvCache> = OnceLock::new();

pub fn kv_cache() -> &'static KvCache {
    KV_CACHE.get_or_init(|| KvCache::new())
}
```

3. **Integrate with existing INDEX_CACHE**: Substituir o `INDEX_CACHE` manual por uma entrada no KV cache:
```rust
// Before: static INDEX_CACHE: OnceLock<RwLock<HashMap<String, Arc<IndexOutput>>>>
// After: use kv_cache().tool_results with key "index:{workspace_id}"
```

4. **Integrate with BM25 cache** (PERF-6015): Substituir o `BM25_CACHE` planejado por `kv_cache().bm25_docs`.

5. **Add file content caching**: `extract_snippet()`, `find_symbol_references()`, e `get_related_tests()` usam `kv_cache().get_file_content()` em vez de `std::fs::read_to_string()`:
```rust
fn read_file_cached(path: &str) -> Option<Arc<String>> {
    let cache = kv_cache();
    if let Some(content) = cache.get_file_content(path) {
        return Some(content);
    }
    let content = std::fs::read_to_string(path).ok()?;
    cache.insert_file_content(path, content.clone());
    Some(Arc::new(content))
}
```

6. **Wire invalidation**: Quando `invalidate_index(workspace_id)` é chamado, também chamar `kv_cache().invalidate_workspace(workspace_id)`.

**Research basis**: The `moka` crate (v0.12) is a Rust port of Java's Caffeine cache, the industry standard for concurrent caching. It uses TinyLFU admission policy (a modified Count-Min Sketch for frequency estimation) combined with LRU eviction, achieving near-optimal hit ratios. Benchmarks from the moka-rs/moka wiki show TinyLFU significantly outperforms plain LRU on search and database workloads. Key features:
- Thread-safe, lock-free concurrent hash table (no Mutex contention)
- TTL (time-to-live) + TTI (time-to-idle) expiration
- Size-based eviction with weigher closures
- `get_with()` for atomic compute-if-absent (coalesces concurrent calls)
- `invalidate_entries_if()` for predicate-based invalidation
- Cloning is cheap (Arc-based, no lock needed)

The SQLite WITHOUT ROWID optimization (from sqlite.org docs) is relevant for the persistent cache layer: tables with non-integer PRIMARY KEYs (like our file_path keys) benefit from clustered index storage, reducing disk I/O by ~50%.

**Acceptance:**
- [ ] `moka::sync::Cache` substitui caches ad-hoc
- [ ] TinyLFU eviction policy ativa
- [ ] TTL + TTI configurados por cache type
- [ ] File content cache reutilizado entre tools
- [ ] `invalidate_workspace()` limpa todos os caches relacionados
- [ ] Memória limitada por `max_capacity` (não cresce indefinidamente)
- [ ] Benchmark: cache hit <1ms vs cache miss ~500ms

**Complexity:** L
**Dependencies:** PERF-6015 (BM25 cache — will be replaced by this), IDX-6016 (invalidation wiring)

---

## 4. Story Points

| Ticket | Points | Priority | Wave |
|--------|--------|----------|------|
| QT-6001 | 3 | P0 | 1 |
| QT-6002 | 3 | P0 | 1 |
| QT-6003 | 3 | P0 | 1 |
| QT-6004 | 1 | P0 | 1 |
| QT-6005 | 3 | P0 | 2 |
| QT-6006 | 3 | P1 | 2 |
| QT-6007 | 3 | P1 | 2 |
| QT-6008 | 3 | P1 | 2 |
| QT-6009 | 3 | P1 | 3 |
| QT-6010 | 1 | P1 | 3 |
| QT-6011 | 1 | P2 | 3 |
| QT-6012 | 2 | P2 | 3 |
| PERF-6013 | 3 | P0 | 4 |
| PERF-6014 | 5 | P0 | 4 |
| PERF-6015 | 3 | P1 | 4 |
| IDX-6016 | 5 | P0 | 5 |
| IDX-6017 | 3 | P1 | 5 |
| CACHE-6018 | 5 | P1 | 6 |
| **Total** | **53** | | |

---

## 5. Parallel Execution Plan

```
Wave 1 (parallel ×2): QT-6001 (tasks.rs), QT-6002 (search.rs)
Wave 2 (parallel ×2): QT-6003 (indexer refs), QT-6004 (memory.rs)
Wave 3 (parallel ×2): QT-6005 (search.rs tests), QT-6006 (memory.rs summary)
Wave 4 (parallel ×2): QT-6007 (audit.rs), QT-6008 (orientation)
Wave 5 (parallel ×2): QT-6009 (indexer intent), QT-6010 (dunce)
Wave 6 (parallel ×2): QT-6011 (terminal.rs), QT-6012 (param naming)
Wave 7 (sequential): PERF-6013 (bincode) → PERF-6014 (memory-safe) → PERF-6015 (BM25 cache)
Wave 8 (sequential): IDX-6016 (incremental indexing) → IDX-6017 (notify crate)
Wave 9: CACHE-6018 (moka KV cache — replaces BM25_CACHE + INDEX_CACHE)
```

---

## 6. Memory Consumption Root Cause Analysis

### The 12GB RAM Spike

During the quality testing session, the MCP server reached 12GB RAM and 20% CPU. The investigation found:

#### Root Cause 1: JSON Index Deserialization (11.19 MB)
- `load_or_build_index()` in `cache.rs` reads `index.json` (11.19 MB) with `std::fs::read_to_string()` then `serde_json::from_str()`.
- serde_json allocates ~3-5x the JSON size in memory during parsing: **~35-55 MB** per load.
- If the cache is invalidated (e.g., by file watcher), it reloads the full index.

#### Root Cause 2: `file_hashes.json` (8.7 MB)
- `load_hash_cache()` reads 8.7 MB of JSON into `CachedHashes` struct.
- Contains `HashMap<String, String>` for hashes + `HashMap<String, Vec<SymbolInfo>>` for symbols + `HashMap<String, Vec<String>>` for imports.
- All loaded into memory simultaneously: **~30 MB**.

#### Root Cause 3: `read_to_string()` Without Limits
- `build_index_with_options()` calls `std::fs::read_to_string(entry_path)` for every changed file.
- No size check. A 100MB generated file (e.g., `node_modules`, lock files, minified JS) is fully loaded.
- With 6208 files, even if only 10% changed, that's 620 files × average 50KB = **~31 MB** of file content in memory simultaneously.

#### Root Cause 4: Mutex Lock Contention
- `cached.lock().unwrap()` is called **per file** inside the rayon parallel iterator.
- This serializes all rayon workers on a single Mutex, effectively making the parallel loop sequential.
- Workers spend time waiting for the lock instead of processing files.

#### Root Cause 5: Redundant Clones
- `file_symbols.clone()` — clones the entire symbols Vec for every file to store in cache.
- `path.clone()` — called 5+ times per file (in FileInfo, SymbolInfo, cache key, output, etc.).
- `imports.clone()` — clones the entire imports Vec for cache storage.

#### Root Cause 6: `compute_embeddings()` (when enabled)
- If `BRAINIAK_EMBED_INDEX=1`, reads ALL files again with `std::fs::read_to_string()`.
- Creates `HashMap<String, Vec<f32>>` with 384-dim vectors for every file AND every symbol.
- 6208 files × 384 floats × 4 bytes = **~9.5 MB** just for file embeddings.
- 11858 symbols × 384 floats × 4 bytes = **~18.2 MB** for symbol embeddings.
- Plus the file content reads: another **~31 MB**.

#### Root Cause 7: `search_workspace` BM25 Reconstruction
- Every call to `search_workspace` builds `all_docs: Vec<(String, Vec<String>)>` from scratch.
- Reads ALL file contents, tokenizes them, stores in a Vec.
- For 6208 files: **~31 MB** of content + tokenized strings per call.
- The `Bm25Cache` struct exists but is dead code — never used.

### Why VS Code Froze

The MCP HTTP server runs in the same process as VS Code's extension host. When the indexer consumed 12GB:
1. Windows started swapping to disk
2. VS Code's UI thread was starved of CPU
3. The extension host process became unresponsive
4. The entire VS Code window froze

### Expected Memory After Fixes

| Component | Before | After | Savings |
|-----------|--------|-------|---------|
| Index JSON deserialization | 55 MB | 12 MB (bincode) | 43 MB |
| file_hashes.json | 30 MB | 8 MB (bincode) | 22 MB |
| File content reads | 31 MB | 10 MB (1MB limit) | 21 MB |
| Mutex contention | N/A | Eliminated | CPU savings |
| Redundant clones | 15 MB | 0 MB (move) | 15 MB |
| BM25 cache | 31 MB/call | 0 MB (cached) | 31 MB/call |
| Embeddings | 58 MB | Disabled by default | 58 MB |
| **Total peak** | **~12 GB*** | **< 200 MB** | **>99%** |

*The 12GB likely includes Windows memory management overhead, VS Code's own memory, and possible memory fragmentation from repeated allocations.

---

## 7. What Was Deferred

| Ticket | Reason | Next Action |
|--------|--------|------------|
| `prepare_context_pack` themes extraction | NLP complexity, needs embedding model | Sprint 61: integrate local embedding model |
| `consolidate_memory` grouping algorithm | Needs semantic similarity | Sprint 61: use embeddings for clustering |
| `parse_compiler_output` for Go/Python | Lower priority | Sprint 62: multi-language support |
| Index pagination for very large workspaces | Not needed yet (<10K files) | Sprint 62: if workspaces grow |

---

## 8. Research References

- **Rust `canonicalize()` UNC issue**: [Rust docs](https://doc.rust-lang.org/std/fs/fn.canonicalize.html) — "On Windows, this converts the path to use extended length path syntax". Solution: [`dunce` crate](https://crates.io/crates/dunce) strips the `\\?\` prefix.
- **Bincode serialization**: [bincode crate](https://crates.io/crates/bincode) — binary serialization format for Rust structs. 3-10x smaller and faster than JSON for structured data.
- **BM25 ranking**: [BM25 Wikipedia](https://en.wikipedia.org/wiki/Okapi_BM25) — term frequency saturation and document length normalization.
- **Rustc error format**: [Rust compiler diagnostic output](https://rustc-dev-guide.rust-lang.org/diagnostics.html) — `error[E0XXX]: message` followed by `--> file:line:column`.
- **MCP spec structuredContent**: [MCP 2025-06-18 spec](https://spec.modelcontextprotocol.io/specification/2025-06-18/) — `outputSchema` for response validation.
- **Rayon Mutex contention**: [Rayon docs](https://docs.rs/rayon) — "avoid locking in parallel iterators; collect results first, then update shared state sequentially".
- **Serde best practices**: [serde.rs](https://serde.rs) — never construct JSON manually; use `#[derive(Serialize)]`.
- **`notify` crate (file watcher)**: [notify v8.1 docs](https://docs.rs/notify/latest/notify/) — cross-platform OS-level file system notification. Uses inotify (Linux), FSEvents (macOS), ReadDirectoryChangesW (Windows). Replaces polling with <1ms latency events. Known limitations: network filesystems (NFS/WSL) require PollWatcher fallback; `max_user_watches` limit on Linux.
- **inotify (Linux kernel)**: [inotify(7) man page](https://man7.org/linux/man-pages/man7/inotify.7.html) — kernel-level filesystem event monitoring. Events: `IN_MODIFY`, `IN_CREATE`, `IN_DELETE`, `IN_MOVED_FROM`, `IN_MOVED_TO`. Not recursive by default — `notify` crate handles recursive watching.
- **`moka` cache (TinyLFU)**: [moka v0.12 docs](https://docs.rs/moka/latest/moka/) — Rust port of Java's Caffeine cache. Uses TinyLFU admission (modified Count-Min Sketch for frequency estimation) + LRU eviction. Thread-safe, lock-free concurrent hash table. Supports TTL, TTI, size-based eviction, weigher closures, `get_with()` for atomic compute-if-absent, `invalidate_entries_if()` for predicate-based invalidation.
- **TinyLFU paper**: [TinyLFU: A Highly Efficient Cache Admission Policy](http://arxiv.org/pdf/1512.00727.pdf) — Einziger et al. Shows TinyLFU achieves near-optimal hit ratio with low memory footprint. Outperforms LRU by 5-30% on search and database workloads.
- **ARC: Self-Tuning Cache**: [ARC paper](https://www.usenix.org/event/fast03/tech/full_papers/megiddo/megiddo.pdf) — Megiddo & Modha. Adaptive Replacement Cache dynamically adjusts between recency and frequency. Basis for modern cache admission policies.
- **SQLite WITHOUT ROWID**: [SQLite docs](https://www.sqlite.org/withoutrowid.html) — clustered index optimization for tables with non-integer PRIMARY KEYs. Reduces storage ~50% and doubles query speed for key-value lookups. Relevant for persistent cache layer.
- **ripgrep architecture**: [ripgrep README](https://github.com/BurntSushi/ripgrep) — uses lock-free parallel recursive directory iterator (crossbeam + ignore crate). Memory-mapped or buffered search. Relevant for indexer file walking performance.
