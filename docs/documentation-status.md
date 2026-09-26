# Documentation Status

Validated against the current repository checkout and the implementation surfaces listed in [the documentation index](README.md).

## Active

The guides in `docs/` describe the current CLI, REST API, MCP server, gateway, dashboard, desktop app, storage model, security controls, and development workflow. They intentionally prefer stable contracts and source-of-truth pointers over copied implementation details that drift quickly.

## Archived

The previous versions of the public guides are preserved under [deprecated](deprecated/). They contain useful historical explanations, but their examples are not guaranteed to work with the current code.

## Historical by design

The following directories are records, not live product references:

- `audits/` — current transition audits only; older reports and raw artifacts are in `audits/deprecated/`.
- `docs/deprecated/audit/` — dated audit reports and assessments.
- `docs/deprecated/internal/` — internal proposals and superseded action plans.
- `sprint-planning/` — sprint scope and completion history.
- `CHANGELOG.md` — release history; old counts describe the release at that time.

## Maintenance rule

When changing a public contract, update the corresponding active guide in the
same change. Do not rewrite a dated audit or sprint plan to match later code;
add a new record instead. New decisions belong in
[`technical-decisions.md`](technical-decisions.md), and current status belongs
in [`current-state.md`](current-state.md).
