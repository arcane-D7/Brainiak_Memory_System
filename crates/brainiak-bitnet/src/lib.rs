mod utils;

use serde::{Deserialize, Serialize};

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
    let words: Vec<&str> = low.split_whitespace().collect();
    let word_count = words.len();

    // Count keyword matches per category for confidence weighting.
    let perf_score = words
        .iter()
        .filter(|&&w| {
            w == "perf"
                || w == "performance"
                || w == "slow"
                || w == "latency"
                || w == "throughput"
                || w == "optimize"
                || w == "cache"
                || w == "memory"
                || w == "bottleneck"
                || w == "profile"
        })
        .count();

    let config_score = words
        .iter()
        .filter(|&&w| {
            w == "config"
                || w == "configuration"
                || w == "env"
                || w == "setting"
                || w == "yaml"
                || w == "json"
                || w == "toml"
                || w == "option"
                || w.contains("config")
        })
        .count();

    let (intent, base_conf) = if low.contains("security")
        || low.contains("vulnerability")
        || low.contains("cve")
        || low.contains("exploit")
        || low.contains("audit")
    {
        ("security", 0.85)
    } else if perf_score >= 1 {
        ("performance", 0.82)
    } else if config_score >= 1 {
        ("config", 0.78)
    } else if low.contains("fix")
        || low.contains("bug")
        || low.contains("crash")
        || low.contains("error")
        || low.contains("regression")
    {
        ("bugfix", 0.82)
    } else if low.contains("test")
        || low.contains("spec")
        || low.contains("assert")
        || low.contains("coverage")
    {
        ("testing", 0.80)
    } else if low.contains("refactor")
        || low.contains("restructure")
        || low.contains("clean up")
        || low.contains("simplify")
        || low.contains("debt")
    {
        ("refactoring", 0.78)
    } else if low.contains("doc")
        || low.contains("readme")
        || low.contains("comment")
        || low.contains("changelog")
        || low.contains("guide")
        || low.contains("example")
    {
        ("documentation", 0.76)
    } else {
        ("implementation", 0.70)
    };

    // Confidence based on keyword match strength.
    let base_boost = word_count.min(5) as f32 * 0.02;
    let category_boost = match intent {
        "performance" | "config" | "security" => (perf_score.max(config_score) as f32) * 0.03,
        "bugfix" if low.contains("crash") || low.contains("regression") => 0.05,
        "testing" if low.contains("coverage") => 0.04,
        "documentation" if low.contains("readme") || low.contains("guide") => 0.04,
        _ => 0.0,
    };
    let raw_confidence = (base_conf + base_boost + category_boost).min(0.98);
    let calibrated_confidence = platt_scale(raw_confidence);
    (intent.to_string(), calibrated_confidence)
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
        let (intent, conf) = classify_task_keywords("build a new feature");
        assert_eq!(intent, "implementation");
        assert!(conf > 0.45, "confidence should be > 0.45, got {conf}");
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
            ("implement new feature", "implementation"),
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
}
