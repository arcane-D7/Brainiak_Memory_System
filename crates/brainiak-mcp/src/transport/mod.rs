//! Brainiak MCP — Transport layer.
//!
//! Contains JSON-RPC 2.0 dispatch, stdio transport, HTTP server, and proxy mode.

mod jsonrpc;
mod proxy;
mod stdio;

pub use http::serve_http;
pub use jsonrpc::{handle_jsonrpc_message, jsonrpc_error, write_jsonrpc_message};
pub use proxy::serve_stdio_proxy;
pub use stdio::{MCP_HTTP_PORT, serve_stdio};

pub mod http;
