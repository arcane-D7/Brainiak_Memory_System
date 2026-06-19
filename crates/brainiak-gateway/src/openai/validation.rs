//! Request validation for OpenAI-compatible requests.
//!
//! Validates incoming requests from GitHub Copilot BYOK. Unknown fields
//! are gracefully ignored (they don't cause errors) — this is handled by
//! the `#[serde(flatten)] extra` field in `ChatCompletionRequest`.

use crate::openai::request::ChatCompletionRequest;

/// Validates an incoming chat completion request.
///
/// Returns `Ok(())` if the request is valid, or an error message if not.
///
/// # Rules
///
/// - `model` must not be empty.
/// - `messages` must not be empty.
/// - Each message must have a non-empty `role`.
///
/// Unknown fields are NOT validated — they are forwarded to the provider.
pub fn validate_chat_request(request: &ChatCompletionRequest) -> Result<(), String> {
    if request.model.is_empty() {
        return Err("field 'model' is required and must not be empty".to_string());
    }
    if request.messages.is_empty() {
        return Err("field 'messages' is required and must not be empty".to_string());
    }
    for (i, msg) in request.messages.iter().enumerate() {
        if msg.role.is_empty() {
            return Err(format!(
                "messages[{i}].role is required and must not be empty"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openai::request::{ChatCompletionRequest, OpenAiMessage};

    fn make_request() -> ChatCompletionRequest {
        ChatCompletionRequest {
            model: "test-model".to_string(),
            messages: vec![OpenAiMessage {
                role: "user".to_string(),
                content: Some(serde_json::Value::String("hello".to_string())),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn valid_request_passes() {
        let req = make_request();
        assert!(validate_chat_request(&req).is_ok());
    }

    #[test]
    fn empty_model_fails() {
        let mut req = make_request();
        req.model = "".to_string();
        assert!(validate_chat_request(&req).is_err());
    }

    #[test]
    fn empty_messages_fails() {
        let mut req = make_request();
        req.messages = vec![];
        assert!(validate_chat_request(&req).is_err());
    }

    #[test]
    fn empty_role_fails() {
        let mut req = make_request();
        req.messages[0].role = "".to_string();
        assert!(validate_chat_request(&req).is_err());
    }

    #[test]
    fn unknown_fields_do_not_cause_error() {
        // Unknown fields are captured in `extra` and should not cause validation errors.
        let mut req = make_request();
        req.extra.insert(
            "custom_param".to_string(),
            serde_json::Value::String("value".to_string()),
        );
        assert!(validate_chat_request(&req).is_ok());
    }
}
