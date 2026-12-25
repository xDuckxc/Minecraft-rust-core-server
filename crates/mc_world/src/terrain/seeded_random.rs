//! Seeded random number generator for deterministic terrain generation.
//!
//! Uses a 64-bit LCG (Linear Congruential Generator) matching Minecraft's
//! JavaRandom implementation for deterministic chunk generation.

/// Seeded random number generator.
///
/// Uses a 64-bit LCG matching Minecraft's Random for chunk generation.
/// Same seed produces same sequence across all runs.
#[derive(Debug, Clone, Copy)]
pub struct SeededRandom {
    seed: u64,
}

impl SeededRandom {
    // LCG parameters (from Java's Random)
    const MULTIPLIER: u64 = 0x5DEECE66D;
    const ADDEND: u64 = 0xB;
    const MASK: u64 = (1u64 << 48) - 1;

    /// Create a new random generator with the given seed.
    pub fn new(seed: u64) -> Self {
        Self {
            seed: (seed ^ Self::MULTIPLIER) & Self::MASK,
        }
    }

    /// Generate the next pseudorandom int value.
    pub fn next_int(&mut self) -> i32 {
        self.next_int_bounded(i32::MAX)
    }

    /// Generate the next pseudorandom int in range [0, bound).
    pub fn next_int_bounded(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }

        let mut val = self.next(31);
        let m = bound.saturating_sub(1);

        if (bound & m) == 0 {
            ((bound as i64) * (val as i64) >> 31) as i32
        } else {
            let mut u = val;
            loop {
                val = u % bound;
                if u - val + m >= 0 {
                    break val;
                }
                u = self.next(31);
            }
        }
    }

    /// Generate the next pseudorandom long value.
    pub fn next_long(&mut self) -> i64 {
        ((self.next(32) as i64) << 32) + self.next(32) as i64
    }

    /// Generate the next pseudorandom float value in [0.0, 1.0).
    pub fn next_float(&mut self) -> f32 {
        (self.next(24) as f32) / (1i32 << 24) as f32
    }

    /// Generate the next pseudorandom double value in [0.0, 1.0).
    pub fn next_double(&mut self) -> f64 {
        (((self.next(26) as i64) << 27) + self.next(27) as i64) as f64 / (1i64 << 53) as f64
    }

    /// Internal: generate next `bits` bits of randomness.
    fn next(&mut self, bits: i32) -> i32 {
        self.seed = (self.seed.wrapping_mul(Self::MULTIPLIER).wrapping_add(Self::ADDEND))
            & Self::MASK;
        (self.seed >> (48 - bits)) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_random_is_deterministic() {
        let mut rng1 = SeededRandom::new(12345);
        let mut rng2 = SeededRandom::new(12345);

        for _ in 0..100 {
            assert_eq!(rng1.next_int(), rng2.next_int());
        }
    }

    #[test]
    fn different_seeds_produce_different_sequences() {
        let mut rng1 = SeededRandom::new(12345);
        let mut rng2 = SeededRandom::new(54321);

        let mut equal_count = 0;
        for _ in 0..100 {
            if rng1.next_int() == rng2.next_int() {
                equal_count += 1;
            }
        }

        // Very unlikely that more than a few match by chance
        assert!(equal_count < 5);
    }

    #[test]
    fn next_int_bounded_respects_range() {
        let mut rng = SeededRandom::new(12345);

        for bound in [1, 10, 100, 1000, i32::MAX] {
            for _ in 0..1000 {
                let val = rng.next_int_bounded(bound);
                assert!(val >= 0 && val < bound);
            }
        }
    }

    #[test]
    fn next_float_is_in_range() {
        let mut rng = SeededRandom::new(12345);

        for _ in 0..1000 {
            let val = rng.next_float();
            assert!(val >= 0.0 && val < 1.0);
        }
    }

    #[test]
    fn next_double_is_in_range() {
        let mut rng = SeededRandom::new(12345);

        for _ in 0..1000 {
            let val = rng.next_double();
            assert!(val >= 0.0 && val < 1.0);
        }
    }

    #[test]
    fn next_long_has_good_distribution() {
        let mut rng = SeededRandom::new(12345);

        let mut positive = 0;
        let mut negative = 0;

        for _ in 0..1000 {
            let val = rng.next_long();
            if val > 0 {
                positive += 1;
            } else {
                negative += 1;
            }
        }

        // Should be roughly half and half
        assert!(positive > 400 && positive < 600);
        assert!(negative > 400 && negative < 600);
    }
}
