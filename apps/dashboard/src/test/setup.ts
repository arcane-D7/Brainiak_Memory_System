import "@testing-library/jest-dom/vitest";
// S89-001 — initialize i18n (English bundled inline) so components render real
// strings in tests instead of falling back to their translation keys.
import "../i18n";
