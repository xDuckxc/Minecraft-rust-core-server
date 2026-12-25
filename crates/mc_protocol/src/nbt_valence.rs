//! Valence NBT wrapper for anonymous network packets.
//!
//! This module wraps Valence's `valence_nbt` crate (v0.8.0, MIT licensed)
//! and provides compatibility functions for HybridMC-RS's protocol layer.
//!
//! **Phase 2 Migration:**
//! Replaces the custom bounded NBT validator with Valence's proven codec.

use crate::buf::Reader;
use crate::error::{ProtocolError, Result};
use valence_nbt::{from_binary, to_binary, Compound, Value};

pub use valence_nbt::{Compound as NbtCompound, Value as NbtValue};

/// NBT tag type constants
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

/// Heightmap encoding constants
pub const HEIGHTMAP_BITS: usize = 9;
pub const HEIGHTMAP_ENTRIES_PER_LONG: usize = 64 / HEIGHTMAP_BITS;
pub const HEIGHTMAP_LONGS: usize = 256_usize.div_ceil(HEIGHTMAP_ENTRIES_PER_LONG);

/// Decode anonymous NBT from a slice, returning the number of bytes consumed.
fn decode_nbt_bytes(data: &[u8]) -> Result<usize> {
    if data.is_empty() {
        return Err(ProtocolError::InvalidPacket("empty NBT data".into()));
    }
    
    let mut slice = data;
    let _ = from_binary::<String>(&mut slice).map_err(|e| {
        ProtocolError::InvalidPacket(format!("invalid NBT: {e}"))
    })?;
    
    Ok(data.len() - slice.len())
}

/// Skip an optional anonymous NBT value, advancing the reader past it.
/// Returns true if NBT was present, false if the first byte was TAG_END.
pub fn skip_optional_anonymous_nbt(reader: &mut Reader<'_>) -> Result<bool> {
    if reader.remaining() == 0 {
        return Err(ProtocolError::InvalidPacket(
            "incomplete optional NBT".into(),
        ));
    }

    // Peek at the first byte without advancing
    let first_slice = reader.peek_rest();
    if first_slice.is_empty() {
        return Err(ProtocolError::InvalidPacket(
            "incomplete optional NBT".into(),
        ));
    }
    
    if first_slice[0] == TAG_END {
        reader.skip_bytes(1)?;  // Advance past the TAG_END
        return Ok(false);
    }

    // Decode from current position and get bytes consumed
    let bytes_consumed = decode_nbt_bytes(first_slice)?;
    
    // Advance the reader by the amount consumed
    reader.skip_bytes(bytes_consumed)?;
    
    Ok(true)
}

/// Skip an anonymous NBT value, advancing the reader past it.
pub fn skip_anonymous_nbt(reader: &mut Reader<'_>) -> Result<()> {
    if reader.remaining() == 0 {
        return Err(ProtocolError::InvalidPacket("empty NBT".into()));
    }

    // Peek at remaining data without advancing
    let remaining = reader.peek_rest();
    
    // Decode and get bytes consumed
    let bytes_consumed = decode_nbt_bytes(remaining)?;
    
    // Advance the reader by the amount consumed
    reader.skip_bytes(bytes_consumed)?;
    
    Ok(())
}

/// Skip an anonymous NBT compound root, advancing the reader past it.
pub fn skip_anonymous_compound(reader: &mut Reader<'_>) -> Result<()> {
    if reader.remaining() == 0 {
        return Err(ProtocolError::InvalidPacket("empty NBT compound".into()));
    }

    // Peek at remaining data without advancing
    let remaining = reader.peek_rest();
    
    // Decode and get bytes consumed
    let bytes_consumed = decode_nbt_bytes(remaining)?;
    
    // Advance the reader by the amount consumed
    reader.skip_bytes(bytes_consumed)?;
    
    Ok(())
}

/// Validate complete anonymous NBT with no trailing bytes.
pub fn validate_anonymous_nbt(bytes: &[u8]) -> Result<()> {
    let mut slice = bytes;
    let _ = from_binary::<String>(&mut slice).map_err(|e| {
        ProtocolError::InvalidPacket(format!("invalid NBT: {e}"))
    })?;
    
    // Check if we consumed everything
    if !slice.is_empty() {
        return Err(ProtocolError::InvalidPacket(
            "trailing bytes in NBT data".into(),
        ));
    }
    
    Ok(())
}

/// Validate complete anonymous NBT compound with no trailing bytes.
pub fn validate_anonymous_compound(bytes: &[u8]) -> Result<()> {
    let mut slice = bytes;
    let _ = from_binary::<String>(&mut slice).map_err(|e| {
        ProtocolError::InvalidPacket(format!("invalid NBT compound: {e}"))
    })?;

    // Check if we consumed everything
    if !slice.is_empty() {
        return Err(ProtocolError::InvalidPacket(
            "trailing bytes in NBT compound".into(),
        ));
    }
    
    Ok(())
}

/// Encode long arrays as anonymous compound NBT.
#[must_use]
pub fn encode_long_array_compound(entries: &[(&str, &[i64])]) -> Vec<u8> {
    let mut compound: Compound<String> = Compound::new();

    for &(name, values) in entries {
        compound.insert(name.to_string(), Value::LongArray(values.to_vec()));
    }

    let mut buffer = Vec::new();
    let _ = to_binary(&compound, &mut buffer, "");
    buffer
}

/// Encode heightmaps as anonymous compound NBT.
#[must_use]
pub fn encode_heightmaps(motion_blocking: &[i64], world_surface: &[i64]) -> Vec<u8> {
    encode_long_array_compound(&[
        ("MOTION_BLOCKING", motion_blocking),
        ("WORLD_SURFACE", world_surface),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compound_with_long_array(name: &str, values: &[i64]) -> Vec<u8> {
        encode_long_array_compound(&[(name, values)])
    }

    #[test]
    fn long_array_compound_validates() {
        let values = [1i64, -2, 0x0102_0304_0506_0708];
        let bytes = compound_with_long_array("HEIGHT", &values);
        validate_anonymous_compound(&bytes).unwrap();
        validate_anonymous_nbt(&bytes).unwrap();
    }

    #[test]
    fn heightmaps_encode_correctly() {
        let motion = vec![128i64; HEIGHTMAP_LONGS];
        let surface = vec![128i64; HEIGHTMAP_LONGS];
        let bytes = encode_heightmaps(&motion, &surface);
        validate_anonymous_compound(&bytes).unwrap();
        assert_eq!(HEIGHTMAP_LONGS, 37);
    }

    #[test]
    fn optional_nbt_distinguishes_absent_and_present() {
        let absent = vec![TAG_END];
        let mut reader = Reader::new(&absent);
        assert!(!skip_optional_anonymous_nbt(&mut reader).unwrap());

        let bytes = compound_with_long_array("X", &[7]);
        let mut reader = Reader::new(&bytes);
        assert!(skip_optional_anonymous_nbt(&mut reader).unwrap());
    }

    #[test]
    fn malformed_nbt_is_rejected() {
        assert!(validate_anonymous_nbt(&[]).is_err());
        assert!(validate_anonymous_nbt(&[TAG_END]).is_err());
        assert!(validate_anonymous_nbt(&[0x7f]).is_err());

        // Trailing bytes rejected
        let mut trailing = compound_with_long_array("X", &[1]);
        trailing.push(0);
        assert!(validate_anonymous_nbt(&trailing).is_err());
    }
}
