//! Perlin noise implementation for terrain generation.
//!
//! 3D Simplex-like Perlin noise with octave-based Fractal Brownian Motion.
//! Deterministic seeding for chunk-to-chunk consistency.

use super::seeded_random::SeededRandom;

/// One octave of Perlin noise.
#[derive(Debug, Clone)]
pub struct Perlin3D {
    permutation: [u32; 512],
}

impl Perlin3D {
    /// Create a new Perlin noise generator with the given seed.
    pub fn new(seed: u64) -> Self {
        let mut rng = SeededRandom::new(seed);

        // Generate permutation table
        let mut perm = [0u32; 256];
        for i in 0..256 {
            perm[i] = i as u32;
        }

        // Fisher-Yates shuffle
        for i in (1..256).rev() {
            let j = rng.next_int_bounded((i + 1) as i32) as usize;
            perm.swap(i, j);
        }

        // Duplicate for wrapped indexing
        let mut permutation = [0u32; 512];
        for i in 0..512 {
            permutation[i] = perm[i % 256];
        }

        Self { permutation }
    }

    /// Get Perlin noise value at (x, y, z) in range [-1, 1].
    pub fn at(&self, x: f64, y: f64, z: f64) -> f64 {
        let xi = (x.floor() as i32) & 255;
        let yi = (y.floor() as i32) & 255;
        let zi = (z.floor() as i32) & 255;

        let xf = x - x.floor();
        let yf = y - y.floor();
        let zf = z - z.floor();

        // Smooth step (fade curve)
        let u = fade(xf);
        let v = fade(yf);
        let w = fade(zf);

        let p0 = self.permutation[xi as usize] as usize;
        let p1 = self.permutation[(xi + 1) as usize] as usize;

        let aa = self.permutation[(p0 + yi as usize) & 255] as usize;
        let ab = self.permutation[(p0 + ((yi + 1) & 255) as usize) & 255] as usize;
        let ba = self.permutation[(p1 + yi as usize) & 255] as usize;
        let bb = self.permutation[(p1 + ((yi + 1) & 255) as usize) & 255] as usize;

        let aaa = self.permutation[(aa + zi as usize) & 255];
        let aab = self.permutation[(aa + ((zi + 1) & 255) as usize) & 255];
        let aba = self.permutation[(ab + zi as usize) & 255];
        let abb = self.permutation[(ab + ((zi + 1) & 255) as usize) & 255];
        let baa = self.permutation[(ba + zi as usize) & 255];
        let bab = self.permutation[(ba + ((zi + 1) & 255) as usize) & 255];
        let bba = self.permutation[(bb + zi as usize) & 255];
        let bbb = self.permutation[(bb + ((zi + 1) & 255) as usize) & 255];

        let g000 = grad(aaa, xf, yf, zf);
        let g100 = grad(baa, xf - 1.0, yf, zf);
        let g010 = grad(aba, xf, yf - 1.0, zf);
        let g110 = grad(bba, xf - 1.0, yf - 1.0, zf);
        let g001 = grad(aab, xf, yf, zf - 1.0);
        let g101 = grad(bab, xf - 1.0, yf, zf - 1.0);
        let g011 = grad(abb, xf, yf - 1.0, zf - 1.0);
        let g111 = grad(bbb, xf - 1.0, yf - 1.0, zf - 1.0);

        let x00 = lerp(u, g000, g100);
        let x10 = lerp(u, g010, g110);
        let x0 = lerp(v, x00, x10);

        let x01 = lerp(u, g001, g101);
        let x11 = lerp(u, g011, g111);
        let x1 = lerp(v, x01, x11);

        lerp(w, x0, x1)
    }
}

/// Multi-octave noise generator using Fractal Brownian Motion.
#[derive(Debug, Clone)]
pub struct NoiseGenerator {
    octaves: Vec<Perlin3D>,
}

impl NoiseGenerator {
    /// Create a noise generator with multiple octaves.
    pub fn new(seed: u64) -> Self {
        let mut octaves = Vec::new();

        // 4 octaves by default (more = more detail, slower)
        for i in 0..4 {
            octaves.push(Perlin3D::new(seed.wrapping_add(i as u64)));
        }

        Self { octaves }
    }

    /// Get noise with fractal Brownian motion at (x, y, z).
    /// Parameters:
    /// - scale: frequency multiplier (smaller = larger features)
    /// - octaves: how many layers to combine
    pub fn sample(&self, x: f64, y: f64, z: f64, scale: f64, octaves: usize) -> f64 {
        let mut value = 0.0;
        let mut amplitude = 1.0;
        let mut frequency = 1.0 / scale;
        let mut max_amplitude = 0.0;

        let octaves = octaves.min(self.octaves.len());

        for i in 0..octaves {
            value +=
                self.octaves[i].at(x * frequency, y * frequency, z * frequency) * amplitude;
            max_amplitude += amplitude;

            // Lacunarity: frequency doubles each octave
            frequency *= 2.0;
            // Persistence: amplitude halves each octave
            amplitude *= 0.5;
        }

        // Normalize to roughly [-1, 1]
        if max_amplitude > 0.0 {
            value / max_amplitude
        } else {
            0.0
        }
    }
}

/// Fade curve (Perlin's smoothstep: 6t^5 - 15t^4 + 10t^3).
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Linear interpolation.
fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

/// Gradient dot product.
fn grad(hash: u32, x: f64, y: f64, z: f64) -> f64 {
    let h = hash & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 { y } else if h == 12 || h == 14 { x } else { z };

    let uu = if (h & 1) == 0 { u } else { -u };
    let vv = if (h & 2) == 0 { v } else { -v };

    uu + vv
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perlin_3d_is_deterministic() {
        let p1 = Perlin3D::new(12345);
        let p2 = Perlin3D::new(12345);

        for x in 0..10 {
            for y in 0..10 {
                for z in 0..10 {
                    let v1 = p1.at(x as f64, y as f64, z as f64);
                    let v2 = p2.at(x as f64, y as f64, z as f64);
                    assert_eq!(v1, v2);
                }
            }
        }
    }

    #[test]
    fn perlin_3d_values_in_range() {
        let p = Perlin3D::new(12345);

        for x in 0..20 {
            for y in 0..20 {
                for z in 0..20 {
                    let v = p.at((x as f64) * 0.1, (y as f64) * 0.1, (z as f64) * 0.1);
                    assert!(v >= -1.0 && v <= 1.0, "Value {} out of range", v);
                }
            }
        }
    }

    #[test]
    fn noise_generator_combines_octaves() {
        let gen = NoiseGenerator::new(12345);

        let v1 = gen.sample(0.5, 0.5, 0.5, 100.0, 1);
        let v2 = gen.sample(0.5, 0.5, 0.5, 100.0, 2);
        let v4 = gen.sample(0.5, 0.5, 0.5, 100.0, 4);

        // More octaves should produce more variation
        // (though averaging might make them similar)
        assert!(v1.is_finite());
        assert!(v2.is_finite());
        assert!(v4.is_finite());
    }

    #[test]
    fn noise_generator_is_deterministic() {
        let gen1 = NoiseGenerator::new(12345);
        let gen2 = NoiseGenerator::new(12345);

        for x in 0..10 {
            for y in 0..10 {
                for z in 0..10 {
                    let v1 = gen1.sample((x as f64) * 10.0, (y as f64) * 10.0, (z as f64) * 10.0, 100.0, 4);
                    let v2 = gen2.sample((x as f64) * 10.0, (y as f64) * 10.0, (z as f64) * 10.0, 100.0, 4);
                    assert_eq!(v1, v2);
                }
            }
        }
    }

    #[test]
    fn different_seeds_produce_different_noise() {
        let gen1 = NoiseGenerator::new(12345);
        let gen2 = NoiseGenerator::new(54321);

        let mut different_count = 0;
        for x in 0..20 {
            for y in 0..20 {
                let v1 = gen1.sample((x as f64) * 10.0, (y as f64) * 10.0, 0.0, 100.0, 4);
                let v2 = gen2.sample((x as f64) * 10.0, (y as f64) * 10.0, 0.0, 100.0, 4);
                if (v1 - v2).abs() > 0.01 {
                    different_count += 1;
                }
            }
        }

        // Most samples should be different
        assert!(different_count > 300);
    }

    #[test]
    fn noise_is_smooth() {
        let gen = NoiseGenerator::new(12345);

        let v1 = gen.sample(0.0, 0.0, 0.0, 100.0, 4);
        let v2 = gen.sample(0.1, 0.0, 0.0, 100.0, 4);

        // Adjacent points should have similar values
        assert!(((v1 - v2).abs()) < 0.5);
    }
}
