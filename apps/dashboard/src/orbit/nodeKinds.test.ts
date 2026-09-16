/**
 * nodeKinds tests (O91-001) — one kind at a time, LOD caps, fact mapping.
 */
import { describe, expect, it } from "vitest";
import { ORB_MODES, countLabel, factsOfMode, modeCanOpenDoc, nodesOfMode } from "./nodeKinds";
import type { GraphNode } from "../types";

function g(id: string, kind: string, extra: Partial<GraphNode> = {}): GraphNode {
  return { id, label: id, kind, node_type: kind, ...extra };
}

const ALL_NODES: GraphNode[] = [
  g("f1", "file", { file_path: "/a.ts" }),
  g("f2", "file", { path: "/b.rs" }),
  g("s1", "symbol"),
  g("t1", "theme"),
  g("e1", "episode"),
  g("d1", "extern_doc"),
];

describe("nodesOfMode", () => {
  it("keeps exactly one kind per mode", () => {
    const files = nodesOfMode(ORB_MODES.files, ALL_NODES);
    expect(files.length).toBe(2);
    for (const n of files) expect(n.kind).toBe("file");

    const syms = nodesOfMode(ORB_MODES.symbols, ALL_NODES);
    expect(syms.length).toBe(1);
    for (const n of syms) expect(n.kind).toBe("symbol");

    const themes = nodesOfMode(ORB_MODES.themes, ALL_NODES);
    expect(themes.length).toBe(1);

    const mems = nodesOfMode(ORB_MODES.memories, ALL_NODES);
    expect(mems.length).toBe(1); // episode only
  });

  it("maps file nodes with path and edge info", () => {
    const files = nodesOfMode(ORB_MODES.files, [g("f1", "file", { file_path: "/a.ts", edge_count: 3 })]);
    expect(files[0].path).toBe("/a.ts");
    expect(files[0].edgeCount).toBe(3);
  });
});

describe("factsOfMode", () => {
  const facts = [
    { id: "1", fact: "how to debug", category: "howto" },
    { id: "2", fact: "api contract", category: "documentation" },
    { id: "3", fact: "user preference", category: "preference" },
  ];

  it("docs mode accepts documentation/howto only", () => {
    const docs = factsOfMode(ORB_MODES.docs, facts);
    expect(docs.length).toBe(2);
    for (const d of docs) {
      expect(d.kind === "howto" || d.kind === "documentation").toBe(true);
    }
  });

  it("memories mode rejects documentation/howto", () => {
    const mems = factsOfMode(ORB_MODES.memories, facts);
    expect(mems.length).toBe(1);
    expect(mems[0].kind).toBe("preference");
  });

  it("other modes return nothing", () => {
    expect(factsOfMode(ORB_MODES.files, facts).length).toBe(0);
  });
});

describe("mode catalog", () => {
  it("modes have distinct accents and caps", () => {
    const colors = new Set(Object.values(ORB_MODES).map((m) => m.color));
    expect(colors.size).toBe(Object.keys(ORB_MODES).length);
    for (const m of Object.values(ORB_MODES)) {
      expect(m.lodCap).toBeGreaterThan(0);
    }
  });

  it("only file/doc modes open documents", () => {
    expect(modeCanOpenDoc("files")).toBe(true);
    expect(modeCanOpenDoc("docs")).toBe(true);
    expect(modeCanOpenDoc("symbols")).toBe(false);
    expect(modeCanOpenDoc("themes")).toBe(false);
    expect(modeCanOpenDoc("memories")).toBe(false);
  });
});

describe("countLabel", () => {
  it("plain count under cap", () => {
    expect(countLabel(10, 10, 3000)).toBe("10");
  });
  it("notes the sample over cap", () => {
    expect(countLabel(5000, 1000, 3000)).toBe("5,000 shown 1,000");
  });
});
