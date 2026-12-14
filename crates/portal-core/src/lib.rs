//! Core model, ARM-style ids and the SQLite resource store.
pub mod error;
pub mod ids;
pub mod model;
pub mod store;

pub use error::{Error, Result};
pub use model::*;
pub use store::Store;

/// The single default local subscription.
pub const SUBSCRIPTION_ID: &str = "00000000-0000-0000-0000-000000000001";
pub const SUBSCRIPTION_NAME: &str = "Local subscription";
pub const DEFAULT_LOCATION: &str = "local";
