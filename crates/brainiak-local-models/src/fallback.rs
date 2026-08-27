use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbeddingFallbackPolicy {
    NativeOnly,
    NativeThenPython,
    PythonOnly,
    Bm25Only,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbeddingSelection {
    Native,
    PythonCompatibility,
    Bm25,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbeddingFallbackDecision {
    pub selection: EmbeddingSelection,
    pub policy: EmbeddingFallbackPolicy,
    pub reason: String,
    pub native_failure: Option<String>,
}

impl EmbeddingFallbackPolicy {
    pub fn select(
        self,
        native_available: bool,
        python_available: bool,
        native_failure: Option<&str>,
    ) -> EmbeddingFallbackDecision {
        let native_failure = native_failure.map(str::to_string);
        let (selection, reason) = match self {
            Self::NativeOnly if native_available => {
                (EmbeddingSelection::Native, "native provider is ready")
            }
            Self::NativeOnly => (
                EmbeddingSelection::Bm25,
                "native provider is unavailable and policy forbids Python fallback",
            ),
            Self::NativeThenPython if native_available => {
                (EmbeddingSelection::Native, "native provider is ready")
            }
            Self::NativeThenPython if python_available => (
                EmbeddingSelection::PythonCompatibility,
                "native provider failed; explicit Python compatibility fallback allowed",
            ),
            Self::NativeThenPython => (
                EmbeddingSelection::Bm25,
                "native and Python providers are unavailable",
            ),
            Self::PythonOnly if python_available => (
                EmbeddingSelection::PythonCompatibility,
                "Python compatibility provider selected explicitly",
            ),
            Self::PythonOnly => (
                EmbeddingSelection::Bm25,
                "Python compatibility provider is unavailable",
            ),
            Self::Bm25Only => (
                EmbeddingSelection::Bm25,
                "BM25-only policy selected explicitly",
            ),
        };
        EmbeddingFallbackDecision {
            selection,
            policy: self,
            reason: reason.to_string(),
            native_failure,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_only_never_selects_python() {
        let decision = EmbeddingFallbackPolicy::NativeOnly.select(false, true, Some("load failed"));
        assert_eq!(decision.selection, EmbeddingSelection::Bm25);
        assert!(decision.reason.contains("forbids Python"));
        assert_eq!(decision.native_failure.as_deref(), Some("load failed"));
    }

    #[test]
    fn explicit_native_then_python_policy_reports_python_fallback() {
        let decision = EmbeddingFallbackPolicy::NativeThenPython.select(
            false,
            true,
            Some("native unavailable"),
        );
        assert_eq!(decision.selection, EmbeddingSelection::PythonCompatibility);
        assert!(decision.reason.contains("explicit Python"));
    }

    #[test]
    fn unavailable_fallbacks_degrade_to_bm25() {
        assert_eq!(
            EmbeddingFallbackPolicy::NativeThenPython
                .select(false, false, None)
                .selection,
            EmbeddingSelection::Bm25
        );
        assert_eq!(
            EmbeddingFallbackPolicy::PythonOnly
                .select(false, false, None)
                .selection,
            EmbeddingSelection::Bm25
        );
        assert_eq!(
            EmbeddingFallbackPolicy::Bm25Only
                .select(true, true, None)
                .selection,
            EmbeddingSelection::Bm25
        );
    }
}
