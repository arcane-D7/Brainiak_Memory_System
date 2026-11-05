//! brainiak-modules-bin shared dispatch logic (S82-004 / S90-003).
//!
//! Each `src/bin/<name>.rs` is a thin wrapper that calls into this module,
//! forwarding argv and invoking the right `run_<module>` function. The heavy
//! lifting stays in the domain crates (`brainiak-backup`, `brainiak-sync`,
//! `brainiak-sandbox`, `brainiak-terminal`, `brainiak-indexer`).

pub mod dispatch;
