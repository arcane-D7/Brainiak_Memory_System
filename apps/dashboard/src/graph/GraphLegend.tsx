/**
 * Obsidian-style graph legend: one row per node type actually present in the
 * data (no silent slice(0, 8) truncation), with live counts.
 */
export interface LegendType {
  type: string;
  count: number;
  color: [number, number, number];
}

function rgbCss([r, g, b]: [number, number, number]): string {
  const to = (v: number) => Math.round(v * 255);
  return `rgb(${to(r)}, ${to(g)}, ${to(b)})`;
}

export function GraphLegend({ types }: { types: LegendType[] }) {
  if (types.length === 0) return null;
  return (
    <div
      className="card"
      style={{
        marginTop: 10,
        padding: "10px 14px",
        display: "flex",
        flexWrap: "wrap",
        gap: "6px 16px",
        alignItems: "center",
      }}
      aria-label="Graph legend"
    >
      {types.map((t) => (
        <span
          key={t.type}
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 6,
            fontSize: "0.72rem",
            color: "var(--t2)",
            fontFamily: "'JetBrains Mono', monospace",
          }}
        >
          <span
            aria-hidden="true"
            style={{
              width: 8,
              height: 8,
              borderRadius: "50%",
              background: rgbCss(t.color),
              boxShadow: `0 0 6px ${rgbCss(t.color)}`,
              flexShrink: 0,
            }}
          />
          {t.type}
          <span style={{ color: "var(--t3)" }}>{t.count.toLocaleString()}</span>
        </span>
      ))}
    </div>
  );
}
