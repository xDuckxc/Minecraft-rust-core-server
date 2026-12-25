//! Bit-packed paletted container for one 16×16×16 chunk section.

use crate::error::ContainerError;

/// Number of entries in a 16×16×16 section.
pub const SECTION_VOLUME: usize = 4096;
/// Minimum bits per entry for indirect palettes (vanilla).
pub const MIN_INDIRECT_BITS: u8 = 4;
/// Maximum bits per entry for indirect palettes (256 palette slots).
pub const MAX_INDIRECT_BITS: u8 = 8;
/// Bits per entry when storing global block-state ids directly (vanilla 1.16+).
pub const DIRECT_BITS: u8 = 15;
/// Largest block-state id representable in direct mode.
pub const MAX_BLOCK_STATE_ID: u32 = (1 << DIRECT_BITS) - 1;

const SIDE: u8 = 16;
const PALETTE_CAPACITY_LIMIT: usize = 1 << MAX_INDIRECT_BITS;

/// Vanilla section index: `(y << 8) | (z << 4) | x`, with `x` fastest.
#[must_use]
pub const fn local_index(x: u8, y: u8, z: u8) -> Option<usize> {
    if x >= SIDE || y >= SIDE || z >= SIDE {
        return None;
    }
    Some(((y as usize) << 8) | ((z as usize) << 4) | (x as usize))
}

#[inline]
fn packed_len(bits: u8) -> usize {
    (SECTION_VOLUME * bits as usize).div_ceil(64)
}

#[inline]
fn read_packed(data: &[u64], bits: u8, index: usize) -> u32 {
    let bit_index = index * bits as usize;
    let word = bit_index / 64;
    let offset = bit_index % 64;
    let first = u128::from(data.get(word).copied().unwrap_or(0));
    let second = u128::from(data.get(word.saturating_add(1)).copied().unwrap_or(0));
    let window = first | (second << 64);
    let mask = (1u128 << bits) - 1;
    ((window >> offset) & mask) as u32
}

#[inline]
fn write_packed(data: &mut [u64], bits: u8, index: usize, value: u32) {
    let bit_index = index * bits as usize;
    let word = bit_index / 64;
    let offset = bit_index % 64;
    let mask = (1u128 << bits) - 1;
    let value = u128::from(value) & mask;

    let first = u128::from(data.get(word).copied().unwrap_or(0));
    let second = u128::from(data.get(word.saturating_add(1)).copied().unwrap_or(0));
    let window = first | (second << 64);
    let updated = (window & !(mask << offset)) | (value << offset);

    if let Some(slot) = data.get_mut(word) {
        *slot = updated as u64;
    }
    if offset + bits as usize > 64 {
        if let Some(slot) = data.get_mut(word.saturating_add(1)) {
            *slot = (updated >> 64) as u64;
        }
    }
}

fn repack(old_data: &[u64], old_bits: u8, new_bits: u8) -> Vec<u64> {
    let mut new_data = vec![0u64; packed_len(new_bits)];
    for index in 0..SECTION_VOLUME {
        let value = read_packed(old_data, old_bits, index);
        write_packed(&mut new_data, new_bits, index, value);
    }
    new_data
}

fn bits_for_palette_len(len: usize) -> u8 {
    let mut bits = MIN_INDIRECT_BITS;
    while bits < MAX_INDIRECT_BITS && (1usize << bits) < len {
        bits += 1;
    }
    bits
}

/// Non-uniform storage: either an indirect palette (4–8 bits) or direct (15 bits).
#[derive(Debug, Clone, PartialEq, Eq)]
struct PackedStorage {
    /// Empty in direct mode.
    palette: Vec<u32>,
    bits_per_entry: u8,
    data: Vec<u64>,
}

impl PackedStorage {
    #[inline]
    fn is_direct(&self) -> bool {
        self.bits_per_entry == DIRECT_BITS
    }

    #[inline]
    fn get(&self, index: usize) -> u32 {
        let raw = read_packed(&self.data, self.bits_per_entry, index);
        if self.is_direct() {
            raw
        } else {
            self.palette.get(raw as usize).copied().unwrap_or(0)
        }
    }

    fn set(&mut self, index: usize, value: u32) -> Result<(), ContainerError> {
        if value > MAX_BLOCK_STATE_ID {
            return Err(ContainerError::ValueOutOfRange {
                value,
                max: MAX_BLOCK_STATE_ID,
            });
        }

        if self.is_direct() {
            write_packed(&mut self.data, DIRECT_BITS, index, value);
            return Ok(());
        }

        if let Some(palette_index) = self.palette.iter().position(|&entry| entry == value) {
            write_packed(
                &mut self.data,
                self.bits_per_entry,
                index,
                palette_index as u32,
            );
            return Ok(());
        }

        let capacity = 1usize << self.bits_per_entry;
        if self.palette.len() < capacity {
            let palette_index = self.palette.len() as u32;
            self.palette.push(value);
            write_packed(&mut self.data, self.bits_per_entry, index, palette_index);
            return Ok(());
        }

        if self.bits_per_entry < MAX_INDIRECT_BITS {
            let new_bits = self.bits_per_entry + 1;
            let new_data = repack(&self.data, self.bits_per_entry, new_bits);
            let palette_index = self.palette.len() as u32;
            self.palette.push(value);
            self.bits_per_entry = new_bits;
            self.data = new_data;
            write_packed(&mut self.data, new_bits, index, palette_index);
            return Ok(());
        }

        // Palette is full at 8 bits (256 entries): switch to direct 15-bit storage.
        let old_bits = self.bits_per_entry;
        let old_data = std::mem::take(&mut self.data);
        let old_palette = std::mem::take(&mut self.palette);
        let mut new_data = vec![0u64; packed_len(DIRECT_BITS)];
        for slot in 0..SECTION_VOLUME {
            let palette_index = read_packed(&old_data, old_bits, slot) as usize;
            let resolved = old_palette.get(palette_index).copied().unwrap_or(0);
            write_packed(&mut new_data, DIRECT_BITS, slot, resolved);
        }
        write_packed(&mut new_data, DIRECT_BITS, index, value);
        self.bits_per_entry = DIRECT_BITS;
        self.data = new_data;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Storage {
    Single(u32),
    Packed(Box<PackedStorage>),
}

/// Paletted block-state storage for a 16×16×16 section (4096 entries).
///
/// A uniform section is a single `u32` with no heap allocation; the whole type
/// is 16 bytes on 64-bit targets (requirement: `< 64` bytes for empty/uniform).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PalettedContainer {
    storage: Storage,
}

impl Default for PalettedContainer {
    fn default() -> Self {
        Self::empty()
    }
}

impl PalettedContainer {
    /// Uniform section filled with block state `0` (air).
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            storage: Storage::Single(0),
        }
    }

    /// Uniform section filled with `value` (no heap allocation).
    #[must_use]
    pub const fn uniform(value: u32) -> Self {
        Self {
            storage: Storage::Single(value),
        }
    }

    /// Reset to a uniform section, releasing any packed storage.
    pub fn fill(&mut self, value: u32) {
        self.storage = Storage::Single(value);
    }

    /// `true` when the section is stored as a single uniform value.
    #[must_use]
    pub const fn is_uniform(&self) -> bool {
        matches!(self.storage, Storage::Single(_))
    }

    /// The uniform value, if the section is uniform.
    #[must_use]
    pub const fn uniform_value(&self) -> Option<u32> {
        match self.storage {
            Storage::Single(value) => Some(value),
            Storage::Packed(_) => None,
        }
    }

    /// Bits per entry in packed storage (`0` for uniform, `4..=8` indirect, `15` direct).
    #[must_use]
    pub fn bits_per_entry(&self) -> u8 {
        match &self.storage {
            Storage::Single(_) => 0,
            Storage::Packed(packed) => packed.bits_per_entry,
        }
    }

    /// Indirect palette entries, or `None` for uniform/direct storage.
    #[must_use]
    pub fn palette(&self) -> Option<&[u32]> {
        match &self.storage {
            Storage::Packed(packed) if !packed.is_direct() => Some(&packed.palette),
            _ => None,
        }
    }

    /// Number of palette slots (`1` for uniform, `0` for direct).
    #[must_use]
    pub fn palette_len(&self) -> usize {
        match &self.storage {
            Storage::Single(_) => 1,
            Storage::Packed(packed) if packed.is_direct() => 0,
            Storage::Packed(packed) => packed.palette.len(),
        }
    }

    /// Packed `u64` words (empty for uniform storage).
    #[must_use]
    pub fn packed_data(&self) -> &[u64] {
        match &self.storage {
            Storage::Single(_) => &[],
            Storage::Packed(packed) => &packed.data,
        }
    }

    /// Heap bytes owned by this container (approximate capacity accounting).
    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        match &self.storage {
            Storage::Single(_) => 0,
            Storage::Packed(packed) => {
                std::mem::size_of::<PackedStorage>()
                    + packed.palette.capacity() * std::mem::size_of::<u32>()
                    + packed.data.capacity() * std::mem::size_of::<u64>()
            }
        }
    }

    /// Read the block state at `index` (`0..4096`), or `None` if out of range.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<u32> {
        if index >= SECTION_VOLUME {
            return None;
        }
        Some(match &self.storage {
            Storage::Single(value) => *value,
            Storage::Packed(packed) => packed.get(index),
        })
    }

    /// Set the block state at `index` (`0..4096`).
    ///
    /// Grows the palette as needed and transparently switches from a uniform
    /// section → 4-bit palette → wider palettes (5–8 bits) → direct 15-bit.
    pub fn set(&mut self, index: usize, value: u32) -> Result<(), ContainerError> {
        if index >= SECTION_VOLUME {
            return Err(ContainerError::IndexOutOfRange { index });
        }
        match &mut self.storage {
            Storage::Single(current) => {
                let current = *current;
                if current == value {
                    return Ok(());
                }
                if value > MAX_BLOCK_STATE_ID {
                    return Err(ContainerError::ValueOutOfRange {
                        value,
                        max: MAX_BLOCK_STATE_ID,
                    });
                }
                if current > MAX_BLOCK_STATE_ID {
                    return Err(ContainerError::ValueOutOfRange {
                        value: current,
                        max: MAX_BLOCK_STATE_ID,
                    });
                }
                let bits = MIN_INDIRECT_BITS;
                let mut data = vec![0u64; packed_len(bits)];
                // Index 0 is the old uniform value; slot `index` becomes palette entry 1.
                write_packed(&mut data, bits, index, 1);
                self.storage = Storage::Packed(Box::new(PackedStorage {
                    palette: vec![current, value],
                    bits_per_entry: bits,
                    data,
                }));
                Ok(())
            }
            Storage::Packed(packed) => packed.set(index, value),
        }
    }

    /// Drop unused palette entries, shrink bit width and collapse to uniform
    /// storage when possible. Call during batched maintenance, not per block.
    pub fn compact(&mut self) {
        let Storage::Packed(packed) = &self.storage else {
            return;
        };

        let mut values: Vec<u32> = Vec::new();
        let mut more_than_256 = false;
        for index in 0..SECTION_VOLUME {
            let value = packed.get(index);
            if !values.contains(&value) {
                if values.len() == PALETTE_CAPACITY_LIMIT {
                    more_than_256 = true;
                    break;
                }
                values.push(value);
            }
        }

        if !more_than_256 && values.len() == 1 {
            if let Some(&value) = values.first() {
                self.storage = Storage::Single(value);
            }
            return;
        }

        if more_than_256 {
            if packed.is_direct() && packed.palette.is_empty() {
                return;
            }
            let mut data = vec![0u64; packed_len(DIRECT_BITS)];
            for index in 0..SECTION_VOLUME {
                write_packed(&mut data, DIRECT_BITS, index, packed.get(index));
            }
            self.storage = Storage::Packed(Box::new(PackedStorage {
                palette: Vec::new(),
                bits_per_entry: DIRECT_BITS,
                data,
            }));
            return;
        }

        let new_bits = bits_for_palette_len(values.len());
        if !packed.is_direct() && packed.bits_per_entry == new_bits && packed.palette == values {
            return;
        }
        let mut data = vec![0u64; packed_len(new_bits)];
        for index in 0..SECTION_VOLUME {
            let value = packed.get(index);
            if let Some(palette_index) = values.iter().position(|&entry| entry == value) {
                write_packed(&mut data, new_bits, index, palette_index as u32);
            }
        }
        self.storage = Storage::Packed(Box::new(PackedStorage {
            palette: values,
            bits_per_entry: new_bits,
            data,
        }));
    }

    /// Materialize all 4096 entries (mainly for tests, debugging and serialization).
    #[must_use]
    pub fn to_vec(&self) -> Vec<u32> {
        (0..SECTION_VOLUME)
            .map(|index| self.get(index).unwrap_or(0))
            .collect()
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::needless_range_loop
)]
mod tests {
    use super::*;

    #[test]
    fn uniform_section_is_small_and_heap_free() {
        assert!(std::mem::size_of::<PalettedContainer>() < 64);
        let container = PalettedContainer::empty();
        assert!(container.is_uniform());
        assert_eq!(container.uniform_value(), Some(0));
        assert_eq!(container.bits_per_entry(), 0);
        assert_eq!(container.packed_data().len(), 0);
        assert_eq!(container.heap_bytes(), 0);
        assert!(container.palette().is_none());
        assert_eq!(container.palette_len(), 1);
        assert!(container.to_vec().iter().all(|&v| v == 0));

        let stone = PalettedContainer::uniform(1);
        assert_eq!(stone.get(4095), Some(1));
        assert_eq!(stone.heap_bytes(), 0);
    }

    #[test]
    fn local_index_matches_vanilla_order() {
        assert_eq!(local_index(0, 0, 0), Some(0));
        assert_eq!(local_index(1, 0, 0), Some(1));
        assert_eq!(local_index(0, 0, 1), Some(16));
        assert_eq!(local_index(0, 1, 0), Some(256));
        assert_eq!(local_index(15, 15, 15), Some(4095));
        assert_eq!(local_index(16, 0, 0), None);
        assert_eq!(local_index(0, 16, 0), None);
        assert_eq!(local_index(0, 0, 16), None);
    }

    #[test]
    fn single_deviation_creates_four_bit_palette() {
        let mut container = PalettedContainer::empty();
        container.set(42, 7).unwrap();
        assert!(!container.is_uniform());
        assert_eq!(container.bits_per_entry(), 4);
        assert_eq!(container.palette(), Some(&[0u32, 7][..]));
        assert_eq!(container.packed_data().len(), 256);
        assert_eq!(
            container.heap_bytes(),
            2048 + std::mem::size_of::<PackedStorage>() + 2 * std::mem::size_of::<u32>()
        );
        assert_eq!(container.get(42), Some(7));
        assert_eq!(container.get(0), Some(0));
        assert_eq!(container.get(4095), Some(0));
    }

    #[test]
    fn palette_widens_when_full_and_preserves_data() {
        let mut container = PalettedContainer::empty();
        // Palette: [0, 1, 2, ..., 15] fills all 16 slots at 4 bits.
        for i in 0..15 {
            container.set(i, i as u32 + 1).unwrap();
        }
        assert_eq!(container.bits_per_entry(), 4);
        assert_eq!(container.palette_len(), 16);
        assert_eq!(container.packed_data().len(), 256);

        // 17th distinct value forces 5 bits and repacks existing entries.
        container.set(100, 16).unwrap();
        assert_eq!(container.bits_per_entry(), 5);
        assert_eq!(container.palette_len(), 17);
        assert_eq!(container.packed_data().len(), 320);
        for i in 0..15 {
            assert_eq!(container.get(i), Some(i as u32 + 1));
        }
        assert_eq!(container.get(100), Some(16));
        assert_eq!(container.get(15), Some(0));
    }

    #[test]
    fn palette_grows_through_all_widths_to_direct() {
        let mut container = PalettedContainer::empty();
        // 256 distinct values total (0 + 1..=255) fit at 8 bits.
        for i in 0..255 {
            container.set(i, i as u32 + 1).unwrap();
        }
        assert_eq!(container.bits_per_entry(), 8);
        assert_eq!(container.palette_len(), 256);
        assert!(container.palette().is_some());
        assert_eq!(container.packed_data().len(), 512);

        // The 257th distinct value switches to direct 15-bit storage.
        container.set(500, 1000).unwrap();
        assert_eq!(container.bits_per_entry(), DIRECT_BITS);
        assert!(container.palette().is_none());
        assert_eq!(container.palette_len(), 0);
        assert_eq!(container.packed_data().len(), 960);
        for i in 0..255 {
            assert_eq!(container.get(i), Some(i as u32 + 1));
        }
        assert_eq!(container.get(500), Some(1000));
        assert_eq!(container.get(255), Some(0));
    }

    #[test]
    fn randomized_edits_match_flat_reference_across_all_widths() {
        for &value_space in &[3u32, 20, 200, 400] {
            let mut container = PalettedContainer::empty();
            let mut reference = vec![0u32; SECTION_VOLUME];
            let mut state = 0x1234_5678u32;
            for step in 0..6000 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let index = (state as usize) % SECTION_VOLUME;
                let value = ((state >> 16) % value_space) + 1;
                container.set(index, value).unwrap();
                reference[index] = value;
                if step % 500 == 0 {
                    for i in 0..SECTION_VOLUME {
                        assert_eq!(container.get(i), Some(reference[i]));
                    }
                }
            }
            for i in 0..SECTION_VOLUME {
                assert_eq!(container.get(i), Some(reference[i]), "space {value_space}");
            }
            if value_space > 256 {
                assert_eq!(container.bits_per_entry(), DIRECT_BITS);
            }
            container.compact();
            for i in 0..SECTION_VOLUME {
                assert_eq!(container.get(i), Some(reference[i]), "after compact");
            }
        }
    }

    #[test]
    fn compact_collapses_uniform_and_shrinks_palette() {
        let mut container = PalettedContainer::empty();
        container.set(1, 5).unwrap();
        assert_eq!(container.bits_per_entry(), 4);

        // Set it back: section is uniform again after compact.
        container.set(1, 0).unwrap();
        container.compact();
        assert!(container.is_uniform());
        assert_eq!(container.uniform_value(), Some(0));
        assert_eq!(container.heap_bytes(), 0);

        // Fill 300 distinct values to reach direct mode, then compact can only
        // shrink when fewer than 257 distinct values remain.
        for i in 0..300 {
            container.set(i, i as u32 + 1).unwrap();
        }
        assert_eq!(container.bits_per_entry(), DIRECT_BITS);
        container.compact();
        assert_eq!(container.bits_per_entry(), DIRECT_BITS);

        for i in 100..300 {
            container.set(i, 1).unwrap();
        }
        container.compact();
        assert_eq!(container.palette_len(), 101); // 0, 1..=100
        assert_eq!(container.bits_per_entry(), 7);
        for i in 0..100 {
            assert_eq!(container.get(i), Some(i as u32 + 1));
        }
        for i in 100..300 {
            assert_eq!(container.get(i), Some(1));
        }
    }

    #[test]
    fn fill_resets_to_uniform_and_releases_storage() {
        let mut container = PalettedContainer::empty();
        for i in 0..300 {
            container.set(i, i as u32 + 1).unwrap();
        }
        assert!(container.heap_bytes() > 0);
        container.fill(9);
        assert!(container.is_uniform());
        assert_eq!(container.heap_bytes(), 0);
        assert_eq!(container.get(123), Some(9));
    }

    #[test]
    fn bounds_and_value_range_are_checked() {
        let mut container = PalettedContainer::empty();
        assert_eq!(container.get(SECTION_VOLUME), None);
        assert_eq!(
            container.set(SECTION_VOLUME, 1),
            Err(ContainerError::IndexOutOfRange {
                index: SECTION_VOLUME
            })
        );
        assert_eq!(
            container.set(0, u32::MAX),
            Err(ContainerError::ValueOutOfRange {
                value: u32::MAX,
                max: MAX_BLOCK_STATE_ID
            })
        );
        // A uniform container may hold a large opaque value, but cannot be
        // mutated into packed storage without exceeding the direct limit.
        let mut big = PalettedContainer::uniform(40_000);
        assert_eq!(big.get(0), Some(40_000));
        assert_eq!(
            big.set(0, 1),
            Err(ContainerError::ValueOutOfRange {
                value: 40_000,
                max: MAX_BLOCK_STATE_ID
            })
        );
        assert_eq!(big.uniform_value(), Some(40_000));
    }

    #[test]
    fn bit_packing_crosses_word_boundaries_exactly() {
        // At 5 bits, entry 12 spans bits 60..65 (crosses the first u64 boundary).
        let mut container = PalettedContainer::empty();
        for i in 0..17u32 {
            container.set(i as usize, i + 1).unwrap();
        }
        assert_eq!(container.bits_per_entry(), 5);
        container.set(12, 31).unwrap();
        assert_eq!(container.get(12), Some(31));
        let mut all = vec![0u32; SECTION_VOLUME];
        for i in 0..17 {
            all[i] = i as u32 + 1;
        }
        all[12] = 31;
        for (i, expected) in all.iter().enumerate() {
            assert_eq!(container.get(i), Some(*expected), "entry {i}");
        }
    }
}
