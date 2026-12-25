//! Player chunk view modelled after Valence's `ChunkView`.
//!
//! A view is a circle of chunk positions around a center, ordered by ascending
//! distance from the center. Keeping the view as a value type lets the tick
//! loop compute what to load (`new.diff(old)`) and what to unload
//! (`old.diff(new)`) whenever a player crosses a chunk border or changes
//! view distance.
//!
//! Adapted from valence-rs/valence (`valence_server/src/chunk_view.rs`, MIT).
//! This implementation has no pre-generated lookup table and keeps the
//! configured streaming radius as the true circle radius.

use mc_world::ChunkPos;

/// Maximum view distance accepted by [`ChunkView`].
pub const MAX_VIEW_DISTANCE: u8 = 32;

/// Circular set of visible chunks around a center chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkView {
    center: ChunkPos,
    dist: u8,
}

impl ChunkView {
    /// Create a view centered on `center`, clamping `dist` to `0..=32`.
    #[must_use]
    pub const fn new(center: ChunkPos, dist: u8) -> Self {
        Self {
            center,
            dist: if dist > MAX_VIEW_DISTANCE {
                MAX_VIEW_DISTANCE
            } else {
                dist
            },
        }
    }

    #[must_use]
    pub const fn center(self) -> ChunkPos {
        self.center
    }

    #[must_use]
    pub const fn dist(self) -> u8 {
        self.dist
    }

    /// Whether `pos` falls inside the circular view.
    #[must_use]
    pub fn contains(self, pos: ChunkPos) -> bool {
        let dx = i64::from(pos.x) - i64::from(self.center.x);
        let dz = i64::from(pos.z) - i64::from(self.center.z);
        let radius = i64::from(self.dist);
        dx * dx + dz * dz <= radius * radius
    }

    /// All positions in the view, sorted by distance from the center.
    ///
    /// Ties are broken deterministically by `(dz, dx)` so tests and network
    /// output stay stable across platforms.
    #[must_use]
    pub fn positions(self) -> Vec<ChunkPos> {
        let radius = i64::from(self.dist);
        let radius_sq = radius * radius;
        let mut offsets: Vec<(i64, i64)> = Vec::new();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dz * dz <= radius_sq {
                    offsets.push((dx, dz));
                }
            }
        }
        offsets.sort_by_key(|&(dx, dz)| (dx * dx + dz * dz, dz, dx));
        offsets
            .into_iter()
            .filter_map(|(dx, dz)| {
                let x = self.center.x.checked_add(i32::try_from(dx).ok()?)?;
                let z = self.center.z.checked_add(i32::try_from(dz).ok()?)?;
                Some(ChunkPos { x, z })
            })
            .collect()
    }

    /// Positions in `self` that are not visible in `other`, in load order.
    #[must_use]
    pub fn diff(self, other: Self) -> Vec<ChunkPos> {
        self.positions()
            .into_iter()
            .filter(|&pos| !other.contains(pos))
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn contains_matches_generated_positions() {
        for dist in 0..=5u8 {
            let view = ChunkView::new(ChunkPos { x: 3, z: -2 }, dist);
            let positions: BTreeSet<(i32, i32)> =
                view.positions().into_iter().map(|p| (p.x, p.z)).collect();
            assert_eq!(positions.len(), view.positions().len());
            for z in -10..=10 {
                for x in -10..=10 {
                    let pos = ChunkPos { x: x + 3, z: z - 2 };
                    assert_eq!(view.contains(pos), positions.contains(&(pos.x, pos.z)));
                }
            }
        }
    }

    #[test]
    fn positions_are_sorted_by_distance_center_first() {
        let center = ChunkPos { x: -7, z: 11 };
        let view = ChunkView::new(center, 4);
        let positions = view.positions();
        assert_eq!(positions.first().copied(), Some(center));
        let key = |pos: ChunkPos| {
            let dx = i64::from(pos.x) - i64::from(center.x);
            let dz = i64::from(pos.z) - i64::from(center.z);
            dx * dx + dz * dz
        };
        assert!(positions.windows(2).all(|w| key(w[0]) <= key(w[1])));
        // Circle radius 4 has 49 integer points.
        assert_eq!(positions.len(), 49);
    }

    #[test]
    fn diff_reports_only_newly_visible_chunks() {
        let old = ChunkView::new(ChunkPos { x: 0, z: 0 }, 2);
        let moved = ChunkView::new(ChunkPos { x: 16, z: 0 }, 2);
        let loaded = moved.diff(old);
        let unloaded = old.diff(moved);
        assert!(!loaded.is_empty());
        assert!(!unloaded.is_empty());
        assert!(loaded
            .iter()
            .all(|&pos| moved.contains(pos) && !old.contains(pos)));
        assert!(unloaded
            .iter()
            .all(|&pos| old.contains(pos) && !moved.contains(pos)));
        assert!(old.diff(old).is_empty());
    }

    #[test]
    fn distance_is_clamped() {
        let view = ChunkView::new(ChunkPos { x: 0, z: 0 }, 255);
        assert_eq!(view.dist(), MAX_VIEW_DISTANCE);
    }
}
