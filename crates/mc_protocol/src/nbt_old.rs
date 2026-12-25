//! Bounded anonymous network-NBT helpers and heightmap encoding (1.21.4).
//!
//! Network NBT omits the root tag's name. The helpers here validate and skip
//! arbitrary untrusted NBT with strict depth, length and remaining-byte bounds
//! before walking nested payloads, instead of allocating based on declared
//! lengths. Server-generated heightmaps are encoded as an anonymous compound
//! containing `TAG_Long_Array` entries.

use crate::buf::{Reader, Writer};
use crate::error::{ProtocolError, Result};
use crate::packets::ensure_finished;

pub const TAG_END: u8 = 0x00;
pub const TAG_BYTE: u8 = 0x01;
pub const TAG_SHORT: u8 = 0x02;
pub const TAG_INT: u8 = 0x03;
pub const TAG_LONG: u8 = 0x04;
pub const TAG_FLOAT: u8 = 0x05;
pub const TAG_DOUBLE: u8 = 0x06;
pub const TAG_BYTE_ARRAY: u8 = 0x07;
pub const TAG_STRING: u8 = 0x08;
pub const TAG_LIST: u8 = 0x09;
pub const TAG_COMPOUND: u8 = 0x0a;
pub const TAG_INT_ARRAY: u8 = 0x0b;
pub const TAG_LONG_ARRAY: u8 = 0x0c;

/// Maximum compound/list nesting accepted from the network.
pub const MAX_NBT_DEPTH: usize = 512;

/// Long-array lengths used by the vanilla overworld heightmaps.
/// 384 world height ⇒ `ceil(log2(385)) = 9` bits per height value.
pub const HEIGHTMAP_BITS: usize = 9;
/// Entries per long with per-long padding (`floor(64 / 9) = 7`).
pub const HEIGHTMAP_ENTRIES_PER_LONG: usize = 64 / HEIGHTMAP_BITS;
/// `ceil(256 / 7) = 37` longs for the 256 block columns of a chunk.
pub const HEIGHTMAP_LONGS: usize = 256_usize.div_ceil(HEIGHTMAP_ENTRIES_PER_LONG);

fn valid_tag(tag: u8) -> bool {
    matches!(
        tag,
        TAG_BYTE
            | TAG_SHORT
            | TAG_INT
            | TAG_LONG
            | TAG_FLOAT
            | TAG_DOUBLE
            | TAG_BYTE_ARRAY
            | TAG_STRING
            | TAG_LIST
            | TAG_COMPOUND
            | TAG_INT_ARRAY
            | TAG_LONG_ARRAY
    )
}

/// Minimum payload bytes consumed by one value of `tag` (excluding its name).
const fn min_payload_size(tag: u8) -> usize {
    match tag {
        TAG_BYTE => 1,
        TAG_SHORT => 2,
        TAG_INT | TAG_FLOAT => 4,
        TAG_LONG | TAG_DOUBLE => 8,
        TAG_BYTE_ARRAY | TAG_INT_ARRAY | TAG_LONG_ARRAY | TAG_LIST => 4,
        TAG_STRING => 2,
        TAG_COMPOUND => 1,
        _ => 0,
    }
}

fn read_non_negative_len(reader: &mut Reader<'_>, what: &str) -> Result<usize> {
    let len = reader.i32()?;
    if len < 0 {
        return Err(ProtocolError::NegativeLength(len));
    }
    usize::try_from(len).map_err(|_| ProtocolError::InvalidPacket(format!("invalid {what} length")))
}

fn skip_payload(reader: &mut Reader<'_>, tag: u8, depth: usize) -> Result<()> {
    if depth > MAX_NBT_DEPTH {
        return Err(ProtocolError::InvalidPacket(
            "NBT nesting exceeds depth limit".into(),
        ));
    }
    match tag {
        TAG_BYTE => {
            reader.read_bytes(1)?;
        }
        TAG_SHORT => {
            reader.read_bytes(2)?;
        }
        TAG_INT | TAG_FLOAT => {
            reader.read_bytes(4)?;
        }
        TAG_LONG | TAG_DOUBLE => {
            reader.read_bytes(8)?;
        }
        TAG_BYTE_ARRAY => {
            let len = read_non_negative_len(reader, "byte array")?;
            reader.read_bytes(len)?;
        }
        TAG_STRING => {
            let len = usize::from(reader.u16()?);
            reader.read_bytes(len)?;
        }
        TAG_LIST => {
            let element_tag = reader.u8()?;
            let len = read_non_negative_len(reader, "list")?;
            if element_tag == TAG_END {
                if len != 0 {
                    return Err(ProtocolError::InvalidPacket(
                        "non-empty NBT list cannot use TAG_End elements".into(),
                    ));
                }
                return Ok(());
            }
            if !valid_tag(element_tag) {
                return Err(ProtocolError::InvalidPacket(format!(
                    "unknown NBT list element tag 0x{element_tag:02x}"
                )));
            }
            let min_size = min_payload_size(element_tag).max(1);
            let needed = len
                .checked_mul(min_size)
                .ok_or_else(|| ProtocolError::InvalidPacket("NBT list length overflows".into()))?;
            if needed > reader.remaining() {
                return Err(ProtocolError::InvalidPacket(format!(
                    "NBT list of {len} elements cannot fit in remaining payload"
                )));
            }
            for _ in 0..len {
                skip_payload(reader, element_tag, depth.saturating_add(1))?;
            }
        }
        TAG_COMPOUND => loop {
            let entry_tag = reader.u8()?;
            if entry_tag == TAG_END {
                break;
            }
            if !valid_tag(entry_tag) {
                return Err(ProtocolError::InvalidPacket(format!(
                    "unknown NBT tag 0x{entry_tag:02x}"
                )));
            }
            let name_len = usize::from(reader.u16()?);
            reader.read_bytes(name_len)?;
            skip_payload(reader, entry_tag, depth.saturating_add(1))?;
        },
        TAG_INT_ARRAY => {
            let len = read_non_negative_len(reader, "int array")?;
            let bytes = len.checked_mul(4).ok_or_else(|| {
                ProtocolError::InvalidPacket("NBT int array length overflows".into())
            })?;
            reader.read_bytes(bytes)?;
        }
        TAG_LONG_ARRAY => {
            let len = read_non_negative_len(reader, "long array")?;
            let bytes = len.checked_mul(8).ok_or_else(|| {
                ProtocolError::InvalidPacket("NBT long array length overflows".into())
            })?;
            reader.read_bytes(bytes)?;
        }
        other => {
            return Err(ProtocolError::InvalidPacket(format!(
                "unknown NBT tag 0x{other:02x}"
            )));
        }
    }
    Ok(())
}

/// Skip an anonymous network-NBT root value (tag id followed by payload).
pub fn skip_anonymous_nbt(reader: &mut Reader<'_>) -> Result<()> {
    let root_tag = reader.u8()?;
    if root_tag == TAG_END {
        return Err(ProtocolError::InvalidPacket(
            "anonymous NBT root cannot be TAG_End".into(),
        ));
    }
    if !valid_tag(root_tag) {
        return Err(ProtocolError::InvalidPacket(format!(
            "unknown NBT root tag 0x{root_tag:02x}"
        )));
    }
    skip_payload(reader, root_tag, 1)
}

/// Skip an anonymous network-NBT compound root, rejecting non-compound roots.
pub fn skip_anonymous_compound(reader: &mut Reader<'_>) -> Result<()> {
    let root_tag = reader.u8()?;
    if root_tag != TAG_COMPOUND {
        return Err(ProtocolError::InvalidPacket(format!(
            "expected anonymous NBT compound, found tag 0x{root_tag:02x}"
        )));
    }
    skip_payload(reader, TAG_COMPOUND, 1)
}

/// Skip an `anonOptionalNbt`: a single `TAG_End` byte means absent, otherwise
/// the byte is the root tag of an anonymous NBT value. Returns whether data was
/// present.
pub fn skip_optional_anonymous_nbt(reader: &mut Reader<'_>) -> Result<bool> {
    let root_tag = reader.u8()?;
    if root_tag == TAG_END {
        return Ok(false);
    }
    if !valid_tag(root_tag) {
        return Err(ProtocolError::InvalidPacket(format!(
            "unknown optional NBT root tag 0x{root_tag:02x}"
        )));
    }
    skip_payload(reader, root_tag, 1)?;
    Ok(true)
}

/// Validate a complete anonymous-NBT byte slice with no trailing bytes.
pub fn validate_anonymous_nbt(bytes: &[u8]) -> Result<()> {
    let mut reader = Reader::new(bytes);
    skip_anonymous_nbt(&mut reader)?;
    ensure_finished(&reader)
}

/// Validate a complete anonymous-NBT compound byte slice with no trailing bytes.
pub fn validate_anonymous_compound(bytes: &[u8]) -> Result<()> {
    let mut reader = Reader::new(bytes);
    skip_anonymous_compound(&mut reader)?;
    ensure_finished(&reader)
}

fn write_named_long_array(w: &mut Writer, name: &str, values: &[i64]) {
    let Ok(name_bytes) = u16::try_from(name.len()).map(|len| (len, name.as_bytes())) else {
        return;
    };
    let (name_len, bytes) = name_bytes;
    w.u8(TAG_LONG_ARRAY);
    w.u16(name_len);
    w.bytes(bytes);
    let len = i32::try_from(values.len()).unwrap_or(i32::MAX);
    w.i32(len);
    for &value in values {
        w.i64(value);
    }
}

/// Encode named long arrays as an anonymous root compound.
#[must_use]
pub fn encode_long_array_compound(entries: &[(&str, &[i64])]) -> Vec<u8> {
    let mut w =
        Writer::with_capacity(32 + entries.iter().map(|(_, v)| 12 + v.len() * 8).sum::<usize>());
    w.u8(TAG_COMPOUND);
    for &(name, values) in entries {
        write_named_long_array(&mut w, name, values);
    }
    w.u8(TAG_END);
    w.into_bytes()
}

/// Encode the overworld `MOTION_BLOCKING` and `WORLD_SURFACE` heightmaps as
/// anonymous network NBT.
#[must_use]
pub fn encode_heightmaps(motion_blocking: &[i64], world_surface: &[i64]) -> Vec<u8> {
    encode_long_array_compound(&[
        ("MOTION_BLOCKING", motion_blocking),
        ("WORLD_SURFACE", world_surface),
    ])
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn compound_with_long_array(name: &str, values: &[i64]) -> Vec<u8> {
        encode_long_array_compound(&[(name, values)])
    }

    #[test]
    fn long_array_compound_round_trips_and_validates() {
        let values = [1i64, -2, 0x0102_0304_0506_0708];
        let bytes = compound_with_long_array("HEIGHT", &values);
        assert_eq!(bytes[0], TAG_COMPOUND);
        validate_anonymous_compound(&bytes).unwrap();
        validate_anonymous_nbt(&bytes).unwrap();

        let mut r = Reader::new(&bytes);
        assert_eq!(r.u8().unwrap(), TAG_COMPOUND);
        assert_eq!(r.u8().unwrap(), TAG_LONG_ARRAY);
        let name_len = usize::from(r.u16().unwrap());
        assert_eq!(r.read_bytes(name_len).unwrap(), b"HEIGHT");
        let len = r.i32().unwrap();
        assert_eq!(len, 3);
        let mut decoded = Vec::new();
        for _ in 0..len {
            decoded.push(r.i64().unwrap());
        }
        assert_eq!(decoded, values);
        assert_eq!(r.u8().unwrap(), TAG_END);
        assert!(r.is_empty());
    }

    #[test]
    fn heightmaps_encode_two_known_long_arrays() {
        let motion = vec![128i64; HEIGHTMAP_LONGS];
        let surface = vec![128i64; HEIGHTMAP_LONGS];
        let bytes = encode_heightmaps(&motion, &surface);
        validate_anonymous_compound(&bytes).unwrap();
        assert_eq!(HEIGHTMAP_LONGS, 37);
        let mut r = Reader::new(&bytes);
        assert_eq!(r.u8().unwrap(), TAG_COMPOUND);
        for name in ["MOTION_BLOCKING", "WORLD_SURFACE"] {
            assert_eq!(r.u8().unwrap(), TAG_LONG_ARRAY);
            let len = usize::from(r.u16().unwrap());
            assert_eq!(r.read_bytes(len).unwrap(), name.as_bytes());
            assert_eq!(r.i32().unwrap(), 37);
            for expected in &motion {
                assert_eq!(r.i64().unwrap(), *expected);
            }
        }
        assert_eq!(r.u8().unwrap(), TAG_END);
        assert!(r.is_empty());
    }

    #[test]
    fn optional_nbt_distinguishes_absent_and_present() {
        let mut absent = Reader::new(&[TAG_END]);
        assert!(!skip_optional_anonymous_nbt(&mut absent).unwrap());
        assert!(absent.is_empty());

        let bytes = compound_with_long_array("X", &[7]);
        let mut present = Reader::new(&bytes);
        assert!(skip_optional_anonymous_nbt(&mut present).unwrap());
        assert!(present.is_empty());
    }

    #[test]
    fn malformed_nbt_is_rejected_without_panics() {
        assert!(validate_anonymous_nbt(&[]).is_err());
        assert!(validate_anonymous_nbt(&[TAG_END]).is_err());
        assert!(validate_anonymous_nbt(&[0x7f]).is_err());
        // Truncated long array payload.
        assert!(validate_anonymous_nbt(&[
            TAG_COMPOUND,
            TAG_LONG_ARRAY,
            0,
            1,
            b'x',
            0,
            0,
            0,
            1,
            0,
            0,
        ])
        .is_err());
        // Negative array length.
        let mut w = Writer::new();
        w.u8(TAG_COMPOUND);
        w.u8(TAG_BYTE_ARRAY);
        w.u16(1);
        w.bytes(b"a");
        w.i32(-1);
        assert!(validate_anonymous_nbt(w.as_slice()).is_err());
        // Trailing bytes are rejected.
        let mut trailing = compound_with_long_array("X", &[1]);
        trailing.push(0);
        assert!(validate_anonymous_nbt(&trailing).is_err());
        // Excessive nesting is rejected before recursion can run away.
        let mut deep = vec![TAG_COMPOUND];
        for _ in 0..(MAX_NBT_DEPTH + 8) {
            deep.extend_from_slice(&[TAG_COMPOUND, 0, 1, b'a']);
        }
        deep.push(TAG_END);
        assert!(validate_anonymous_nbt(&deep).is_err());
    }

    #[test]
    fn list_with_non_end_elements_validates_and_huge_counts_fail_fast() {
        let mut w = Writer::new();
        w.u8(TAG_COMPOUND);
        w.u8(TAG_LIST);
        w.u16(1);
        w.bytes(b"l");
        w.u8(TAG_INT);
        w.i32(2);
        w.i32(10);
        w.i32(20);
        w.u8(TAG_END);
        validate_anonymous_compound(w.as_slice()).unwrap();

        let mut huge = Writer::new();
        huge.u8(TAG_COMPOUND);
        huge.u8(TAG_LIST);
        huge.u16(1);
        huge.bytes(b"l");
        huge.u8(TAG_INT);
        huge.i32(i32::MAX);
        assert!(validate_anonymous_compound(huge.as_slice()).is_err());

        let mut bad_empty_list = Writer::new();
        bad_empty_list.u8(TAG_COMPOUND);
        bad_empty_list.u8(TAG_LIST);
        bad_empty_list.u16(1);
        bad_empty_list.bytes(b"l");
        bad_empty_list.u8(TAG_END);
        bad_empty_list.i32(1);
        bad_empty_list.u8(TAG_END);
        assert!(validate_anonymous_compound(bad_empty_list.as_slice()).is_err());
    }
}
