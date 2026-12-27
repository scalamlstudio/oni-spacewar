//! Integer hashing and a seeded RNG. Everything a star is made of comes from
//! `hash(seed, grid, sector, index)`, so any star can be regenerated alone.

const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

/// splitmix64 finaliser.
#[inline]
pub fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Order-sensitive hash of a few words.
#[inline]
pub fn hash(parts: &[u64]) -> u64 {
    let mut h = GOLDEN;
    for &p in parts {
        h = mix64(h ^ p).wrapping_add(GOLDEN);
    }
    mix64(h)
}

/// splitmix64 stream.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }
    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(GOLDEN);
        mix64(self.0)
    }
    /// Uniform in [0, 1).
    #[inline]
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
    #[inline]
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f64()
    }
    /// Standard normal (Box–Muller, libm so it is the same on every machine).
    pub fn normal(&mut self) -> f64 {
        let u1 = 1.0 - self.f64(); // (0, 1]
        let u2 = self.f64();
        libm::sqrt(-2.0 * libm::log(u1)) * libm::cos(core::f64::consts::TAU * u2)
    }
    /// Poisson count: Knuth below 30, rounded normal approximation above.
    pub fn poisson(&mut self, lambda: f64) -> u32 {
        if lambda <= 0.0 {
            return 0;
        }
        if lambda < 30.0 {
            let l = libm::exp(-lambda);
            let mut k = 0u32;
            let mut p = 1.0;
            loop {
                p *= self.f64();
                if p <= l {
                    return k;
                }
                k += 1;
            }
        }
        let n = lambda + libm::sqrt(lambda) * self.normal();
        libm::round(n).max(0.0) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn poisson_mean() {
        let mut r = Rng::new(7);
        for &l in &[0.5, 5.0, 80.0] {
            let n = 20000;
            let s: u64 = (0..n).map(|_| r.poisson(l) as u64).sum();
            let mean = s as f64 / n as f64;
            assert!((mean - l).abs() < 0.05 * l + 0.05, "lambda {l} mean {mean}");
        }
    }
}
