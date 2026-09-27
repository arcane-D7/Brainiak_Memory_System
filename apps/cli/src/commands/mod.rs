// Command-group modules extracted from main.rs (modularity audit 2026-09-11).

#[cfg(feature = "full")]
pub(crate) mod agent;
#[cfg(feature = "full")]
pub(crate) mod backup;
#[cfg(feature = "full")]
pub(crate) mod conversations;
#[cfg(feature = "gateway")]
pub(crate) mod gateway;
#[cfg(feature = "full")]
pub(crate) mod model;
#[cfg(feature = "full")]
pub(crate) mod policy;
#[cfg(feature = "full")]
pub(crate) mod skills;
#[cfg(feature = "full")]
pub(crate) mod subagent;
#[cfg(feature = "full")]
pub(crate) mod sync;
