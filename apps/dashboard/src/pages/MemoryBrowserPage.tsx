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
    <div className="animate-[fadein_0.22s_ease-out]">
      <PageHead prefix="sys.06" title="Memory Browser" />

      {/* Record new memory */}
      <div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
        <div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Record Memory Event</div>
        <div className="flex flex-wrap items-center gap-2 mb-2" >
          <select
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-auto min-w-[160px]" value={wsId}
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
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-auto min-w-[160px]" value={recType}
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
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] min-h-[80px] resize-y font-inherit mb-2" placeholder="Describe what you want to remember…"
value={recContent}
onChange={(e) => setRecContent(e.target.value)}
/>
        <div className="flex flex-wrap items-center gap-2">
          <button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={recordMemory} disabled={recBusy}>
            {recBusy ? "Recording…" : "+ Record"}
          </button>
          {recMsg && (
            <span
              className={`text-[0.78rem]${recMsg.startsWith("Error") ? "text-destructive" : "text-primary"}`}
            >
              {recMsg}
            </span>
          )}
        </div>
      </div>

      {/* Search bar */}
      <div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
        <div className="flex flex-wrap items-center gap-2">
          <input
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] flex-1 min-w-[180px]" placeholder="Search memory — leave empty for all episodes"
value={query}
onChange={(e) => setQuery(e.target.value)}
onKeyDown={(e) => e.key === "Enter" && search()}
/>
          <button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" onClick={search} disabled={loading}>
            {loading ? "Searching…" : "Search"}
          </button>
        </div>
        {error && (
          <div className="text-[var(--danger)] text-[0.8rem] py-1.5 mt-2" >
            {error}
          </div>
        )}
        {episodes.length > 0 && (
          <div className="text-[0.7rem] text-[var(--t3)] mt-1.5">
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
                className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] relative border-l-[3px] border-l-[var(--accent)]"
              >
                <button
type="button" onClick={() => setExpandedId(isExp ? null : ep.id || null)}
onKeyDown={(e) => {
if (e.key === "Enter" || e.key === " ")
setExpandedId(isExp ? null : ep.id || null);
                  }} className="cursor-pointer text-left w-full font-inherit text-inherit bg-transparent border-0 p-0">
                  <div className="flex justify-between items-start mb-1.5">
                    <div className="flex gap-2 items-center flex-wrap">
                      <Bdg color="g">{ep.kind ?? "episode"}</Bdg>
                      {ep.sensitivity && ep.sensitivity !== "internal" && (
                        <Bdg color="m">{ep.sensitivity}</Bdg>
                      )}
                      <span className="font-semibold text-[0.83rem] text-foreground">
                        {title}
                      </span>
                    </div>
                    <span className="text-[var(--t3)] text-[0.7rem] font-mono whitespace-nowrap">
                      {ep.created_at?.slice(0, 16)}
                    </span>
                  </div>
                  <div className="text-[0.81rem] text-muted-foreground leading-relaxed">
                    {isExp ? body : body.length > 200 ? `${body.slice(0, 200)}…` : body}
                  </div>
                  {ep.themes && ep.themes.length > 0 && (
                    <div className="mt-1.5 flex flex-wrap gap-[5px] mt-2" >
                      {ep.themes.map((t) => (
                        <Bdg key={t} color="b">
                          {t}
                        </Bdg>
                      ))}
                    </div>
                  )}
                  {ep.tags && ep.tags.length > 0 && (
                    <div className="mt-1.5 flex flex-wrap gap-[5px] mt-1.5" >
                      {ep.tags.map((t) => (
                        <Bdg key={t} color="a">
                          {t}
                        </Bdg>
                      ))}
                    </div>
                  )}
                  {isExp && ep.id && (
                    <div className="mt-2 text-[0.68rem] text-[var(--t3)] font-mono">
                      id: {ep.id}
                    </div>
                  )}
                </button>
                <button
                  type="button"
                  className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed btn-sm absolute top-2 right-2 px-1.5 py-0.5 text-[0.75rem] text-destructive"
                  onClick={(e) => {
                    e.stopPropagation();
                    setShowDelete(ep.id);
                  }}
                  aria-label="Delete memory episode"
                  title="Delete episode"
                >
                  🗑️
                </button>
              </div>
            );
          })}
        </div>
      ) : (
        !loading && (
          <div className="px-5 py-10 text-center text-[var(--t3)]">
            <div className="text-3xl mb-2.5">🧠</div>
            <div className="text-[0.9rem] mb-1.5">No memory episodes yet</div>
            <div className="text-[0.72rem]">
              Record events above or run <code>brainiak memory add-episode</code>
            </div>
          </div>
        )
      )}
    </div>
  );
}
