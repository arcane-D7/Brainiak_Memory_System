# Runtime Modes

Brainiak supports four runtime modes that control how agents execute and whether they can use remote providers.

| Mode | Description | Use When |
|------|-------------|----------|
| `standard` | Normal operation. Remote model providers allowed (subject to workspace policy allowlist). All features enabled. | Default for most development work. |
| `online_only` | Requires at least one remote model provider. Local models are not allowed. Enforces that `deny_all_remote_providers` is `false`. | When you want to guarantee remote API usage (e.g., for cost tracking or team standardisation). |
| `local_micro_agent` | Reserved for future BitNet local model integration. Currently falls back to `standard`. | Planned for when BitNet local model support is functional. |
| `hybrid` | Auto-selects between local and remote providers per-task based on workspace policy and token budget. | When you want the system to choose the most cost-effective model for each request. |

## How to Set

Set the runtime mode when creating a workspace:

```bash
brainiak workspace create my-app --path /path/to/project --runtime-mode standard
```

Or change mode later:

```bash
brainiak workspace set-mode my-app --mode online_only
```

## Security Impact

| Mode | `.env`/`.ssh` Access | Remote Providers | Policy Override |
|------|----------------------|------------------|-----------------|
| `standard` | Filtered by policy | Allowed if in allowlist | No |
| `online_only` | Filtered by policy | Required | No |
| `local_micro_agent` | Filtered by policy | Blocked if policy says so | No |
| `hybrid` | Filtered by policy | Conditionally allowed | No |

**All modes** respect the workspace policy engine (`brainiak-policy`). The runtime mode is a higher-level selection that influences defaults, not a security override.

## Notes

- `local_micro_agent` is currently a placeholder — BitNet integration is `BRAINIAK_BITNET_ENABLED` heuristic stub only.
- The dashboard UI shows all four modes in the workspace settings dropdown.
