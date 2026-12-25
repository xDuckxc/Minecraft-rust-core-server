//! Typed packet codecs for Minecraft 1.21.4 (protocol 769).
//!
//! `encode()` returns the complete packet body (packet id + payload) ready to
//! pass to [`crate::frame::encode_frame`]. `decode(payload)` takes the bytes
//! *after* the packet id and rejects trailing garbage.

pub mod configuration;
pub mod handshake;
pub mod login;
pub mod play;
pub mod status;
pub mod text;

use crate::buf::Reader;
use crate::error::{ProtocolError, Result};

/// Split a packet body into `(packet_id, payload)`.
pub fn split_packet(body: &[u8]) -> Result<(i32, &[u8])> {
    let mut reader = Reader::new(body);
    let id = reader.varint()?;
    Ok((id, reader.rest()))
}

/// Read only the packet id from a packet body.
pub fn packet_id(body: &[u8]) -> Result<i32> {
    split_packet(body).map(|(id, _)| id)
}

/// Return [`ProtocolError::TrailingBytes`] if any unread bytes remain.
pub fn ensure_finished(reader: &Reader<'_>) -> Result<()> {
    if reader.remaining() == 0 {
        Ok(())
    } else {
        Err(ProtocolError::TrailingBytes(reader.remaining()))
    }
}
