//! brainiak-terminal — A standalone terminal wrapper binary.
//!
//! Wraps the native shell (pwsh, bash, zsh) with:
//! - Real-time mirror logs
//! - Background process management
//! - Structured output search
//! - Process lifecycle control

mod cli;
mod log;
mod manager;
mod native;
mod output;
mod runner;
mod shell;

use clap::Parser;

fn main() -> anyhow::Result<()> {
    let args = cli::Cli::parse();
    args.execute()
}
