// S96 codemod — replace legacy CSS-string class tokens with Tailwind utilities.
//
// JSX-aware: only rewrites tokens INSIDE className attribute values (static
// strings and JSX expression string/template literals). Every transformed
// file is re-parsed with the TypeScript parser; any file that fails to parse
// is left untouched and reported.
//
// Usage: node scripts/codemod-legacy-classes.mjs src --apply
//        (without --apply: dry run, prints what would change)

import { readFileSync, writeFileSync } from "node:fs";
import { readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import ts from "typescript";

const args = process.argv.slice(2);
const APPLY = args.includes("--apply");
const ROOT = join(process.cwd(), args.find((a) => !a.startsWith("--")) || "src");

// ── Legacy class → Tailwind utilities ───────────────────────────────────────
// Values replicate the legacy definitions exactly (Hermes tokens via var()).
const MAP = {
	page: "animate-[fadein_0.22s_ease-out]",
	card: "rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]",
	"card-title":
		"mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]",
	btn: "inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none",
	"btn-ghost":
		"inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed",
	"btn-danger":
		"inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--danger)] border border-[color-mix(in_oklch,var(--danger)_35%,transparent)] transition-colors duration-150 hover:bg-[color-mix(in_oklch,var(--danger)_10%,transparent)] hover:border-[var(--danger)]",
	field: "block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]",
	tbl: "w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0",
	bdg: "inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] whitespace-nowrap",
	dot: "inline-block size-1.5 rounded-full shrink-0 align-middle mr-1",
	"dot-g": "bg-[var(--accent)] shadow-[0_0_5px_oklch(68%_0.11_152/0.5)]",
	"dot-r": "bg-[var(--danger)]",
	"dot-live": "animate-[pulse-glow_2.8s_ease-in-out_infinite]",
	"msg-err": "text-[var(--danger)] text-[0.8rem] py-1.5",
	"msg-ok": "text-[var(--accent)] text-[0.8rem] py-1.5",
	"sub-label":
		"mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]",
	"check-row":
		"flex items-center gap-2 text-[0.82rem] text-[var(--t2)] cursor-pointer [&_input]:cursor-pointer [&_input]:size-3.5 [&_input]:accent-[var(--accent)]",
	fg1: "grid grid-cols-1 gap-[9px]",
	fg2: "grid grid-cols-2 gap-[9px]",
	frow: "flex flex-wrap items-center gap-2",
	"stat-strip":
		"mb-3 grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-px overflow-hidden rounded-lg border border-border bg-[var(--border)]",
	"stat-cell": "bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]",
	"stat-label": "mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]",
	"stat-value": "flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]",
	snippet:
		"mt-[7px] px-3 py-2.5 rounded-[5px] border border-border bg-background font-mono text-[0.74rem] leading-[1.6] text-[var(--t2)] whitespace-pre-wrap [overflow-wrap:break-word]",
	"tag-row": "mt-1.5 flex flex-wrap gap-[5px]",
};

const LEGACY_TOKENS = new Set(Object.keys(MAP));

// ── File collection ──────────────────────────────────────────────────────────
const files = [];
(function walk(dir) {
	for (const name of readdirSync(dir)) {
		const p = join(dir, name);
		const st = statSync(p);
		if (st.isDirectory()) walk(p);
		else if (/\.(tsx)$/.test(name) && !p.endsWith("main.tsx")) files.push(p);
	}
})(ROOT);

// ── Token replacement inside a class string ─────────────────────────────────
function mapTokens(classText) {
	const tokens = classText.split(/\s+/).filter(Boolean);
	const mapped = [];
	for (const t of tokens) {
		if (LEGACY_TOKENS.has(t)) {
			mapped.push(MAP[t]);
		} else {
			mapped.push(t);
		}
	}
	// Dedupe while preserving order (a legacy token may already have an
	// equivalent utility adjacent, e.g. "card rounded-lg" from earlier waves).
	const seen = new Set();
	const out = [];
	for (const t of mapped) {
		if (seen.has(t)) continue;
		seen.add(t);
		out.push(t);
	}
	return out.join(" ");
}

// Rewrite every string/template-literal inside a JSX attribute expression.
function rewriteExpr(exprText) {
	let out = "";
	let i = 0;
	while (i < exprText.length) {
		const ch = exprText[i];
		if (ch === '"' || ch === "'") {
			const end = exprText.indexOf(ch, i + 1);
			if (end === -1) {
				out += exprText.slice(i);
				break;
			}
			const inner = exprText.slice(i + 1, end);
			out += ch + mapTokens(inner) + ch;
			i = end + 1;
		} else if (ch === "`") {
			// Template literal — rewrite the literal chunks between ${...}.
			let j = i + 1;
			let lit = "";
			while (j < exprText.length && exprText[j] !== "`") {
				if (exprText[j] === "\\") {
					lit += exprText.slice(j, j + 2);
					j += 2;
					continue;
				}
				lit += exprText[j];
				j++;
			}
			out += "`" + mapTokens(lit) + "`";
			i = j + 1;
		} else {
			out += ch;
			i++;
		}
	}
	return out;
}

// ── className scan via TypeScript AST ────────────────────────────────────────
// The AST approach eliminates brace-counting heuristics entirely. For each
// className initializer we emit ONE edit spanning the whole initializer and
// reconstruct its text from the AST — never patching literal sub-ranges,
// which is where delimiter offsets go wrong.
function findClassNameEdits(src) {
	const edits = [];
	const sf = ts.createSourceFile("f.tsx", src, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);

	function visit(node) {
		if (
			ts.isJsxAttribute(node) &&
			node.name.text === "className" &&
			node.initializer
		) {
			const init = node.initializer;
			if (ts.isStringLiteral(init)) {
				const after = mapTokens(init.text);
				if (after !== init.text) {
					// Node spans include the surrounding quotes.
					edits.push({ start: init.getStart(sf), end: init.getEnd(), text: `"${after}"` });
				}
			} else if (ts.isJsxExpression(init) && init.expression) {
				const expr = init.expression;
				if (ts.isStringLiteral(expr)) {
					const after = mapTokens(expr.text);
					if (after !== expr.text) {
						edits.push({ start: expr.getStart(sf), end: expr.getEnd(), text: `"${after}"` });
					}
				} else if (ts.isTemplateExpression(expr)) {
					// Rebuild the whole template: mapped literal chunks, original
					// expressions with their inner string literals token-mapped.
					let text = "`" + mapTokens(expr.head.text);
					for (const span of expr.templateSpans) {
						const exprText = src.slice(
							span.expression.getStart(sf),
							span.expression.getEnd(),
						);
						text += "${" + rewriteExprBody(exprText) + "}";
						text += mapTokens(span.literal.text);
					}
					text += "`";
					if (text !== src.slice(expr.getStart(sf), expr.getEnd())) {
						edits.push({ start: expr.getStart(sf), end: expr.getEnd(), text });
					}
				}
			}
		}
		ts.forEachChild(node, visit);
	}
	visit(sf);
	return edits;
}

// ── TS parse safety net ──────────────────────────────────────────────────────
function parses(source) {
	const sf = ts.createSourceFile("f.tsx", source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
	const diags = sf.parseDiagnostics || [];
	return diags.length === 0;
}

// Rewrite every string/template-literal inside an expression body (used when
// reconstructing `${...}` spans from the AST).
function rewriteExprBody(exprText) {
	let out = "";
	let i = 0;
	while (i < exprText.length) {
		const ch = exprText[i];
		if (ch === '"' || ch === "'") {
			const end = exprText.indexOf(ch, i + 1);
			if (end === -1) {
				out += exprText.slice(i);
				break;
			}
			const inner = exprText.slice(i + 1, end);
			const mapped = mapTokens(inner);
			// Prefer double quotes unless the inner text contains one.
			out += mapped === inner ? exprText.slice(i, end + 1) : `"${mapped}"`;
			i = end + 1;
		} else {
			out += ch;
			i++;
		}
	}
	return out;
}

// ── Main ─────────────────────────────────────────────────────────────────────
let touched = 0;
let replaced = 0;
const rejected = [];

for (const f of files) {
	const src = readFileSync(f, "utf8");
	const edits = findClassNameEdits(src);
	if (edits.length === 0) continue;

	let out = src;
	for (const e of [...edits].sort((a, b) => b.start - a.start)) {
		out = out.slice(0, e.start) + e.text + out.slice(e.end);
	}

	if (!parses(out)) {
		rejected.push(f);
		continue;
	}

	const nEdits = edits.length;
	replaced += nEdits;
	touched++;
	if (APPLY) writeFileSync(f, out);
	console.log(`${APPLY ? "WROTE" : "WOULD"}  ${f}  (${nEdits} className sites)`);
}

console.log(`\n${APPLY ? "Applied" : "Dry-run"}: ${touched} files, ${replaced} className sites`);
if (rejected.length) {
	console.log(`REJECTED (parse failed, left untouched):\n${rejected.join("\n")}`);
	process.exit(1);
}
