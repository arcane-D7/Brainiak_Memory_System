use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BitNetInference {
    pub intent: String,
    pub confidence: f32,
    pub summary: String,
}

pub fn classify_task(task: &str) -> Option<BitNetInference> {
    if !is_enabled() {
        return None;
    }
    let low = task.to_lowercase();
    let intent = if low.contains("fix") || low.contains("bug") {
        "bugfix"
    } else if low.contains("test") {
        "testing"
    } else {
        "implementation"
    };
    Some(BitNetInference {
        intent: intent.to_string(),
        confidence: 0.88,
        summary: format!("bitnet classified task as {intent}"),
    })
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
