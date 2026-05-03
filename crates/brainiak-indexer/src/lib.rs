use anyhow::Result;
use ignore::WalkBuilder;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolInfo {
    pub name: String,
    pub kind: String,
    pub file: String,
    pub line: usize,
    pub exported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IndexOutput {
    pub files: Vec<String>,
    pub symbols: Vec<SymbolInfo>,
    pub import_graph: HashMap<String, Vec<String>>,
    pub tests: Vec<String>,
}

pub fn build_index(roots: &[String]) -> Result<IndexOutput> {
    let mut output = IndexOutput::default();
    let symbol_re = Regex::new(r"^(?:export\s+)?(function|class|const|let|type|interface)\s+([A-Za-z_][A-Za-z0-9_]*)")?;
    let import_re = Regex::new(r#"^\s*import .* from ['\"]([^'\"]+)['\"]"#)?;

    for root in roots {
        let walker = WalkBuilder::new(root)
            .hidden(false)
            .git_ignore(true)
            .git_global(true)
            .git_exclude(true)
            .build();

        for entry in walker.flatten() {
            if !entry.file_type().map(|f| f.is_file()).unwrap_or(false) {
                continue;
            }
            let path = entry.path().to_string_lossy().to_string();
            if path.contains("/node_modules/") || path.contains("/dist/") || path.contains("/target/") {
                continue;
            }
            output.files.push(path.clone());
            if is_test_path(&path) {
                output.tests.push(path.clone());
            }
            if let Ok(content) = std::fs::read_to_string(entry.path()) {
                let mut imports = vec![];
                for (idx, line) in content.lines().enumerate() {
                    if let Some(caps) = symbol_re.captures(line.trim()) {
                        let exported = line.trim().starts_with("export ");
                        output.symbols.push(SymbolInfo {
                            kind: caps[1].to_string(),
                            name: caps[2].to_string(),
                            file: path.clone(),
                            line: idx + 1,
                            exported,
                        });
                    }
                    if let Some(caps) = import_re.captures(line) {
                        imports.push(caps[1].to_string());
                    }
                }
                if !imports.is_empty() {
                    output.import_graph.insert(path, imports);
                }
            }
        }
    }

    Ok(output)
}

pub fn find_symbol(index: &IndexOutput, query: &str) -> Vec<SymbolInfo> {
    index
        .symbols
        .iter()
        .filter(|s| s.name.eq_ignore_ascii_case(query) || s.name.to_lowercase().contains(&query.to_lowercase()))
        .cloned()
        .collect()
}

pub fn find_files_by_intent(index: &IndexOutput, intent: &str, limit: usize) -> Vec<String> {
    let terms: Vec<String> = intent.to_lowercase().split_whitespace().map(str::to_string).collect();
    let mut scored: Vec<(i32, String)> = index
        .files
        .iter()
        .map(|f| {
            let low = f.to_lowercase();
            let score = terms.iter().map(|t| low.contains(t) as i32).sum();
            (score, f.clone())
        })
        .filter(|(s, _)| *s > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().take(limit).map(|(_, f)| f).collect()
}

pub fn related_tests(index: &IndexOutput, target: &str) -> Vec<String> {
    let stem = target
        .split('/')
        .next_back()
        .unwrap_or(target)
        .split('.')
        .next()
        .unwrap_or(target)
        .to_lowercase();

    index
        .tests
        .iter()
        .filter(|t| t.to_lowercase().contains(&stem))
        .cloned()
        .collect()
}

fn is_test_path(path: &str) -> bool {
    let low = path.to_lowercase();
    low.ends_with(".test.ts") || low.ends_with(".spec.ts") || low.ends_with(".test.tsx") || low.contains("/__tests__/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_tests() {
        assert!(is_test_path("src/checkout/schema.test.ts"));
        assert!(!is_test_path("src/checkout/schema.ts"));
    }
}
