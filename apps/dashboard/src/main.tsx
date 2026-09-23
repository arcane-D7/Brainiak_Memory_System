import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { ErrorBoundary } from "./components/ErrorBoundary";
import App from "./App";
import "./index.css";
import "./i18n";

// Design-system CSS injection
(() => {
  const css = `
*, *::before, *::after { box-sizing: border-box; margin: 0; padding: 0; }

:root {
  --bg:         oklch(10%   0.007 210);
  --surface:    oklch(14%   0.008 210);
  --surface-hi: oklch(18%   0.009 210);
  --rail:       oklch(12%   0.007 210);
  --border:     oklch(24%   0.009 210);
  --border-hi:  oklch(36%   0.011 210);
  --accent:     oklch(68%   0.11  152);
  --accent-lo:  oklch(68%   0.11  152 / 0.09);
  --accent-dim: oklch(52%   0.08  152);
  --gold:       oklch(74%   0.14   80);
  --cyan:       oklch(72%   0.12  198);
  --violet:     oklch(63%   0.12  282);
  --amber:      oklch(73%   0.13   72);
  --danger:     oklch(58%   0.16   22);
  --t1:         oklch(88%   0.006 210);
  --t2:         oklch(64%   0.007 210);
  --t3:         oklch(56%   0.007 210); /* was 42% — fixed for WCAG AA 4.5:1 contrast */

  /* status aliases (used by SecurityPage strength meter) */
  --ok:   var(--accent);
  --warn: var(--amber);
  --err:  var(--danger);

  /* status backgrounds (auth warning banner) */
  --warn-bg:              oklch(20% 0.02  80);
  --warn-fg:              var(--amber);
  --warn-border:          oklch(45% 0.08  80);
  --warn-bg-critical:     oklch(18% 0.05  25);
  --warn-fg-critical:     oklch(70% 0.19  25);
  --warn-border-critical: oklch(35% 0.10  25);
}

.light {
  --bg:         oklch(97%   0.003 210);
  --surface:    oklch(94%   0.004 210);
  --surface-hi: oklch(90%   0.005 210);
  --rail:       oklch(93%   0.004 210);
  --border:     oklch(80%   0.006 210);
  --border-hi:  oklch(68%   0.007 210);
  --accent:     oklch(48%   0.15  152);
  --accent-lo:  oklch(48%   0.15  152 / 0.12);
  --accent-dim: oklch(38%   0.10  152);
  --gold:       oklch(62%   0.16   80);
  --cyan:       oklch(55%   0.14  198);
  --violet:     oklch(50%   0.15  282);
  --amber:      oklch(65%   0.15   72);
  --danger:     oklch(52%   0.18   22);
  --t1:         oklch(20%   0.008 210);
  --t2:         oklch(40%   0.007 210);
  --t3:         oklch(60%   0.006 210);

  /* status aliases */
  --ok:   var(--accent);
  --warn: var(--amber);
  --err:  var(--danger);

  /* status backgrounds — light-tuned */
  --warn-bg:              oklch(93% 0.06  80);
  --warn-fg:              oklch(38% 0.10  70);
  --warn-border:          oklch(78% 0.10  80);
  --warn-bg-critical:     oklch(93% 0.05  25);
  --warn-fg-critical:     oklch(45% 0.18  25);
  --warn-border-critical: oklch(75% 0.10  25);
}
html, body { height: 100%; }
body {
  font-family: 'Space Grotesk', system-ui, sans-serif;
  background: var(--bg);
  color: var(--t1);
  line-height: 1.5;
  -webkit-font-smoothing: antialiased;
}
body::before {
  content: '';
  position: fixed; inset: 0;
  background-image:
    radial-gradient(ellipse 70% 55% at 8% 92%,  oklch(68% 0.11 152 / 0.07) 0%, transparent 60%),
    radial-gradient(ellipse 55% 65% at 92% 8%,  oklch(63% 0.12 282 / 0.05) 0%, transparent 55%),
    linear-gradient(oklch(68% 0.11 152 / 0.028) 1px, transparent 1px),
    linear-gradient(90deg, oklch(68% 0.11 152 / 0.028) 1px, transparent 1px);
  background-size: 100% 100%, 100% 100%, 32px 32px, 32px 32px;
  pointer-events: none; z-index: 0;
}
#root { position: relative; z-index: 1; height: 100vh; }

::-webkit-scrollbar { width: 4px; height: 4px; }
::-webkit-scrollbar-track { background: transparent; }
::-webkit-scrollbar-thumb { background: var(--border-hi); border-radius: 2px; }
::-webkit-scrollbar-thumb:hover { background: var(--accent-dim); }

code {
  font-family: 'JetBrains Mono', monospace;
  font-size: 0.82em; color: var(--accent-dim);
  background: var(--accent-lo);
  padding: 1px 5px; border-radius: 3px;
}
pre { font-family: 'JetBrains Mono', monospace; }
pre code { background: transparent; padding: 0; color: inherit; }

.nav-item {
  display: flex; align-items: center; gap: 9px;
  width: 100%; padding: 7px 16px;
  background: transparent; border: none;
  color: var(--t2); cursor: pointer;
  font-size: 0.8rem; font-family: 'Space Grotesk', inherit; font-weight: 500;
  letter-spacing: 0.025em; text-align: left;
  transition: color 0.15s ease-out, background 0.15s ease-out, transform 0.1s ease-out;
}
.nav-item:hover { color: var(--t1); background: var(--surface-hi); }
.nav-item:hover svg { transform: scale(1.12); }
.nav-item svg { transition: transform 0.15s ease-out; }
.nav-item.active {
  color: var(--accent);
  background: color-mix(in oklch, var(--accent) 10%, var(--surface));
  box-shadow: inset 0 1px 0 oklch(100% 0 0 / 0.04), 0 1px 2px oklch(0% 0 0 / 0.2);
}
.nav-item.active svg { color: var(--accent); filter: drop-shadow(0 0 4px oklch(68% 0.11 152 / 0.45)); }

.btn {
  display: inline-flex; align-items: center; gap: 5px;
  padding: 6px 14px; background: var(--accent); color: var(--bg);
  border: none; border-radius: 5px; cursor: pointer;
  font-size: 0.75rem; font-family: inherit; font-weight: 700;
  letter-spacing: 0.06em; text-transform: uppercase;
  transition: background 0.18s ease-out, color 0.18s ease-out, transform 0.1s ease-out;
  white-space: nowrap;
}
.btn:hover { background: var(--gold); color: var(--bg); transform: translateY(-1px); }
.btn:active { transform: translateY(0); }
.btn:disabled { opacity: 0.35; cursor: not-allowed; transform: none; }

.btn-ghost {
  display: inline-flex; align-items: center; gap: 5px;
  padding: 5px 13px; background: transparent; color: var(--t2);
  border: 1px solid var(--border); border-radius: 5px; cursor: pointer;
  font-size: 0.75rem; font-family: inherit; font-weight: 500;
  letter-spacing: 0.06em; text-transform: uppercase;
  transition: border-color 0.15s, color 0.15s, background 0.15s; white-space: nowrap;
}
.btn-ghost:hover { border-color: var(--accent-dim); color: var(--t1); background: var(--surface-hi); }
.btn-ghost:disabled { opacity: 0.35; cursor: not-allowed; }

.btn-danger {
  display: inline-flex; align-items: center; gap: 5px;
  padding: 5px 13px; background: transparent; color: var(--danger);
  border: 1px solid var(--danger); border-radius: 5px; cursor: pointer;
  font-size: 0.75rem; font-family: inherit; font-weight: 500;
  letter-spacing: 0.06em; text-transform: uppercase;
  transition: background 0.15s, border-color 0.15s; white-space: nowrap;
  border-color: color-mix(in oklch, var(--danger) 35%, transparent);
}
.btn-danger:hover { background: color-mix(in oklch, var(--danger) 10%, transparent); border-color: var(--danger); }

.field {
  display: block; width: 100%; padding: 8px 11px;
  background: var(--bg); border: 1px solid var(--border); border-radius: 6px;
  color: var(--t1); font-size: 0.82rem; font-family: inherit; outline: none;
  transition: border-color 0.15s, box-shadow 0.15s;
}
.field:focus { border-color: var(--accent-dim); box-shadow: 0 0 0 3px var(--accent-lo); }
.field::placeholder { color: var(--t3); }
.field option { background: var(--surface); color: var(--t1); }

.card {
  background: color-mix(in oklch, var(--surface) 92%, transparent);
  border: 1px solid var(--border);
  border-radius: 10px; padding: 18px 20px; margin-bottom: 12px;
  box-shadow: 0 1px 2px oklch(0% 0 0 / 0.18), 0 4px 14px oklch(0% 0 0 / 0.12);
  backdrop-filter: blur(6px);
  transition: border-color 0.15s, transform 0.15s ease-out;
}
.card:hover { border-color: var(--border-hi); }
.card-title {
  font-size: 0.69rem; font-weight: 600;
  letter-spacing: 0.1em; text-transform: uppercase;
  color: var(--t3); margin-bottom: 14px;
}

.tbl { width: 100%; border-collapse: collapse; font-size: 0.81rem; }
.tbl th {
  text-align: left; padding: 8px 12px; color: var(--t3);
  font-size: 0.69rem; font-weight: 600; letter-spacing: 0.09em; text-transform: uppercase;
  border-bottom: 1px solid var(--border); white-space: nowrap;
}
.tbl td { padding: 9px 12px; border-bottom: 1px solid var(--border); color: var(--t2); }
.tbl td:first-child { color: var(--t1); }
.tbl tbody tr:hover td { background: var(--surface-hi); }
.tbl tbody tr:last-child td { border-bottom: none; }

.bdg {
  display: inline-flex; align-items: center; gap: 4px;
  padding: 2px 8px; border-radius: 4px;
  font-size: 0.69rem; font-weight: 600; letter-spacing: 0.03em; white-space: nowrap;
}

.dot {
  display: inline-block; width: 6px; height: 6px;
  border-radius: 50%; flex-shrink: 0; vertical-align: middle; margin-right: 4px;
}
.dot-g { background: var(--accent); box-shadow: 0 0 5px oklch(68% 0.11 152 / 0.5); }
.dot-r { background: var(--danger); }
.dot-m { background: var(--border-hi); }

@keyframes pulse-glow {
  0%, 100% { box-shadow: 0 0 3px oklch(68% 0.11 152 / 0.4); opacity: 1; }
  50%       { box-shadow: 0 0 8px oklch(68% 0.11 152 / 0.7); opacity: 0.85; }
}
.dot-live { animation: pulse-glow 2.8s ease-in-out infinite; }

@keyframes fadein {
  from { opacity: 0; transform: translateY(6px); }
  to   { opacity: 1; transform: translateY(0); }
}
.page { animation: fadein 0.22s ease-out; }

.msg-err { color: var(--danger); font-size: 0.8rem; padding: 6px 0; }
.msg-ok  { color: var(--accent); font-size: 0.8rem; padding: 6px 0; }
.sub-label { font-size: 0.68rem; letter-spacing: 0.1em; text-transform: uppercase; color: var(--t3); margin-bottom: 6px; font-weight: 600; }

@keyframes fadeSlideUp {
  from { opacity: 0; transform: translateY(12px); }
  to   { opacity: 1; transform: translateY(0); }
}

@keyframes paletteDrop {
  from { opacity: 0; transform: translateY(-10px) scale(0.985); }
  to   { opacity: 1; transform: translateY(0) scale(1); }
}

@keyframes skelPulse {
  0%, 100% { opacity: 1; }
  50%      { opacity: 0.45; }
}

.fg2 { display: grid; grid-template-columns: 1fr 1fr; gap: 9px; }
.fg1 { display: grid; grid-template-columns: 1fr; gap: 9px; }
.frow { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }

.check-row { display: flex; align-items: center; gap: 8px; font-size: 0.82rem; color: var(--t2); cursor: pointer; }
.check-row input { accent-color: var(--accent); width: 14px; height: 14px; cursor: pointer; }

.stat-strip {
  display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
  gap: 2px; border: 1px solid var(--border); border-radius: 8px; overflow: hidden; margin-bottom: 12px;
  background: var(--border);
}
.stat-cell { background: var(--surface); padding: 16px 18px; transition: background 0.15s; }
.stat-cell:hover { background: var(--surface-hi); }
.stat-label { font-size: 0.67rem; letter-spacing: 0.1em; text-transform: uppercase; color: var(--t3); margin-bottom: 8px; }
.stat-value { font-size: 0.95rem; font-weight: 600; color: var(--t1); display: flex; align-items: center; gap: 4px; }

.snippet {
  margin: 7px 0 0; font-size: 0.74rem; color: var(--t2);
  white-space: pre-wrap; overflow-wrap: break-word;
  background: var(--bg); padding: 10px 12px; border-radius: 5px;
  font-family: 'JetBrains Mono', monospace; border: 1px solid var(--border); line-height: 1.6;
}
.tag-row { display: flex; gap: 5px; flex-wrap: wrap; margin-top: 6px; }

@media (prefers-reduced-motion: reduce) {
  .dot-live, .page, .fadeSlideUp, [style*="skelPulse"] {
    animation: none !important;
  }
  /* S95-003: Tailwind-driven animations (palette, skeletons, orb grid). */
  [class*="animate-"], [class*="[animation:"] {
    animation: none !important;
  }
  *, *::before, *::after { scroll-behavior: auto !important; }
}
`;
  const el = document.createElement("style");
  el.textContent = css;
  document.head.appendChild(el);
})();

// Global error handlers
window.addEventListener("unhandledrejection", (event) => {
  event.preventDefault();
  const msg =
    event.reason instanceof Error ? event.reason.message : String(event.reason ?? "unknown");
  const push = (window as unknown as Record<string, unknown>).__termPush;
  if (typeof push === "function") {
    push(`[unhandled] ${msg}`);
  } else {
    console.error("[Brainiak] unhandled rejection:", msg);
  }
});

window.addEventListener("error", (event) => {
  const msg =
    event.error instanceof Error ? event.error.message : (event.message ?? "unknown error");
  const push = (window as unknown as Record<string, unknown>).__termPush;
  if (typeof push === "function") {
    push(`[error] ${msg}`);
  }
});

// Bootstrap
const rootEl = document.getElementById("root");
if (!rootEl) throw new Error("Root element #root not found");
createRoot(rootEl).render(
  <StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  </StrictMode>,
);
