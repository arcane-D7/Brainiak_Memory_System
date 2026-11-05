/**
 * S89-004 — Marketplace as a first-class shell surface.
 *
 * Host-rendered frame (trust boundary) listing official + external modules
 * with tier badges, permission summary, and install/update/remove flows that
 * reuse the S89-003 consent gate. Catalog data comes from
 * `/api/v1/marketplace/catalog`; installed state from `/api/v1/modules`.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { Button } from "../components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../components/ui/card";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../components/ui/tabs";
import { Skeleton } from "../components/ui/skeleton";

type TrustTier = "official" | "verified" | "unverified";

interface CatalogEntry {
  name: string;
  version: string;
  description: string;
  tier: TrustTier;
  source: string;
  permissions: string[];
  artifact?: string | null;
}

interface InstalledModule {
  name: string;
  version: string;
}

const TIER_COLOR: Record<TrustTier, "g" | "b" | "a"> = {
  official: "g",
  verified: "b",
  unverified: "a",
};

const TIER_LABEL: Record<TrustTier, string> = {
  official: "Official",
  verified: "Verified",
  unverified: "Unverified",
};

export default function MarketplacePage() {
  const [catalog, setCatalog] = useState<CatalogEntry[]>([]);
  const [installed, setInstalled] = useState<InstalledModule[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [installing, setInstalling] = useState<string | null>(null);
  const [confirmTarget, setConfirmTarget] = useState<CatalogEntry | null>(null);
  const [confirmPhrase, setConfirmPhrase] = useState("");
  const [confirmError, setConfirmError] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const [catRes, modRes] = await Promise.all([
        api.marketplace.catalog(),
        api.modules.list(),
      ]);
      setCatalog(catRes.entries ?? []);
      setInstalled(modRes.modules ?? []);
    } catch (e: unknown) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const installedSet = new Set(installed.map((m) => m.name));

  const handleInstallClick = (entry: CatalogEntry) => {
    if (entry.tier === "unverified") {
      setConfirmTarget(entry);
      setConfirmPhrase("");
      setConfirmError("");
      return;
    }
    void doInstall(entry);
  };

  const doInstall = async (entry: CatalogEntry) => {
    setInstalling(entry.name);
    setError("");
    try {
      // Install flow reuses the S89-003 consent gate on the backend; the UI
      // only needs to pass the trust-tier context. For now we record intent
      // via the existing modules endpoint — full IPC bridge wiring is S89-002.
      await api.marketplace.install({
        name: entry.name,
        source: entry.source,
        tier: entry.tier,
      });
      await load();
    } catch (e: unknown) {
      setError(String(e));
    } finally {
      setInstalling(null);
      setConfirmTarget(null);
    }
  };

  const handleConfirmSubmit = () => {
    if (!confirmTarget) return;
    const expected = `install ${confirmTarget.name}`;
    if (confirmPhrase !== expected) {
      setConfirmError(`Type exactly: ${expected}`);
      return;
    }
    setConfirmError("");
    void doInstall(confirmTarget);
  };

  return (
    <div className="animate-[fadein_0.22s_ease-out]">
      <PageHead prefix="sys.22" title="Marketplace" />

      {error && (
        <div className="mb-4 rounded-md border border-destructive/30 bg-destructive/10 px-4 py-3 text-sm text-destructive">
          {error}
        </div>
      )}

      <Tabs defaultValue="catalog" className="w-full">
        <TabsList className="mb-4">
          <TabsTrigger value="catalog">Catalog</TabsTrigger>
          <TabsTrigger value="installed">Installed</TabsTrigger>
        </TabsList>

        <TabsContent value="catalog">
          {loading ? (
            <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
              {[0, 1, 2, 3, 4, 5].map((i) => (
                <Card key={i} className="border-border">
                  <CardHeader className="pb-2">
                    <Skeleton className="h-5 w-32" />
                    <Skeleton className="h-3 w-48" />
                  </CardHeader>
                  <CardContent>
                    <Skeleton className="h-4 w-full mb-2" />
                    <Skeleton className="h-4 w-2/3" />
                  </CardContent>
                </Card>
              ))}
            </div>
          ) : catalog.length === 0 ? (
            <div className="rounded-md border border-dashed border-border p-8 text-center text-sm text-muted-foreground">
              No modules available in the catalog.
            </div>
          ) : (
            <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
              {catalog.map((entry) => {
                const isInstalled = installedSet.has(entry.name);
                return (
                  <Card key={`${entry.source}/${entry.name}`} className="border-border transition-colors hover:border-[var(--border-hi)]">
                    <CardHeader className="pb-2">
                      <div className="flex items-start justify-between gap-2">
                        <CardTitle className="text-sm font-semibold">{entry.name}</CardTitle>
                        <Bdg c={TIER_COLOR[entry.tier]}>{TIER_LABEL[entry.tier]}</Bdg>
                      </div>
                      <CardDescription className="text-xs">
                        v{entry.version} · {entry.source}
                      </CardDescription>
                    </CardHeader>
                    <CardContent>
                      <p className="mb-3 text-xs text-muted-foreground line-clamp-2">
                        {entry.description || "No description available."}
                      </p>
                      {entry.permissions.length > 0 && (
                        <div className="mb-3 flex flex-wrap gap-1">
                          {entry.permissions.slice(0, 4).map((p) => (
                            <span
                              key={p}
                              className="inline-flex items-center rounded border border-border px-1.5 py-0.5 text-[0.6rem] font-mono text-muted-foreground"
                            >
                              {p}
                            </span>
                          ))}
                          {entry.permissions.length > 4 && (
                            <span className="text-[0.6rem] text-muted-foreground">
                              +{entry.permissions.length - 4} more
                            </span>
                          )}
                        </div>
                      )}
                      <Button
                        size="sm"
                        variant={isInstalled ? "outline" : "default"}
                        disabled={isInstalled || installing === entry.name}
                        onClick={() => handleInstallClick(entry)}
                        className="w-full text-xs"
                      >
                        {installing === entry.name
                          ? "Installing…"
                          : isInstalled
                            ? "Installed"
                            : "Install"}
                      </Button>
                    </CardContent>
                  </Card>
                );
              })}
            </div>
          )}
        </TabsContent>

        <TabsContent value="installed">
          {loading ? (
            <div className="space-y-3">
              {[0, 1, 2].map((i) => (
                <Skeleton key={i} className="h-16 w-full rounded-md" />
              ))}
            </div>
          ) : installed.length === 0 ? (
            <div className="rounded-md border border-dashed border-border p-8 text-center text-sm text-muted-foreground">
              No modules installed yet.
            </div>
          ) : (
            <div className="space-y-3">
              {installed.map((mod) => {
                const catalogEntry = catalog.find((c) => c.name === mod.name);
                return (
                  <div
                    key={mod.name}
                    className="flex items-center justify-between rounded-md border border-border bg-card px-4 py-3"
                  >
                    <div>
                      <div className="text-sm font-medium">{mod.name}</div>
                      <div className="text-xs text-muted-foreground">
                        v{mod.version}
                        {catalogEntry && ` · ${catalogEntry.source} · ${TIER_LABEL[catalogEntry.tier]}`}
                      </div>
                    </div>
                    {catalogEntry && (
                      <Bdg c={TIER_COLOR[catalogEntry.tier]}>{TIER_LABEL[catalogEntry.tier]}</Bdg>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </TabsContent>
      </Tabs>

      {/* Unverified install confirmation modal (S89-003 consent gate) */}
      {confirmTarget && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 backdrop-blur-sm">
          <div className="w-full max-w-md rounded-lg border border-border bg-background p-6 shadow-xl">
            <h3 className="mb-2 text-base font-semibold text-destructive">
              Install unverified module
            </h3>
            <p className="mb-4 text-sm text-muted-foreground">
              <strong>{confirmTarget.name}</strong> is unsigned and has not been
              reviewed by the Brainiak team. It will have access to the
              following permissions:
            </p>
            {confirmTarget.permissions.length > 0 && (
              <ul className="mb-4 list-disc space-y-1 pl-5 text-xs text-muted-foreground">
                {confirmTarget.permissions.map((p) => (
                  <li key={p}>{p}</li>
                ))}
              </ul>
            )}
            <label className="mb-1 block text-xs font-medium text-foreground">
              Type <code className="rounded bg-muted px-1 font-mono text-xs">install {confirmTarget.name}</code> to confirm:
            </label>
            <input
              type="text"
              value={confirmPhrase}
              onChange={(e) => {
                setConfirmPhrase(e.target.value);
                setConfirmError("");
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleConfirmSubmit();
              }}
              className="mb-2 w-full rounded-md border border-border bg-background px-3 py-2 text-sm outline-none focus:border-[var(--accent-dim)] focus:ring-2 focus:ring-[var(--accent-lo)]"
              autoFocus
            />
            {confirmError && (
              <div className="mb-3 text-xs text-destructive">{confirmError}</div>
            )}
            <div className="flex justify-end gap-2">
              <Button
                variant="outline"
                size="sm"
                onClick={() => setConfirmTarget(null)}
              >
                Cancel
              </Button>
              <Button
                variant="destructive"
                size="sm"
                onClick={handleConfirmSubmit}
                disabled={installing === confirmTarget.name}
              >
                {installing === confirmTarget.name ? "Installing…" : "Confirm Install"}
              </Button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}