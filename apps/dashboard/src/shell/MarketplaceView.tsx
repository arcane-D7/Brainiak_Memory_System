/**
 * Marketplace view (S89-004): first-class shell surface for module
 * discovery. Host-rendered frame (trust boundary); catalog data flows
 * through the IPC bridge (`/api/v1/modules` for installed,
 * registry `index.json` for available).
 *
 * Trust tiers: official (badge), verified (badge), unverified (warning).
 */
import React from "react";
import { checkConsent } from "./viewHost";

export interface CatalogEntry {
  name: string;
  version: string;
  description: string;
  tier: "official" | "verified" | "unverified";
  permissions: string[];
  updateAvailable?: boolean;
}

export const MarketplaceView: React.FC<{
  base: string;
  apiKey: string;
  installed: CatalogEntry[];
  catalog: CatalogEntry[];
}> = ({ base, apiKey, installed, catalog }) => {
  const [filter, setFilter] = React.useState("");
  const [confirming, setConfirming] = React.useState<CatalogEntry | null>(null);
  const [typed, setTyped] = React.useState("");
  const [busy, setBusy] = React.useState(false);

  const q = filter.toLowerCase();
  const shown = catalog.filter(
    (e) =>
      e.name.toLowerCase().includes(q) ||
      e.description.toLowerCase().includes(q),
  );

  const install = async (entry: CatalogEntry) => {
    if (entry.tier === "unverified" && !checkConsent("marketplace", "install-unverified")) {
      return;
    }
    setConfirming(entry);
    setTyped("");
  };

  const confirmInstall = async () => {
    if (!confirming) return;
    if (
      confirming.tier === "unverified" &&
      typed !== `install ${confirming.name}`
    ) {
      return; // must type the phrase exactly
    }
    setBusy(true);
    try {
      await fetch(`${base}/api/v1/modules/install`, {
        method: "POST",
        headers: {
          Authorization: `Bearer ${apiKey}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({ name: confirming.name }),
      });
    } catch {
      /* install errors surface on next bindings refresh */
    } finally {
      setBusy(false);
      setConfirming(null);
    }
  };

  return (
    <div className="shell-page shell-marketplace">
      <h2 className="shell-page-title">Marketplace</h2>
      <input
        className="shell-search"
        placeholder="Search modules…"
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
        aria-label="Search modules"
      />
      <section aria-label="Installed">
        <h3>Installed ({installed.length})</h3>
        {installed.length === 0 && (
          <div className="shell-empty">No modules installed yet.</div>
        )}
        <ul className="shell-list">
          {installed.map((m) => (
            <li key={m.name}>
              <TierBadge tier={m.tier} /> <strong>{m.name}</strong>{" "}
              <span className="shell-muted">v{m.version}</span>
              {m.updateAvailable && (
                <span className="shell-badge-update">update available</span>
              )}
            </li>
          ))}
        </ul>
      </section>
      <section aria-label="Catalog">
        <h3>Catalog ({shown.length})</h3>
        <ul className="shell-list">
          {shown.map((m) => (
            <li key={m.name}>
              <TierBadge tier={m.tier} /> <strong>{m.name}</strong>{" "}
              <span className="shell-muted">v{m.version}</span>
              <p className="shell-muted">{m.description}</p>
              <details>
                <summary>Permissions ({m.permissions.length})</summary>
                <ul>
                  {m.permissions.map((p) => (
                    <li key={p}>{p}</li>
                  ))}
                </ul>
              </details>
              <button
                className="shell-action"
                disabled={busy}
                onClick={() => install(m)}
              >
                Install
              </button>
            </li>
          ))}
        </ul>
      </section>
      {confirming && (
        <div className="shell-dialog" role="dialog" aria-label="Confirm install">
          <h3>
            Install {confirming.name} v{confirming.version}?
          </h3>
          <TierBadge tier={confirming.tier} />
          <p>
            Requested permissions:{" "}
            {confirming.permissions.join(", ") || "none"}
          </p>
          {confirming.tier === "unverified" && (
            <>
              <p className="shell-warning">
                Unverified module: review its code before installing. Type{" "}
                <code>install {confirming.name}</code> to confirm.
              </p>
              <input
                className="shell-input"
                value={typed}
                onChange={(e) => setTyped(e.target.value)}
                aria-label="Type confirmation phrase"
              />
            </>
          )}
          <button
            className="shell-action"
            disabled={
              busy ||
              (confirming.tier === "unverified" &&
                typed !== `install ${confirming.name}`)
            }
            onClick={confirmInstall}
          >
            Confirm
          </button>
          <button
            className="shell-action shell-action-ghost"
            onClick={() => setConfirming(null)}
          >
            Cancel
          </button>
        </div>
      )}
    </div>
  );
};

export const TierBadge: React.FC<{ tier: CatalogEntry["tier"] }> = ({
  tier,
}) => (
  <span className={`shell-tier shell-tier-${tier}`} aria-label={`${tier} module`}>
    {tier}
  </span>
);
