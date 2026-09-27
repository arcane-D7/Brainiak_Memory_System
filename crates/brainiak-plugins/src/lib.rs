//! Brainiak plugin architecture (Sprint 81).
//!
//! The host executable stays stable (fixed SHA-256 for Defender ASR hash
//! reputation); tools, prompts, and CLI subcommands ship as external
//! artifacts loaded at runtime:
//!
//! - WASM tool plugins (`~/.brainiak/plugins/*.wasm` + `manifest.json`)
//! - Prompt packs (`~/.brainiak/prompts/*.md`)
//! - External subcommands (`brainiak-*` executables)

pub mod discovery;
pub mod domain_modules;
pub mod host_functions;
pub mod lifecycle;
pub mod manifest;
pub mod policy_consent;
pub mod progress;
pub mod prompts;
pub mod registry;
pub mod tool_modules;
pub mod trust_tiers;
pub mod update_channel;
pub mod utility_modules;
pub mod wasm_runtime;

pub mod agent_modules;
pub mod driver_abi;
pub mod driver_modules;
pub mod view_modules;

pub use agent_modules::{agent_modules, package_agent_modules, seed_skill_packs};
pub use discovery::{DiscoveredPlugin, PluginsDir, discover_plugins};
pub use domain_modules::{domain_modules, domain_prompt_packs, package_domain_modules};
pub use driver_abi::{DriverError, ProcessDriver, driver_available};
pub use driver_modules::{
    DriverCapabilities, DriverManifest, DriverModel, builtin_drivers, package_drivers,
};
pub use manifest::{
    HOST_ABI_VERSION, NavSection, PluginKind, PluginManifest, PluginPermission, PluginToolDef,
    PluginViewDef, ViewAction, ViewBinding, ViewPanel,
};
pub use policy_consent::{consent_key, is_plugin_enabled, set_plugin_enabled};
pub use prompts::{list_prompts, load_prompt, prompts_dir, reset_prompt};
pub use tool_modules::{ExecutionMode, ToolModule, builtin_tool_modules, package_builtin_modules};
pub use utility_modules::{package_utility_modules, utility_modules};
pub use view_modules::{DeclarativeView, Panel, builtin_views, package_views};
pub use wasm_runtime::{HostState, StorageHandle, WasmRuntime, WasmRuntimeError, WasmToolAdapter};
