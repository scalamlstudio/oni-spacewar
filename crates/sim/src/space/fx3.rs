//! 3D integer fixed point (design/BATTLE_3D_PLAN.md § 1.2).
//!
//! Positions are `i32` sub-units, [`SUB_M`] per metre (≈ 1 mm). The mission
//! boundary keeps every coordinate within ±2²² sub-units, so squared lengths
//! and dot products fit `i64`; anything multiplied further (the lock cone)
//! widens to `i128`. Lengths come from `i64::isqrt`; there is no float here.

use serde::{Deserialize, Serialize};

/// Sub-units per metre.
pub const SUB_M: i32 = 1024;
/// Simulation ticks per second.
pub const TICKS: i32 = 60;

/// Whole metres to sub-units.
pub const fn m(metres: i32) -> i32 {
    metres * SUB_M
}

/// Tenths of a metre to sub-units (for radii like 1.3 m).
pub const fn dm(tenths: i32) -> i32 {
    tenths * SUB_M / 10
}

/// Metres per second to sub-units per tick (rounded).
pub const fn mps(metres_per_s: i32) -> i32 {
    (metres_per_s * SUB_M + TICKS / 2) / TICKS
}

/// Seconds to ticks.
pub const fn secs(s: i32) -> i32 {
    s * TICKS
}

/// Per-second blend rate (the prototype's `lerp(.., rate * dt)`) as a /256
/// factor per tick.
pub const fn rate256(rate_tenths_per_s: i32) -> i32 {
    (rate_tenths_per_s * 256 + TICKS * 5) / (TICKS * 10)
}

/// A 3D vector in sub-units (or a Q16 direction, see [`FxVec3::dot`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub struct FxVec3 {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl FxVec3 {
    pub const ZERO: Self = Self { x: 0, y: 0, z: 0 };

    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    /// From whole metres.
    pub const fn from_m(x: i32, y: i32, z: i32) -> Self {
        Self::new(m(x), m(y), m(z))
    }

    pub fn dot(self, o: Self) -> i64 {
        self.x as i64 * o.x as i64 + self.y as i64 * o.y as i64 + self.z as i64 * o.z as i64
    }

    /// Squared length, widened so it cannot overflow inside the boundary.
    pub fn length_squared(self) -> i64 {
        self.dot(self)
    }

    /// Length via integer square root (deterministic on every platform).
    pub fn length(self) -> i64 {
        self.length_squared().isqrt()
    }

    /// This vector rescaled to length `len` (zero stays zero).
    pub fn scale_to(self, len: i32) -> Self {
        let l = self.length();
        if l == 0 {
            return Self::ZERO;
        }
        let s = |c: i32| (c as i64 * len as i64 / l) as i32;
        Self::new(s(self.x), s(self.y), s(self.z))
    }

    /// Clamp the length to at most `max`.
    pub fn clamp_length(self, max: i32) -> Self {
        let m = max as i64;
        if self.length_squared() > m * m {
            self.scale_to(max)
        } else {
            self
        }
    }

    /// Multiply by a Q16 factor.
    pub fn mul_q16(self, q16: i32) -> Self {
        let s = |c: i32| ((c as i64 * q16 as i64) >> 16) as i32;
        Self::new(s(self.x), s(self.y), s(self.z))
    }

    /// Multiply by `num / den` (integer, truncating toward zero).
    pub fn mul_div(self, num: i32, den: i32) -> Self {
        let s = |c: i32| (c as i64 * num as i64 / den as i64) as i32;
        Self::new(s(self.x), s(self.y), s(self.z))
    }

    /// The prototype's `lerp(target, k)` with `k = k256 / 256`.
    pub fn approach(self, target: Self, k256: i32) -> Self {
        self + (target - self).mul_div(k256, 256)
    }

    pub fn dist_squared(self, o: Self) -> i64 {
        (self - o).length_squared()
    }
}

impl core::ops::Add for FxVec3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl core::ops::AddAssign for FxVec3 {
    fn add_assign(&mut self, o: Self) {
        *self = *self + o;
    }
}

impl core::ops::Sub for FxVec3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl core::ops::Neg for FxVec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// Squared distance from `p` to the segment `a`–`b` (the prototype's
/// `seg_dist`, squared, in integers), so a fast missile can't tunnel.
pub fn seg_dist_squared(a: FxVec3, b: FxVec3, p: FxVec3) -> i64 {
    let ab = b - a;
    let den = ab.length_squared();
    let num = (p - a).dot(ab);
    if den == 0 || num <= 0 {
        return p.dist_squared(a);
    }
    if num >= den {
        return p.dist_squared(b);
    }
    let c = |a: i32, d: i32| a + (d as i128 * num as i128 / den as i128) as i32;
    let closest = FxVec3::new(c(a.x, ab.x), c(a.y, ab.y), c(a.z, ab.z));
    p.dist_squared(closest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_lengths_and_scaling() {
        assert_eq!(FxVec3::from_m(2, 3, 6).length(), m(7) as i64);
        assert_eq!(FxVec3::new(0, 0, -900).scale_to(30), FxVec3::new(0, 0, -30));
        assert_eq!(FxVec3::ZERO.scale_to(30), FxVec3::ZERO);
        assert_eq!(
            FxVec3::from_m(10, 0, 0).clamp_length(m(4)),
            FxVec3::from_m(4, 0, 0)
        );
        assert_eq!(
            FxVec3::new(256, 0, 0).approach(FxVec3::ZERO, 64),
            FxVec3::new(192, 0, 0)
        );
        assert_eq!(mps(60), SUB_M);
        assert_eq!(rate256(35), 15);
    }

    #[test]
    fn boundary_values_do_not_overflow() {
        let far = FxVec3::new(1 << 22, -(1 << 22), 1 << 22);
        assert_eq!(far.length_squared(), 3 * (1i64 << 44));
        assert_eq!(far.scale_to(m(1)).length(), 1023);
    }

    #[test]
    fn swept_distance() {
        let a = FxVec3::from_m(0, 0, 0);
        let b = FxVec3::from_m(10, 0, 0);
        assert_eq!(
            seg_dist_squared(a, b, FxVec3::from_m(5, 2, 0)),
            (m(2) as i64).pow(2)
        );
        assert_eq!(
            seg_dist_squared(a, b, FxVec3::from_m(-3, 0, 4)),
            (m(5) as i64).pow(2)
        );
        assert_eq!(
            seg_dist_squared(a, b, FxVec3::from_m(13, 4, 0)),
            (m(5) as i64).pow(2)
        );
        assert_eq!(
            seg_dist_squared(a, a, FxVec3::from_m(0, 1, 0)),
            (m(1) as i64).pow(2)
        );
    }
}
