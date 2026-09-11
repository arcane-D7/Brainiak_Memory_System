//! $name` command group — extracted from main.rs (modularity audit 2026-09-11).

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(
    storage: &Storage,
    base: &std::path::Path,
    command: PolicyCommands,
) -> Result<()> {
    match command {
        PolicyCommands::Show { workspace } => {
            let json = storage.load_workspace_policy(&workspace)?;
            match json {
                None => println!("no_policy_set ΓÇö using defaults"),
                Some(j) => {
                    let v: serde_json::Value = serde_json::from_str(&j)?;
                    println!("{}", serde_json::to_string_pretty(&v)?);
                }
            }
        }
        PolicyCommands::Set { workspace, preset } => {
            let preset_enum = match preset.to_lowercase().as_str() {
                "personal" => brainiak_policy::PolicyPreset::Personal,
                "team" => brainiak_policy::PolicyPreset::Team,
                "company-strict" => brainiak_policy::PolicyPreset::CompanyStrict,
                other => {
                    return Err(anyhow!(
                        "unknown preset '{}' ΓÇö valid: personal, team, company-strict",
                        other
                    ));
                }
            };
            let policy = WorkspacePolicy {
                workspace_id: workspace.clone(),
                preset: preset_enum,
                ..Default::default()
            };
            let json = serde_json::to_string(&policy)?;
            storage.save_workspace_policy(&workspace, &json)?;
            println!("policy_set:{workspace} preset:{preset}");
        }
        PolicyCommands::AllowTool { workspace, tool } => {
            let raw = storage
                .load_workspace_policy(&workspace)?
                .unwrap_or_else(|| {
                    serde_json::to_string(&WorkspacePolicy {
                        workspace_id: workspace.clone(),
                        ..Default::default()
                    })
                    .unwrap()
                });
            let mut policy: WorkspacePolicy = serde_json::from_str(&raw)?;
            if !policy.tool_allowlist.contains(&tool) {
                policy.tool_allowlist.push(tool.clone());
            }
            policy.tool_denylist.retain(|t| t != &tool);
            storage.save_workspace_policy(&workspace, &serde_json::to_string(&policy)?)?;
            println!("tool_allowed:{tool}");
        }
        PolicyCommands::DenyTool { workspace, tool } => {
            let raw = storage
                .load_workspace_policy(&workspace)?
                .unwrap_or_else(|| {
                    serde_json::to_string(&WorkspacePolicy {
                        workspace_id: workspace.clone(),
                        ..Default::default()
                    })
                    .unwrap()
                });
            let mut policy: WorkspacePolicy = serde_json::from_str(&raw)?;
            if !policy.tool_denylist.contains(&tool) {
                policy.tool_denylist.push(tool.clone());
            }
            policy.tool_allowlist.retain(|t| t != &tool);
            storage.save_workspace_policy(&workspace, &serde_json::to_string(&policy)?)?;
            println!("tool_denied:{tool}");
        }
        PolicyCommands::AllowProvider {
            workspace,
            provider,
        } => {
            let raw = storage
                .load_workspace_policy(&workspace)?
                .unwrap_or_else(|| {
                    serde_json::to_string(&WorkspacePolicy {
                        workspace_id: workspace.clone(),
                        ..Default::default()
                    })
                    .unwrap()
                });
            let mut policy: WorkspacePolicy = serde_json::from_str(&raw)?;
            if !policy.approved_model_providers.contains(&provider) {
                policy.approved_model_providers.push(provider.clone());
            }
            storage.save_workspace_policy(&workspace, &serde_json::to_string(&policy)?)?;
            println!("provider_approved:{provider}");
        }
        PolicyCommands::Suggest { workspace } => {
            use brainiak_policy::{AuditEventSummary, suggest_policy_updates};

            // Load policy (or default).
            let raw = storage
                .load_workspace_policy(&workspace)?
                .unwrap_or_else(|| {
                    serde_json::to_string(&WorkspacePolicy {
                        workspace_id: workspace.clone(),
                        ..Default::default()
                    })
                    .unwrap()
                });
            let policy: WorkspacePolicy = serde_json::from_str(&raw)?;

            // Load recent audit events and aggregate into summaries.
            let events = storage.list_audit_events(&workspace, 500)?;
            let mut agg: std::collections::HashMap<(String, String, String), usize> =
                std::collections::HashMap::new();
            for ev in &events {
                let key = (
                    ev.event_type.clone(),
                    ev.detail.clone(),
                    ev.decision.clone(),
                );
                *agg.entry(key).or_default() += 1;
            }
            let summaries: Vec<AuditEventSummary> = agg
                .into_iter()
                .map(
                    |((event_type, detail, decision), count)| AuditEventSummary {
                        event_type,
                        detail,
                        decision,
                        count,
                    },
                )
                .collect();

            let suggestions = suggest_policy_updates(&summaries, &policy);
            if suggestions.is_empty() {
                println!("no_suggestions: policy looks good for workspace '{workspace}'");
            } else {
                println!("Policy suggestions for workspace '{workspace}':\n");
                for (i, s) in suggestions.iter().enumerate() {
                    println!("  [{}] {} ΓÇö {}", i + 1, s.kind.to_uppercase(), s.target);
                    println!("      Reason: {}", s.reason);
                    println!(
                        "      Confidence: {:.0}%  |  Current state: {}",
                        s.confidence * 100.0,
                        s.current_state
                    );
                    println!();
                }
            }
        }
    }

    Ok(())
}
