// commitlint.config.mjs
// Enforces Conventional Commits: feat|fix|docs|style|refactor|perf|test|build|ci|chore|revert(scope): subject
export default {
  extends: ['@commitlint/config-conventional'],
  rules: {
    // Scope is optional but type is mandatory
    'scope-case': [2, 'always', 'lower-case'],
    'subject-case': [0, 'never'], // Allow any subject casing
    'subject-max-length': [2, 'always', 100],
    'body-max-line-length': [0, 'never'], // No body line limit
  },
};
