//! Thread-safe, byte-bounded LRU cache for decoded chunk payloads.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::{CacheError, ChunkData};

/// Absolute chunk coordinates used as the cache key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

/// Read-only cache entry metadata and chunk bytes.
#[derive(Debug, Clone)]
pub struct ChunkCacheEntry {
    pub data: Arc<ChunkData>,
    pub last_access_tick: u64,
    pub player_tickets: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkCacheStats {
    pub entries: usize,
    pub used_bytes: usize,
    pub capacity_bytes: usize,
}

#[derive(Debug)]
struct StoredChunk {
    data: Arc<ChunkData>,
    bytes: usize,
    last_access_tick: u64,
    player_tickets: u32,
}

#[derive(Debug)]
struct Inner {
    entries: HashMap<ChunkPos, StoredChunk>,
    used_bytes: usize,
}

/// Bounded chunk cache. Its mutex is held only for map/LRU bookkeeping;
/// expensive chunk I/O and decoding must happen before `insert`.
#[derive(Debug)]
pub struct ChunkCache {
    capacity_bytes: usize,
    inner: Mutex<Inner>,
}

impl ChunkCache {
    pub fn new(capacity_bytes: usize) -> Result<Self, CacheError> {
        if capacity_bytes == 0 {
            return Err(CacheError::ZeroCapacity);
        }
        Ok(Self {
            capacity_bytes,
            inner: Mutex::new(Inner {
                entries: HashMap::new(),
                used_bytes: 0,
            }),
        })
    }

    /// Insert or replace a decoded chunk, then evict un-ticketed LRU entries
    /// until the byte budget is satisfied. Returns evicted positions.
    pub fn insert(
        &self,
        pos: ChunkPos,
        data: Arc<ChunkData>,
        tick: u64,
    ) -> Result<Vec<ChunkPos>, CacheError> {
        let bytes = data.nbt.len();
        if bytes > self.capacity_bytes {
            return Err(CacheError::EntryTooLarge {
                size: bytes,
                capacity: self.capacity_bytes,
            });
        }
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(old) = inner.entries.remove(&pos) {
            inner.used_bytes = inner.used_bytes.saturating_sub(old.bytes);
        }
        inner.used_bytes = inner.used_bytes.saturating_add(bytes);
        inner.entries.insert(
            pos,
            StoredChunk {
                data,
                bytes,
                last_access_tick: tick,
                player_tickets: 0,
            },
        );
        Self::evict_locked(&mut inner, self.capacity_bytes)
    }

    pub fn get(&self, pos: ChunkPos, tick: u64) -> Option<ChunkCacheEntry> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entry = inner.entries.get_mut(&pos)?;
        entry.last_access_tick = tick;
        Some(ChunkCacheEntry {
            data: Arc::clone(&entry.data),
            last_access_tick: entry.last_access_tick,
            player_tickets: entry.player_tickets,
        })
    }

    pub fn add_player_ticket(&self, pos: ChunkPos) -> bool {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(entry) = inner.entries.get_mut(&pos) else {
            return false;
        };
        entry.player_tickets = entry.player_tickets.saturating_add(1);
        true
    }

    /// Remove one ticket, returning false when no entry/ticket exists.
    pub fn remove_player_ticket(&self, pos: ChunkPos) -> bool {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(entry) = inner.entries.get_mut(&pos) else {
            return false;
        };
        if entry.player_tickets == 0 {
            return false;
        }
        entry.player_tickets -= 1;
        true
    }

    pub fn evict_to_budget(&self) -> Vec<ChunkPos> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Self::evict_locked(&mut inner, self.capacity_bytes).unwrap_or_default()
    }

    /// Evict un-ticketed LRU entries until the used byte count is at most
    /// `target_bytes` (emergency memory pressure). Ticketed chunks are kept.
    pub fn evict_unticketed_to(&self, target_bytes: usize) -> Vec<ChunkPos> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Self::evict_locked(&mut inner, target_bytes).unwrap_or_default()
    }

    /// Remove every chunk whose position is not in `keep` (standby cleanup).
    /// Returns the removed entries' data so dirty payloads can be flushed.
    pub fn evict_except(&self, keep: &[ChunkPos]) -> Vec<(ChunkPos, Arc<ChunkData>)> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut removed_positions: Vec<ChunkPos> = inner
            .entries
            .keys()
            .copied()
            .filter(|pos| !keep.contains(pos))
            .collect();
        removed_positions.sort_by_key(|pos| (pos.x, pos.z));
        let mut removed = Vec::with_capacity(removed_positions.len());
        for pos in removed_positions {
            if let Some(entry) = inner.entries.remove(&pos) {
                inner.used_bytes = inner.used_bytes.saturating_sub(entry.bytes);
                removed.push((pos, entry.data));
            }
        }
        removed
    }

    /// Borrow cached chunk data without updating its access tick.
    #[must_use]
    pub fn peek(&self, pos: ChunkPos) -> Option<Arc<ChunkData>> {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.entries.get(&pos).map(|entry| Arc::clone(&entry.data))
    }

    pub fn stats(&self) -> ChunkCacheStats {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        ChunkCacheStats {
            entries: inner.entries.len(),
            used_bytes: inner.used_bytes,
            capacity_bytes: self.capacity_bytes,
        }
    }

    fn evict_locked(inner: &mut Inner, capacity: usize) -> Result<Vec<ChunkPos>, CacheError> {
        let mut evicted = Vec::new();
        while inner.used_bytes > capacity {
            let candidate = inner
                .entries
                .iter()
                .filter(|(_, entry)| entry.player_tickets == 0)
                .min_by_key(|(_, entry)| entry.last_access_tick)
                .map(|(pos, _)| *pos);
            let Some(pos) = candidate else {
                break;
            };
            if let Some(entry) = inner.entries.remove(&pos) {
                inner.used_bytes = inner.used_bytes.saturating_sub(entry.bytes);
                evicted.push(pos);
            }
        }
        Ok(evicted)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::ChunkCompression;

    fn chunk(bytes: usize) -> Arc<ChunkData> {
        Arc::new(ChunkData {
            compression: ChunkCompression::None,
            nbt: vec![0; bytes],
        })
    }

    #[test]
    fn lru_evicts_un_ticketed_chunks_by_byte_budget() {
        let cache = ChunkCache::new(10).unwrap();
        let a = ChunkPos { x: 0, z: 0 };
        let b = ChunkPos { x: 1, z: 0 };
        let c = ChunkPos { x: 2, z: 0 };
        assert!(cache.insert(a, chunk(5), 1).unwrap().is_empty());
        assert!(cache.insert(b, chunk(5), 2).unwrap().is_empty());
        assert_eq!(cache.insert(c, chunk(5), 3).unwrap(), vec![a]);
        assert!(cache.get(a, 4).is_none());
        assert_eq!(cache.stats().used_bytes, 10);
    }

    #[test]
    fn emergency_eviction_and_standby_cleanup_respect_targets() {
        let cache = ChunkCache::new(100).unwrap();
        let positions: Vec<ChunkPos> = (0..4).map(|x| ChunkPos { x, z: 0 }).collect();
        for (i, pos) in positions.iter().enumerate() {
            cache.insert(*pos, chunk(25), i as u64).unwrap();
        }
        // Shrink to 75 bytes: evicts the least recently accessed chunk only.
        assert_eq!(cache.evict_unticketed_to(75), vec![positions[0]]);
        assert_eq!(cache.stats().used_bytes, 75);
        assert_eq!(cache.peek(positions[0]), None);
        assert_eq!(cache.peek(positions[1]).unwrap().nbt.len(), 25);

        // Standby cleanup keeps only the spawn chunk and returns removed data.
        let removed = cache.evict_except(&[positions[1]]);
        assert_eq!(removed.len(), 2);
        assert!(removed
            .iter()
            .all(|(pos, data)| *pos != positions[1] && data.nbt.len() == 25));
        assert_eq!(cache.stats().entries, 1);
        assert_eq!(cache.stats().used_bytes, 25);
        // `peek` does not advance the LRU tick.
        assert_eq!(cache.peek(positions[1]).unwrap().nbt.len(), 25);
        assert_eq!(cache.get(positions[1], 99).unwrap().last_access_tick, 99);
    }

    #[test]
    fn tickets_protect_chunks_and_metadata_tracks_access() {
        let cache = ChunkCache::new(10).unwrap();
        let a = ChunkPos { x: 0, z: 0 };
        let b = ChunkPos { x: 1, z: 0 };
        cache.insert(a, chunk(6), 1).unwrap();
        assert!(cache.add_player_ticket(a));
        // The new, un-ticketed chunk is the only evictable candidate; `a`
        // remains resident even though it was accessed earlier.
        assert_eq!(cache.insert(b, chunk(6), 2).unwrap(), vec![b]);
        assert_eq!(cache.stats().used_bytes, 6);
        assert!(cache.remove_player_ticket(a));
        assert!(cache.evict_to_budget().is_empty());
        assert_eq!(cache.get(a, 9).unwrap().last_access_tick, 9);
    }
}
