//! Brainiak user configuration file (`~/.brainiak/brainiak.json`).
//!
//! Styled after VS Code's settings.json: JSON with comments allowed (JSONC),
//! unknown keys ignored (forward compatibility), sensible defaults, and the
//! file is always optional — everything works with the built-in defaults.
//!
//! Precedence (highest wins):
//! 1. Environment variables (`BRAINIAK_API_KEY`, `BRAINIAK_MODE`, …)
//! 2. `brainiak.json`
//! 3. Built-in defaults

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Root of the user-facing configuration file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct BrainiakConfig {
    /// Services and startup behaviour.
    #[serde(default)]
    pub services: ServicesConfig,
    /// REST API server settings.
    #[serde(default)]
    pub api: ApiConfig,
    /// MCP server settings.
    #[serde(default)]
    pub mcp: McpConfig,
    /// Telemetry / crash reporting opt-in.
    #[serde(default)]
    pub telemetry: TelemetryConfig,
    /// Local model (embedding/reranker) defaults.
    #[serde(default)]
    pub models: ModelsConfig,
}

/// Auto-start and process lifecycle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ServicesConfig {
    /// Start the REST API server automatically when the OS boots.
    /// Implemented via the Windows Run registry key (user scope).
    #[serde(default)]
    pub auto_start_api: bool,
    /// Start the MCP HTTP server automatically when the OS boots.
    #[serde(default)]
    pub auto_start_mcp: bool,
    /// Keep a lockfile guard so a second `brainiak api` exits instead of
    /// failing with a port conflict (default true).
    #[serde(default = "default_true")]
    pub single_instance: bool,
}

impl Default for ServicesConfig {
    fn default() -> Self {
        Self {
            auto_start_api: false,
            auto_start_mcp: false,
            single_instance: true,
        }
    }
}

/// REST API settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ApiConfig {
    /// Bind address for `brainiak api`.
    #[serde(default = "default_api_addr")]
    pub bind: String,
    /// "local" (127.0.0.1 only) or "online" (requires an API key).
    #[serde(default = "default_api_mode")]
    pub mode: String,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            bind: default_api_addr(),
            mode: default_api_mode(),
        }
    }
}

/// MCP settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct McpConfig {
    /// Transport advertised in generated mcp.json files: "stdio" or "http".
    #[serde(default = "default_mcp_transport")]
    pub transport: String,
    /// Bind port for http transport.
    #[serde(default = "default_mcp_port")]
    pub port: u16,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            transport: default_mcp_transport(),
            port: default_mcp_port(),
        }
    }
}

/// Telemetry opt-in (mirrors the DB flag; the DB remains authoritative).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TelemetryConfig {
    #[serde(default)]
    pub crash_reports: bool,
}

/// Local model defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ModelsConfig {
    /// Preferred embedding provider id registered via `brainiak model add`.
    #[serde(default)]
    pub embedding_provider_id: Option<String>,
}

fn default_true() -> bool {
    true
}
fn default_api_addr() -> String {
    "127.0.0.1:7747".to_string()
}
fn default_api_mode() -> String {
    "local".to_string()
}
fn default_mcp_transport() -> String {
    "stdio".to_string()
}
fn default_mcp_port() -> u16 {
    7748
}

/// Errors while loading the configuration file.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("failed to read {0}: {1}")]
    Read(String, std::io::Error),
    #[error("failed to parse {0}: {1}")]
    Parse(String, String),
}

impl BrainiakConfig {
    /// Default path: `<brainiak_home>/brainiak.json`.
    pub fn default_path(base_dir: &Path) -> PathBuf {
        base_dir.join("brainiak.json")
    }

    /// Load the config file. Missing file = defaults. Parse errors are
    /// reported as `Err` so callers can warn instead of silently ignoring
    /// a typo'd file.
    pub fn load(base_dir: &Path) -> Result<Self, ConfigError> {
        Self::load_from(&Self::default_path(base_dir))
    }

    /// Load from an explicit path. A missing file yields defaults (not an error).
    pub fn load_from(path: &Path) -> Result<Self, ConfigError> {
        let raw = match std::fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(e) => return Err(ConfigError::Read(path.display().to_string(), e)),
        };
        Self::parse_jsonc(&raw, &path.display().to_string())
    }

    /// Parse JSON with comments (JSONC) and trailing commas tolerated —
    /// matching the lenient style of VS Code settings.
    pub fn parse_jsonc(raw: &str, origin: &str) -> Result<Self, ConfigError> {
        let stripped = strip_comments(raw);
        serde_json::from_str(&stripped)
            .map_err(|e| ConfigError::Parse(origin.to_string(), e.to_string()))
    }

    /// Write a default config file (only if it does not already exist).
    /// Returns true when the file was created.
    pub fn scaffold(base_dir: &Path) -> std::io::Result<bool> {
        let path = Self::default_path(base_dir);
        if path.exists() {
            return Ok(false);
        }
        let template = r#"{
  // Brainiak configuration — JSON with comments (like VS Code settings.json).
  // Everything below is optional; delete keys to fall back to defaults.

  "services": {
    "autoStartApi": false,    // start the REST API when the OS boots
    "autoStartMcp": false,    // start the MCP HTTP server when the OS boots
    "singleInstance": true    // guard against two `brainiak api` processes
  },

  "api": {
    "bind": "127.0.0.1:7747", // REST API address
    "mode": "local"           // "local" (loopback only) or "online"
  },

  "mcp": {
    "transport": "stdio",     // "stdio" (IDE spawns the CLI) or "http"
    "port": 7748              // used when transport is "http"
  },

  "telemetry": {
    "crashReports": false     // opt-in crash reporting (see docs/security-model.md)
  },

  "models": {
    "embeddingProviderId": null // id registered via `brainiak model add`
  }
}
"#;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, template)?;
        Ok(true)
    }
}

/// Strip `//` line comments and `/* */` block comments, ignoring string
/// literals (so URLs like "https://…" survive). Trailing commas are removed
/// so hand-edited files parse like VS Code settings.
fn strip_comments(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut in_string = false;
    let mut escaped = false;
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                out.push(ch);
                i += 1;
            }
            '/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            '/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            }
            _ => {
                out.push(ch);
                i += 1;
            }
        }
    }
    // Remove trailing commas before } or ] (outside strings — strings were
    // already normalized above; this pass is safe because a trailing comma
    // inside a string literal would have a `"` before the comma).
    let mut result = String::with_capacity(out.len());
    let mut prev_ws_comma = false;
    let chars: Vec<char> = out.chars().collect();
    let mut in_str = false;
    let mut esc = false;
    for (idx, &ch) in chars.iter().enumerate() {
        if in_str {
            result.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                result.push(ch);
            }
            ',' => {
                // Look ahead: if the next non-whitespace char is } or ], drop the comma.
                let mut j = idx + 1;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                    prev_ws_comma = true; // skip this comma
                } else {
                    result.push(ch);
                }
            }
            _ => {
                let _ = prev_ws_comma;
                prev_ws_comma = false;
                result.push(ch);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_file_missing() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = BrainiakConfig::load(dir.path()).unwrap();
        assert_eq!(cfg.api.bind, "127.0.0.1:7747");
        assert!(!cfg.services.auto_start_api);
        assert!(!cfg.telemetry.crash_reports);
    }

    #[test]
    fn parses_jsonc_with_comments_and_trailing_comma() {
        let raw = r#"
        {
            // services block
            "services": {
                "autoStartApi": true, // boot start
                "autoStartMcp": false,
            },
            "api": { "bind": "127.0.0.1:9999", /* block comment */ },
            "telemetry": { "crashReports": true, },
        }"#;
        let cfg = BrainiakConfig::parse_jsonc(raw, "test").unwrap();
        assert!(cfg.services.auto_start_api);
        assert!(!cfg.services.auto_start_mcp);
        assert_eq!(cfg.api.bind, "127.0.0.1:9999");
        assert!(cfg.telemetry.crash_reports);
    }

    #[test]
    fn urls_inside_strings_survive_comment_stripping() {
        let raw = r#"{ "api": { "bind": "127.0.0.1:7747", "mode": "local" }, "note": "https://example.com//path" }"#;
        let cfg = BrainiakConfig::parse_jsonc(raw, "test").unwrap();
        assert_eq!(cfg.api.bind, "127.0.0.1:7747");
    }

    #[test]
    fn unknown_keys_are_ignored_forward_compatible() {
        let raw = r#"{ "futureFeature": { "x": 1 }, "api": { "mode": "online" } }"#;
        let cfg = BrainiakConfig::parse_jsonc(raw, "test").unwrap();
        assert_eq!(cfg.api.mode, "online");
    }

    #[test]
    fn parse_error_reports_origin() {
        let raw = r#"{ "api": { "bind": 123 } }"#; // wrong type
        let err = BrainiakConfig::parse_jsonc(raw, "my-file.json").unwrap_err();
        assert!(err.to_string().contains("my-file.json"));
    }

    #[test]
    fn scaffold_creates_file_once() {
        let dir = tempfile::tempdir().unwrap();
        assert!(BrainiakConfig::scaffold(dir.path()).unwrap());
        assert!(!BrainiakConfig::scaffold(dir.path()).unwrap());
        // Scaffolded file must parse.
        let cfg = BrainiakConfig::load(dir.path()).unwrap();
        assert!(!cfg.services.auto_start_api);
    }
}
