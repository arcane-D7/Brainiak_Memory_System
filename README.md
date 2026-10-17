# Brainiak Official Plugins

Official plugin registry for the Brainiak Memory System.

This repository is the authoritative source for signed, trusted-tier plugin
packages. Each plugin directory follows the PDK (Plugin Development Kit)
architecture defined in .

## Trust Tiers

| Tier | Meaning |
|---|---|
| **official** | Maintained by the Brainiak core team. Signed and shipped with the MSIX installer. |
| **verified** | Third-party plugins that pass the trust contract and are registered in the marketplace catalog. |
| **community** | Unverified community plugins. Not installed by default. |

## Plugin Layout



## Signatures

All published releases are signed with the release key. The signing
infrastructure is described in .

## S89 Sprint Tickets

- **S89-001** — i18n pt/en/es + a11y spot-check (done)
- **S89-002** — Repository split: move official plugin sources here
- **S89-003** — Trust-tier policy enforced in CI
- **S89-004** — Marketplace catalog: register + query API
- **S89-005** — Signing readiness: release key, signature verification

