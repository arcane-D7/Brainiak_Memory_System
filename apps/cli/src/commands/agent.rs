//! `agent` command group — S90-003 wave 2: process dispatch to `brainiak-agent`.
//!
//! The CLI no longer links `brainiak_agents`: every operation forwards argv
//! to the runner binary (S87-002 / S90-003), preserving output shapes.

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(
    _storage: &Storage,
    _base: &std::path::Path,
    command: AgentCommands,
) -> Result<()> {
    match command {
        AgentCommands::Create {
            workspace,
            role,
            provider,
            model,
            max_steps,
        } => {
            let mut args = vec![
                "create".into(),
                "--workspace".into(),
                workspace,
                "--role".into(),
                role,
                "--provider".into(),
                provider,
                "--model".into(),
                model,
            ];
            args.push("--max-steps".into());
            args.push(max_steps.to_string());
            dispatch_to_module("agent", &args)?;
        }
        AgentCommands::List { workspace } => {
            let mut args = vec!["list".into()];
            if let Some(ws) = workspace {
                args.push("--workspace".into());
                args.push(ws);
            }
            dispatch_to_module("agent", &args)?;
        }
        AgentCommands::Show { id } => {
            dispatch_to_module("agent", &["show".into(), "--id".into(), id])?;
        }
        AgentCommands::Run {
            id,
            task,
            workspace,
            max_steps,
        } => {
            let mut args = vec!["run".into(), "--id".into(), id, "--task".into(), task];
            if let Some(ws) = workspace {
                args.push("--workspace".into());
                args.push(ws);
            }
            if let Some(ms) = max_steps {
                args.push("--max-steps".into());
                args.push(ms.to_string());
            }
            dispatch_to_module("agent", &args)?;
        }
        AgentCommands::RunHistory { workspace, limit } => {
            let mut args = vec![
                "run-history".into(),
                "--workspace".into(),
                workspace,
                "--limit".into(),
                limit.to_string(),
            ];
            dispatch_to_module("agent", &args)?;
        }
    }

    Ok(())
}
