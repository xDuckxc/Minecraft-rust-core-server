//! Errors surfaced by the server core.

use mc_protocol::ProtocolError;
use thiserror::Error;

/// Top-level error type for `mc_server`.
#[derive(Debug, Error)]
pub enum ServerError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    #[error("protocol error: {0}")]
    Protocol(#[from] ProtocolError),

    #[error("invalid configuration: {0}")]
    Config(String),

    #[error("online mode is not available in this build (compile with `--features online-mode`)")]
    OnlineModeUnsupported,

    #[cfg(feature = "online-mode")]
    #[error("online-mode authentication setup failed: {0}")]
    OnlineAuth(String),

    #[error("server task failed: {0}")]
    Join(#[from] tokio::task::JoinError),

    #[error("JVM bridge error: {0}")]
    Jvm(#[from] mc_jvm_bridge::JvmError),
}
