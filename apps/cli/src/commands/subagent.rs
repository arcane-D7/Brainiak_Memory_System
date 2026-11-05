//! `subagent` command group — S90-003: process dispatch to `brainiak-subagent`.
//!
//! The CLI no longer links `brainiak_subagents`: every operation forwards
//! argv to the runner binary (S90-003), preserving output shapes.

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(
    _storage: &Storage,
    _base: &std::path::Path,
    command: SubagentCommands,
) -> Result<()> {
    match command {
        SubagentCommands::Setup => {
            dispatch_to_module("subagent", &["setup".into()])?;
        }
        SubagentCommands::Create {
            profile,
            provider,
            workspace,
            model_strategy,
            install,
            global,
        } => {
            let mut args = vec![
                "create".into(),
                profile,
                "--provider".into(),
                provider,
                "--workspace".into(),
                workspace,
                "--model-strategy".into(),
                model_strategy,
            ];
            if install {
                args.push("--install".into());
            }
            if global {
                args.push("--global".into());
            }
            dispatch_to_module("subagent", &args)?;
        }
        SubagentCommands::Models { provider } => {
            dispatch_to_module("subagent", &["models".into(), provider])?;
        }
        SubagentCommands::Test { id } => {
            dispatch_to_module("subagent", &["test".into(), id])?;
        }
        SubagentCommands::Install { id } => {
            dispatch_to_module("subagent", &["install".into(), id])?;
        }
    }

    Ok(())
}
