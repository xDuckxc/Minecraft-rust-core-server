//! Packet framing: VarInt length prefix, 2 MiB cap and optional zlib compression.
//!
//! Wire layout after login's *Set Compression* packet:
//!
//! ```text
//! [frame length VarInt] [uncompressed length VarInt] [payload]
//!                        0  -> payload is raw packet bytes
//!                        >0 -> payload is a zlib stream of that many bytes
//! ```

use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::{Compression as ZlibLevel, Decompress, FlushDecompress, Status};

use crate::buf::{write_varint, Reader};
use crate::error::{ProtocolError, Result};

/// Hard cap for any packet (compressed or uncompressed), per `Rules.md` §4.2.
pub const MAX_PACKET_SIZE: usize = 2_097_152;

/// Minecraft's frame length is a VarInt21: at most three bytes.
pub const MAX_FRAME_LENGTH_BYTES: usize = 3;

/// Vanilla default threshold negotiated during login (256 bytes).
pub const DEFAULT_COMPRESSION_THRESHOLD: usize = 256;

const ZLIB_LEVEL: u32 = 4;
const INFLATE_CHUNK: usize = 16 * 1024;

/// Decode a frame-length prefix from the start of `bytes`.
///
/// Returns `Ok(Some((frame_length, prefix_len)))` once complete, `Ok(None)` if
/// more bytes are needed, or an error for a zero, oversized or over-wide prefix.
pub fn parse_frame_length(bytes: &[u8]) -> Result<Option<(usize, usize)>> {
    let mut value: usize = 0;
    for i in 0..MAX_FRAME_LENGTH_BYTES {
        let Some(&byte) = bytes.get(i) else {
            return Ok(None);
        };
        let low = usize::from(byte & 0x7f);
        value |= low << (7 * i);
        if byte & 0x80 == 0 {
            if value == 0 {
                return Err(ProtocolError::ZeroLengthFrame);
            }
            if value > MAX_PACKET_SIZE {
                return Err(ProtocolError::PacketTooLarge {
                    size: value,
                    limit: MAX_PACKET_SIZE,
                });
            }
            return Ok(Some((value, i + 1)));
        }
    }
    Err(ProtocolError::FrameLengthTooWide)
}

/// Encode one packet body (`id` + payload) into a length-prefixed frame.
///
/// `threshold` is `None` before compression is negotiated, or the negotiated
/// byte threshold afterwards. Bodies smaller than the threshold are sent with a
/// zero data-length marker.
pub fn encode_frame(body: &[u8], threshold: Option<usize>) -> Result<Vec<u8>> {
    if body.len() > MAX_PACKET_SIZE {
        return Err(ProtocolError::PacketTooLarge {
            size: body.len(),
            limit: MAX_PACKET_SIZE,
        });
    }

    let Some(threshold) = threshold else {
        let mut out = Vec::with_capacity(body.len() + 3);
        write_varint(&mut out, body.len() as i32);
        out.extend_from_slice(body);
        return Ok(out);
    };

    let mut inner = Vec::with_capacity(body.len() + 8);
    if body.len() < threshold {
        write_varint(&mut inner, 0);
        inner.extend_from_slice(body);
    } else {
        write_varint(&mut inner, body.len() as i32);
        compress_into(body, &mut inner)?;
    }

    if inner.len() > MAX_PACKET_SIZE {
        return Err(ProtocolError::PacketTooLarge {
            size: inner.len(),
            limit: MAX_PACKET_SIZE,
        });
    }

    let mut out = Vec::with_capacity(inner.len() + 3);
    write_varint(&mut out, inner.len() as i32);
    out.extend_from_slice(&inner);
    Ok(out)
}

/// Decode a frame (without its outer length prefix) into a packet body.
///
/// `threshold` must be the same compression setting used by the peer. All size
/// fields are validated before allocation or decompression.
pub fn decode_frame(frame: Vec<u8>, threshold: Option<usize>) -> Result<Vec<u8>> {
    if frame.len() > MAX_PACKET_SIZE {
        return Err(ProtocolError::PacketTooLarge {
            size: frame.len(),
            limit: MAX_PACKET_SIZE,
        });
    }

    let Some(threshold) = threshold else {
        return Ok(frame);
    };

    let mut reader = Reader::new(&frame);
    let raw_len = reader.varint()?;
    if raw_len < 0 {
        return Err(ProtocolError::InvalidPacket(format!(
            "negative uncompressed length {raw_len}"
        )));
    }
    let declared = usize::try_from(raw_len)
        .map_err(|_| ProtocolError::InvalidPacket("uncompressed length overflow".into()))?;
    if declared > MAX_PACKET_SIZE {
        return Err(ProtocolError::PacketTooLarge {
            size: declared,
            limit: MAX_PACKET_SIZE,
        });
    }

    if declared == 0 {
        let payload = reader.rest();
        if payload.is_empty() {
            return Err(ProtocolError::InvalidPacket(
                "uncompressed packet is empty".into(),
            ));
        }
        return Ok(payload.to_vec());
    }

    if declared < threshold {
        return Err(ProtocolError::BelowThreshold {
            size: declared,
            threshold,
        });
    }

    let compressed = reader.rest();
    if compressed.is_empty() {
        return Err(ProtocolError::Decompression(
            "declared payload is missing".into(),
        ));
    }
    decompress_exact(compressed, declared)
}

fn compress_into(input: &[u8], out: &mut Vec<u8>) -> Result<()> {
    let mut encoder = ZlibEncoder::new(
        Vec::with_capacity(input.len() / 2 + 16),
        ZlibLevel::new(ZLIB_LEVEL),
    );
    encoder
        .write_all(input)
        .map_err(|e| ProtocolError::Compression(e.to_string()))?;
    let compressed = encoder
        .finish()
        .map_err(|e| ProtocolError::Compression(e.to_string()))?;
    out.extend_from_slice(&compressed);
    Ok(())
}

fn decompress_exact(input: &[u8], expected: usize) -> Result<Vec<u8>> {
    let mut inflater = Decompress::new(true);
    let mut chunk = [0u8; INFLATE_CHUNK];
    let mut out = Vec::with_capacity(expected.min(64 * 1024));

    loop {
        let consumed_total = usize::try_from(inflater.total_in()).unwrap_or(usize::MAX);
        let remaining_input = input.get(consumed_total..).unwrap_or_default();
        // Allow one byte past the declared size so oversized streams are detected
        // without ever letting the output grow past `expected + 1`.
        let room = (expected + 1).saturating_sub(out.len());
        let max_write = room.min(chunk.len());
        if max_write == 0 {
            return Err(ProtocolError::CompressedLengthMismatch {
                declared: expected,
                actual: out.len(),
            });
        }
        let output_slice = chunk
            .get_mut(..max_write)
            .ok_or_else(|| ProtocolError::Decompression("invalid output window".into()))?;

        let before_in = inflater.total_in();
        let before_out = inflater.total_out();
        let status = inflater
            .decompress(remaining_input, output_slice, FlushDecompress::Finish)
            .map_err(|e| ProtocolError::Decompression(e.to_string()))?;
        let consumed =
            usize::try_from(inflater.total_in().saturating_sub(before_in)).unwrap_or(usize::MAX);
        let produced =
            usize::try_from(inflater.total_out().saturating_sub(before_out)).unwrap_or(usize::MAX);

        let produced_slice = chunk.get(..produced).unwrap_or_default();
        out.extend_from_slice(produced_slice);
        if out.len() > expected {
            return Err(ProtocolError::CompressedLengthMismatch {
                declared: expected,
                actual: out.len(),
            });
        }

        match status {
            Status::StreamEnd => break,
            _ => {
                if consumed == 0 && produced == 0 {
                    return Err(ProtocolError::Decompression(
                        "truncated or stalled zlib stream".into(),
                    ));
                }
            }
        }
    }

    let consumed_total = usize::try_from(inflater.total_in()).unwrap_or(usize::MAX);
    if consumed_total < input.len() {
        return Err(ProtocolError::CompressedTrailingBytes(
            input.len() - consumed_total,
        ));
    }
    if out.len() != expected {
        return Err(ProtocolError::CompressedLengthMismatch {
            declared: expected,
            actual: out.len(),
        });
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::buf::{write_varint, Writer};

    fn packet_body(size: usize) -> Vec<u8> {
        let mut body = vec![0x2a];
        // Semi-compressible payload to exercise both raw and compressed paths.
        for i in 0..size.saturating_sub(1) {
            body.push((i % 13) as u8);
        }
        body
    }

    #[test]
    fn uncompressed_round_trip() {
        let body = packet_body(300);
        let frame = encode_frame(&body, None).unwrap();
        let (len, prefix) = parse_frame_length(&frame).unwrap().unwrap();
        assert_eq!(prefix, 2);
        assert_eq!(len, body.len());
        let decoded = decode_frame(frame[prefix..].to_vec(), None).unwrap();
        assert_eq!(decoded, body);
    }

    #[test]
    fn frame_length_prefix_handles_partial_input() {
        assert_eq!(parse_frame_length(&[]).unwrap(), None);
        assert_eq!(parse_frame_length(&[0x80]).unwrap(), None);
        assert_eq!(parse_frame_length(&[0xac]).unwrap(), None);
        assert_eq!(parse_frame_length(&[0xac, 0x02]).unwrap(), Some((300, 2)));
    }

    #[test]
    fn frame_length_rejects_zero_oversize_and_wide_prefix() {
        assert!(matches!(
            parse_frame_length(&[0x00]),
            Err(ProtocolError::ZeroLengthFrame)
        ));
        // 2_097_153 = 0x81 0x80 0x80 0x01 would need 4 bytes; 3-byte max is 2^21-1.
        assert!(matches!(
            parse_frame_length(&[0x80, 0x80, 0x80]),
            Err(ProtocolError::FrameLengthTooWide)
        ));
        // Largest 3-byte VarInt prefix is 2^21 - 1, just under the 2 MiB cap.
        assert_eq!(
            parse_frame_length(&[0xff, 0xff, 0x7f]).unwrap(),
            Some((2_097_151, 3))
        );
        // Oversized frames need a 4th byte, which the VarInt21 prefix rejects.
        assert!(matches!(
            parse_frame_length(&[0x81, 0x80, 0x80, 0x01]),
            Err(ProtocolError::FrameLengthTooWide)
        ));
    }

    #[test]
    fn body_over_two_mebibytes_is_rejected_before_encoding() {
        let body = vec![0u8; MAX_PACKET_SIZE + 1];
        let err = encode_frame(&body, None).unwrap_err();
        assert!(matches!(
            err,
            ProtocolError::PacketTooLarge {
                size,
                limit: MAX_PACKET_SIZE
            } if size == MAX_PACKET_SIZE + 1
        ));
        let err = encode_frame(&body, Some(256)).unwrap_err();
        assert!(matches!(err, ProtocolError::PacketTooLarge { .. }));
    }

    #[test]
    fn compressed_round_trip_below_and_above_threshold() {
        // Below threshold: data-length marker is 0 and payload is raw.
        let small = packet_body(10);
        let frame = encode_frame(&small, Some(256)).unwrap();
        let (len, prefix) = parse_frame_length(&frame).unwrap().unwrap();
        let inner = frame[prefix..].to_vec();
        assert_eq!(len, inner.len());
        assert_eq!(inner[0], 0); // zero declared length
        let decoded = decode_frame(inner, Some(256)).unwrap();
        assert_eq!(decoded, small);

        // At/above threshold: data-length > 0 and zlib stream.
        let large = packet_body(4096);
        let frame = encode_frame(&large, Some(256)).unwrap();
        let (len, prefix) = parse_frame_length(&frame).unwrap().unwrap();
        assert_eq!(len, frame.len() - prefix);
        let inner = frame[prefix..].to_vec();
        let mut r = Reader::new(&inner);
        assert_eq!(r.varint().unwrap() as usize, large.len());
        let decoded = decode_frame(inner, Some(256)).unwrap();
        assert_eq!(decoded, large);
    }

    #[test]
    fn threshold_boundary_is_compressed_at_exact_threshold() {
        let body = packet_body(256);
        let frame = encode_frame(&body, Some(256)).unwrap();
        let (_, prefix) = parse_frame_length(&frame).unwrap().unwrap();
        let inner = frame[prefix..].to_vec();
        let mut r = Reader::new(&inner);
        assert_eq!(r.varint().unwrap() as usize, 256);
        assert_eq!(decode_frame(inner, Some(256)).unwrap(), body);
    }

    #[test]
    fn compressed_frame_declaring_too_much_is_rejected() {
        // Declared length > 2 MiB, tiny payload: rejected before allocation.
        let mut inner = Vec::new();
        write_varint(&mut inner, (MAX_PACKET_SIZE + 1) as i32);
        inner.extend_from_slice(&[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]);
        let err = decode_frame(inner, Some(256)).unwrap_err();
        assert!(matches!(err, ProtocolError::PacketTooLarge { .. }));
    }

    #[test]
    fn below_threshold_compressed_frame_is_rejected() {
        let mut inner = Vec::new();
        write_varint(&mut inner, 100); // < 256
        inner.extend_from_slice(&[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]);
        let err = decode_frame(inner, Some(256)).unwrap_err();
        assert!(matches!(
            err,
            ProtocolError::BelowThreshold { size: 100, .. }
        ));
    }

    #[test]
    fn declared_size_mismatch_is_rejected() {
        // Compress 1000 zero bytes, but declare 999.
        let body = vec![0u8; 1000];
        let mut frame = Vec::new();
        write_varint(&mut frame, 999);
        compress_into(&body, &mut frame).unwrap();
        let err = decode_frame(frame, Some(256)).unwrap_err();
        assert!(matches!(
            err,
            ProtocolError::CompressedLengthMismatch {
                declared: 999,
                actual: 1000
            }
        ));

        // Declare fewer than actual with a huge inflation: must stop at expected + 1.
        let big = vec![0u8; 1_000_000];
        let mut frame = Vec::new();
        write_varint(&mut frame, 600); // >= threshold, compressed room small
        compress_into(&big, &mut frame).unwrap();
        let err = decode_frame(frame, Some(256)).unwrap_err();
        assert!(matches!(
            err,
            ProtocolError::CompressedLengthMismatch { .. }
        ));
    }

    #[test]
    fn truncated_and_trailing_zlib_streams_are_rejected() {
        let body = packet_body(1024);
        let mut frame = Vec::new();
        write_varint(&mut frame, body.len() as i32);
        compress_into(&body, &mut frame).unwrap();

        let mut truncated = frame.clone();
        truncated.pop();
        let err = decode_frame(truncated, Some(256)).unwrap_err();
        assert!(matches!(err, ProtocolError::Decompression(_)));

        let mut trailing = frame.clone();
        trailing.push(0xde);
        let err = decode_frame(trailing, Some(256)).unwrap_err();
        assert!(matches!(err, ProtocolError::CompressedTrailingBytes(1)));
    }

    #[test]
    fn garbage_zlib_is_rejected_without_panicking() {
        let mut frame = Vec::new();
        write_varint(&mut frame, 512);
        frame.extend_from_slice(&[0xff; 32]);
        let err = decode_frame(frame, Some(256)).unwrap_err();
        assert!(matches!(
            err,
            ProtocolError::Decompression(_) | ProtocolError::CompressedLengthMismatch { .. }
        ));
    }

    #[test]
    fn zero_declared_length_with_empty_payload_is_rejected() {
        let mut frame = Vec::new();
        write_varint(&mut frame, 0);
        assert!(decode_frame(frame, Some(256)).is_err());
    }

    #[test]
    fn fragmented_varint_writer_matches_reader() {
        let mut w = Writer::new();
        w.varint(769);
        w.string("localhost");
        assert_eq!(w.into_bytes().len(), 12);
    }
}
