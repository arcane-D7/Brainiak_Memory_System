# Repository Instructions

## Commit Messages

When generating commit messages in Source Control or chat, follow the repository's Conventional Commits rules from `commitlint.config.mjs`.

- Use the format `<type>(optional-scope): <subject>`.
- Allowed types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`.
- Keep the scope lowercase when present.
- Keep the subject concise and descriptive.
- For documentation-only changes, prefer `docs:`.
- For structural changes without behavior changes, prefer `refactor:`.
- Do not generate a commit message without a type and subject.