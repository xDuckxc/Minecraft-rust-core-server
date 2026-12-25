#![deny(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
//! HybridMC-RS server core: async TCP accept loop, bounded per-client channels
//! and a deterministic 20 TPS tick loop that drives protocol sessions.

pub mod analysis;
pub mod chunk_view;
pub mod cli;
pub mod config;
pub mod config_file;
pub mod content;
pub mod datapack;
pub mod error;
pub mod identity;
pub mod metrics;
pub mod network;
#[cfg(feature = "online-mode")]
pub mod online;
pub mod resource_http;
pub mod scaling;
pub mod server;
pub mod session;
pub mod status;
pub mod world;

/// Online-mode authentication context when compiled with `online-mode`.
#[cfg(feature = "online-mode")]
pub type SharedAuth = Option<std::sync::Arc<online::AuthContext>>;

/// Placeholder authentication context when online mode is compiled out.
#[cfg(not(feature = "online-mode"))]
#[derive(Debug, Default, Clone)]
pub struct OfflineAuth;

/// Placeholder authentication context when online mode is compiled out.
#[cfg(not(feature = "online-mode"))]
pub type SharedAuth = OfflineAuth;

pub use config::ServerConfig;
pub use error::ServerError;
pub use server::{RunningServer, Server, TICK_RATE_HZ};
