import i18n from "i18next";
import { initReactI18next } from "react-i18next";

const cachedLang = localStorage.getItem("brainiak-lang") ?? "en";

i18n.use(initReactI18next).init({
	lng: cachedLang,
	fallbackLng: "en",
	interpolation: { escapeValue: false },
	resources: {},
	ns: ["common"],
	defaultNS: "common",
});

export default i18n;