//! Handshake state (serverbound only).

use crate::buf::{Reader, Writer};
use crate::error::{ProtocolError, Result};
use crate::packets::ensure_finished;

/// Maximum server-address length accepted from a client (modern vanilla cap).
pub const MAX_SERVER_ADDRESS_CHARS: usize = 1024;

/// The connection's next protocol state requested in the handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum NextState {
    /// Server list ping.
    Status = 1,
    /// Player login.
    Login = 2,
    /// Transfer between servers (not supported by this server yet).
    Transfer = 3,
}

impl NextState {
    /// Parse the VarInt wire value (`1`, `2` or `3`).
    pub fn from_varint(value: i32) -> Result<Self> {
        match value {
            1 => Ok(Self::Status),
            2 => Ok(Self::Login),
            3 => Ok(Self::Transfer),
            other => Err(ProtocolError::InvalidPacket(format!(
                "unknown next state {other}"
            ))),
        }
    }
}

/// `minecraft:intention` — the first packet of every connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handshake {
    pub protocol_version: i32,
    pub server_address: String,
    pub server_port: u16,
    pub next_state: NextState,
}

impl Handshake {
    /// Packet id in the handshake state.
    pub const ID: i32 = 0x00;

    /// Decode from the payload (after the packet id).
    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let protocol_version = r.varint()?;
        let server_address = r.string(MAX_SERVER_ADDRESS_CHARS)?;
        let server_port = r.u16()?;
        let intent = r.varint()?;
        let next_state = NextState::from_varint(intent)?;
        ensure_finished(&r)?;
        Ok(Self {
            protocol_version,
            server_address,
            server_port,
            next_state,
        })
    }

    /// Encode as a complete packet body (id + payload).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(32);
        w.varint(Self::ID);
        w.varint(self.protocol_version);
        w.string(&self.server_address);
        w.u16(self.server_port);
        w.varint(self.next_state as i32);
        w.into_bytes()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::packets::split_packet;

    #[test]
    fn round_trip() {
        let hs = Handshake {
            protocol_version: 769,
            server_address: "localhost".into(),
            server_port: 25565,
            next_state: NextState::Login,
        };
        let body = hs.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, Handshake::ID);
        assert_eq!(Handshake::decode(payload).unwrap(), hs);
    }

    #[test]
    fn status_intent_round_trip() {
        let hs = Handshake {
            protocol_version: 769,
            server_address: "play.example.com".into(),
            server_port: 25565,
            next_state: NextState::Status,
        };
        let body = hs.encode();
        let (_, payload) = split_packet(&body).unwrap();
        assert_eq!(
            Handshake::decode(payload).unwrap().next_state,
            NextState::Status
        );
    }

    #[test]
    fn rejects_trailing_bytes_and_bad_intent() {
        let hs = Handshake {
            protocol_version: 769,
            server_address: "localhost".into(),
            server_port: 25565,
            next_state: NextState::Status,
        };
        let mut body = hs.encode();
        body.push(0x42);
        let (_, payload) = split_packet(&body).unwrap();
        assert!(matches!(
            Handshake::decode(payload),
            Err(ProtocolError::TrailingBytes(1))
        ));

        let mut bad = Writer::new();
        bad.varint(769);
        bad.string("localhost");
        bad.u16(25565);
        bad.varint(9);
        let bytes = bad.into_bytes();
        assert!(matches!(
            Handshake::decode(&bytes),
            Err(ProtocolError::InvalidPacket(_))
        ));
    }

    #[test]
    fn rejects_oversized_address_and_truncated_payload() {
        let body = Handshake {
            protocol_version: 769,
            server_address: "a".repeat(MAX_SERVER_ADDRESS_CHARS + 1),
            server_port: 25565,
            next_state: NextState::Login,
        };
        // Encoding is fine; the server must reject the oversized incoming string.
        let encoded = body.encode();
        let (_, payload) = split_packet(&encoded).unwrap();
        assert!(matches!(
            Handshake::decode(payload),
            Err(ProtocolError::StringTooLong { .. })
        ));
        assert!(Handshake::decode(&[0x80]).is_err());
    }
}
