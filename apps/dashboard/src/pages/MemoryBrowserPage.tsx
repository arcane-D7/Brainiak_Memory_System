import { useCallback, useEffect, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { ConfirmDialog } from "../molecules/ConfirmDialog";
import { useWorkspaceSelector } from "../hooks/useWorkspaceSelector";
import { useDashboardStore } from "../stores/useDashboardStore";

type RawEpisode = {
  id: string;
  title?: string;
  summary?: string;
  content?: string;
  kind?: string;
  created_at?: string;
  tags?: string[];
  themes?: string[];
  sensitivity?: string;
};

export default function MemoryBrowserPage() {
  const { workspaces, wsId, setWsId } = useWorkspaceSelector("brainiak:mb:wsId");
  const [searchParams] = useSearchParams();
  // follow the global workspace selector so galaxy deep-links keep context
  const globalWs = useDashboardStore((s) => s.currentWorkspace);
  useEffect(() => {
    if (globalWs && workspaces.some((w) => w.id === globalWs) && globalWs !== wsId) {
      setWsId(globalWs);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [globalWs, workspaces.length]);
  const [episodes, setEpisodes] = useState<RawEpisode[]>([]);
  // URL ?q= wins over the persisted value so galaxy deep-links always apply
  const [query, setQuery] = useState(searchParams.get("q") ?? "");
  useEffect(() => {
    try {
      localStorage.setItem("brainiak:mb:query", JSON.stringify(query));
    } catch {
      // storage full or private mode
    }
  }, [query]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [showDelete, setShowDelete] = useState<string | null>(null);
  // Record form
  const [recContent, setRecContent] = useState("");
  const [recType, setRecType] = useState("manual.entry");
  const [recBusy, setRecBusy] = useState(false);
  const [recMsg, setRecMsg] = useState("");

  const search = useCallback(async () => {
    if (!wsId) return;
    setLoading(true);
    setError("");
    try {
      const r = (await api.memory.list(wsId, query || undefined)) as {
        episodes?: RawEpisode[];
      };
      setEpisodes(r.episodes ?? []);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [wsId, query]);

  // Auto-load when workspace is selected
  useEffect(() => {
    if (wsId) search();
  }, [wsId, search]);

  const recordMemory = async () => {
    if (!wsId || !recContent.trim()) {
      setRecMsg("Select workspace and enter content.");
      return;
    }
    setRecBusy(true);
    setRecMsg("");
    try {
      await api.memory.record(wsId, recContent, recType);
      setRecMsg("Recorded ✓");
      setRecContent("");
      setTimeout(() => setRecMsg(""), 2500);
      search();
    } catch (e) {
      setRecMsg(`Error: ${e}`);
    } finally {
      setRecBusy(false);
    }
  };

  return (
    <div className="page">
      <PageHead prefix="sys.06" title="Memory Browser" />

      {/* Record new memory */}
      <div className="card">
        <div className="card-title">Record Memory Event</div>
        <div className="frow" style={{ marginBottom: 8 }}>
          <select
            className="field"
            style={{ width: "auto", minWidth: 160 }}
            value={wsId}
            onChange={(e) => setWsId(e.target.value)}
          >
            <option value="">Select workspace…</option>
            {workspaces.map((w) => (
              <option key={w.id} value={w.id}>
                {w.name || w.id}
              </option>
            ))}
          </select>
          <select
            className="field"
            style={{ width: "auto", minWidth: 160 }}
            value={recType}
            onChange={(e) => setRecType(e.target.value)}
          >
            <option value="manual.entry">Manual Entry</option>
            <option value="decision.made">Decision Made</option>
            <option value="lesson.learned">Lesson Learned</option>
            <option value="issue.encountered">Issue Encountered</option>
            <option value="context.note">Context Note</option>
          </select>
        </div>
        <textarea
          className="field"
          style={{
            minHeight: 80,
            resize: "vertical",
            fontFamily: "inherit",
            marginBottom: 8,
          }}
          placeholder="Describe what you want to remember…"
          value={recContent}
          onChange={(e) => setRecContent(e.target.value)}
        />
        <div className="frow">
          <button type="button" className="btn" onClick={recordMemory} disabled={recBusy}>
            {recBusy ? "Recording…" : "+ Record"}
          </button>
          {recMsg && (
            <span
              style={{
                color: recMsg.startsWith("Error") ? "var(--danger)" : "var(--accent)",
                fontSize: "0.78rem",
              }}
            >
              {recMsg}
            </span>
          )}
        </div>
      </div>

      {/* Search bar */}
      <div className="card">
        <div className="frow">
          <input
            className="field"
            style={{ flex: 1, minWidth: 180 }}
            placeholder="Search memory — leave empty for all episodes"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && search()}
          />
          <button type="button" className="btn-ghost" onClick={search} disabled={loading}>
            {loading ? "Searching…" : "Search"}
          </button>
        </div>
        {error && (
          <div className="msg-err" style={{ marginTop: 8 }}>
            {error}
          </div>
        )}
        {episodes.length > 0 && (
          <div style={{ fontSize: "0.7rem", color: "var(--t3)", marginTop: 6 }}>
            {episodes.length} episodes
          </div>
        )}
      </div>

      {/* Episodes */}
      {episodes.length > 0 ? (
        <div>
          {episodes.map((ep, i) => {
            const isExp = expandedId === ep.id;
            const title = ep.title ?? ep.kind ?? "Episode";
            const body = ep.summary ?? ep.content ?? "";
            return (
              <div
                key={ep.id || `ep-${i}`}
                className="card"
                style={{
                  position: "relative",
                  borderLeft: `3px solid var(--accent)`,
                }}
              >
                <button
                  type="button"
                  style={{
                    cursor: "pointer",
                    textAlign: "left",
                    width: "100%",
                    fontFamily: "inherit",
                    fontSize: "inherit",
                    color: "inherit",
                    background: "transparent",
                    border: "none",
                    padding: 0,
                  }}
                  onClick={() => setExpandedId(isExp ? null : ep.id || null)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ")
                      setExpandedId(isExp ? null : ep.id || null);
                  }}
                >
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "flex-start",
                      marginBottom: 6,
                    }}
                  >
                    <div
                      style={{
                        display: "flex",
                        gap: 8,
                        alignItems: "center",
                        flexWrap: "wrap" as const,
                      }}
                    >
                      <Bdg color="g">{ep.kind ?? "episode"}</Bdg>
                      {ep.sensitivity && ep.sensitivity !== "internal" && (
                        <Bdg color="m">{ep.sensitivity}</Bdg>
                      )}
                      <span
                        style={{
                          fontWeight: 600,
                          fontSize: "0.83rem",
                          color: "var(--t1)",
                        }}
                      >
                        {title}
                      </span>
                    </div>
                    <span
                      style={{
                        color: "var(--t3)",
                        fontSize: "0.7rem",
                        fontFamily: "'JetBrains Mono', monospace",
                        whiteSpace: "nowrap" as const,
                      }}
                    >
                      {ep.created_at?.slice(0, 16)}
                    </span>
                  </div>
                  <div
                    style={{
                      fontSize: "0.81rem",
                      color: "var(--t2)",
                      lineHeight: 1.55,
                    }}
                  >
                    {isExp ? body : body.length > 200 ? `${body.slice(0, 200)}…` : body}
                  </div>
                  {ep.themes && ep.themes.length > 0 && (
                    <div className="tag-row" style={{ marginTop: 8 }}>
                      {ep.themes.map((t) => (
                        <Bdg key={t} color="b">
                          {t}
                        </Bdg>
                      ))}
                    </div>
                  )}
                  {ep.tags && ep.tags.length > 0 && (
                    <div className="tag-row" style={{ marginTop: 6 }}>
                      {ep.tags.map((t) => (
                        <Bdg key={t} color="a">
                          {t}
                        </Bdg>
                      ))}
                    </div>
                  )}
                  {isExp && ep.id && (
                    <div
                      style={{
                        marginTop: 8,
                        fontSize: "0.68rem",
                        color: "var(--t3)",
                        fontFamily: "'JetBrains Mono', monospace",
                      }}
                    >
                      id: {ep.id}
                    </div>
                  )}
                </button>
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={(e) => {
                    e.stopPropagation();
                    setShowDelete(ep.id);
                  }}
                  aria-label="Delete memory episode"
                  title="Delete episode"
                  style={{
                    position: "absolute",
                    top: 8,
                    right: 8,
                    color: "var(--danger)",
                    fontSize: "0.75rem",
                    padding: "2px 6px",
                  }}
                >
                  🗑️
                </button>
              </div>
            );
          })}
        </div>
      ) : (
        !loading && (
          <div
            style={{
              padding: "40px 20px",
              textAlign: "center",
              color: "var(--t3)",
            }}
          >
            <div style={{ fontSize: "2rem", marginBottom: 10 }}>🧠</div>
            <div style={{ fontSize: "0.9rem", marginBottom: 6 }}>No memory episodes yet</div>
            <div style={{ fontSize: "0.72rem" }}>
              Record events above or run <code>brainiak memory add-episode</code>
            </div>
          </div>
        )
      )}
    </div>
  );
}
