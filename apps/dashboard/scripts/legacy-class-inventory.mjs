// S96 inventory — count legacy CSS class tokens in JSX across src.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const ROOT = new URL("../src/", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");

const files = [];
(function walk(dir) {
	for (const name of readdirSync(dir)) {
		const p = join(dir, name);
		const st = statSync(p);
		if (st.isDirectory()) walk(p);
		else if (/\.(tsx?|css)$/.test(name) && !p.endsWith("main.tsx")) files.push(p);
	}
})(ROOT);

const LEGACY = [
	"card", "card-title", "btn", "btn-ghost", "btn-danger", "field", "tbl",
	"bdg", "dot", "dot-g", "dot-r", "dot-live", "page", "msg-err", "msg-ok",
	"sub-label", "check-row", "fg1", "fg2", "frow", "stat-strip", "stat-cell",
	"stat-label", "stat-value", "snippet", "tag-row", "nav-item",
];

const counts = new Map(LEGACY.map((c) => [c, 0]));
const perFile = [];

for (const f of files) {
	const text = readFileSync(f, "utf8");
	let fileTotal = 0;
	for (const c of LEGACY) {
		// className="... card ..." — word-boundary token match inside quoted
		// class strings and template literals.
		const re = new RegExp(`['"\`]([^'"\`]*\\b${c.replace(/-/g, "\\-")}\\b[^'"\`]*)['"\`]`, "g");
		let m;
		while ((m = re.exec(text)) !== null) {
			// Only count tokens inside className-ish strings: heuristic — the
			// matched string must appear within 40 chars before "className" or
			// the string itself contains only class-ish tokens. Simpler: count
			// occurrences of the token as a standalone word.
		}
		// Simpler: standalone word occurrences outside the CSS definition file.
		const wordRe = new RegExp(`(?<![\\w-])${c.replace(/-/g, "\\-")}(?![\\w-])`, "g");
		const n = (text.match(wordRe) || []).length;
		if (n > 0) {
			counts.set(c, (counts.get(c) || 0) + n);
			fileTotal += n;
		}
	}
	if (fileTotal > 0) perFile.push([f, fileTotal]);
}

let total = 0;
for (const [c, n] of [...counts.entries()].sort((a, b) => b[1] - a[1])) {
	total += n;
	console.log(`${String(n).padStart(4)}  .${c}`);
}
console.log(`${String(total).padStart(4)}  TOTAL (word occurrences, incl. false positives)`);
console.log("\nFiles touched:", perFile.length);
