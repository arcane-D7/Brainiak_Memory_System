# Standalone Services

Independently installable process products. Each binary has its own lifecycle,
configuration, and policy and does not require the Brainiak CLI host, dashboard,
harness, or desktop.

## brainiak-gateway

Standalone [OI]-compatible gateway. Depends on `brainiak-gateway` crate and
provider configuration only.

```bash
# Validate configuration and provider capability state (no server start).
brainiak-gateway --config brainiak.providers.yaml health

# Start the gateway. Single provider is selected implicitly; pass --provider
# when more than one is configured.
BRAINIAK_OPENROUTER_API_KEY=... brainiak-gateway --config brainiak.providers.yaml serve --bind 127.0.0.1:7748 --provider openrouter
```

Behavior:

- `health` reports each provider's id, kind, base URL, key environment variable,
  whether the key is present, and model count. Missing keys are reported but do
  not fail health; `serve` fails closed when the selected provider's key is
  unset.
- Configuration comes from `--config` or `BRAINIAK_GATEWAY_CONFIG`. Missing,
  invalid, or provider-less configuration fails before startup.
- Provider kind must be one of the documented kinds; unknown kinds are rejected.
- Offline startup: binding and health work without provider reachability; the
  first proxied request surfaces the upstream error.

## brainiak-sandbox

Standalone policy-approved task runner. Depends on the `brainiak-sandbox`
crate only — no memory, harness, gateway, dashboard, or CLI dependencies.

```bash
# Verify the policy loads (JSON file with allowed_tasks + optional custom_tasks).
brainiak-sandbox --config policy.json health

# Run one task. cwd must exist; tasks outside allowed_tasks are rejected.
brainiak-sandbox --config policy.json run --task git_status --cwd ./my-repo --args '{}'
```

Policy contract (JSON):

```json
{
  "allowed_tasks": ["git_status", "git_diff", "pnpm_test", "cargo_check"],
  "custom_tasks": [
    { "id": "docs_lint", "command": "node", "args": ["lint-docs.js"], "timeout_secs": 30 }
  ]
}
```

Fail-closed rules:

- Missing policy (`--config` unset and `BRAINIAK_SANDBOX_CONFIG` unset), empty
  `allowed_tasks`, unknown task, nonexistent cwd, and non-object `--args` all
  fail before spawning anything.
- Custom task commands cannot be absolute paths or contain shell
  metacharacters; task args cannot contain metacharacters, `..` traversal,
  or absolute paths. Null bytes are rejected.
- Output is redacted for known secret keys and private-key markers before it is
  returned.
- Timeout cancels the child process: at the deadline the runner kills the
  child and waits for it instead of leaking an orphan (covered by
  `timeout_cancels_runaway_task`).

## Gateway CLI integration (unchanged)

`brainiak gateway serve` in the complete CLI still forwards to the installed
module binary. The standalone `brainiak-gateway` is the same service without
requiring the CLI host, so it can be installed, updated, and rolled back
independently.
