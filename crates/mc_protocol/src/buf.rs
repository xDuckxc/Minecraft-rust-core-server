//! Cursor-based reader and writer for Minecraft's primitive wire types.

use crate::error::{ProtocolError, Result};

/// Maximum encoded width of a VarInt.
pub const MAX_VARINT_BYTES: usize = 5;
/// Maximum encoded width of a VarLong.
pub const MAX_VARLONG_BYTES: usize = 10;

/// Number of bytes `value` occupies when encoded as a VarInt.
#[must_use]
pub fn varint_len(value: i32) -> usize {
    let mut v = value as u32;
    let mut len = 1;
    while v & !0x7f != 0 {
        v >>= 7;
        len += 1;
    }
    len
}

/// Number of bytes `value` occupies when encoded as a VarLong.
#[must_use]
pub fn varlong_len(value: i64) -> usize {
    let mut v = value as u64;
    let mut len = 1;
    while v & !0x7f != 0 {
        v >>= 7;
        len += 1;
    }
    len
}

/// Encode a VarInt (7 bits per byte, little-endian groups, max 5 bytes).
pub fn write_varint(buf: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        if v & !0x7f == 0 {
            buf.push(v as u8);
            return;
        }
        buf.push(((v & 0x7f) | 0x80) as u8);
        v >>= 7;
    }
}

/// Encode a VarLong (7 bits per byte, little-endian groups, max 10 bytes).
pub fn write_varlong(buf: &mut Vec<u8>, value: i64) {
    let mut v = value as u64;
    loop {
        if v & !0x7f == 0 {
            buf.push(v as u8);
            return;
        }
        buf.push(((v & 0x7f) | 0x80) as u8);
        v >>= 7;
    }
}

/// A bounds-checked cursor over an immutable packet payload.
///
/// The cursor never panics: every read returns [`ProtocolError::UnexpectedEof`]
/// when the buffer is short.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    /// Wrap a byte slice.
    #[must_use]
    pub const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// Current offset from the start of the slice.
    #[must_use]
    pub const fn position(&self) -> usize {
        self.pos
    }

    /// Number of unread bytes.
    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    /// `true` when no bytes remain.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    fn eof(&self, needed: usize) -> ProtocolError {
        ProtocolError::UnexpectedEof {
            needed,
            remaining: self.remaining(),
        }
    }

    /// Peek at the remaining bytes without advancing the reader.
    #[must_use]
    pub fn peek_rest(&self) -> &'a [u8] {
        self.data.get(self.pos..).unwrap_or_default()
    }

    /// Borrow the remaining bytes and advance to the end.
    pub fn rest(&mut self) -> &'a [u8] {
        let rest = self.peek_rest();
        self.pos = self.data.len();
        rest
    }

    /// Advance the reader by exactly `len` bytes.
    pub fn skip_bytes(&mut self, len: usize) -> Result<()> {
        if len > self.remaining() {
            return Err(self.eof(len));
        }
        self.pos = self
            .pos
            .checked_add(len)
            .ok_or_else(|| self.eof(len))?;
        Ok(())
    }

    /// Read exactly `len` bytes.
    pub fn read_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let remaining = self.remaining();
        if len > remaining {
            return Err(self.eof(len));
        }
        let end = self.pos.checked_add(len).ok_or_else(|| self.eof(len))?;
        let slice = self.data.get(self.pos..end).ok_or_else(|| self.eof(len))?;
        self.pos = end;
        Ok(slice)
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let bytes = self.read_bytes(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    /// Read an unsigned byte.
    pub fn u8(&mut self) -> Result<u8> {
        let [byte] = self.read_array::<1>()?;
        Ok(byte)
    }

    /// Read a signed byte.
    pub fn i8(&mut self) -> Result<i8> {
        Ok(self.u8()? as i8)
    }

    /// Read a boolean (`0` = false, anything else = true, matching vanilla).
    pub fn bool(&mut self) -> Result<bool> {
        Ok(self.u8()? != 0)
    }

    /// Read a big-endian `u16`.
    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.read_array::<2>()?))
    }

    /// Read a big-endian `i16`.
    pub fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_be_bytes(self.read_array::<2>()?))
    }

    /// Read a big-endian `u32`.
    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.read_array::<4>()?))
    }

    /// Read a big-endian `i32`.
    pub fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.read_array::<4>()?))
    }

    /// Read a big-endian `i64`.
    pub fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_be_bytes(self.read_array::<8>()?))
    }

    /// Read a big-endian `f32`.
    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_be_bytes(self.read_array::<4>()?))
    }

    /// Read a big-endian `f64`.
    pub fn f64(&mut self) -> Result<f64> {
        Ok(f64::from_be_bytes(self.read_array::<8>()?))
    }

    /// Read a `u128` in two's-complement network order.
    pub fn u128(&mut self) -> Result<u128> {
        Ok(u128::from_be_bytes(self.read_array::<16>()?))
    }

    /// Read a 16-byte UUID.
    pub fn uuid(&mut self) -> Result<[u8; 16]> {
        self.read_array::<16>()
    }

    /// Read a VarInt (at most 5 bytes).
    pub fn varint(&mut self) -> Result<i32> {
        let mut value: u32 = 0;
        for i in 0..MAX_VARINT_BYTES {
            let byte = self.u8()?;
            if i == MAX_VARINT_BYTES - 1 && byte & 0x80 != 0 {
                return Err(ProtocolError::VarIntTooBig);
            }
            let low = u32::from(byte & 0x7f);
            value |= low << (7 * i);
            if byte & 0x80 == 0 {
                return Ok(value as i32);
            }
        }
        Err(ProtocolError::VarIntTooBig)
    }

    /// Read a VarLong (at most 10 bytes).
    pub fn varlong(&mut self) -> Result<i64> {
        let mut value: u64 = 0;
        for i in 0..MAX_VARLONG_BYTES {
            let byte = self.u8()?;
            if i == MAX_VARLONG_BYTES - 1 && byte & 0x80 != 0 {
                return Err(ProtocolError::VarLongTooBig);
            }
            let low = u64::from(byte & 0x7f);
            value |= low << (7 * i);
            if byte & 0x80 == 0 {
                return Ok(value as i64);
            }
        }
        Err(ProtocolError::VarLongTooBig)
    }

    /// Read a length-prefixed UTF-8 string.
    ///
    /// `max_chars` is the vanilla character limit (UTF-16 code units). The wire
    /// byte limit is `max_chars * 3`, checked before any allocation, and the
    /// decoded string is re-checked against `max_chars`.
    pub fn string(&mut self, max_chars: usize) -> Result<String> {
        let raw_len = self.varint()?;
        if raw_len < 0 {
            return Err(ProtocolError::NegativeLength(raw_len));
        }
        let len = usize::try_from(raw_len).map_err(|_| ProtocolError::NegativeLength(raw_len))?;
        let max_bytes = max_chars.saturating_mul(3);
        if len > max_bytes {
            return Err(ProtocolError::StringTooLong {
                length: len,
                max: max_bytes,
            });
        }
        let bytes = self.read_bytes(len)?;
        let text = std::str::from_utf8(bytes).map_err(ProtocolError::InvalidUtf8)?;
        let units = text.encode_utf16().count();
        if units > max_chars {
            return Err(ProtocolError::StringTooLong {
                length: units,
                max: max_chars,
            });
        }
        Ok(text.to_owned())
    }

    /// Read a VarInt-length-prefixed byte array (maximum `max_bytes`).
    ///
    /// The declared length is validated against both `max_bytes` and the
    /// remaining input before any allocation.
    pub fn byte_array(&mut self, max_bytes: usize) -> Result<Vec<u8>> {
        let raw_len = self.varint()?;
        if raw_len < 0 {
            return Err(ProtocolError::NegativeLength(raw_len));
        }
        let len = usize::try_from(raw_len).map_err(|_| ProtocolError::NegativeLength(raw_len))?;
        if len > max_bytes {
            return Err(ProtocolError::InvalidPacket(format!(
                "byte array of {len} bytes exceeds limit of {max_bytes}"
            )));
        }
        Ok(self.read_bytes(len)?.to_vec())
    }
}

/// Growable writer for outbound packet payloads.
///
/// Writing to a `Vec` cannot fail, so these methods are infallible.
#[derive(Debug, Clone, Default)]
pub struct Writer {
    data: Vec<u8>,
}

impl Writer {
    /// Create an empty writer.
    #[must_use]
    pub fn new() -> Self {
        Self { data: Vec::new() }
    }

    /// Create an empty writer with reserved capacity.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            data: Vec::with_capacity(capacity),
        }
    }

    /// Number of bytes written so far.
    #[must_use]
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// `true` when nothing has been written.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Borrow the written bytes.
    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }

    /// Consume the writer and return the payload.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    /// Append raw bytes.
    pub fn bytes(&mut self, bytes: &[u8]) {
        self.data.extend_from_slice(bytes);
    }

    /// Append an unsigned byte.
    pub fn u8(&mut self, value: u8) {
        self.data.push(value);
    }

    /// Append a signed byte.
    pub fn i8(&mut self, value: i8) {
        self.data.push(value as u8);
    }

    /// Append a boolean as `0` or `1`.
    pub fn bool(&mut self, value: bool) {
        self.data.push(u8::from(value));
    }

    /// Append a big-endian `u16`.
    pub fn u16(&mut self, value: u16) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    /// Append a big-endian `i16`.
    pub fn i16(&mut self, value: i16) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    /// Append a big-endian `u32`.
    pub fn u32(&mut self, value: u32) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    /// Append a big-endian `i32`.
    pub fn i32(&mut self, value: i32) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    /// Append a big-endian `i64`.
    pub fn i64(&mut self, value: i64) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    /// Append a big-endian `f32`.
    pub fn f32(&mut self, value: f32) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    /// Append a big-endian `f64`.
    pub fn f64(&mut self, value: f64) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    /// Append a 16-byte UUID.
    pub fn uuid(&mut self, uuid: &[u8; 16]) {
        self.bytes(uuid);
    }

    /// Append a VarInt.
    pub fn varint(&mut self, value: i32) {
        write_varint(&mut self.data, value);
    }

    /// Append a VarLong.
    pub fn varlong(&mut self, value: i64) {
        write_varlong(&mut self.data, value);
    }

    /// Append a length-prefixed UTF-8 string.
    pub fn string(&mut self, value: &str) {
        let len = i32::try_from(value.len()).unwrap_or(i32::MAX);
        self.varint(len);
        self.bytes(value.as_bytes());
    }

    /// Append a VarInt-length-prefixed byte array.
    pub fn byte_array(&mut self, value: &[u8]) {
        let len = i32::try_from(value.len()).unwrap_or(i32::MAX);
        self.varint(len);
        self.bytes(value);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn round_trip_varint(value: i32) {
        let mut buf = Vec::new();
        write_varint(&mut buf, value);
        assert_eq!(buf.len(), varint_len(value));
        let mut r = Reader::new(&buf);
        assert_eq!(r.varint().unwrap(), value);
        assert!(r.is_empty());
    }

    #[test]
    fn varint_round_trips_boundaries() {
        for value in [
            0,
            1,
            2,
            127,
            128,
            255,
            16_383,
            16_384,
            2_097_151,
            2_097_152,
            i32::MAX,
            -1,
            i32::MIN,
        ] {
            round_trip_varint(value);
        }
        assert_eq!(varint_len(0), 1);
        assert_eq!(varint_len(127), 1);
        assert_eq!(varint_len(128), 2);
        assert_eq!(varint_len(i32::MAX), 5);
        assert_eq!(varint_len(-1), 5);
    }

    #[test]
    fn byte_array_round_trip_and_limits() {
        let mut w = Writer::new();
        w.byte_array(&[0xde, 0xad, 0xbe, 0xef]);
        let encoded = w.into_bytes();
        let mut r = Reader::new(&encoded);
        assert_eq!(r.byte_array(4).unwrap(), vec![0xde, 0xad, 0xbe, 0xef]);
        assert!(r.is_empty());

        let mut r = Reader::new(&encoded);
        assert!(r.byte_array(3).is_err());
        let mut r = Reader::new(&[0xff, 0xff, 0xff, 0xff, 0x0f]);
        assert!(matches!(
            r.byte_array(4),
            Err(ProtocolError::NegativeLength(_))
        ));
    }

    #[test]
    fn varint_known_encodings() {
        let mut buf = Vec::new();
        write_varint(&mut buf, 300);
        assert_eq!(buf, [0xac, 0x02]);
        buf.clear();
        write_varint(&mut buf, -1);
        assert_eq!(buf, [0xff, 0xff, 0xff, 0xff, 0x0f]);
        buf.clear();
        write_varint(&mut buf, i32::MIN);
        assert_eq!(buf, [0x80, 0x80, 0x80, 0x80, 0x08]);
    }

    #[test]
    fn varint_rejects_truncated_and_oversized() {
        // Continuation bit set but no further bytes.
        let eof = Reader::new(&[0x80, 0x80]).varint().unwrap_err();
        assert!(matches!(eof, ProtocolError::UnexpectedEof { .. }));

        // Six bytes (fifth byte still has continuation bit).
        let too_big = Reader::new(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x01])
            .varint()
            .unwrap_err();
        assert!(matches!(too_big, ProtocolError::VarIntTooBig));

        // Exactly five bytes is accepted.
        let mut buf = Vec::new();
        write_varint(&mut buf, i32::MIN);
        assert_eq!(Reader::new(&buf).varint().unwrap(), i32::MIN);
    }

    #[test]
    fn varlong_round_trips_boundaries() {
        for value in [0i64, 1, 127, 128, i64::MAX, i64::MIN, -1] {
            let mut buf = Vec::new();
            write_varlong(&mut buf, value);
            assert_eq!(buf.len(), varlong_len(value));
            let mut r = Reader::new(&buf);
            assert_eq!(r.varlong().unwrap(), value);
            assert!(r.is_empty());
        }
        assert_eq!(varlong_len(i64::MAX), 9);
        assert_eq!(varlong_len(i64::MIN), 10);

        let too_big = Reader::new(&[0x80; 11]).varlong().unwrap_err();
        assert!(matches!(too_big, ProtocolError::VarLongTooBig));
    }

    #[test]
    fn primitives_round_trip() {
        let mut w = Writer::new();
        w.u8(0xfe);
        w.i8(-3);
        w.bool(true);
        w.bool(false);
        w.u16(65_535);
        w.i16(-1234);
        w.u32(u32::MAX);
        w.i32(-42);
        w.i64(i64::MIN);
        w.f32(1.5);
        w.f64(-2.25);
        w.bytes(b"abc");
        let bytes = w.into_bytes();

        let mut r = Reader::new(&bytes);
        assert_eq!(r.u8().unwrap(), 0xfe);
        assert_eq!(r.i8().unwrap(), -3);
        assert!(r.bool().unwrap());
        assert!(!r.bool().unwrap());
        assert_eq!(r.u16().unwrap(), 65_535);
        assert_eq!(r.i16().unwrap(), -1234);
        assert_eq!(r.u32().unwrap(), u32::MAX);
        assert_eq!(r.i32().unwrap(), -42);
        assert_eq!(r.i64().unwrap(), i64::MIN);
        assert_eq!(r.f32().unwrap(), 1.5);
        assert_eq!(r.f64().unwrap(), -2.25);
        assert_eq!(r.read_bytes(3).unwrap(), b"abc");
        assert!(r.is_empty());
    }

    #[test]
    fn string_round_trip_and_utf8_limits() {
        let mut w = Writer::new();
        w.string("hello");
        w.string("");
        w.string("สวัสดี"); // 6 UTF-16 code units, 18 UTF-8 bytes
        let bytes = w.into_bytes();

        let mut r = Reader::new(&bytes);
        assert_eq!(r.string(16).unwrap(), "hello");
        assert_eq!(r.string(16).unwrap(), "");
        assert_eq!(r.string(6).unwrap(), "สวัสดี");
        assert!(r.is_empty());

        // 6 chars * 3 = 18 bytes; a 5-char limit rejects before reading.
        let mut r = Reader::new(&bytes);
        assert!(r.string(16).is_ok());
        assert!(r.string(16).is_ok());
        assert!(matches!(
            r.string(5),
            Err(ProtocolError::StringTooLong { .. })
        ));
    }

    #[test]
    fn string_rejects_overlong_invalid_and_truncated() {
        // Length larger than max_chars * 3 is rejected before reading.
        let mut buf = Vec::new();
        write_varint(&mut buf, 49);
        buf.extend_from_slice(&[b'a'; 49]);
        let err = Reader::new(&buf).string(16).unwrap_err();
        assert!(matches!(err, ProtocolError::StringTooLong { .. }));

        // Declared length beyond the buffer.
        let mut buf = Vec::new();
        write_varint(&mut buf, 10);
        buf.extend_from_slice(b"short");
        let err = Reader::new(&buf).string(16).unwrap_err();
        assert!(matches!(err, ProtocolError::UnexpectedEof { .. }));

        // Invalid UTF-8.
        let mut buf = Vec::new();
        write_varint(&mut buf, 2);
        buf.extend_from_slice(&[0xff, 0xfe]);
        let err = Reader::new(&buf).string(16).unwrap_err();
        assert!(matches!(err, ProtocolError::InvalidUtf8(_)));

        // Negative length.
        let mut buf = Vec::new();
        write_varint(&mut buf, -5);
        let err = Reader::new(&buf).string(16).unwrap_err();
        assert!(matches!(err, ProtocolError::NegativeLength(-5)));

        // Too many UTF-16 code units for the limit even though bytes fit.
        let mut buf = Vec::new();
        write_varint(&mut buf, 5);
        buf.extend_from_slice(b"abcde");
        let err = Reader::new(&buf).string(4).unwrap_err();
        assert!(matches!(err, ProtocolError::StringTooLong { .. }));
    }

    #[test]
    fn reader_never_panics_on_short_input() {
        let mut r = Reader::new(&[]);
        assert!(r.u8().is_err());
        assert!(r.u16().is_err());
        assert!(r.i32().is_err());
        assert!(r.i64().is_err());
        assert!(r.uuid().is_err());
        assert!(r.string(16).is_err());
        assert_eq!(r.rest(), &[] as &[u8]);
    }

    #[test]
    fn uuid_round_trips() {
        let bytes = [7u8; 16];
        let mut w = Writer::new();
        w.uuid(&bytes);
        let out = w.into_bytes();
        assert_eq!(Reader::new(&out).uuid().unwrap(), bytes);
    }
}
