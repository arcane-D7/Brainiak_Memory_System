//! Plugin consent (S81-003).
//!
//! Plugins ship disabled. `brainiak plugins enable <name>` records consent
//! in auth.db app_config (`plugin_consent:<name>` = "1"). The registry only
//! serves tools from enabled plugins.

/// Config key prefix for plugin consent.
pub fn consent_key(name: &str) -> String {
    format!("plugin_consent:{name}")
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
}
