//! Smart routing, fallback, and health tracking for the Brainiak Local AI Gateway.

pub mod fallback;
pub mod health;
pub mod router;

pub use fallback::*;
pub use health::*;
pub use router::*;
