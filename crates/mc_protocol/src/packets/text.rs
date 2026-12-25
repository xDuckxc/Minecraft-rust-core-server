//! Minimal network-NBT text component codec (1.20.3+ disconnect reasons).
//!
//! The full protocol sends an anonymous `TAG_Compound` with extra optional
//! fields (color, extra, ...). For server-generated plain-text disconnects a
//! single `text` string is enough; the decoder here intentionally accepts only
//! that subset and rejects anything else.

use crate::buf::{Reader, Writer};
use crate::error::{ProtocolError, Result};
use crate::packets::ensure_finished;

const TAG_END: u8 = 0x00;
const TAG_COMPOUND: u8 = 0x0a;
const TAG_STRING: u8 = 0x08;

fn truncate_utf8(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default()
}

/// Encode `{"text": "<text>"}` as anonymous network NBT.
#[must_use]
pub fn network_nbt_text(text: &str) -> Vec<u8> {
    let text = truncate_utf8(text, usize::from(u16::MAX));
    let len = u16::try_from(text.len()).unwrap_or(u16::MAX);
    let mut w = Writer::with_capacity(text.len() + 16);
    w.u8(TAG_COMPOUND); // root, anonymous: no name follows
    w.u8(TAG_STRING);
    w.u16(4);
    w.bytes(b"text");
    w.u16(len);
    w.bytes(text.as_bytes());
    w.u8(TAG_END);
    w.into_bytes()
}

/// Decode a network-NBT text component produced by [`network_nbt_text`].
pub fn decode_network_nbt_text(bytes: &[u8]) -> Result<String> {
    let mut r = Reader::new(bytes);
    if r.u8()? != TAG_COMPOUND {
        return Err(ProtocolError::InvalidPacket(
            "expected anonymous NBT compound".into(),
        ));
    }
    let mut text: Option<String> = None;
    loop {
        match r.u8()? {
            TAG_END => break,
            TAG_STRING => {
                let name_len = usize::from(r.u16()?);
                let name_bytes = r.read_bytes(name_len)?;
                let name = std::str::from_utf8(name_bytes).map_err(ProtocolError::InvalidUtf8)?;
                let value_len = usize::from(r.u16()?);
                let value_bytes = r.read_bytes(value_len)?;
                let value = std::str::from_utf8(value_bytes).map_err(ProtocolError::InvalidUtf8)?;
                if name == "text" {
                    text = Some(value.to_owned());
                }
            }
            other => {
                return Err(ProtocolError::InvalidPacket(format!(
                    "unsupported NBT tag 0x{other:02x} in text component"
                )));
            }
        }
    }
    ensure_finished(&r)?;
    text.ok_or_else(|| ProtocolError::InvalidPacket("NBT text component is missing 'text'".into()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_plain_text() {
        let bytes = network_nbt_text("Timed out");
        assert_eq!(decode_network_nbt_text(&bytes).unwrap(), "Timed out");
    }

    #[test]
    fn round_trip_empty_and_unicode() {
        assert_eq!(decode_network_nbt_text(&network_nbt_text("")).unwrap(), "");
        let thai = "หมดเวลารอ";
        assert_eq!(
            decode_network_nbt_text(&network_nbt_text(thai)).unwrap(),
            thai
        );
    }

    #[test]
    fn overlong_text_is_truncated_on_char_boundary() {
        let long = "ก".repeat(40_000); // 120_000 bytes > 65535
        let bytes = network_nbt_text(&long);
        let decoded = decode_network_nbt_text(&bytes).unwrap();
        assert!(decoded.len() <= usize::from(u16::MAX));
        assert!(long.starts_with(&decoded));
    }

    #[test]
    fn invalid_nbt_is_rejected() {
        assert!(decode_network_nbt_text(&[]).is_err());
        assert!(decode_network_nbt_text(&[TAG_COMPOUND, 0x01, 0x00]).is_err());
        // Missing text field.
        let mut w = Writer::new();
        w.u8(TAG_COMPOUND);
        w.u8(TAG_STRING);
        w.u16(1);
        w.bytes(b"x");
        w.u16(1);
        w.bytes(b"y");
        w.u8(TAG_END);
        assert!(decode_network_nbt_text(w.as_slice()).is_err());
        // Trailing bytes.
        let mut extra = network_nbt_text("ok");
        extra.push(0);
        assert!(matches!(
            decode_network_nbt_text(&extra),
            Err(ProtocolError::TrailingBytes(1))
        ));
    }
}
