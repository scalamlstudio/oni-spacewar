//! Uniform-grid broad phase (design/BATTLE_3D_PLAN.md § 1.4).
//!
//! Rebuilt from scratch every step from the enemy list, so it is derived
//! data: never rolled back, never hashed, can't go stale. Entries are
//! `(cell key, enemy index)` sorted as a pair, which is a total order, so the
//! sort and every query are deterministic. Queries return enemy indices
//! sorted ascending (= ascending enemy ID, since `enemies` is ID-sorted).

use super::fx3::{m, FxVec3};

/// Cell edge in sub-units (16 m).
pub const CELL: i32 = m(16);
/// Cell coordinates are offset by this so they pack as unsigned 21-bit fields.
const BIAS: i64 = 1 << 20;

fn cell_of(c: i32) -> i64 {
    c.div_euclid(CELL) as i64
}

fn key(cx: i64, cy: i64, cz: i64) -> u64 {
    (((cx + BIAS) as u64) << 42) | (((cy + BIAS) as u64) << 21) | ((cz + BIAS) as u64)
}

#[derive(Default, Debug)]
pub struct Grid {
    entries: Vec<(u64, u32)>,
}

impl Grid {
    /// Rebuild from positions (index = position in the slice).
    pub fn rebuild(&mut self, positions: impl Iterator<Item = FxVec3>) {
        self.entries.clear();
        for (i, p) in positions.enumerate() {
            self.entries
                .push((key(cell_of(p.x), cell_of(p.y), cell_of(p.z)), i as u32));
        }
        self.entries.sort_unstable();
    }

    /// Indices of every entry whose cell touches the cube `center ± radius`
    /// (a superset of the sphere; callers do the exact test), ascending.
    pub fn query(&self, center: FxVec3, radius: i32, out: &mut Vec<u32>) {
        out.clear();
        let lo = |c: i32| cell_of(c.saturating_sub(radius));
        let hi = |c: i32| cell_of(c.saturating_add(radius));
        for cx in lo(center.x)..=hi(center.x) {
            for cy in lo(center.y)..=hi(center.y) {
                // A run of z cells is one contiguous key range.
                let (k0, k1) = (key(cx, cy, lo(center.z)), key(cx, cy, hi(center.z)));
                let start = self.entries.partition_point(|e| e.0 < k0);
                for e in &self.entries[start..] {
                    if e.0 > k1 {
                        break;
                    }
                    out.push(e.1);
                }
            }
        }
        out.sort_unstable();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_finds_neighbours_in_index_order() {
        let pts = [
            FxVec3::from_m(0, 0, 0),
            FxVec3::from_m(100, 0, 0),
            FxVec3::from_m(-5, 3, -2),
            FxVec3::from_m(15, 15, 15),
            FxVec3::from_m(-40, 0, 0),
        ];
        let mut g = Grid::default();
        g.rebuild(pts.iter().copied());
        let mut out = Vec::new();
        g.query(FxVec3::ZERO, m(8), &mut out);
        assert_eq!(out, vec![0, 2, 3]);
        g.query(FxVec3::from_m(-40, 0, 0), m(1), &mut out);
        assert_eq!(out, vec![4]);
        // A big sphere spans many cells.
        g.query(FxVec3::ZERO, m(60), &mut out);
        assert_eq!(out, vec![0, 2, 3, 4]);
    }
}
