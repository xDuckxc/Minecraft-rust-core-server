//! Login state packets (offline-mode flow, protocol 769).

use uuid::Uuid;

use crate::buf::{Reader, Writer};
use crate::error::{ProtocolError, Result};
use crate::packets::ensure_finished;

/// Maximum username length in chars.
pub const MAX_USERNAME_CHARS: usize = 16;
/// Maximum number of profile properties in `Login Success`.
pub const MAX_PROPERTIES: usize = 16;
/// Maximum characters in the Encryption Request server id.
pub const MAX_ENCRYPTION_SERVER_ID_CHARS: usize = 20;
/// Maximum encoded size of the RSA public key in Encryption Request.
pub const MAX_ENCRYPTION_PUBLIC_KEY_BYTES: usize = 1024;
/// Maximum encoded size of a verify token or encrypted shared secret.
pub const MAX_ENCRYPTION_TOKEN_BYTES: usize = 512;

/// `game_profile.Property` (textures etc. — empty in offline mode).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}

impl Property {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let name = r.string(64)?;
        let value = r.string(32_767)?;
        let signature = if r.bool()? {
            Some(r.string(1024)?)
        } else {
            None
        };
        Ok(Self {
            name,
            value,
            signature,
        })
    }

    fn encode(&self, w: &mut Writer) {
        w.string(&self.name);
        w.string(&self.value);
        match &self.signature {
            Some(sig) => {
                w.bool(true);
                w.string(sig);
            }
            None => w.bool(false),
        }
    }
}

/// Serverbound `hello` / Login Start (id `0x00`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginStart {
    pub username: String,
    pub uuid: Uuid,
}

impl LoginStart {
    pub const ID: i32 = 0x00;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let username = r.string(MAX_USERNAME_CHARS)?;
        let uuid_bytes = r.uuid()?;
        ensure_finished(&r)?;
        Ok(Self {
            username,
            uuid: Uuid::from_bytes(uuid_bytes),
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(32);
        w.varint(Self::ID);
        w.string(&self.username);
        w.uuid(self.uuid.as_bytes());
        w.into_bytes()
    }
}

/// Clientbound `login_finished` / Login Success (id `0x02`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginSuccess {
    pub uuid: Uuid,
    pub username: String,
    pub properties: Vec<Property>,
}

impl LoginSuccess {
    pub const ID: i32 = 0x02;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let uuid_bytes = r.uuid()?;
        let username = r.string(MAX_USERNAME_CHARS)?;
        let raw_count = r.varint()?;
        if raw_count < 0 {
            return Err(ProtocolError::NegativeLength(raw_count));
        }
        let count = usize::try_from(raw_count)
            .map_err(|_| ProtocolError::InvalidPacket("property count overflow".into()))?;
        if count > MAX_PROPERTIES {
            return Err(ProtocolError::InvalidPacket(format!(
                "too many profile properties: {count}"
            )));
        }
        let mut properties = Vec::with_capacity(count.min(4));
        for _ in 0..count {
            properties.push(Property::decode(&mut r)?);
        }
        ensure_finished(&r)?;
        Ok(Self {
            uuid: Uuid::from_bytes(uuid_bytes),
            username,
            properties,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(64);
        w.varint(Self::ID);
        w.uuid(self.uuid.as_bytes());
        w.string(&self.username);
        let count = i32::try_from(self.properties.len()).unwrap_or(i32::MAX);
        w.varint(count);
        for property in &self.properties {
            property.encode(&mut w);
        }
        w.into_bytes()
    }
}

/// Clientbound `hello` / Encryption Request (id `0x01`).
///
/// The public key is X.509 `SubjectPublicKeyInfo` DER; the client encrypts a
/// random 16-byte shared secret and echoes the verify token with PKCS#1 v1.5.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptionRequest {
    pub server_id: String,
    pub public_key: Vec<u8>,
    pub verify_token: Vec<u8>,
    pub should_authenticate: bool,
}

impl EncryptionRequest {
    pub const ID: i32 = 0x01;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let server_id = r.string(MAX_ENCRYPTION_SERVER_ID_CHARS)?;
        let public_key = r.byte_array(MAX_ENCRYPTION_PUBLIC_KEY_BYTES)?;
        let verify_token = r.byte_array(MAX_ENCRYPTION_TOKEN_BYTES)?;
        let should_authenticate = r.bool()?;
        ensure_finished(&r)?;
        Ok(Self {
            server_id,
            public_key,
            verify_token,
            should_authenticate,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(
            8 + self.server_id.len() + self.public_key.len() + self.verify_token.len(),
        );
        w.varint(Self::ID);
        w.string(&self.server_id);
        w.byte_array(&self.public_key);
        w.byte_array(&self.verify_token);
        w.bool(self.should_authenticate);
        w.into_bytes()
    }
}

/// Serverbound `key` / Encryption Response (id `0x01`).
///
/// Both arrays are RSA PKCS#1 v1.5 ciphertexts encrypted with the server's
/// public key; the decrypted shared secret is 16 bytes for AES/CFB8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptionResponse {
    pub shared_secret: Vec<u8>,
    pub verify_token: Vec<u8>,
}

impl EncryptionResponse {
    pub const ID: i32 = 0x01;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let shared_secret = r.byte_array(MAX_ENCRYPTION_TOKEN_BYTES)?;
        let verify_token = r.byte_array(MAX_ENCRYPTION_TOKEN_BYTES)?;
        ensure_finished(&r)?;
        Ok(Self {
            shared_secret,
            verify_token,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(8 + self.shared_secret.len() + self.verify_token.len());
        w.varint(Self::ID);
        w.byte_array(&self.shared_secret);
        w.byte_array(&self.verify_token);
        w.into_bytes()
    }
}

/// Clientbound `compress` / Set Compression (id `0x03`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetCompression {
    pub threshold: i32,
}

impl SetCompression {
    pub const ID: i32 = 0x03;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let threshold = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self { threshold })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(6);
        w.varint(Self::ID);
        w.varint(self.threshold);
        w.into_bytes()
    }
}

/// Serverbound `login_acknowledged` (id `0x03`, empty).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoginAcknowledged;

impl LoginAcknowledged {
    pub const ID: i32 = 0x03;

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

/// Clientbound `login_disconnect` (id `0x00`): JSON text component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginDisconnect {
    pub reason_json: String,
}

impl LoginDisconnect {
    pub const ID: i32 = 0x00;
    /// Vanilla string limit for the disconnect reason.
    pub const MAX_REASON_CHARS: usize = 262_144;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let reason_json = r.string(Self::MAX_REASON_CHARS)?;
        ensure_finished(&r)?;
        Ok(Self { reason_json })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(self.reason_json.len() + 8);
        w.varint(Self::ID);
        w.string(&self.reason_json);
        w.into_bytes()
    }

    /// Build a disconnect for a plain-text message (`{"text": "..."}`).
    #[must_use]
    pub fn text(message: &str) -> Self {
        let escaped = serde_json::to_string(message).unwrap_or_else(|_| "\"\"".to_owned());
        Self {
            reason_json: format!("{{\"text\":{escaped}}}"),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::packets::split_packet;

    #[test]
    fn login_start_round_trip() {
        let uuid = Uuid::from_bytes([9u8; 16]);
        let start = LoginStart {
            username: "Steve".into(),
            uuid,
        };
        let body = start.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, LoginStart::ID);
        assert_eq!(LoginStart::decode(payload).unwrap(), start);
    }

    #[test]
    fn login_success_round_trip_with_property() {
        let success = LoginSuccess {
            uuid: Uuid::from_bytes([1u8; 16]),
            username: "Alex".into(),
            properties: vec![Property {
                name: "textures".into(),
                value: "abc".into(),
                signature: Some("sig".into()),
            }],
        };
        let body = success.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, LoginSuccess::ID);
        assert_eq!(LoginSuccess::decode(payload).unwrap(), success);
    }

    #[test]
    fn set_compression_and_ack_round_trip() {
        let sc = SetCompression { threshold: 256 };
        let (id, payload) = {
            let body = sc.encode();
            let (id, payload) = split_packet(&body).unwrap();
            (id, payload.to_vec())
        };
        assert_eq!(id, SetCompression::ID);
        assert_eq!(SetCompression::decode(&payload).unwrap(), sc);

        let ack = LoginAcknowledged;
        let (id, payload) = {
            let body = ack.encode();
            let (id, payload) = split_packet(&body).unwrap();
            (id, payload.to_vec())
        };
        assert_eq!(id, LoginAcknowledged::ID);
        assert!(LoginAcknowledged::decode(&payload).is_ok());
        assert!(LoginAcknowledged::decode(&[0]).is_err());
    }

    #[test]
    fn encryption_packets_round_trip() {
        let request = EncryptionRequest {
            server_id: String::new(),
            public_key: vec![0x30, 0x82, 0x01, 0x0a],
            verify_token: vec![1, 2, 3, 4],
            should_authenticate: true,
        };
        let body = request.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, EncryptionRequest::ID);
        assert_eq!(EncryptionRequest::decode(payload).unwrap(), request);

        let response = EncryptionResponse {
            shared_secret: vec![0xaa; 128],
            verify_token: vec![0xbb; 128],
        };
        let body = response.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, EncryptionResponse::ID);
        assert_eq!(EncryptionResponse::decode(payload).unwrap(), response);

        // Oversized arrays are rejected before allocation; trailing bytes fail.
        let mut w = Writer::new();
        w.varint(EncryptionResponse::ID);
        w.varint(i32::try_from(crate::packets::login::MAX_ENCRYPTION_TOKEN_BYTES + 1).unwrap());
        w.varint(0);
        let oversized = w.into_bytes();
        let (_, payload) = split_packet(&oversized).unwrap();
        assert!(EncryptionResponse::decode(payload).is_err());
        let mut trailing = response.encode();
        trailing.push(0);
        let (_, payload) = split_packet(&trailing).unwrap();
        assert!(EncryptionResponse::decode(payload).is_err());
    }

    #[test]
    fn disconnect_text_escapes_json() {
        let d = LoginDisconnect::text("bad \"name\"\n");
        let parsed: serde_json::Value = serde_json::from_str(&d.reason_json).unwrap();
        assert_eq!(parsed["text"], "bad \"name\"\n");
        let body = d.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, LoginDisconnect::ID);
        assert_eq!(LoginDisconnect::decode(payload).unwrap(), d);
    }

    #[test]
    fn login_start_rejects_bad_username_and_truncation() {
        let body = LoginStart {
            username: "a".repeat(17),
            uuid: Uuid::nil(),
        }
        .encode();
        let (_, payload) = split_packet(&body).unwrap();
        assert!(matches!(
            LoginStart::decode(payload),
            Err(ProtocolError::StringTooLong { .. })
        ));
        assert!(LoginStart::decode(&[3, b'a', b'b']).is_err());
    }
}
