//! Errors surfaced by the embedded JVM bridge.

use std::path::PathBuf;

use thiserror::Error;

/// Top-level error type for `mc_jvm_bridge`.
#[derive(Debug, Error)]
pub enum JvmError {
    #[error("JAVA_HOME is not set or JVM library was not found at {0}")]
    LibraryNotFound(PathBuf),

    #[error("failed to load libjvm: {0}")]
    DynamicLoad(String),

    #[error("JNI call failed: {0}")]
    Jni(String),

    #[error("Java exception occurred: {0}")]
    JavaException(String),

    #[error("invalid JVM configuration: {0}")]
    Config(String),

    #[error("invalid IPC record: {0}")]
    Protocol(String),

    #[error("path traversal rejected: {0}")]
    PathTraversal(PathBuf),

    #[error("JVM is already shut down")]
    Shutdown,
}
