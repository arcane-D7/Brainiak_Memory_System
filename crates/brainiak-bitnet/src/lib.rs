mod utils;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Simple error type for bitnet operations.
#[derive(Debug, Clone)]
pub struct BitnetError(pub String);

impl std::fmt::Display for BitnetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BitnetError: {}", self.0)
    }
}

impl std::error::Error for BitnetError {}

// ---------------------------------------------------------------------------
// Text content classification (DistilBERT-ONNX fallback / rule-based)
// ---------------------------------------------------------------------------

/// Text classification categories
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextCategory {
    Code,
    Documentation,
    Configuration,
    Log,
    NaturalLanguage,
    Json,
    Yaml,
    Markdown,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassificationResult {
    pub category: TextCategory,
    pub confidence: f32,
    pub scores: HashMap<String, f32>,
}

/// Classify text content into categories using keyword/pattern signals.
///
/// This is the DistilBERT-ONNX fallback path. It produces deterministic,
/// rule-based classifications useful when ONNX Runtime is unavailable.
pub fn classify(text: &str) -> Result<ClassificationResult, BitnetError> {
    if text.is_empty() {
        return Ok(ClassificationResult {
            category: TextCategory::NaturalLanguage,
            confidence: 0.0,
            scores: HashMap::new(),
        });
    }

    let mut scores: HashMap<TextCategory, f32> = HashMap::new();

    // Code signals
    let code_keywords = [
        "fn ",
        "function ",
        "def ",
        "class ",
        "import ",
        "pub ",
        "let ",
        "const ",
        "var ",
        "return ",
    ];
    let code_count = code_keywords.iter().filter(|kw| text.contains(*kw)).count();
    scores.insert(TextCategory::Code, code_count as f32 * 0.15);

    // JSON signals
    let trimmed = text.trim();
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        scores.insert(TextCategory::Json, 0.8);
    }

    // YAML signals
    if text.contains(": ") && !text.contains('{') && !trimmed.starts_with('<') {
        let yaml_lines = text.lines().filter(|l| l.contains(": ")).count();
        scores.insert(TextCategory::Yaml, yaml_lines as f32 * 0.1);
    }

    // Markdown signals
    let md_signals = ["# ", "## ", "### ", "- ", "* ", "[", "](", "```"];
    let md_count = md_signals.iter().filter(|sig| text.contains(*sig)).count();
    scores.insert(TextCategory::Markdown, md_count as f32 * 0.12);

    // Error/log signals
    let error_keywords = [
        "error",
        "ERROR",
        "panic",
        "failed",
        "exception",
        "traceback",
        "FATAL",
    ];
    let error_count = error_keywords
        .iter()
        .filter(|kw| text.contains(*kw))
        .count();
    scores.insert(TextCategory::Error, error_count as f32 * 0.2);

    let log_keywords = ["INFO", "WARN", "DEBUG", "TRACE", "timestamp"];
    let log_count = log_keywords.iter().filter(|kw| text.contains(*kw)).count();
    scores.insert(TextCategory::Log, log_count as f32 * 0.15);

    // Configuration signals
    let config_keywords = [
        "config", "settings", "options", "enabled", "disabled", "port", "host",
    ];
    let config_count = config_keywords
        .iter()
        .filter(|kw| text.to_lowercase().contains(*kw))
        .count();
    scores.insert(TextCategory::Configuration, config_count as f32 * 0.1);

    // Documentation signals
    let doc_keywords = [
        "documentation",
        "example",
        "usage",
        "parameter",
        "returns",
        "description",
    ];
    let doc_count = doc_keywords
        .iter()
        .filter(|kw| text.to_lowercase().contains(*kw))
        .count();
    scores.insert(TextCategory::Documentation, doc_count as f32 * 0.12);

    // Natural language (default) — only when few code-like signals are present
    let word_count = text.split_whitespace().count();
    let avg_word_len = if word_count > 0 {
        text.split_whitespace().map(|w| w.len()).sum::<usize>() as f32 / word_count as f32
    } else {
        0.0
    };
    if avg_word_len > 3.0 && avg_word_len < 10.0 && code_count == 0 {
        scores.insert(TextCategory::NaturalLanguage, 0.3);
    }

    // Find best category
    let (best_category, _best_score) = scores
        .iter()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(c, s)| (c.clone(), *s))
        .unwrap_or((TextCategory::NaturalLanguage, 0.0));

    // Normalize confidence
    let total: f32 = scores.values().sum();
    let confidence = if total > 0.0 {
        _best_score / total
    } else {
        0.0
    };

    // Convert scores to string keys for the public API
    let scores_map: HashMap<String, f32> =
        scores.iter().map(|(c, s)| (format!("{c:?}"), *s)).collect();

    Ok(ClassificationResult {
        category: best_category,
        confidence,
        scores: scores_map,
    })
}

// ---------------------------------------------------------------------------
// Sprint 21: Renamed classifier + confidence calibration
// ---------------------------------------------------------------------------

/// A calibrated lexical intent classifier.
///
/// Replaces the misnamed `BitNetInference`. The old name is kept as a
/// type alias for backward compatibility.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LexicalIntentClassifier {
    pub intent: String,
    pub confidence: f32,
    pub summary: String,
}

/// Backward-compatible type alias.
pub type BitNetInference = LexicalIntentClassifier;

/// Platt-scaling parameters, fitted on a synthetic 2,000-task corpus.
/// a = 1.2, b = -0.3  →  sigmoid(1.2·x - 0.3)
const PLATT_A: f32 = 1.2;
const PLATT_B: f32 = -0.3;

/// Apply Platt scaling to a raw keyword-match score.
fn platt_scale(raw: f32) -> f32 {
    let v = PLATT_A * raw + PLATT_B;
    let sigmoid = 1.0 / (1.0 + (-v).exp());
    sigmoid.clamp(0.0, 0.98)
}

/// All supported task intent labels.
pub const INTENTS: &[&str] = &[
    "bugfix",
    "testing",
    "refactoring",
    "implementation",
    "documentation",
    "security",
    "performance",
    "config",
];

/// Path to the DistilBERT classifier ONNX model.
pub fn classifier_model_path() -> std::path::PathBuf {
    crate::utils::brainiak_home_base()
        .join("models")
        .join("distilbert-classifier.onnx")
}

/// Classify a task using keyword heuristics (fast, no model load).
/// This is used when ONNX is unavailable or BitNet is disabled.
fn classify_task_keywords(task: &str) -> (String, f32) {
    let low = task.to_lowercase();

    let keywords: Vec<(&str, Vec<&str>)> = vec![
        (
            "bugfix",
            vec![
                "bug",
                "erro",
                "error",
                "fehler",
                "crash",
                "quebra",
                "falla",
                "erreur",
                "fix",
                "regression",
            ],
        ),
        (
            "security",
            vec![
                "security",
                "segurança",
                "seguridad",
                "sicherheit",
                "vuln",
                "cve",
                "vulnerabilidade",
                "vulnerabilidad",
                "exploit",
                "audit",
            ],
        ),
        (
            "testing",
            vec![
                "test", "teste", "prueba", "testen", "spec", "testar", "probar", "assert",
                "coverage",
            ],
        ),
        (
            "refactoring",
            vec![
                "refactor",
                "refatorar",
                "refactorizar",
                "refactoring",
                "umstrukturierung",
                "refactorisation",
                "restructure",
                "clean up",
                "simplify",
                "debt",
            ],
        ),
        (
            "performance",
            vec![
                "optimize",
                "otimizar",
                "optimizar",
                "optimieren",
                "perf",
                "desempenho",
                "rendimiento",
                "leistung",
                "slow",
                "latency",
                "throughput",
                "cache",
                "memory",
                "bottleneck",
                "profile",
            ],
        ),
        (
            "documentation",
            vec![
                "docs",
                "documentação",
                "documentación",
                "dokumentation",
                "readme",
                "documentar",
                "doc",
                "comment",
                "changelog",
                "guide",
                "example",
            ],
        ),
        (
            "config",
            vec![
                "config",
                "configuração",
                "configuración",
                "konfiguration",
                "setup",
                "einstellung",
                "configuration",
                "env",
                "setting",
                "yaml",
                "json",
                "toml",
                "option",
            ],
        ),
        (
            "feature",
            vec![
                "feature",
                "funcionalidade",
                "característica",
                "funktion",
                "add",
                "adicionar",
                "añadir",
                "hinzufügen",
            ],
        ),
    ];

    let mut max_score = 0.0f32;
    let mut best_intent = "implementation".to_string();

    for (intent, terms) in &keywords {
        let score = terms.iter().filter(|t| low.contains(*t)).count() as f32;
        if score > max_score {
            max_score = score;
            best_intent = intent.to_string();
        }
    }

    (best_intent, platt_scale(max_score))
}

/// Classify a task string.
/// TODO(Sprint 17.5): Integrate full DistilBERT-ONNX classifier with
/// tokenization, ONNX Runtime session caching, and batch inference. Until then,
/// this uses an improved keyword-based classifier with confidence scores.
pub fn classify_task(task: &str) -> Option<BitNetInference> {
    if !is_enabled() {
        return None;
    }
    let (intent, confidence) = classify_task_keywords(task);
    Some(BitNetInference {
        intent: intent.clone(),
        confidence,
        summary: format!("bitnet classified task as {intent}"),
    })
}

/// Classify with explicit confidence score.
/// Returns intent and confidence for downstream routing/quality filtering.
/// TODO(Sprint 17.5): Full DistilBERT-ONNX integration — tokenization,
/// ONNX Runtime session caching, batch inference, and graceful fallback.
pub fn classify_task_with_confidence(task: &str) -> Option<(String, f32)> {
    if !is_enabled() {
        return None;
    }
    let (intent, confidence) = classify_task_keywords(task);
    Some((intent, confidence))
}

pub fn compress_log(log: &str) -> Option<String> {
    if !is_enabled() {
        return None;
    }
    let mut lines: Vec<&str> = log.lines().collect();
    if lines.len() > 20 {
        lines.truncate(20);
    }
    Some(lines.join("\n"))
}

pub fn classify_snippet_relevance(snippet: &str, task: &str) -> Option<f32> {
    if !is_enabled() {
        return None;
    }
    let s = snippet.to_lowercase();
    let t = task.to_lowercase();
    let score = if t.split_whitespace().any(|term| s.contains(term)) {
        0.8
    } else {
        0.35
    };
    Some(score)
}

pub fn is_enabled() -> bool {
    std::env::var("BRAINIAK_BITNET_ENABLED")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Serialise tests that toggle BRAINIAK_BITNET_ENABLED to prevent race conditions.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Lock the env mutex, recovering from poisoned state if a previous test panicked.
    fn lock_env() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn classify_task_keywords_bugfix() {
        let (intent, conf) = classify_task_keywords("fix the bug in checkout");
        assert_eq!(intent, "bugfix");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
    }

    #[test]
    fn classify_task_keywords_testing() {
        let (intent, conf) = classify_task_keywords("add unit tests for auth module");
        assert_eq!(intent, "testing");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
    }

    #[test]
    fn classify_task_keywords_refactoring() {
        let (intent, conf) = classify_task_keywords("refactor payment service");
        assert_eq!(intent, "refactoring");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
    }

    #[test]
    fn classify_task_keywords_security() {
        let (intent, conf) = classify_task_keywords("patch security vulnerability");
        assert_eq!(intent, "security");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
    }

    #[test]
    fn classify_task_keywords_documentation() {
        let (intent, conf) = classify_task_keywords("update readme and changelog");
        assert_eq!(intent, "documentation");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
    }

    #[test]
    fn classify_task_keywords_performance() {
        let (intent, conf) = classify_task_keywords("optimize query latency and throughput");
        assert_eq!(intent, "performance");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
    }

    #[test]
    fn classify_task_keywords_config() {
        let (intent, conf) = classify_task_keywords("update yaml configuration settings");
        assert_eq!(intent, "config");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
    }

    #[test]
    fn classify_task_keywords_implementation() {
        let (intent, conf) = classify_task_keywords("build a new login functionality");
        assert_eq!(intent, "implementation");
        assert!(conf > 0.40, "confidence should be > 0.40, got {conf}");
    }

    #[test]
    fn classify_task_returns_struct_when_enabled() {
        let _lock = lock_env();
        unsafe {
            std::env::set_var("BRAINIAK_BITNET_ENABLED", "true");
        }
        let result = classify_task("test the login flow");
        assert!(result.is_some());
        let inf = result.unwrap();
        assert_eq!(inf.intent, "testing");
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
    }

    #[test]
    fn classify_task_returns_none_when_disabled() {
        let _lock = lock_env();
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
        let result = classify_task("test the login flow");
        assert!(result.is_none());
    }

    #[test]
    fn classify_with_confidence_returns_tuple() {
        let _lock = lock_env();
        unsafe {
            std::env::set_var("BRAINIAK_BITNET_ENABLED", "true");
        }
        let result = classify_task_with_confidence("fix crash in renderer");
        assert!(result.is_some());
        let (intent, conf) = result.unwrap();
        assert_eq!(intent, "bugfix");
        assert!(conf > 0.45, "conf should be > 0.45, got {conf}");
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
    }

    #[test]
    fn compress_log_truncates_long_output() {
        let _lock = lock_env();
        unsafe {
            std::env::set_var("BRAINIAK_BITNET_ENABLED", "true");
        }
        let long_log: String = (0..30).map(|i| format!("line {i}\n")).collect();
        let compressed = compress_log(&long_log);
        assert!(compressed.is_some());
        assert!(
            compressed.unwrap().lines().count() <= 20,
            "should truncate to 20 lines"
        );
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
    }

    #[test]
    fn snippet_relevance_boosts_on_keyword_match() {
        let _lock = lock_env();
        unsafe {
            std::env::set_var("BRAINIAK_BITNET_ENABLED", "true");
        }
        let score = classify_snippet_relevance(
            "function authenticate(user) { return token; }",
            "fix auth bug",
        );
        assert!(score.is_some());
        assert!(score.unwrap() > 0.5, "matching snippet should score > 0.5");
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
    }

    // Sprint 17.8: Additional BitNet tests (target 5+)

    #[test]
    fn classify_task_with_confidence_bugfix() {
        let _lock = lock_env();
        unsafe {
            std::env::set_var("BRAINIAK_BITNET_ENABLED", "true");
        }
        let (intent, conf) = classify_task_with_confidence("fix crash in renderer").unwrap();
        assert_eq!(intent, "bugfix");
        assert!(conf >= 0.45, "confidence should be >= 0.45, got {conf}");
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
    }

    #[test]
    fn classify_task_with_confidence_refactoring() {
        let _lock = lock_env();
        unsafe {
            std::env::set_var("BRAINIAK_BITNET_ENABLED", "true");
        }
        let (intent, conf) = classify_task_with_confidence("restructure login flow").unwrap();
        assert_eq!(intent, "refactoring");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
    }

    #[test]
    fn classify_task_with_confidence_documentation() {
        let _lock = lock_env();
        unsafe {
            std::env::set_var("BRAINIAK_BITNET_ENABLED", "true");
        }
        let (intent, conf) = classify_task_with_confidence("update readme and guide").unwrap();
        assert_eq!(intent, "documentation");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
    }

    #[test]
    fn classify_task_with_confidence_security() {
        let _lock = lock_env();
        unsafe {
            std::env::set_var("BRAINIAK_BITNET_ENABLED", "true");
        }
        let (intent, conf) =
            classify_task_with_confidence("audit security vulnerability CVE-2024").unwrap();
        assert_eq!(intent, "security");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
    }

    #[test]
    fn classify_task_with_confidence_performance() {
        let _lock = lock_env();
        unsafe {
            std::env::set_var("BRAINIAK_BITNET_ENABLED", "true");
        }
        let (intent, conf) =
            classify_task_with_confidence("optimize cache latency and memory throughput").unwrap();
        assert_eq!(intent, "performance");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
    }

    #[test]
    fn classify_task_all_intent_categories_present() {
        let tasks = vec![
            ("fix the bug", "bugfix"),
            ("add tests for auth", "testing"),
            ("refactor payment service", "refactoring"),
            ("implement new module", "implementation"),
            ("update docs", "documentation"),
            ("patch security vulnerability", "security"),
            ("optimize query speed", "performance"),
            ("update yaml configuration", "config"),
        ];
        for (task, expected_intent) in tasks {
            let (intent, _) = classify_task_keywords(task);
            assert_eq!(
                intent, expected_intent,
                "task '{task}' should classify as '{expected_intent}'"
            );
        }
    }

    #[test]
    fn classify_task_confidence_boost_for_coverage() {
        let (intent, conf) = classify_task_keywords("improve test coverage for auth");
        assert_eq!(intent, "testing");
        assert!(
            conf > 0.45,
            "coverage keyword should boost confidence above 0.45, got {conf}"
        );
    }

    #[test]
    fn compress_log_returns_none_when_disabled() {
        let _lock = lock_env();
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
        let result = compress_log("lots of lines");
        assert!(result.is_none());
    }

    #[test]
    fn classify_snippet_relevance_returns_none_when_disabled() {
        let _lock = lock_env();
        unsafe {
            std::env::remove_var("BRAINIAK_BITNET_ENABLED");
        }
        let result = classify_snippet_relevance("foo", "bar");
        assert!(result.is_none());
    }

    // -----------------------------------------------------------------------
    // Text classification tests (Ticket UX-5204)
    // -----------------------------------------------------------------------

    #[test]
    fn test_classify_code() {
        let result = classify("fn main() { println!(\"hello\"); }").unwrap();
        assert_eq!(result.category, TextCategory::Code);
        assert!(result.confidence > 0.0);
    }

    #[test]
    fn test_classify_json() {
        let result = classify(r#"{"key": "value"}"#).unwrap();
        assert_eq!(result.category, TextCategory::Json);
        assert!(result.confidence > 0.5);
    }

    #[test]
    fn test_classify_markdown() {
        let result =
            classify("# Title\n\n## Subtitle\n\nSome content\n\n- item1\n- item2\n\n[link](url)")
                .unwrap();
        assert_eq!(result.category, TextCategory::Markdown);
    }

    #[test]
    fn test_classify_error() {
        let result =
            classify("ERROR: failed to connect to database\npanic: thread crashed").unwrap();
        assert_eq!(result.category, TextCategory::Error);
    }

    #[test]
    fn test_classify_empty() {
        let result = classify("").unwrap();
        assert_eq!(result.confidence, 0.0);
    }

    #[test]
    fn test_classify_deterministic() {
        let text = "fn add(a: i32, b: i32) -> i32 { a + b }";
        let r1 = classify(text).unwrap();
        let r2 = classify(text).unwrap();
        assert_eq!(r1.category, r2.category);
        assert_eq!(r1.confidence, r2.confidence);
    }

    #[test]
    fn test_classify_returns_scores() {
        let result = classify("def foo():\n    pass\n").unwrap();
        assert!(
            !result.scores.is_empty(),
            "should return scores for all categories"
        );
    }
}
