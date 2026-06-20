use super::engine::{ContentType, PolicyInputs};

/// Risk scorer — calculates a risk score for policy inputs.
#[derive(Default)]
pub struct RiskScorer;

impl RiskScorer {
    pub fn new() -> Self {
        Self
    }

    pub fn score(&self, inputs: &PolicyInputs) -> f64 {
        let mut score: f64 = 0.0;

        // Content sensitivity
        if inputs.secret_type.is_some() {
            score += 0.3;
        }
        if inputs.content_type == Some(ContentType::PrivateKey) {
            score += 0.4;
        }
        if inputs.content_type == Some(ContentType::Secrets) {
            score += 0.3;
        }
        if inputs.content_type == Some(ContentType::Pii) {
            score += 0.2;
        }

        // Provider trust
        if inputs.provider_id.as_deref() == Some("local") {
            score -= 0.2;
        }

        // Request size
        if inputs.context_size > 10_000 {
            score += 0.1;
        }
        if inputs.context_size > 50_000 {
            score += 0.1;
        }

        score.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::scanner::SecretType;

    #[test]
    fn test_risk_score_zero_for_empty_inputs() {
        let scorer = RiskScorer::new();
        let inputs = PolicyInputs::default();
        let score = scorer.score(&inputs);
        assert_eq!(score, 0.0);
    }

    #[test]
    fn test_risk_score_secret_type() {
        let scorer = RiskScorer::new();
        let inputs = PolicyInputs {
            secret_type: Some(SecretType::OpenAiKey),
            ..Default::default()
        };
        let score = scorer.score(&inputs);
        assert!((score - 0.3).abs() < 1e-6);
    }

    #[test]
    fn test_risk_score_private_key() {
        let scorer = RiskScorer::new();
        let inputs = PolicyInputs {
            content_type: Some(ContentType::PrivateKey),
            ..Default::default()
        };
        let score = scorer.score(&inputs);
        assert!((score - 0.4).abs() < 1e-6);
    }

    #[test]
    fn test_risk_score_local_provider_reduces() {
        let scorer = RiskScorer::new();
        let inputs = PolicyInputs {
            secret_type: Some(SecretType::OpenAiKey),
            provider_id: Some("local".to_string()),
            ..Default::default()
        };
        let score = scorer.score(&inputs);
        assert!((score - 0.1).abs() < 1e-6);
    }

    #[test]
    fn test_risk_score_large_context() {
        let scorer = RiskScorer::new();
        let inputs = PolicyInputs {
            context_size: 60_000,
            ..Default::default()
        };
        let score = scorer.score(&inputs);
        assert!((score - 0.2).abs() < 1e-6);
    }

    #[test]
    fn test_risk_score_clamped() {
        let scorer = RiskScorer::new();
        let inputs = PolicyInputs {
            secret_type: Some(SecretType::OpenAiKey),
            content_type: Some(ContentType::PrivateKey),
            context_size: 60_000,
            ..Default::default()
        };
        let score = scorer.score(&inputs);
        // 0.3 + 0.4 + 0.1 + 0.1 = 0.9
        assert!((score - 0.9).abs() < 1e-6);
    }
}
