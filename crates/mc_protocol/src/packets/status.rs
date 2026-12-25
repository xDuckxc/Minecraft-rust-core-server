//! Server list ping (status state) packets.

use crate::buf::{Reader, Writer};
use crate::error::{ProtocolError, Result};
use crate::packets::ensure_finished;

/// Maximum length of the JSON status string (vanilla cap).
pub const MAX_STATUS_JSON_CHARS: usize = 32767;

/// Serverbound `status_request` (id `0x00`, empty).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StatusRequest;

impl StatusRequest {
    pub const ID: i32 = 0x00;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let r = Reader::new(payload);
        ensure_finished(&r)?;
        Ok(Self)
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(1);
        w.varint(Self::ID);
        w.into_bytes()
    }
}

/// Clientbound `status_response` (id `0x00`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusResponse {
    pub json: String,
}

impl StatusResponse {
    pub const ID: i32 = 0x00;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let json = r.string(MAX_STATUS_JSON_CHARS)?;
        ensure_finished(&r)?;
        Ok(Self { json })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(self.json.len() + 8);
        w.varint(Self::ID);
        w.string(&self.json);
        w.into_bytes()
    }
}

/// Serverbound `ping_request` (id `0x01`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PingRequest {
    pub time: i64,
}

impl PingRequest {
    pub const ID: i32 = 0x01;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let time = r.i64()?;
        ensure_finished(&r)?;
        Ok(Self { time })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(9);
        w.varint(Self::ID);
        w.i64(self.time);
        w.into_bytes()
    }
}

/// Clientbound `ping_response` (id `0x01`): echoes the client's opaque payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PongResponse {
    pub time: i64,
}

impl PongResponse {
    pub const ID: i32 = 0x01;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let time = r.i64()?;
        ensure_finished(&r)?;
        Ok(Self { time })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(9);
        w.varint(Self::ID);
        w.i64(self.time);
        w.into_bytes()
    }
}

/// Helper: convert bytes into a JSON string for [`StatusResponse`].
pub fn parse_status_json(response: &StatusResponse) -> Result<serde_json::Value> {
    serde_json::from_str(&response.json)
        .map_err(|e| ProtocolError::InvalidPacket(format!("invalid status JSON: {e}")))
}
