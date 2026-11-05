//! Plugin consent (S81-003, hardened S89-003).
//!
//! Plugins ship disabled. `brainiak plugins enable <name>` records consent
//! in auth.db app_config (`plugin_consent:<name>` = "1"). The registry only
//! serves tools from enabled plugins.
//!
//! S89-003 hardening: consent is tracked **per permission**, not just per
//! plugin bundle. A plugin update that adds new permissions requires fresh
//! approval for each new permission; existing approvals are preserved.
//! Downgrading trust tier (e.g. official → unverified) revokes all
//! permission grants and requires re-consent.

use std::collections::BTreeSet;

/// Config key prefix for plugin consent.
pub fn consent_key(name: &str) -> String {
    format!("plugin_consent:{name}")
}

/// Config key for per-permission consent: `plugin_perm:<name>:<perm>`.
pub fn perm_consent_key(plugin: &str, perm: &str) -> String {
    format!("plugin_perm:{plugin}:{perm}")
}

/// True when the user enabled the plugin.
pub fn is_plugin_enabled(get_config: &dyn Fn(&str) -> Option<String>, name: &str) -> bool {
    get_config(&consent_key(name)).as_deref() == Some("1")
}

/// Record consent (enable) or revoke (disable).
pub fn set_plugin_enabled(
    put_config: &dyn Fn(&str, &str) -> anyhow::Result<()>,
    name: &str,
    enabled: bool,
) -> anyhow::Result<()> {
    put_config(&consent_key(name), if enabled { "1" } else { "0" })
}

/// Check whether a specific permission has been approved for a plugin.
pub fn is_permission_granted(
    get_config: &dyn Fn(&str) -> Option<String>,
    plugin: &str,
    perm: &str,
) -> bool {
    get_config(&perm_consent_key(plugin, perm)).as_deref() == Some("1")
}

/// Grant or revoke a single permission for a plugin.
pub fn set_permission_granted(
    put_config: &dyn Fn(&str, &str) -> anyhow::Result<()>,
    plugin: &str,
    perm: &str,
    granted: bool,
) -> anyhow::Result<()> {
    put_config(
        &perm_consent_key(plugin, perm),
        if granted { "1" } else { "0" },
    )
}

/// Returns the subset of `requested` permissions that have NOT yet been
/// granted. Used during install/update to drive the review UI.
pub fn missing_permissions(
    get_config: &dyn Fn(&str) -> Option<String>,
    plugin: &str,
    requested: &[&str],
) -> Vec<String> {
    requested
        .iter()
        .filter(|p| !is_permission_granted(get_config, plugin, p))
        .map(|p| p.to_string())
        .collect()
}

/// Revoke all permission grants for a plugin (used on trust-tier downgrade
/// or uninstall).
pub fn revoke_all_permissions(
    get_config: &dyn Fn(&str) -> Option<String>,
    put_config: &dyn Fn(&str, &str) -> anyhow::Result<()>,
    plugin: &str,
    known_perms: &[&str],
) -> anyhow::Result<()> {
    for perm in known_perms {
        if is_permission_granted(get_config, plugin, perm) {
            set_permission_granted(put_config, plugin, perm, false)?;
        }
    }
    Ok(())
}

/// Compute newly-requested permissions between an old set and a new set.
/// These require fresh user approval even if the plugin was previously
/// enabled.
pub fn new_permissions(old: &[&str], new: &[&str]) -> Vec<String> {
    let old_set: BTreeSet<&str> = old.iter().copied().collect();
    let mut added: Vec<String> = new
        .iter()
        .filter(|p| !old_set.contains(*p))
        .map(|p| p.to_string())
        .collect();
    added.sort();
    added
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    struct Store(Mutex<HashMap<String, String>>);
    impl Store {
        fn get(&self, k: &str) -> Option<String> {
            self.0.lock().unwrap().get(k).cloned()
        }
        fn put(&self, k: &str, v: &str) -> anyhow::Result<()> {
            self.0.lock().unwrap().insert(k.to_string(), v.to_string());
            Ok(())
        }
    }

    #[test]
    fn consent_lifecycle() {
        let store = Store(Mutex::new(HashMap::new()));
        assert!(!is_plugin_enabled(&|k| store.get(k), "echo"));
        set_plugin_enabled(&|k, v| store.put(k, v), "echo", true).unwrap();
        assert!(is_plugin_enabled(&|k| store.get(k), "echo"));
        set_plugin_enabled(&|k, v| store.put(k, v), "echo", false).unwrap();
        assert!(!is_plugin_enabled(&|k| store.get(k), "echo"));
    }

    #[test]
    fn per_permission_grant_and_revoke() {
        let store = Store(Mutex::new(HashMap::new()));
        assert!(!is_permission_granted(
            &|k| store.get(k),
            "evil-mod",
            "net:full"
        ));
        set_permission_granted(&|k, v| store.put(k, v), "evil-mod", "net:full", true).unwrap();
        assert!(is_permission_granted(
            &|k| store.get(k),
            "evil-mod",
            "net:full"
        ));
        set_permission_granted(&|k, v| store.put(k, v), "evil-mod", "net:full", false).unwrap();
        assert!(!is_permission_granted(
            &|k| store.get(k),
            "evil-mod",
            "net:full"
        ));
    }

    #[test]
    fn missing_permissions_reports_only_unapproved() {
        let store = Store(Mutex::new(HashMap::new()));
        set_permission_granted(&|k, v| store.put(k, v), "mod-a", "fs:read", true).unwrap();
        let missing = missing_permissions(
            &|k| store.get(k),
            "mod-a",
            &["fs:read", "net:full", "storage:write"],
        );
        assert_eq!(missing, vec!["net:full", "storage:write"]);
    }

    #[test]
    fn new_permissions_detects_additions_on_update() {
        let old = &["fs:read", "net:basic"];
        let new = &["fs:read", "net:basic", "net:full", "exec:shell"];
        let added = new_permissions(old, new);
        assert_eq!(added, vec!["exec:shell", "net:full"]);
    }

    #[test]
    fn revoke_all_clears_every_grant() {
        let store = Store(Mutex::new(HashMap::new()));
        let perms = ["fs:read", "net:full", "storage:write"];
        for p in &perms {
            set_permission_granted(&|k, v| store.put(k, v), "mod-b", p, true).unwrap();
        }
        revoke_all_permissions(&|k| store.get(k), &|k, v| store.put(k, v), "mod-b", &perms)
            .unwrap();
        for p in &perms {
            assert!(!is_permission_granted(&|k| store.get(k), "mod-b", p));
        }
    }
}
