// S89-001 — accessibility spot-check: contrast ratios for the design tokens.
// Converts OKLCH (L C H) to sRGB and computes WCAG 2.1 contrast ratios for the
// key text/background pairs used by the shell. Run: node scripts/a11y-contrast.mjs
//
// Thresholds: AA normal text 4.5, AA large text 3.0, non-text UI 3.0.

// --- OKLCH -> linear sRGB -> sRGB -------------------------------------------
function oklchToRgb(L, C, H) {
	const h = (H * Math.PI) / 180;
	const a = C * Math.cos(h);
	const b = C * Math.sin(h);

	const l_ = L + 0.3963377774 * a + 0.2158037573 * b;
	const m_ = L - 0.1055613458 * a - 0.0638541728 * b;
	const s_ = L - 0.0894841775 * a - 1.291485548 * b;

	const l = l_ ** 3;
	const m = m_ ** 3;
	const s = s_ ** 3;

	const rl = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
	const gl = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
	const bl = -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s;

	const enc = (x) => {
		const v = x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055;
		return Math.min(1, Math.max(0, v));
	};
	return [enc(rl), enc(gl), enc(bl)];
}

function luminance([r, g, b]) {
	const lin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
	const [R, G, B] = [lin(r), lin(g), lin(b)];
	return 0.2126 * R + 0.7152 * G + 0.0722 * B;
}

function contrast(fg, bg) {
	const L1 = luminance(fg);
	const L2 = luminance(bg);
	const [hi, lo] = L1 > L2 ? [L1, L2] : [L2, L1];
	return (hi + 0.05) / (lo + 0.05);
}

// --- Token sets -------------------------------------------------------------
const DARK = {
	bg: [0.10, 0.007, 210],
	card: [0.14, 0.008, 210],
	rail: [0.12, 0.007, 210],
	t1: [0.88, 0.006, 210], // foreground / primary text
	t2: [0.64, 0.007, 210], // muted-foreground / secondary text
	t3: [0.56, 0.007, 210], // accent-fg / tertiary text
	accent: [0.68, 0.11, 152], // brand green
	gold: [0.74, 0.14, 80],
	cyan: [0.72, 0.12, 198],
	violet: [0.63, 0.12, 282],
	amber: [0.73, 0.13, 72],
	danger: [0.58, 0.16, 22],
};

const LIGHT = {
	bg: [0.97, 0.003, 210],
	card: [0.94, 0.004, 210],
	rail: [0.94, 0.004, 210],
	t1: [0.20, 0.008, 210],
	t2: [0.40, 0.007, 210],
	t3: [0.60, 0.006, 210],
	accent: [0.48, 0.15, 152],
	gold: [0.55, 0.12, 80],
	cyan: [0.45, 0.10, 198],
	violet: [0.42, 0.14, 282],
	amber: [0.52, 0.12, 72],
	danger: [0.52, 0.18, 22],
};

const PAIRS = [
	["t1", "bg", 4.5, "body text on background"],
	["t1", "card", 4.5, "body text on card"],
	["t2", "bg", 4.5, "secondary text on background"],
	["t2", "card", 4.5, "secondary text on card"],
	["t3", "bg", 3.0, "tertiary text (large/label) on background"],
	["t3", "card", 3.0, "tertiary text (large/label) on card"],
	["accent", "bg", 3.0, "brand green on background (non-text UI)"],
	["gold", "bg", 3.0, "gold accent on background"],
	["cyan", "bg", 3.0, "cyan accent on background"],
	["violet", "bg", 3.0, "violet accent on background"],
	["amber", "bg", 3.0, "amber accent on background"],
	["danger", "bg", 3.0, "danger on background"],
	["t1", "rail", 4.5, "rail text"],
	["accent", "rail", 3.0, "active nav accent on rail"],
];

function run(name, tokens) {
	console.log(`\n=== ${name} ===`);
	let fails = 0;
	for (const [fgKey, bgKey, min, desc] of PAIRS) {
		const ratio = contrast(oklchToRgb(...tokens[fgKey]), oklchToRgb(...tokens[bgKey]));
		const ok = ratio >= min;
		if (!ok) fails++;
		console.log(
			`${ok ? "PASS" : "FAIL"}  ${ratio.toFixed(2).padStart(5)}:1  (min ${min})  ${fgKey}/${bgKey} — ${desc}`,
		);
	}
	console.log(`-> ${fails === 0 ? "all pairs meet threshold" : `${fails} below threshold`}`);
	return fails;
}

let total = 0;
total += run("DARK", DARK);
total += run("LIGHT", LIGHT);
console.log(`\n${total === 0 ? "A11Y CONTRAST: PASS" : `A11Y CONTRAST: ${total} FAILING PAIRS`}`);
process.exit(total === 0 ? 0 : 1);
