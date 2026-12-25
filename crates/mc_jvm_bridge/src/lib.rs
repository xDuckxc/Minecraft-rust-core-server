//! Embedded JVM bridge for HybridMC-RS (Milestones 4.1, 4.2, 4.3).
//!
//! All `unsafe` code for dynamic `libjvm` loading, JNI invocations, and shared
//! `DirectByteBuffer` ring buffers is strictly isolated inside this crate
//! (`Rules.md` Section 3.3).

pub mod error;
mod ffi;
pub mod jvm;
pub mod protocol;
pub mod ring;

pub use error::JvmError;
pub use jvm::{find_libjvm, resolve_plugins_dir, JvmBridge, JvmConfig, JvmHeapStats};
pub use protocol::{JvmCommand, JvmEvent};
pub use ring::{RingBuffer, RingRecord, DEFAULT_RING_DATA_BYTES, RING_HEADER_BYTES};
