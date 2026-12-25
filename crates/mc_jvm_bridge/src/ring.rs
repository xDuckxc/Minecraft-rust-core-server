//! Bounded, cache-line-padded, single-producer/single-consumer (SPSC)
//! ring buffer shared between Rust and the embedded JVM via `DirectByteBuffer`
//! (Milestone 4.2, Rule 1.1).
//!
//! Layout (little-endian):
//! * Offset `0..8`:   `write_pos` (`u64`, monotonic byte counter, producer Release)
//! * Offset `8..16`:  `capacity` (`u64`, power-of-two ring data capacity)
//! * Offset `16..24`: `dropped_total` (`u64`, monotonic counter of dropped writes)
//! * Offset `64..72`: `read_pos` (`u64`, monotonic byte counter, consumer Release)
//! * Offset `192..`:  contiguous record data (`capacity` bytes)
//!
//! Each record starts with an 8-byte header:
//! * `type_id: u16`, `flags: u16` (`0xffff` = wrap-skip padding), `payload_len: u32`
//!   followed by `payload_len` bytes, zero-padded to a 4-byte boundary.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::JvmError;

/// Cache-line padded header size (3 × 64 bytes).
pub const RING_HEADER_BYTES: usize = 192;
/// Default ring data capacity (1 MiB, power of two).
pub const DEFAULT_RING_DATA_BYTES: usize = 1024 * 1024;
/// Flag value indicating a wrap-around padding record that jumps to offset 0.
pub const FLAG_WRAP_SKIP: u16 = 0xffff;

const RECORD_HEADER_BYTES: usize = 8;
const OFF_WRITE_POS: usize = 0;
const OFF_CAPACITY: usize = 8;
const OFF_DROPPED: usize = 16;
const OFF_READ_POS: usize = 64;

/// A single decoded record pulled from a [`RingBuffer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RingRecord {
    pub type_id: u16,
    pub payload: Vec<u8>,
}

enum Backing {
    /// Rust-owned aligned buffer used in unit tests and offline mode.
    Owned(Box<[u8]>),
    /// Externally owned JVM `DirectByteBuffer` memory kept alive by a JNI `GlobalRef`.
    External { ptr: *mut u8, total_len: usize },
}

// SAFETY: Access to the SPSC ring buffer is synchronized by atomic Release/Acquire
// updates on `write_pos` and `read_pos`, and ownership of the `External` pointer
// is exclusively held by `JvmBridge`, which retains the backing `GlobalRef` until
// after the buffer is dropped.
unsafe impl Send for Backing {}

/// Wait-free bounded SPSC ring buffer view over shared memory.
pub struct RingBuffer {
    backing: Backing,
    capacity: usize,
}

impl std::fmt::Debug for RingBuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RingBuffer")
            .field("capacity", &self.capacity)
            .field("write_pos", &self.write_pos())
            .field("read_pos", &self.read_pos())
            .field("dropped_total", &self.dropped_total())
            .finish()
    }
}

#[inline]
const fn align4(n: usize) -> usize {
    (n + 3) & !3
}

impl RingBuffer {
    /// Allocate an owned ring buffer for tests or pure-Rust pipelines.
    pub fn new_owned(data_capacity: usize) -> Result<Self, JvmError> {
        validate_capacity(data_capacity)?;
        let total = RING_HEADER_BYTES
            .checked_add(data_capacity)
            .ok_or_else(|| JvmError::Config("ring buffer size overflow".into()))?;
        let data = vec![0u8; total].into_boxed_slice();
        let mut ring = Self {
            backing: Backing::Owned(data),
            capacity: data_capacity,
        };
        ring.init_header();
        Ok(ring)
    }

    /// Wrap a raw JVM `DirectByteBuffer` memory region and initialize its header.
    ///
    /// # Safety
    /// * `ptr` must be valid, non-null, 8-byte aligned, and writable for `total_len` bytes.
    /// * The backing memory must remain allocated and unmoved for the lifetime of this
    ///   `RingBuffer` (e.g., via a JNI `GlobalRef` dropped strictly after this value).
    /// * Only one producer thread and one consumer thread may access this buffer concurrently.
    pub unsafe fn from_direct_buffer(ptr: *mut u8, total_len: usize) -> Result<Self, JvmError> {
        if ptr.is_null() {
            return Err(JvmError::Jni("DirectByteBuffer address is null".into()));
        }
        if !(ptr as usize).is_multiple_of(std::mem::align_of::<u64>()) {
            return Err(JvmError::Jni(
                "DirectByteBuffer address is not 8-byte aligned".into(),
            ));
        }
        if total_len <= RING_HEADER_BYTES {
            return Err(JvmError::Config(
                "DirectByteBuffer is smaller than ring header".into(),
            ));
        }
        let capacity = total_len - RING_HEADER_BYTES;
        validate_capacity(capacity)?;
        let mut ring = Self {
            backing: Backing::External { ptr, total_len },
            capacity,
        };
        ring.init_header();
        Ok(ring)
    }

    fn base_ptr(&self) -> *mut u8 {
        match &self.backing {
            Backing::Owned(slice) => slice.as_ptr().cast_mut(),
            Backing::External { ptr, .. } => *ptr,
        }
    }

    fn total_len(&self) -> usize {
        match &self.backing {
            Backing::Owned(slice) => slice.len(),
            Backing::External { total_len, .. } => *total_len,
        }
    }

    fn init_header(&mut self) {
        let base = self.base_ptr();
        // SAFETY: Constructor validated that `base` is valid, 8-byte aligned, and covers
        // at least `RING_HEADER_BYTES + capacity` bytes. Exclusive `&mut self` prevents races.
        unsafe {
            std::ptr::write_bytes(base, 0, RING_HEADER_BYTES);
            AtomicU64::from_ptr(base.add(OFF_CAPACITY).cast::<u64>())
                .store(self.capacity as u64, Ordering::Release);
        }
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    #[must_use]
    pub fn write_pos(&self) -> u64 {
        let base = self.base_ptr();
        // SAFETY: `OFF_WRITE_POS` is 8-byte aligned and inside the validated header.
        unsafe {
            AtomicU64::from_ptr(base.add(OFF_WRITE_POS).cast::<u64>()).load(Ordering::Acquire)
        }
    }

    #[must_use]
    pub fn read_pos(&self) -> u64 {
        let base = self.base_ptr();
        // SAFETY: `OFF_READ_POS` is 8-byte aligned and inside the validated header.
        unsafe { AtomicU64::from_ptr(base.add(OFF_READ_POS).cast::<u64>()).load(Ordering::Acquire) }
    }

    #[must_use]
    pub fn dropped_total(&self) -> u64 {
        let base = self.base_ptr();
        // SAFETY: `OFF_DROPPED` is 8-byte aligned and inside the validated header.
        unsafe { AtomicU64::from_ptr(base.add(OFF_DROPPED).cast::<u64>()).load(Ordering::Acquire) }
    }

    /// Push a single record as the producer. Returns `false` (and increments
    /// `dropped_total`) if the ring does not currently have enough free space.
    pub fn try_push(&self, type_id: u16, payload: &[u8]) -> bool {
        let Ok(payload_len_u32) = u32::try_from(payload.len()) else {
            self.inc_dropped();
            return false;
        };
        let record_len = align4(RECORD_HEADER_BYTES.saturating_add(payload.len()));
        if record_len > self.capacity {
            self.inc_dropped();
            return false;
        }

        let base = self.base_ptr();
        // SAFETY: Header offsets are 8-byte aligned and live within `total_len()`.
        let write_atomic = unsafe { AtomicU64::from_ptr(base.add(OFF_WRITE_POS).cast::<u64>()) };
        let read_atomic = unsafe { AtomicU64::from_ptr(base.add(OFF_READ_POS).cast::<u64>()) };

        let mut wp = write_atomic.load(Ordering::Relaxed);
        let rp = read_atomic.load(Ordering::Acquire);
        let used = wp.wrapping_sub(rp) as usize;
        if used > self.capacity {
            self.inc_dropped();
            return false;
        }
        let mut free = self.capacity - used;
        let mask = (self.capacity - 1) as u64;
        let mut offset = (wp & mask) as usize;
        let tail = self.capacity - offset;

        if tail < record_len {
            // Need to skip the remaining tail bytes so records stay contiguous.
            if free < tail + record_len {
                self.inc_dropped();
                return false;
            }
            if tail >= RECORD_HEADER_BYTES {
                self.write_record_header(offset, 0, FLAG_WRAP_SKIP, 0);
            }
            wp = wp.wrapping_add(tail as u64);
            free -= tail;
            offset = 0;
        }

        if free < record_len {
            self.inc_dropped();
            return false;
        }

        self.write_record_header(offset, type_id, 0, payload_len_u32);
        let dst_offset = RING_HEADER_BYTES + offset + RECORD_HEADER_BYTES;
        debug_assert!(dst_offset + payload.len() <= self.total_len());
        // SAFETY: Bounds above ensure `[dst_offset .. dst_offset + payload.len()]`
        // lies strictly inside the allocated data ring and is unobservable by the
        // consumer until `write_pos` is advanced with `Ordering::Release`.
        unsafe {
            std::ptr::copy_nonoverlapping(payload.as_ptr(), base.add(dst_offset), payload.len());
        }
        let pad_len = record_len - (RECORD_HEADER_BYTES + payload.len());
        if pad_len > 0 {
            // SAFETY: Padding bytes lie inside the same reserved record slot.
            unsafe {
                std::ptr::write_bytes(base.add(dst_offset + payload.len()), 0, pad_len);
            }
        }
        write_atomic.store(wp.wrapping_add(record_len as u64), Ordering::Release);
        true
    }

    /// Pop up to `max_records` records as the consumer (bounded per tick).
    pub fn drain(&self, max_records: usize) -> Vec<RingRecord> {
        let mut out = Vec::new();
        while out.len() < max_records {
            let Some(record) = self.try_pop() else {
                break;
            };
            out.push(record);
        }
        out
    }

    /// Pop a single record as the consumer, or `None` when empty.
    pub fn try_pop(&self) -> Option<RingRecord> {
        let base = self.base_ptr();
        // SAFETY: Header offsets are 8-byte aligned and live within `total_len()`.
        let write_atomic = unsafe { AtomicU64::from_ptr(base.add(OFF_WRITE_POS).cast::<u64>()) };
        let read_atomic = unsafe { AtomicU64::from_ptr(base.add(OFF_READ_POS).cast::<u64>()) };
        let mask = (self.capacity - 1) as u64;

        let mut rp = read_atomic.load(Ordering::Relaxed);
        let wp = write_atomic.load(Ordering::Acquire);
        loop {
            let available = wp.wrapping_sub(rp) as usize;
            if available == 0 {
                return None;
            }
            let offset = (rp & mask) as usize;
            let tail = self.capacity - offset;
            if tail < RECORD_HEADER_BYTES {
                rp = rp.wrapping_add(tail as u64);
                read_atomic.store(rp, Ordering::Release);
                continue;
            }
            let (type_id, flags, payload_len) = self.read_record_header(offset);
            if flags == FLAG_WRAP_SKIP {
                rp = rp.wrapping_add(tail as u64);
                read_atomic.store(rp, Ordering::Release);
                continue;
            }
            let payload_len = payload_len as usize;
            let record_len = align4(RECORD_HEADER_BYTES.checked_add(payload_len)?);
            if record_len > available || record_len > tail {
                // Corrupted record: advance to `wp` to recover without panicking.
                read_atomic.store(wp, Ordering::Release);
                return None;
            }
            let src_offset = RING_HEADER_BYTES + offset + RECORD_HEADER_BYTES;
            let mut payload = vec![0u8; payload_len];
            // SAFETY: `record_len <= available` and `record_len <= tail` guarantee
            // the producer finished writing this slot before the Acquire load on `wp`.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    base.add(src_offset),
                    payload.as_mut_ptr(),
                    payload_len,
                );
            }
            read_atomic.store(rp.wrapping_add(record_len as u64), Ordering::Release);
            return Some(RingRecord { type_id, payload });
        }
    }

    fn inc_dropped(&self) {
        let base = self.base_ptr();
        // SAFETY: `OFF_DROPPED` is 8-byte aligned and inside the validated header.
        unsafe {
            AtomicU64::from_ptr(base.add(OFF_DROPPED).cast::<u64>())
                .fetch_add(1, Ordering::Relaxed);
        }
    }

    fn write_record_header(&self, offset: usize, type_id: u16, flags: u16, payload_len: u32) {
        let base = self.base_ptr();
        let start = RING_HEADER_BYTES + offset;
        let mut header = [0u8; RECORD_HEADER_BYTES];
        if let Some(dst) = header.get_mut(0..2) {
            dst.copy_from_slice(&type_id.to_le_bytes());
        }
        if let Some(dst) = header.get_mut(2..4) {
            dst.copy_from_slice(&flags.to_le_bytes());
        }
        if let Some(dst) = header.get_mut(4..8) {
            dst.copy_from_slice(&payload_len.to_le_bytes());
        }
        debug_assert!(start + RECORD_HEADER_BYTES <= self.total_len());
        // SAFETY: Caller verified `offset + RECORD_HEADER_BYTES <= capacity`.
        unsafe {
            std::ptr::copy_nonoverlapping(header.as_ptr(), base.add(start), RECORD_HEADER_BYTES);
        }
    }

    fn read_record_header(&self, offset: usize) -> (u16, u16, u32) {
        let base = self.base_ptr();
        let start = RING_HEADER_BYTES + offset;
        let mut header = [0u8; RECORD_HEADER_BYTES];
        // SAFETY: Caller verified `tail >= RECORD_HEADER_BYTES`.
        unsafe {
            std::ptr::copy_nonoverlapping(
                base.add(start),
                header.as_mut_ptr(),
                RECORD_HEADER_BYTES,
            );
        }
        let type_id = u16::from_le_bytes([header[0], header[1]]);
        let flags = u16::from_le_bytes([header[2], header[3]]);
        let payload_len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        (type_id, flags, payload_len)
    }
}

fn validate_capacity(data_capacity: usize) -> Result<(), JvmError> {
    if data_capacity < 64 || !data_capacity.is_power_of_two() {
        return Err(JvmError::Config(format!(
            "ring buffer data capacity ({data_capacity}) must be a power of two >= 64"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{JvmCommand, JvmEvent};
    use uuid::Uuid;

    #[test]
    fn event_and_command_round_trip_and_wrap_around() {
        let ring = RingBuffer::new_owned(128).unwrap();
        let uuid = Uuid::new_v4();
        let event = JvmEvent::PlayerJoin {
            uuid,
            username: "Steve".into(),
        };
        let (tid, payload) = event.encode();

        // Force multiple wrap-arounds across the 128-byte ring.
        for _ in 0..20 {
            assert!(ring.try_push(tid, &payload));
            let rec = ring.try_pop().unwrap();
            assert_eq!(JvmEvent::decode(rec.type_id, &rec.payload).unwrap(), event);
        }
        assert!(ring.try_pop().is_none());
        assert_eq!(ring.dropped_total(), 0);

        let cmd = JvmCommand::Broadcast {
            message: "hi from java".into(),
        };
        let (cid, cpayload) = cmd.encode();
        assert!(ring.try_push(cid, &cpayload));
        let rec = ring.try_pop().unwrap();
        assert_eq!(JvmCommand::decode(rec.type_id, &rec.payload).unwrap(), cmd);
    }

    #[test]
    fn full_ring_drops_instead_of_growing() {
        let ring = RingBuffer::new_owned(64).unwrap();
        let payload = [0x42u8; 20];
        assert!(ring.try_push(1, &payload)); // 28 bytes
        assert!(ring.try_push(1, &payload)); // 56 bytes
        assert!(!ring.try_push(1, &payload)); // full!
        assert_eq!(ring.dropped_total(), 1);
        assert_eq!(ring.drain(10).len(), 2);
        assert!(ring.try_push(1, &payload));
    }
}
