//! Bounded NBT value tree for Anvil/NBT files (`level.dat`, chunk records).
//!
//! Unlike the wire-oriented helpers in `mc_protocol::nbt`, region files store
//! *named* root compounds. Parsing is strictly bounded by the input length and
//! a small depth cap so hostile world files cannot exhaust memory or stack.

use mc_protocol::buf::Reader;
use mc_protocol::nbt::{
    TAG_BYTE, TAG_BYTE_ARRAY, TAG_COMPOUND, TAG_DOUBLE, TAG_END, TAG_FLOAT, TAG_INT, TAG_INT_ARRAY,
    TAG_LIST, TAG_LONG, TAG_LONG_ARRAY, TAG_SHORT, TAG_STRING,
};

/// Maximum nesting depth accepted from disk NBT.
pub const MAX_NBT_VALUE_DEPTH: usize = 64;

/// Error while parsing an NBT value tree.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NbtValueError {
    #[error("invalid NBT: {0}")]
    Invalid(String),
}

/// Owned NBT tag value.
#[derive(Debug, Clone, PartialEq)]
pub enum NbtValue {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List {
        element_tag: u8,
        items: Vec<NbtValue>,
    },
    Compound(Vec<(String, NbtValue)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl NbtValue {
    /// Look up a field inside a compound.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&NbtValue> {
        let Self::Compound(entries) = self else {
            return None;
        };
        entries
            .iter()
            .find_map(|(key, value)| (key == name).then_some(value))
    }

    /// `true` when this is a compound.
    #[must_use]
    pub const fn is_compound(&self) -> bool {
        matches!(self, Self::Compound(_))
    }

    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Byte(v) => Some(i64::from(*v)),
            Self::Short(v) => Some(i64::from(*v)),
            Self::Int(v) => Some(i64::from(*v)),
            Self::Long(v) => Some(*v),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_i32(&self) -> Option<i32> {
        i32::try_from(self.as_i64()?).ok()
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_list(&self) -> Option<&[NbtValue]> {
        match self {
            Self::List { items, .. } => Some(items.as_slice()),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_long_array(&self) -> Option<&[i64]> {
        match self {
            Self::LongArray(values) => Some(values.as_slice()),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_compound(&self) -> Option<&[(String, NbtValue)]> {
        match self {
            Self::Compound(entries) => Some(entries.as_slice()),
            _ => None,
        }
    }
}

fn read_string(reader: &mut Reader<'_>) -> Result<String, NbtValueError> {
    let len = usize::from(reader.u16().map_err(invalid)?);
    let bytes = reader.read_bytes(len).map_err(invalid)?;
    decode_modified_utf8(bytes).map_err(|err| NbtValueError::Invalid(err.to_string()))
}

/// Decode Java's Modified UTF-8 (used by NBT strings and `DataInput`).
///
/// Differences from standard UTF-8: NUL is encoded as `C0 80`, and
/// supplementary characters are encoded as two 3-byte CESU-8 surrogate code
/// units. Overlong encodings (other than `C0 80`), raw NUL bytes, 4-byte
/// UTF-8 sequences and unpaired surrogates are rejected.
pub(crate) fn decode_modified_utf8(bytes: &[u8]) -> Result<String, NbtValueError> {
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len());
    let mut iter = bytes.iter().copied();
    while let Some(b0) = iter.next() {
        if b0 == 0 {
            return Err(NbtValueError::Invalid(
                "modified UTF-8 string contains a raw NUL byte".into(),
            ));
        }
        if b0 < 0x80 {
            units.push(u16::from(b0));
            continue;
        }
        if b0 & 0xE0 == 0xC0 {
            let Some(b1) = iter.next() else {
                return Err(NbtValueError::Invalid(
                    "truncated 2-byte modified UTF-8 sequence".into(),
                ));
            };
            if b1 & 0xC0 != 0x80 {
                return Err(NbtValueError::Invalid(
                    "invalid modified UTF-8 continuation byte".into(),
                ));
            }
            let unit = (u16::from(b0 & 0x1F) << 6) | u16::from(b1 & 0x3F);
            if unit != 0 && unit < 0x80 {
                return Err(NbtValueError::Invalid(
                    "overlong modified UTF-8 sequence".into(),
                ));
            }
            units.push(unit);
            continue;
        }
        if b0 & 0xF0 == 0xE0 {
            let (Some(b1), Some(b2)) = (iter.next(), iter.next()) else {
                return Err(NbtValueError::Invalid(
                    "truncated 3-byte modified UTF-8 sequence".into(),
                ));
            };
            if b1 & 0xC0 != 0x80 || b2 & 0xC0 != 0x80 {
                return Err(NbtValueError::Invalid(
                    "invalid modified UTF-8 continuation byte".into(),
                ));
            }
            let unit =
                (u16::from(b0 & 0x0F) << 12) | (u16::from(b1 & 0x3F) << 6) | u16::from(b2 & 0x3F);
            if unit < 0x800 {
                return Err(NbtValueError::Invalid(
                    "overlong modified UTF-8 sequence".into(),
                ));
            }
            units.push(unit);
            continue;
        }
        return Err(NbtValueError::Invalid(format!(
            "invalid modified UTF-8 lead byte 0x{b0:02x}"
        )));
    }
    String::from_utf16(&units)
        .map_err(|_| NbtValueError::Invalid("unpaired UTF-16 surrogate in NBT string".into()))
}

fn push_modified_unit(out: &mut Vec<u8>, unit: u16) {
    if unit == 0 {
        out.extend_from_slice(&[0xC0, 0x80]);
    } else if unit < 0x80 {
        out.push((unit & 0x7F) as u8);
    } else if unit < 0x800 {
        out.push(0xC0 | ((unit >> 6) & 0x1F) as u8);
        out.push(0x80 | (unit & 0x3F) as u8);
    } else {
        out.push(0xE0 | ((unit >> 12) & 0x0F) as u8);
        out.push(0x80 | ((unit >> 6) & 0x3F) as u8);
        out.push(0x80 | (unit & 0x3F) as u8);
    }
}

/// Encode a string as Modified UTF-8, stopping before `max_bytes` so the
/// caller can always store the u16 length prefix.
fn encode_modified_utf8_bounded(text: &str, max_bytes: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len().min(max_bytes));
    for ch in text.chars() {
        let before = out.len();
        let mut buf = [0u16; 2];
        for unit in ch.encode_utf16(&mut buf).iter().copied() {
            push_modified_unit(&mut out, unit);
        }
        if out.len() > max_bytes {
            out.truncate(before);
            break;
        }
    }
    out
}

fn invalid(err: mc_protocol::ProtocolError) -> NbtValueError {
    NbtValueError::Invalid(err.to_string())
}

fn read_len(
    reader: &mut Reader<'_>,
    min_entry_bytes: usize,
    what: &str,
) -> Result<usize, NbtValueError> {
    let raw = reader.i32().map_err(invalid)?;
    if raw < 0 {
        return Err(NbtValueError::Invalid(format!(
            "negative {what} length {raw}"
        )));
    }
    let len =
        usize::try_from(raw).map_err(|_| NbtValueError::Invalid("array length overflow".into()))?;
    let needed = len
        .checked_mul(min_entry_bytes.max(1))
        .ok_or_else(|| NbtValueError::Invalid("array length overflow".into()))?;
    if needed > reader.remaining() {
        return Err(NbtValueError::Invalid(format!(
            "{what} of {len} entries cannot fit in the remaining payload"
        )));
    }
    Ok(len)
}

fn parse_payload(
    reader: &mut Reader<'_>,
    tag: u8,
    depth: usize,
) -> Result<NbtValue, NbtValueError> {
    if depth > MAX_NBT_VALUE_DEPTH {
        return Err(NbtValueError::Invalid(
            "NBT nesting exceeds depth limit".into(),
        ));
    }
    match tag {
        TAG_BYTE => Ok(NbtValue::Byte(reader.i8().map_err(invalid)?)),
        TAG_SHORT => Ok(NbtValue::Short(reader.i16().map_err(invalid)?)),
        TAG_INT => Ok(NbtValue::Int(reader.i32().map_err(invalid)?)),
        TAG_LONG => Ok(NbtValue::Long(reader.i64().map_err(invalid)?)),
        TAG_FLOAT => Ok(NbtValue::Float(reader.f32().map_err(invalid)?)),
        TAG_DOUBLE => Ok(NbtValue::Double(reader.f64().map_err(invalid)?)),
        TAG_BYTE_ARRAY => {
            let len = read_len(reader, 1, "byte array")?;
            Ok(NbtValue::ByteArray(
                reader.read_bytes(len).map_err(invalid)?.to_vec(),
            ))
        }
        TAG_STRING => Ok(NbtValue::String(read_string(reader)?)),
        TAG_LIST => {
            let element_tag = reader.u8().map_err(invalid)?;
            let len = read_len(reader, 1, "list")?;
            if element_tag == TAG_END {
                if len != 0 {
                    return Err(NbtValueError::Invalid(
                        "non-empty NBT list cannot use TAG_End elements".into(),
                    ));
                }
                return Ok(NbtValue::List {
                    element_tag,
                    items: Vec::new(),
                });
            }
            if !valid_tag(element_tag) {
                return Err(NbtValueError::Invalid(format!(
                    "unknown NBT list element tag 0x{element_tag:02x}"
                )));
            }
            let mut items = Vec::with_capacity(len.min(4096));
            for _ in 0..len {
                items.push(parse_payload(reader, element_tag, depth.saturating_add(1))?);
            }
            Ok(NbtValue::List { element_tag, items })
        }
        TAG_COMPOUND => {
            let mut entries = Vec::new();
            loop {
                let entry_tag = reader.u8().map_err(invalid)?;
                if entry_tag == TAG_END {
                    break;
                }
                if !valid_tag(entry_tag) {
                    return Err(NbtValueError::Invalid(format!(
                        "unknown NBT tag 0x{entry_tag:02x}"
                    )));
                }
                let name = read_string(reader)?;
                let value = parse_payload(reader, entry_tag, depth.saturating_add(1))?;
                entries.push((name, value));
            }
            Ok(NbtValue::Compound(entries))
        }
        TAG_INT_ARRAY => {
            let len = read_len(reader, 4, "int array")?;
            let mut values = Vec::with_capacity(len.min(4096));
            for _ in 0..len {
                values.push(reader.i32().map_err(invalid)?);
            }
            Ok(NbtValue::IntArray(values))
        }
        TAG_LONG_ARRAY => {
            let len = read_len(reader, 8, "long array")?;
            let mut values = Vec::with_capacity(len.min(4096));
            for _ in 0..len {
                values.push(reader.i64().map_err(invalid)?);
            }
            Ok(NbtValue::LongArray(values))
        }
        other => Err(NbtValueError::Invalid(format!(
            "unknown NBT tag 0x{other:02x}"
        ))),
    }
}

const fn valid_tag(tag: u8) -> bool {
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

/// Parse a named-root NBT file (`TAG_*`, `u16` name, payload).
pub fn parse_named_root(bytes: &[u8]) -> Result<NbtValue, NbtValueError> {
    let mut reader = Reader::new(bytes);
    let tag = reader.u8().map_err(invalid)?;
    if tag == TAG_END || !valid_tag(tag) {
        return Err(NbtValueError::Invalid(format!(
            "invalid NBT root tag 0x{tag:02x}"
        )));
    }
    let _root_name = read_string(&mut reader)?;
    let value = parse_payload(&mut reader, tag, 1)?;
    if !reader.is_empty() {
        return Err(NbtValueError::Invalid(
            "trailing bytes after NBT root".into(),
        ));
    }
    Ok(value)
}

/// Encode helper used to build Anvil compounds deterministically.
#[derive(Debug, Default)]
pub struct NbtWriter {
    buf: Vec<u8>,
}

impl NbtWriter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn begin_named_compound(&mut self, name: &str) {
        self.buf.push(TAG_COMPOUND);
        self.write_name(name);
    }

    pub fn begin_compound(&mut self, name: &str) {
        self.buf.push(TAG_COMPOUND);
        self.write_name(name);
    }

    /// Begin a compound element inside a `TAG_List<TAG_Compound>`. List
    /// elements carry neither a type byte nor a name: only the compound body
    /// (entries followed by `TAG_End`).
    pub fn begin_compound_element(&mut self) {}

    pub fn end_compound(&mut self) {
        self.buf.push(TAG_END);
    }

    fn write_name(&mut self, name: &str) {
        let bytes = encode_modified_utf8_bounded(name, usize::from(u16::MAX));
        let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
        self.buf.extend_from_slice(&len.to_be_bytes());
        self.buf.extend_from_slice(&bytes);
    }

    pub fn int(&mut self, name: &str, value: i32) {
        self.buf.push(TAG_INT);
        self.write_name(name);
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn byte(&mut self, name: &str, value: i8) {
        self.buf.push(TAG_BYTE);
        self.write_name(name);
        self.buf.push(value as u8);
    }

    pub fn string(&mut self, name: &str, value: &str) {
        self.buf.push(TAG_STRING);
        self.write_name(name);
        let bytes = encode_modified_utf8_bounded(value, usize::from(u16::MAX));
        let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
        self.buf.extend_from_slice(&len.to_be_bytes());
        self.buf.extend_from_slice(&bytes);
    }

    pub fn long_array(&mut self, name: &str, values: &[i64]) {
        self.buf.push(TAG_LONG_ARRAY);
        self.write_name(name);
        let len = i32::try_from(values.len()).unwrap_or(i32::MAX);
        self.buf.extend_from_slice(&len.to_be_bytes());
        for &value in values {
            self.buf.extend_from_slice(&value.to_be_bytes());
        }
    }

    /// Write an empty list of compounds.
    pub fn empty_compound_list(&mut self, name: &str) {
        self.buf.push(TAG_LIST);
        self.write_name(name);
        self.buf.push(TAG_COMPOUND);
        self.buf.extend_from_slice(&0i32.to_be_bytes());
    }

    /// Begin a list of compounds with a declared element count.
    pub fn begin_compound_list(&mut self, name: &str, count: usize) {
        self.buf.push(TAG_LIST);
        self.write_name(name);
        self.buf.push(TAG_COMPOUND);
        let len = i32::try_from(count).unwrap_or(i32::MAX);
        self.buf.extend_from_slice(&len.to_be_bytes());
    }

    /// Begin a list of strings with a declared element count.
    pub fn begin_string_list(&mut self, name: &str, count: usize) {
        self.buf.push(TAG_LIST);
        self.write_name(name);
        self.buf.push(TAG_STRING);
        let len = i32::try_from(count).unwrap_or(i32::MAX);
        self.buf.extend_from_slice(&len.to_be_bytes());
    }

    /// Write an unnamed string list element.
    pub fn string_element(&mut self, value: &str) {
        let bytes = encode_modified_utf8_bounded(value, usize::from(u16::MAX));
        let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
        self.buf.extend_from_slice(&len.to_be_bytes());
        self.buf.extend_from_slice(&bytes);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn named_root_round_trips_through_writer() {
        let mut w = NbtWriter::new();
        w.begin_named_compound("");
        w.int("x", -7);
        w.byte("y", 3);
        w.string("name", "hello");
        w.long_array("data", &[1, -2]);
        w.empty_compound_list("list");
        w.end_compound();
        let bytes = w.into_bytes();
        let value = parse_named_root(&bytes).unwrap();
        assert_eq!(value.get("x").and_then(NbtValue::as_i32), Some(-7));
        assert_eq!(value.get("name").and_then(NbtValue::as_str), Some("hello"));
        assert_eq!(
            value.get("data").and_then(NbtValue::as_long_array),
            Some(&[1i64, -2][..])
        );
        assert_eq!(value.get("list").and_then(NbtValue::as_list), Some(&[][..]));
    }

    #[test]
    fn malformed_nbt_is_rejected() {
        assert!(parse_named_root(&[]).is_err());
        assert!(parse_named_root(&[0]).is_err());
        assert!(parse_named_root(&[0x7f]).is_err());
        // Trailing bytes are rejected.
        let mut w = NbtWriter::new();
        w.begin_named_compound("");
        w.end_compound();
        let mut bytes = w.into_bytes();
        bytes.push(0);
        assert!(parse_named_root(&bytes).is_err());
        // Huge list length fails before allocation.
        let mut raw = vec![TAG_COMPOUND, 0, 0, TAG_LIST, 0, 0, b'l'];
        raw.push(TAG_COMPOUND);
        raw.extend_from_slice(&i32::MAX.to_be_bytes());
        assert!(parse_named_root(&raw).is_err());
    }

    #[test]
    fn modified_utf8_decodes_nul_and_surrogate_pairs() {
        assert_eq!(decode_modified_utf8(b"hello").unwrap(), "hello");
        assert_eq!(decode_modified_utf8(&[0xC0, 0x80]).unwrap(), "\0");
        assert_eq!(decode_modified_utf8(&[0xC3, 0xA9]).unwrap(), "\u{e9}");
        assert_eq!(
            decode_modified_utf8(&[0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80]).unwrap(),
            "\u{1f600}"
        );
    }

    #[test]
    fn modified_utf8_rejects_malformed_sequences() {
        for bad in [
            &[0x00][..],
            &[0xC1, 0x81][..],
            &[0xF0, 0x9F, 0x98, 0x80][..],
            &[0xED, 0xA0, 0xBD][..],
            &[0xC0][..],
            &[0xC0, 0x40][..],
            &[0xE0, 0x80, 0x80][..],
            &[0x80][..],
        ] {
            assert!(decode_modified_utf8(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn nbt_round_trips_modified_utf8_names_and_strings() {
        let mut w = NbtWriter::new();
        w.begin_named_compound("root\0\u{1f600}");
        w.string("greeting", "hi\0there \u{1f600}");
        w.end_compound();
        let bytes = w.into_bytes();
        // The string payload must use CESU-8/MUTF-8, not a raw NUL or 4-byte UTF-8.
        assert!(bytes.windows(2).any(|pair| pair == [0xC0, 0x80]));
        assert!(!bytes.contains(&0xF0));
        let value = parse_named_root(&bytes).unwrap();
        assert_eq!(
            value.get("greeting").and_then(NbtValue::as_str),
            Some("hi\0there \u{1f600}")
        );

        // A raw NUL inside a string payload is invalid modified UTF-8.
        let mut raw = vec![TAG_COMPOUND, 0, 0, TAG_STRING, 0, 1, b's', 0, 1, 0];
        raw.push(TAG_END);
        assert!(parse_named_root(&raw).is_err());
    }
}
