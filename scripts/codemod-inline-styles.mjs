#!/usr/bin/env node
/**
 * S94 codemod — converts mechanical inline-style patterns to Tailwind utilities.
 *
 * Uses a JSX tag scanner (brace + quote aware) instead of a regex, because
 * attributes legitimately contain `=>` (arrow handlers) and `{}` expressions.
 *
 * Safety contract: an inline style object is rewritten ONLY when EVERY property
 * is a static literal with a known mapping. Anything dynamic is left untouched,
 * so a missed conversion is always safe (the ratchet gate catches regressions).
 */
import { readFileSync, writeFileSync } from "node:fs";
import { execSync } from "node:child_process";
import { createRequire } from "node:module";

// Use the TypeScript parser as a safety net: any transform that produces a
// syntax error is discarded (the file is left untouched).
const require = createRequire(import.meta.url);
let ts = null;
for (const candidate of [
	"typescript",
	"../apps/dashboard/node_modules/typescript",
	"../apps/dashboard/node_modules/typescript/lib/typescript.js",
]) {
	try {
		ts = require(candidate);
		break;
	} catch {
		/* try next */
	}
}
if (!ts) {
	console.error("FATAL: typescript parser unavailable — refusing to run without the safety net.");
	process.exit(2);
}

function parses(source, fileName) {
	if (!ts) return true; // no parser available -> rely on tsc later
	const sf = ts.createSourceFile(fileName, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
	return (sf.parseDiagnostics ?? []).length === 0;
}

const ROOT = process.argv[2] ?? "apps/dashboard/src";
const APPLY = process.argv.includes("--apply");

// ---- value maps -----------------------------------------------------------
const spacing = (v) => {
	const n = typeof v === "number" ? v : Number.parseFloat(String(v));
	if (Number.isNaN(n)) return null;
	const map = {
		0: "0", 2: "0.5", 4: "1", 6: "1.5", 8: "2", 10: "2.5", 12: "3",
		14: "3.5", 16: "4", 20: "5", 24: "6", 32: "8", 40: "10", 48: "12",
	};
	return map[n] ?? null;
};
const radius = (v) => {
	const n = typeof v === "number" ? v : Number.parseFloat(String(v));
	const map = {
		0: "rounded-none", 2: "rounded-sm", 3: "rounded-[3px]", 4: "rounded", 5: "rounded-[5px]",
		6: "rounded-md", 7: "rounded-[7px]", 8: "rounded-lg", 9: "rounded-[9px]",
		10: "rounded-[10px]", 12: "rounded-xl", 14: "rounded-[14px]", 16: "rounded-2xl",
		20: "rounded-[20px]", 9999: "rounded-full",
	};
	if (map[n]) return map[n];
	// off-scale numeric radius -> arbitrary px
	if (!Number.isNaN(n)) return `rounded-[${n}px]`;
	// percentage / string radius
	const s = String(v);
	if (/^\d+%$/.test(s)) return `rounded-[${s}]`;
	return null;
};
const textSize = (v) => {
	const s = String(v);
	if (s === "inherit") return "text-inherit";
	const map = {
		"0.67rem": "text-[0.67rem]", "0.7rem": "text-[0.7rem]", "0.75rem": "text-xs",
		"0.78rem": "text-[0.78rem]", "0.8rem": "text-[0.8rem]", "0.82rem": "text-[0.82rem]",
		"0.85rem": "text-sm", "0.875rem": "text-sm", "0.9rem": "text-[0.9rem]",
		"1rem": "text-base", "1.1rem": "text-lg", "1.2rem": "text-xl",
		"1.4rem": "text-2xl", "1.6rem": "text-[1.6rem]", "2rem": "text-3xl",
	};
	if (map[s]) return map[s];
	// em units -> arbitrary (inherits the parent font size).
	if (/^[\d.]+em$/.test(s)) return `text-[${s}]`;
	// rem units already absolute -> keep verbatim (never divide by 16 again).
	if (/^[\d.]+rem$/.test(s)) return `text-[${s}]`;
	// numeric px values: rem = px/16
	const n = typeof v === "number" ? v : Number.parseFloat(s);
	if (!Number.isNaN(n) && n > 0 && n <= 64) {
		const rem = (n / 16).toFixed(3).replace(/0+$/, "").replace(/\.$/, "");
		return `text-[${rem}rem]`;
	}
	return null;
};
const colorUtil = (prop, v) => {
	const s = String(v);
	if (s === "none" || s === "transparent") {
		if (prop === "background" || prop === "backgroundColor") return "bg-transparent";
		if (prop === "borderColor") return "border-transparent";
		return null;
	}
	if (s === "inherit") return "text-inherit";
	if (s === "currentColor") return "text-current";
	// Raw oklch literals -> arbitrary value (single source of truth stays in
	// tokens; these are one-off tints from the legacy theme).
	if (/^oklch\(/.test(s)) {
		const flat = s.replace(/\s+/g, " ");
		if (prop === "color") return `text-[${flat}]`;
		if (prop === "background" || prop === "backgroundColor") return `bg-[${flat}]`;
		if (prop === "borderColor") return `border-[${flat}]`;
		return null;
	}
	// rgba/hex fallbacks used by chat/transcript blocks
	if (/^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(s)) {
		if (prop === "color") return `text-[${s}]`;
		if (prop === "background" || prop === "backgroundColor") return `bg-[${s}]`;
	}
	if (/^rgba?\(/.test(s)) {
		const flat = s.replace(/\s+/g, "");
		if (prop === "color") return `text-[${flat}]`;
		if (prop === "background" || prop === "backgroundColor") return `bg-[${flat}]`;
	}
	const m = s.match(/^var\((--[\w-]+)\)$/);
	if (!m) return null;
	const tok = m[1];
	const bgMap = {
		"--bg": "bg-background", "--surface": "bg-card", "--surface-hi": "bg-muted",
		"--rail": "bg-sidebar", "--accent": "bg-primary", "--danger": "bg-destructive", "--gold": "bg-gold",
		"--fg-muted": "bg-card", "--t3": "bg-[var(--t3)]",
	};
	const fgMap = {
		"--t1": "text-foreground", "--t2": "text-muted-foreground", "--t3": "text-[var(--t3)]",
		"--fg-muted": "text-muted-foreground",
		"--accent": "text-primary", "--gold": "text-gold", "--danger": "text-destructive",
		"--cyan": "text-cyan", "--violet": "text-violet", "--amber": "text-amber",
		"--ok": "text-primary", "--warn": "text-amber", "--err": "text-destructive",
	};
	if (prop === "background" || prop === "backgroundColor") return bgMap[tok] ?? `bg-[var(${tok})]`;
	if (prop === "color") return fgMap[tok] ?? `text-[var(${tok})]`;
	if (prop === "borderColor") return `border-[var(${tok})]`;
	return null;
};
const fontWeight = (v) =>
	({ 400: "font-normal", 500: "font-medium", 600: "font-semibold", 700: "font-bold", 800: "font-extrabold" })[v] ?? null;

/** Position util that preserves the source unit (px/vh/vw/%/rem/em). */
const posUtil = (prop, v) => {
	if (v === 0) return `${prop}-0`;
	const s = String(v);
	const m = s.match(/^(-?[\d.]+)(px|vh|vw|%|rem|em)$/);
	if (!m) return null;
	const [, num, unit] = m;
	// Bare numbers were px in the legacy inline styles.
	return `${prop}-[${num}${unit}]`;
};

/** Size util (width/height/min/max) that preserves the source unit. */
const sizeUtil = (prefix, v) => {
	const s = String(v);
	if (s === "auto") return `${prefix}-auto`;
	if (s === "100%") return prefix === "w" ? "w-full" : "h-full";
	if (/^min\(/.test(s)) return `${prefix}-[${s.replace(/\s+/g, "_")}]`;
	const m = s.match(/^([\d.]+)(px|vh|vw|%|rem|em)$/);
	if (m) return `${prefix}-[${m[1]}${m[2]}]`;
	// Bare numeric: legacy inline styles used px.
	if (/^\d+(\.\d+)?$/.test(s)) return `${prefix}-[${s}px]`;
	return null;
};

/** Margin shorthand (".5rem 0", "0 auto", "0 0 .5rem 0") -> utilities. */
const marginShorthand = (prefix, v) => {
	const tokens = String(v).split(/\s+/);
	if (tokens.length === 1) return marginUtil(prefix, tokens[0]);
	const conv = (side, t) => {
		if (t === "auto") return `${prefix}${side}-auto`;
		const rem = t.match(/^([\d.]+)rem$/);
		if (rem) return `${prefix}${side}-[${t}]`;
		const px = t.match(/^([\d.]+)(px)?$/);
		if (px) {
			const sp = spacing(Number.parseFloat(px[1]));
			return sp ? `${prefix}${side}-${sp}` : `${prefix}${side}-[${px[1]}px]`;
		}
		return null;
	};
	if (tokens.length === 2) {
		const [tb, lr] = tokens;
		const a = conv("t", tb), b = conv("r", lr);
		return a && b ? `${a} ${conv("b", tb)} ${b} ${conv("l", lr)}` : null;
	}
	if (tokens.length === 3) {
		const [t, lr, b] = tokens;
		const a = conv("t", t), m = conv("r", lr), c = conv("b", b);
		return a && m && c ? `${a} ${m} ${conv("l", lr)} ${c}` : null;
	}
	if (tokens.length === 4) {
		const [t, r, b, l] = tokens;
		const a = conv("t", t), x = conv("r", r), c = conv("b", b), d = conv("l", l);
		return a && x && c && d ? `${a} ${x} ${c} ${d}` : null;
	}
	return null;
};

/** Margin util preserving the source unit (px default for bare numbers). */
const marginUtil = (prefix, v) => {
	const s = String(v);
	if (s === "0" || v === 0) return `${prefix}-0`;
	if (s === "auto") return `${prefix}-auto`;
	const rem = s.match(/^([\d.]+)rem$/);
	if (rem) return `${prefix}-[${s}]`;
	const px = s.match(/^([\d.]+)(px)?$/);
	if (px) {
		const sp = spacing(Number.parseFloat(px[1]));
		return sp ? `${prefix}-${sp}` : `${prefix}-[${px[1]}px]`;
	}
	return null;
};

const CONV = {
	fontSize: textSize,
	color: (v) => colorUtil("color", v),
	background: (v) => colorUtil("background", v),
	backgroundColor: (v) => colorUtil("backgroundColor", v),
	display: (v) => ({ flex: "flex", "inline-flex": "inline-flex", block: "block", "inline-block": "inline-block", grid: "grid", none: "hidden", inline: "inline" })[v] ?? null,
	alignItems: (v) => ({ center: "items-center", "flex-start": "items-start", "flex-end": "items-end", baseline: "items-baseline", stretch: "items-stretch" })[v] ?? null,
	justifyContent: (v) => ({ center: "justify-center", "space-between": "justify-between", "flex-start": "justify-start", "flex-end": "justify-end", "space-around": "justify-around" })[v] ?? null,
	flexDirection: (v) => ({ column: "flex-col", row: "flex-row" })[v] ?? null,
	flexWrap: (v) => ({ wrap: "flex-wrap", nowrap: "flex-nowrap" })[v] ?? null,
	fontWeight,
	fontFamily: (v) => (/mono/i.test(String(v)) ? "font-mono" : /grotesk|sans|system-ui/i.test(String(v)) ? "font-sans" : String(v) === "inherit" ? "font-inherit" : null),
	lineHeight: (v) => {
		const n = Number.parseFloat(String(v));
		if (Number.isNaN(n)) return null;
		if (n <= 1.2) return "leading-tight";
		if (n <= 1.5) return "leading-normal";
		if (n <= 1.7) return "leading-relaxed";
		return "leading-loose";
	},
	textAlign: (v) => ({ center: "text-center", right: "text-right", left: "text-left" })[v] ?? null,
	textTransform: (v) => ({ uppercase: "uppercase", lowercase: "lowercase", capitalize: "capitalize" })[v] ?? null,
	position: (v) => ({ absolute: "absolute", relative: "relative", fixed: "fixed", sticky: "sticky" })[v] ?? null,
	cursor: (v) => ({ pointer: "cursor-pointer", default: "cursor-default", "not-allowed": "cursor-not-allowed", text: "cursor-text", help: "cursor-help" })[v] ?? null,
	overflow: (v) => ({ hidden: "overflow-hidden", auto: "overflow-auto", scroll: "overflow-scroll" })[v] ?? null,
	overflowY: (v) => ({ auto: "overflow-y-auto", scroll: "overflow-y-scroll", hidden: "overflow-y-hidden" })[v] ?? null,
	overflowX: (v) => ({ auto: "overflow-x-auto", scroll: "overflow-x-scroll", hidden: "overflow-x-hidden" })[v] ?? null,
	resize: (v) => ({ vertical: "resize-y", horizontal: "resize-x", both: "resize", none: "resize-none" })[v] ?? null,
	justifySelf: (v) => ({ start: "justify-self-start", end: "justify-self-end", center: "justify-self-center", stretch: "justify-self-stretch" })[v] ?? null,
	alignSelf: (v) => ({ start: "self-start", end: "self-end", center: "self-center", stretch: "self-stretch", baseline: "self-baseline" })[v] ?? null,
	outline: (v) => (String(v) === "none" ? "outline-none" : null),
	tabSize: (v) => (/^\d+$/.test(String(v)) ? `tab-[${v}]` : null),
	gridTemplateColumns: (v) => {
		const s = String(v).replace(/\s+/g, " ").trim();
		const rep = s.match(/^repeat\((\d+),\s*1fr\)$/);
		if (rep) return `grid-cols-${rep[1]}`;
		const fr = s.match(/^1fr( 1fr)+$/);
		if (fr) return `grid-cols-${fr[0].split(" ").length}`;
		if (/^\d+px 1fr$/.test(s)) return `grid-cols-[${s.replace(" ", "_")}]`;
		const auto = s.match(/^repeat\(auto-fit,\s*minmax\((\d+)px,\s*1fr\)\)$/);
		if (auto) return `grid-cols-[repeat(auto-fit,minmax(${auto[1]}px,1fr))]`;
		return null;
	},
	textDecoration: (v) => ({ none: "no-underline", underline: "underline" })[v] ?? null,
	whiteSpace: (v) => ({ nowrap: "whitespace-nowrap", "pre-wrap": "whitespace-pre-wrap" })[v] ?? null,
	letterSpacing: (v) => {
		const s = String(v);
		if (s === "0.1em") return "tracking-[0.1em]";
		if (s === "-0.02em") return "tracking-[-0.02em]";
		if (/^-?[\d.]+em$/.test(s)) return `tracking-[${s}]`;
		return null;
	},
	borderRadius: radius,
	gap: (v) => {
		const s = String(v);
		// Two-value gap "5px 12px" -> gap-x/gap-y.
		const parts = s.split(/\s+/);
		if (parts.length === 2) {
			const y = spacing(Number.parseFloat(parts[0]));
			const x = spacing(Number.parseFloat(parts[1]));
			if (y && x) return `gap-x-${x} gap-y-${y}`;
		}
		const rem = s.match(/^([\d.]+)rem$/);
		if (rem) return `gap-[${s}]`;
		const sp = spacing(v);
		return sp ? `gap-${sp}` : /^\d+$/.test(s) ? `gap-[${s}px]` : null;
	},
	flexShrink: (v) => ({ 0: "shrink-0", 1: "shrink" })[v] ?? null,
	flexGrow: (v) => ({ 0: "grow-0", 1: "grow" })[v] ?? null,
	rowGap: (v) => { const s = spacing(v); return s ? `gap-y-${s}` : null; },
	columnGap: (v) => { const s = spacing(v); return s ? `gap-x-${s}` : null; },
	paddingLeft: (v) => { const s = spacing(v); return s ? `pl-${s}` : `pl-[${v}px]`; },
	paddingRight: (v) => { const s = spacing(v); return s ? `pr-${s}` : `pr-[${v}px]`; },
	paddingTop: (v) => { const s = spacing(v); return s ? `pt-${s}` : `pt-[${v}px]`; },
	paddingBottom: (v) => { const s = spacing(v); return s ? `pb-${s}` : `pb-[${v}px]`; },
	padding: (v) => {
		// Values may be "10px 14px", "0 4px", "1rem", or numeric 10. Preserve the unit.
		const tokens = String(v).split(/\s+/);
		// Non-px units (rem/em/%/vh) go straight to arbitrary utilities.
		if (tokens.some((t) => /(rem|em|%|vh|vw)$/.test(t))) {
			const arb = tokens.map((t) => t).join("_");
			if (tokens.length === 1) return `p-[${tokens[0]}]`;
			if (tokens.length === 2) return `px-[${tokens[1]}] py-[${tokens[0]}]`;
			if (tokens.length === 4) {
				const [t, r, b, l] = tokens;
				return `pt-[${t}] pr-[${r}] pb-[${b}] pl-[${l}]`;
			}
			return `p-[${arb}]`;
		}
		const pxOf = (t) => {
			const m = String(t).match(/^([\d.]+)(px)?$/);
			return m ? Number.parseFloat(m[1]) : null;
		};
		const parts = tokens.map(pxOf);
		if (parts.some((p) => p === null)) return null;
		const arb = (px) => `[${px}px]`;
		if (parts.length === 1) {
			const s = spacing(parts[0]);
			return s ? `p-${s}` : `p-${arb(parts[0])}`;
		}
		if (parts.length === 2) {
			const y = spacing(parts[0]), x = spacing(parts[1]);
			return y && x ? `px-${x} py-${y}` : `px-${arb(parts[1])} py-${arb(parts[0])}`;
		}
		if (parts.length === 3) {
			const [t, x, b] = parts;
			return `pt-${spacing(t) ?? arb(t)} px-${spacing(x) ?? arb(x)} pb-${spacing(b) ?? arb(b)}`;
		}
		if (parts.length === 4) {
			const [t, r, b, l] = parts;
			return `pt-${spacing(t) ?? arb(t)} pr-${spacing(r) ?? arb(r)} pb-${spacing(b) ?? arb(b)} pl-${spacing(l) ?? arb(l)}`;
		}
		return null;
	},
	margin: (v) => marginShorthand("m", v),
	marginTop: (v) => marginUtil("mt", v),
	marginBottom: (v) => marginUtil("mb", v),
	marginLeft: (v) => marginUtil("ml", v),
	marginRight: (v) => marginUtil("mr", v),
	border: (v) => {
		const s = String(v);
		if (/^1px solid var\(--[\w-]+\)$/.test(s)) return "border";
		if (s === "1px solid transparent") return "border border-transparent";
		if (/^1px solid #|^1px solid oklch/.test(s)) {
			const color = s.replace("1px solid ", "").replace(/\s+/g, "");
			return `border border-[${color}]`;
		}
		if (s === "none") return "border-0";
		return null;
	},
	borderTop: (v) => (/^1px solid var\(--[\w-]+\)$/.test(String(v)) ? "border-t" : null),
	borderBottom: (v) => (/^1px solid var\(--[\w-]+\)$/.test(String(v)) ? "border-b" : null),
	borderLeft: (v) => (/^1px solid var\(--[\w-]+\)$/.test(String(v)) ? "border-l" : /^2px solid var\(--[\w-]+\)$/.test(String(v)) ? "border-l-2" : null),
	borderRight: (v) => (/^1px solid var\(--[\w-]+\)$/.test(String(v)) ? "border-r" : /^2px solid var\(--[\w-]+\)$/.test(String(v)) ? "border-r-2" : null),
	borderColor: (v) => colorUtil("borderColor", v),
	width: (v) => sizeUtil("w", v),
	height: (v) => sizeUtil("h", v),
	minHeight: (v) => sizeUtil("min-h", v),
	maxHeight: (v) => sizeUtil("max-h", v),
	maxWidth: (v) => sizeUtil("max-w", v),
	minWidth: (v) => sizeUtil("min-w", v),
	textOverflow: (v) => ({ ellipsis: "text-ellipsis", clip: "text-clip" })[v] ?? null,
	overflowWrap: (v) => ({ anywhere: "wrap-anywhere", "break-word": "wrap-break-word" })[v] ?? null,
	float: (v) => ({ left: "float-left", right: "float-right", none: "float-none" })[v] ?? null,
	animation: (v) => (/^pulse\b/.test(String(v)) ? "animate-pulse" : /^spin\b/.test(String(v)) ? "animate-spin" : /^ping\b/.test(String(v)) ? "animate-ping" : /^bounce\b/.test(String(v)) ? "animate-bounce" : null),
	transition: (v) => {
		const s = String(v);
		if (/opacity/.test(s)) return "transition-opacity";
		if (/transform/.test(s)) return "transition-transform";
		if (/all|color|background|border/.test(s)) return "transition-colors";
		return "transition";
	},
	accentColor: (v) => {
		const m = String(v).match(/^var\((--[\w-]+)\)$/);
		return m ? `accent-[var(${m[1]})]` : null;
	},
	boxShadow: (v) => (String(v) === "none" ? "shadow-none" : null),
	// Position helpers: preserve the ORIGINAL unit (px/vh/vw/%). Never assume px.
	inset: (v) => (v === 0 ? "inset-0" : null),
	top: (v) => posUtil("top", v),
	bottom: (v) => posUtil("bottom", v),
	left: (v) => posUtil("left", v),
	right: (v) => posUtil("right", v),
	flex: (v) => {
		const s = String(v);
		const m = s.match(/^1 1 (\d+)px$/);
		if (m) return `flex-[1_1_${m[1]}px]`;
		const n = Number(s);
		if (n === 1) return "flex-1";
		if (n === 0) return "flex-none";
		if (!Number.isNaN(n)) return `flex-[${n}]`;
		return null;
	},
	wordBreak: (v) => ({ "break-all": "break-all", "break-word": "break-words", normal: "break-normal" })[v] ?? null,
	pointerEvents: (v) => ({ none: "pointer-events-none", auto: "pointer-events-auto" })[v] ?? null,
	userSelect: (v) => ({ none: "select-none", text: "select-text" })[v] ?? null,
	objectFit: (v) => ({ cover: "object-cover", contain: "object-contain", fill: "object-fill" })[v] ?? null,
	zIndex: (v) => (/^\d+$/.test(String(v)) ? `z-[${v}]` : null),
};

// ---- scanner --------------------------------------------------------------
function findTagEnd(src, start) {
	let depth = 0;
	let quote = null;
	for (let i = start; i < src.length; i++) {
		const ch = src[i];
		if (quote) {
			if (ch === quote) quote = null;
			continue;
		}
		if (ch === '"' || ch === "'" || ch === "`") { quote = ch; continue; }
		if (ch === "{") depth++;
		else if (ch === "}") depth--;
		else if (ch === ">" && depth === 0) return i + 1;
	}
	return -1;
}

function findStyleObject(src, styleIdx) {
	const open = src.indexOf("{{", styleIdx);
	if (open < 0) return null;
	let depth = 0;
	for (let i = open + 1; i < src.length; i++) {
		const ch = src[i];
		if (ch === "{") depth++;
		else if (ch === "}") {
			depth--;
			if (depth === 0) return [open + 2, i];
		}
	}
	return null;
}

function parseStyleBody(body) {
	const pairs = [];
	let i = 0;
	while (i < body.length) {
		while (i < body.length && /[\s,]/.test(body[i])) i++;
		if (i >= body.length) break;
		const propMatch = /^([a-zA-Z]+)\s*:\s*/.exec(body.slice(i));
		if (!propMatch) return null;
		const prop = propMatch[1];
		i += propMatch[0].length;
		const lit = /^("([^"]*)"|'([^']*)'|(\d+(?:\.\d+)?))/.exec(body.slice(i));
		if (!lit) return null;
		const value = lit[2] ?? lit[3] ?? Number(lit[4]);
		pairs.push([prop, value]);
		i += lit[0].length;
		// Tolerate TypeScript assertions after a literal: `as const`, `as number`.
		const assertion = /^\s+as\s+(const|number|string)\b/.exec(body.slice(i));
		if (assertion) i += assertion[0].length;
	}
	return pairs;
}

// ---- run ------------------------------------------------------------------
const files = execSync(`git ls-files "${ROOT}/**/*.tsx"`, { encoding: "utf8" })
	.split("\n").map((f) => f.trim()).filter((f) => f && !f.includes(".test."));

const ALLOW = new Set([
	"apps/dashboard/src/orbit/OrbitCanvas.tsx",
	"apps/dashboard/src/pages/Graph3DPage.tsx",
	"apps/dashboard/src/pages/DevThemePage.tsx",
	"apps/dashboard/src/atoms/Bdg.tsx",
	"apps/dashboard/src/molecules/AuthWarningBanner.tsx",
]);

let converted = 0;
const touched = [];
const rejections = [];

for (const file of files) {
	if (ALLOW.has(file)) continue;
	const src = readFileSync(file, "utf8");
	let out = "";
	let i = 0;
	let changed = false;
	let usesCn = false;

	while (i < src.length) {
		if (src[i] === "<" && /[A-Za-z]/.test(src[i + 1] ?? "")) {
			const end = findTagEnd(src, i);
			if (end > 0) {
				const tag = src.slice(i, end);
				const styleIdx = tag.indexOf("style={{");
				if (styleIdx >= 0) {
					const bounds = findStyleObject(tag, styleIdx);
					if (bounds) {
						const pairs = parseStyleBody(tag.slice(bounds[0], bounds[1]));
						if (pairs && pairs.length > 0) {
							const utils = [];
							let allOk = true;
						let rejectReason = null;
						for (const [prop, value] of pairs) {
							const fn = CONV[prop];
							if (!fn) { allOk = false; rejectReason = `no converter: ${prop}`; break; }
							const util = fn(value);
							if (!util) { allOk = false; rejectReason = `no mapping: ${prop}=${JSON.stringify(value)}`; break; }
							utils.push(util);
						}
						if (!allOk && process.env.CODEMOD_DEBUG) {
							rejections.push(`${file}: ${rejectReason}`);
							}
							if (allOk) {
								const joined = utils.join(" ");
								const styleAttrEnd = bounds[1] + 2;
								// head ends right before `style`; tail starts right after `}}`.
								// Whitespace between the removed attribute and its neighbors
								// must be preserved EXACTLY once (bug fix: joining `<div` +
								// `className=` without the separator produced `<divclassName`).
								const beforeStyle = tag.slice(0, styleIdx);
								const afterStyle = tag.slice(styleAttrEnd);
								const sepBefore = /\s$/.test(beforeStyle) ? " " : "";
								const sepAfter = /^\s/.test(afterStyle) ? " " : "";
								let head = beforeStyle.replace(/\s+$/, sepBefore);
								let tail = afterStyle.replace(/^\s+/, sepAfter);
								let rebuilt = head + tail;
								// Normalize any accidental double spaces between attributes.
								rebuilt = rebuilt.replace(/(\s)\s+(?=[\w/])/g, "$1");

								const clsMatch = rebuilt.match(/className="([^"]*)"/);
								if (clsMatch) {
									const merged = `${clsMatch[1]} ${joined}`.trim();
									rebuilt = rebuilt.replace(clsMatch[0], `className="${merged}"`);
								} else if (/className=\{/.test(rebuilt)) {
									// Dynamic className expression (template literal, cn(...),
									// ternary). Wrap it with cn() and append the utilities —
									// brace-aware so nested braces/backticks are preserved.
									const clsIdx = rebuilt.indexOf("className={");
									const exprStart = clsIdx + "className={".length;
									let depth = 1;
									let q = null;
									let exprEnd = -1;
									for (let k = exprStart; k < rebuilt.length; k++) {
										const c = rebuilt[k];
										if (q) {
											if (c === q) q = null;
											continue;
										}
										if (c === "`" || c === '"' || c === "'") { q = c; continue; }
										if (c === "{") depth++;
										else if (c === "}") {
											depth--;
											if (depth === 0) { exprEnd = k; break; }
										}
									}
									if (exprEnd > 0) {
										const expr = rebuilt.slice(exprStart, exprEnd);
										const replacement = `className={cn(${expr}, "${joined}")}`;
										rebuilt =
											rebuilt.slice(0, clsIdx) + replacement + rebuilt.slice(exprEnd + 1);
										usesCn = true;
									}
								} else {
									const close = rebuilt.match(/(\/?)>$/);
									const selfClose = close ? close[1] : "";
									const inner = rebuilt.slice(0, rebuilt.length - close[0].length).replace(/\s+$/, " ");
									rebuilt = `${inner}className="${joined}"${selfClose}>`;
								}

								out += rebuilt;
								i = end;
								converted++;
								changed = true;
								continue;
							}
						}
					}
				}
				out += tag;
				i = end;
				continue;
			}
		}
		out += src[i];
		i++;
	}

	if (changed) {
		if (usesCn && !/from "@\/lib\/utils"/.test(out)) {
			out = out.replace(/^(import[^\n]*\n)/, `$1import { cn } from "@/lib/utils";\n`);
		}
		// Safety net: discard the whole file transform if it no longer parses.
		if (!parses(out, file)) {
			if (process.env.CODEMOD_DEBUG) {
				const lines = out.split("\n");
				const sf = ts.createSourceFile(file, out, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
				const d = (sf.parseDiagnostics ?? [])[0];
				if (d) {
					const { line } = sf.getLineAndCharacterOfPosition(d.start);
					console.log(`  [debug] ${file}:${line + 1} — ${lines[line]}`);
				}
			}
			console.log(`  [skip] ${file} — transform would break syntax`);
		} else {
			touched.push(file);
			if (APPLY) writeFileSync(file, out);
		}
	}
}

console.log(`converted blocks: ${converted}`);
console.log(`files touched: ${touched.length}${APPLY ? "" : " (dry-run)"}`);
if (!APPLY) console.log("\nRun with --apply to write changes.");

if (process.env.CODEMOD_DEBUG && rejections.length > 0) {
	const counts = new Map();
	for (const r of rejections) {
		const reason = r.slice(r.indexOf(": ") + 2);
		counts.set(reason, (counts.get(reason) ?? 0) + 1);
	}
	console.log(`\nRejections (${rejections.length} blocks) — top reasons:`);
	[...counts.entries()]
		.sort((a, b) => b[1] - a[1])
		.slice(0, 25)
		.forEach(([reason, n]) => console.log(`  ${String(n).padStart(4)}  ${reason}`));
}
