//! Error types returned by the protocol codecs.

use thiserror::Error;

/// Convenience alias used across `mc_protocol`.
pub type Result<T> = std::result::Result<T, ProtocolError>;

/// Every failure mode of decoding untrusted network input.
///
/// All variants are returned as values; no malformed input may panic.
#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("unexpected end of input: needed {needed} bytes, {remaining} remaining")]
    UnexpectedEof { needed: usize, remaining: usize },

    #[error("VarInt is wider than 5 bytes")]
    VarIntTooBig,

    #[error("VarLong is wider than 10 bytes")]
    VarLongTooBig,

    #[error("string length {length} bytes exceeds limit of {max} bytes")]
    StringTooLong { length: usize, max: usize },

    #[error("string contains invalid UTF-8: {0}")]
    InvalidUtf8(#[from] std::str::Utf8Error),

    #[error("negative length {0} is not allowed")]
    NegativeLength(i32),

    #[error("frame length prefix is wider than 3 bytes")]
    FrameLengthTooWide,

    #[error("frame length cannot be zero")]
    ZeroLengthFrame,

    #[error("packet of {size} bytes exceeds maximum of {limit} bytes")]
    PacketTooLarge { size: usize, limit: usize },

    #[error("compressed frame declares {size} bytes which is below the threshold {threshold}")]
    BelowThreshold { size: usize, threshold: usize },

    #[error("compressed frame declared {declared} bytes but inflated to {actual} bytes")]
    CompressedLengthMismatch { declared: usize, actual: usize },

    #[error("zlib decompression failed: {0}")]
    Decompression(String),

    #[error("zlib compression failed: {0}")]
    Compression(String),

    #[error("compressed frame has {0} trailing bytes after the zlib stream")]
    CompressedTrailingBytes(usize),

    #[error("packet has {0} trailing bytes")]
    TrailingBytes(usize),

    #[error("invalid packet: {0}")]
    InvalidPacket(String),

    #[error("unexpected packet id 0x{id:02x} in {state} state")]
    UnexpectedPacket { id: i32, state: &'static str },

    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}
