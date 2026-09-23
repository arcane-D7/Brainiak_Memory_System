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
		0: "rounded-none", 2: "rounded-sm", 4: "rounded", 6: "rounded-md",
		8: "rounded-lg", 10: "rounded-[10px]", 12: "rounded-xl", 16: "rounded-2xl", 9999: "rounded-full",
	};
	return map[n] ?? null;
};
const textSize = (v) => {
	const map = {
		"0.67rem": "text-[0.67rem]", "0.7rem": "text-[0.7rem]", "0.75rem": "text-xs",
		"0.78rem": "text-[0.78rem]", "0.8rem": "text-[0.8rem]", "0.82rem": "text-[0.82rem]",
		"0.85rem": "text-sm", "0.875rem": "text-sm", "0.9rem": "text-[0.9rem]",
		"1rem": "text-base", "1.1rem": "text-lg", "1.2rem": "text-xl",
		"1.4rem": "text-2xl", "1.6rem": "text-[1.6rem]", "2rem": "text-3xl",
	};
	if (map[String(v)]) return map[String(v)];
	// numeric px values: rem = px/16
	const n = typeof v === "number" ? v : Number.parseFloat(String(v));
	if (!Number.isNaN(n) && n > 0 && n <= 64) return `text-[${(n / 16).toFixed(3).replace(/0+$/, "").replace(/\.$/, "")}rem]`;
	return null;
};
const colorUtil = (prop, v) => {
	const s = String(v);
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
	fontFamily: (v) => (/mono/i.test(String(v)) ? "font-mono" : /grotesk|sans/i.test(String(v)) ? "font-sans" : null),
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
	textDecoration: (v) => ({ none: "no-underline", underline: "underline" })[v] ?? null,
	whiteSpace: (v) => ({ nowrap: "whitespace-nowrap", "pre-wrap": "whitespace-pre-wrap" })[v] ?? null,
	letterSpacing: (v) => (String(v) === "0.1em" ? "tracking-[0.1em]" : String(v) === "-0.02em" ? "tracking-[-0.02em]" : null),
	borderRadius: radius,
	gap: (v) => { const s = spacing(v); return s ? `gap-${s}` : null; },
	padding: (v) => {
		const parts = String(v).split(/\s+/).map(Number);
		if (parts.some(Number.isNaN)) return null;
		// Arbitrary px fallback keeps the value pixel-exact when off-scale.
		const arb = (px) => `[${px}px]`;
		if (parts.length === 1) {
			const s = spacing(parts[0]);
			return s ? `p-${s}` : `p-${arb(parts[0])}`;
		}
		if (parts.length === 2) {
			const y = spacing(parts[0]), x = spacing(parts[1]);
			return y && x ? `px-${x} py-${y}` : `px-${arb(parts[1])} py-${arb(parts[0])}`;
		}
		if (parts.length === 4) {
			const [t, r, b, l] = parts;
			return `pt-${spacing(t) ?? arb(t)} pr-${spacing(r) ?? arb(r)} pb-${spacing(b) ?? arb(b)} pl-${spacing(l) ?? arb(l)}`;
		}
		return null;
	},
	margin: (v) => { const s = spacing(v); return s ? `m-${s}` : `m-[${v}px]`; },
	marginTop: (v) => { const s = spacing(v); return s ? `mt-${s}` : `mt-[${v}px]`; },
	marginBottom: (v) => { const s = spacing(v); return s ? `mb-${s}` : `mb-[${v}px]`; },
	marginLeft: (v) => { const s = spacing(v); return s ? `ml-${s}` : `ml-[${v}px]`; },
	marginRight: (v) => { const s = spacing(v); return s ? `mr-${s}` : `mr-[${v}px]`; },
	border: (v) => {
		const s = String(v);
		if (/^1px solid var\(--[\w-]+\)$/.test(s)) return "border";
		if (/^1px solid #|^1px solid oklch/.test(s)) {
			const color = s.replace("1px solid ", "").replace(/\s+/g, "");
			return `border border-[${color}]`;
		}
		if (s === "none") return "border-0";
		return null;
	},
	width: (v) => {
		const s = String(v);
		if (s === "100%") return "w-full";
		if (s === "auto") return "w-auto";
		if (/^\d+px$/.test(s)) return `w-[${s}]`;
		return null;
	},
	height: (v) => {
		const s = String(v);
		if (s === "100%") return "h-full";
		if (s === "auto") return "h-auto";
		if (/^\d+px$/.test(s)) return `h-[${s}]`;
		return null;
	},
	minHeight: (v) => (/^\d+px$/.test(String(v)) ? `min-h-[${v}]` : String(v) === "100vh" ? "min-h-screen" : null),
	maxHeight: (v) => (/^\d+px$/.test(String(v)) ? `max-h-[${v}px]` : null),
	maxWidth: (v) => (/^\d+px$/.test(String(v)) ? `max-w-[${v}px]` : null),
	minWidth: (v) => (/^\d+px$/.test(String(v)) ? `min-w-[${v}px]` : null),
	flex: (v) => {
		const n = Number(v);
		if (n === 1) return "flex-1";
		if (n === 0) return "flex-none";
		if (Number.isNaN(n)) return null;
		return `flex-[${n}]`;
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
							for (const [prop, value] of pairs) {
								const fn = CONV[prop];
								const util = fn ? fn(value) : null;
								if (!util) { allOk = false; break; }
								utils.push(util);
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
