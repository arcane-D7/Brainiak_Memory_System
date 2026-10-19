import i18n from "i18next";
import HttpBackend from "i18next-http-backend";
import { initReactI18next } from "react-i18next";
import { enCommon } from "./resources";

/**
 * S89-001 — i18n was previously non-functional: `resources: {}` and no backend
 * were registered, so the `public/locales/*.json` files were never loaded and
 * every `t()` call fell back to its key. English is now bundled inline
 * (`resources`) so `t()` works synchronously; pt/es load lazily via the HTTP
 * backend from `public/locales/<lng>/common.json`. The language is cached in
 * localStorage under `brainiak-lang`.
 */
export const SUPPORTED_LANGS = ["en", "pt", "es"] as const;
export type SupportedLang = (typeof SUPPORTED_LANGS)[number];

function resolveInitialLang(): SupportedLang {
	// Storage can be unavailable (SSR, restricted contexts, and the Node 26
	// jsdom test environment where `localStorage` is undefined) — fall back
	// to the browser language instead of panicking at import time.
	let cached: string | null = null;
	try {
		cached = globalThis.localStorage?.getItem("brainiak-lang") ?? null;
	} catch {
		cached = null;
	}
	if (cached && (SUPPORTED_LANGS as readonly string[]).includes(cached)) {
		return cached as SupportedLang;
	}
	const browser =
		globalThis.navigator?.language?.slice(0, 2).toLowerCase() ?? "en";
	return (SUPPORTED_LANGS as readonly string[]).includes(browser)
		? (browser as SupportedLang)
		: "en";
}

i18n
	.use(HttpBackend)
	.use(initReactI18next)
	.init({
		lng: resolveInitialLang(),
		fallbackLng: "en",
		interpolation: { escapeValue: false },
		ns: ["common"],
		defaultNS: "common",
		resources: {
			en: { common: enCommon },
		},
		partialBundledLanguages: true,
		backend: {
			loadPath: "/locales/{{lng}}/{{ns}}.json",
		},
	});

/** Persist the choice and switch language (used by the Settings switcher). */
export function setLanguage(lang: SupportedLang) {
	localStorage.setItem("brainiak-lang", lang);
	return i18n.changeLanguage(lang);
}

export default i18n;
