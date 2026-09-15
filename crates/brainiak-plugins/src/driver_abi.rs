//! Model driver ABI (S85-003): providers as process modules.
//!
//! The host resolves a provider id to a driver via `~/.brainiak/drivers/
//! <provider>/manifest.json` (S82-007) and talks to the driver **process**
//! over a line-delimited JSON-RPC stdio protocol — the same shape the
//! gateway already uses. This keeps the host free of provider adapter code:
//! adding/updating a provider never rebuilds the host.
//!
//! Protocol (one JSON object per line on the driver's stdout):
//!   → {"op":"health"}                       ← {"ok":true,"message":"..."}
//!   → {"op":"list_models"}                  ← {"ok":true,"models":[...]}
//!   → {"op":"chat","request":{...}}         ← {"ok":true,"response":{...}}
//!   → {"op":"embed","request":{...}}        ← {"ok":true,"response":{...}}
//!
//! Drivers without a binary on PATH fall back to the built-in adapter
//! (transitional, until every provider ships as a process).

use brainiak_models::{ChatRequest, ChatResponse, ModelClient, ModelInfo, ProviderHealth};
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

#[derive(Debug, thiserror::Error)]
pub enum DriverError {
    #[error("driver binary not found: {0}")]
    NotFound(String),
    #[error("driver protocol error: {0}")]
    Protocol(String),
    #[error("driver io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("driver serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

struct DriverProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl DriverProcess {
    fn spawn(binary: &std::path::Path) -> Result<Self, DriverError> {
        let mut child = Command::new(binary)
            .arg("driver")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| DriverError::Protocol("driver stdin unavailable".into()))?;
        let stdout = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| DriverError::Protocol("driver stdout unavailable".into()))?,
        );
        Ok(Self {
            child,
            stdin,
            stdout,
        })
    }

    fn request(&mut self, payload: &Value) -> Result<Value, DriverError> {
        let line = serde_json::to_string(payload)?;
        writeln!(self.stdin, "{line}")?;
        self.stdin.flush()?;
        let mut reply = String::new();
        self.stdout.read_line(&mut reply)?;
        serde_json::from_str(&reply)
            .map_err(|e| DriverError::Protocol(format!("invalid driver reply: {e}")))
    }
}

impl Drop for DriverProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A provider behind a driver process, implementing ModelClient.
pub struct ProcessDriver {
    provider_id: String,
    process: Mutex<DriverProcess>,
}

impl ProcessDriver {
    /// Provider id this driver serves (provenance for `model list`).
    pub fn provider_id(&self) -> &str {
        &self.provider_id
    }
    /// Resolve the driver binary for a provider: `~/.brainiak/bin/
    /// brainiak-driver-<provider>` then PATH.
    pub fn resolve(provider_id: &str) -> Option<std::path::PathBuf> {
        let exe = format!("brainiak-driver-{provider_id}");
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(std::path::PathBuf::from)
            .unwrap_or_default();
        let bin_dir = home.join(".brainiak").join("bin");
        let candidates = [bin_dir.join(&exe), bin_dir.join(format!("{exe}.exe"))];
        candidates.iter().find(|p| p.exists()).cloned().or_else(|| {
            std::env::var_os("PATH").and_then(|paths| {
                std::env::split_paths(&paths).find_map(|dir| {
                    let full = dir.join(&exe);
                    if full.exists() {
                        Some(full)
                    } else {
                        let win = dir.join(format!("{exe}.exe"));
                        win.exists().then_some(win)
                    }
                })
            })
        })
    }

    pub fn connect(provider_id: &str) -> Result<Self, DriverError> {
        let binary = Self::resolve(provider_id)
            .ok_or_else(|| DriverError::NotFound(format!("brainiak-driver-{provider_id}")))?;
        Ok(Self {
            provider_id: provider_id.to_string(),
            process: Mutex::new(DriverProcess::spawn(&binary)?),
        })
    }

    fn rpc(&self, payload: &Value) -> Result<Value, DriverError> {
        let mut proc = self
            .process
            .lock()
            .map_err(|e| DriverError::Protocol(format!("lock: {e}")))?;
        proc.request(payload)
    }
}

#[async_trait::async_trait]
impl ModelClient for ProcessDriver {
    async fn health_check(&self) -> anyhow::Result<ProviderHealth> {
        let reply = self
            .rpc(&serde_json::json!({"op": "health"}))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(ProviderHealth {
            ok: reply.get("ok").and_then(|v| v.as_bool()).unwrap_or(false),
            message: reply
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("driver")
                .to_string(),
        })
    }

    async fn list_models(&self) -> anyhow::Result<Vec<ModelInfo>> {
        let reply = self
            .rpc(&serde_json::json!({"op": "list_models"}))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let models = reply
            .get("models")
            .cloned()
            .unwrap_or(serde_json::Value::Array(vec![]));
        serde_json::from_value(models).map_err(|e| anyhow::anyhow!("models: {e}"))
    }

    async fn chat(&self, request: ChatRequest) -> anyhow::Result<ChatResponse> {
        let req = serde_json::to_value(&request).map_err(|e| anyhow::anyhow!("serialize: {e}"))?;
        let reply = self
            .rpc(&serde_json::json!({"op": "chat", "request": req}))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let response = reply
            .get("response")
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("missing response"))?;
        serde_json::from_value(response).map_err(|e| anyhow::anyhow!("deserialize: {e}"))
    }
}

/// Was the process-dispatch driver used for this provider? (Provenance for
/// `brainiak model list`.)
pub fn driver_available(provider_id: &str) -> bool {
    ProcessDriver::resolve(provider_id).is_some()
}
