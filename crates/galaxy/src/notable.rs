//! Notable star systems (TAKOAI-155): the [`NOTABLE_COUNT`] (40) stars per galaxy that carry
//! gameplay (lore slots, travel targets) and are drawn as glowing systems.
//!
//! They are picked from the galaxy's own generated population, so each one is
//! a real [`Star`] with a stable [`StarId`](crate::StarId):
//!
//! 1. A position is drawn with probability ∝ a *light-weighted* density,
//!    `Σ density × mean_flux^NOTABLE_LIGHT_POWER` (exact rejection sampling
//!    over a cell grid, using the per-kind density bounds). Bright kinds
//!    trace the arms (young stars) and the bulge (giants), so the systems do
//!    too; the power keeps the bulge from taking almost all of them, and an
//!    extra arm contrast (`NOTABLE_ARM_BOOST`) favours the spiral arms.
//! 2. Around that position, the generated stars in a small box (about
//!    `NOTABLE_NEIGHBOURS` of them) are gathered and one is chosen with
//!    weight `luminosity ^ NOTABLE_LUM_BIAS`: still mostly ordinary dwarfs,
//!    but giants and hot stars are over-represented.
//!
//! Deterministic from the galaxy seed; the order is the draw order.

use crate::catalog::Star;
use crate::model::{Kind, KINDS};
use crate::rng::{hash, Rng};
use crate::Galaxy;

/// Notable systems per galaxy (tuning constant; 100 before TAKOAI-196).
/// Changing it changes every designation: bump `GENERATOR_VERSION`.
pub const NOTABLE_COUNT: usize = 40;
/// Luminosity weight exponent when choosing among the neighbours (0 = uniform pick).
pub const NOTABLE_LUM_BIAS: f64 = 0.3;
/// Positions are drawn ∝ Σ_kind density × mean_flux^NOTABLE_LIGHT_POWER:
/// 0 = by star count, 1 = by light (which piles them into the bulge).
pub const NOTABLE_LIGHT_POWER: f64 = 0.35;
/// Extra spiral-arm contrast of the sampling weight (like the young kinds' `arm_amp`).
pub const NOTABLE_ARM_BOOST: f64 = 0.8;
/// Target number of stars in the neighbourhood box.
pub const NOTABLE_NEIGHBOURS: f64 = 40.0;

/// Cell edges of the sampling grid along one axis, symmetric about 0.
fn radial_edges(r: f64, n: usize) -> Vec<f64> {
    (0..=n)
        .map(|i| -r + 2.0 * r * i as f64 / n as f64)
        .collect()
}

/// Vertical edges: finer near the plane (geometric), symmetric about 0.
fn vertical_edges(z: f64) -> Vec<f64> {
    let half: Vec<f64> = (0..=8)
        .map(|j| z * (libm::pow(2.0, j as f64) - 1.0) / 255.0)
        .collect();
    let mut e: Vec<f64> = half.iter().rev().map(|v| -v).collect();
    e.extend(half.iter().skip(1));
    e
}

impl Galaxy {
    fn light_weights(&self) -> [f64; 10] {
        std::array::from_fn(|i| libm::pow(self.model.lum[i].mean_flux, NOTABLE_LIGHT_POWER))
    }

    /// Light-weighted density (see the module docs) at `p`.
    pub fn light_density(&self, p: [f64; 3]) -> f64 {
        let w = self.light_weights();
        let d = self.model.densities(p);
        let arm = crate::model::Model::arm_factor(NOTABLE_ARM_BOOST, d.arm, d.fade);
        d.kind.iter().zip(&w).map(|(rho, w)| rho * w).sum::<f64>() * arm
    }

    fn light_bound(&self, lo: [f64; 3], hi: [f64; 3], w: &[f64; 10]) -> f64 {
        let m = &self.model;
        let arm_max = if m.p.arms == 0 {
            1.0
        } else {
            1.0 + NOTABLE_ARM_BOOST * (1.0 / m.arm_mean - 1.0)
        };
        Kind::ALL
            .iter()
            .map(|&k| m.density_bound(k, lo, hi) * w[k.idx()])
            .sum::<f64>()
            * arm_max
    }

    /// `n` positions drawn ∝ the light-weighted density (exact rejection sampling).
    pub fn sample_light(&self, n: usize, stream: u64) -> Vec<[f64; 3]> {
        self.sample_light_on(n, stream, default_threads())
    }

    /// [`Galaxy::sample_light`] on `threads` threads (same result for any count).
    pub fn sample_light_on(&self, n: usize, stream: u64, threads: usize) -> Vec<[f64; 3]> {
        let [r, z] = self.model.p.extent;
        let xs = radial_edges(r, 40);
        let zs = vertical_edges(z);
        let w = self.light_weights();
        // cell bounds in a fixed order; rows of the grid are split over the
        // cores (each cell is independent, so the thread count never matters)
        let (nx, nz) = (xs.len() - 1, zs.len() - 1);
        let mut cells: Vec<([f64; 3], [f64; 3], f64)> =
            vec![([0.0; 3], [0.0; 3], 0.0); nx * nx * nz];
        let threads = threads.max(1);
        let chunk = cells.len().div_ceil(threads).max(1);
        std::thread::scope(|sc| {
            for (ci, part) in cells.chunks_mut(chunk).enumerate() {
                let (xs, zs, w) = (&xs, &zs, &w);
                sc.spawn(move || {
                    for (k, cell) in part.iter_mut().enumerate() {
                        let i = ci * chunk + k;
                        let (ix, iy, iz) = (i / (nx * nz), (i / nz) % nx, i % nz);
                        let lo = [xs[ix], xs[iy], zs[iz]];
                        let hi = [xs[ix + 1], xs[iy + 1], zs[iz + 1]];
                        let vol = (hi[0] - lo[0]) * (hi[1] - lo[1]) * (hi[2] - lo[2]);
                        *cell = (lo, hi, self.light_bound(lo, hi, w) * vol);
                    }
                });
            }
        });
        let mut cdf = Vec::with_capacity(cells.len());
        let mut acc = 0.0;
        for c in &cells {
            acc += c.2;
            cdf.push(acc);
        }
        let mut rng = Rng::new(hash(&[self.seed, 0x707A_B1E5, stream]));
        let mut out = Vec::with_capacity(n);
        let mut tries = 0u64;
        while out.len() < n && tries < 50_000_000 {
            tries += 1;
            let u = rng.f64() * acc;
            let i = cdf.partition_point(|&c| c <= u).min(cells.len() - 1);
            let (lo, hi, w) = cells[i];
            let p = [0, 1, 2].map(|k| lo[k] + (hi[k] - lo[k]) * rng.f64());
            let vol = (hi[0] - lo[0]) * (hi[1] - lo[1]) * (hi[2] - lo[2]);
            if rng.f64() * (w / vol) < self.light_density(p) {
                out.push(p);
            }
        }
        out
    }

    /// The galaxy's `n` notable systems (see the module docs). No duplicates.
    /// Neighbourhoods are gathered on all cores; each sample has its own RNG
    /// stream, so the result does not depend on the thread count.
    pub fn notable_systems(&self, n: usize) -> Vec<Star> {
        self.notable_systems_on(n, default_threads())
    }

    /// [`Galaxy::notable_systems`] on `threads` worker threads (1 = this
    /// thread only, for callers that already run many galaxies in parallel).
    /// The result is the same for any thread count.
    pub fn notable_systems_on(&self, n: usize, threads: usize) -> Vec<Star> {
        let mut out: Vec<Star> = Vec::with_capacity(n);
        let mut stream = 0;
        while out.len() < n && stream < 8 {
            let need = n - out.len();
            let pts = self.sample_light_on(need + need / 8 + 2, stream, threads);
            let picks = self.pick_near_all(&pts, stream, threads);
            for s in picks.into_iter().flatten() {
                if out.len() < n && out.iter().all(|o| o.id != s.id) {
                    out.push(s);
                }
            }
            stream += 1;
        }
        out
    }

    fn pick_near_all(&self, pts: &[[f64; 3]], stream: u64, threads: usize) -> Vec<Option<Star>> {
        let mut res: Vec<Option<Star>> = vec![None; pts.len()];
        let cache = crate::catalog::ClusterCache::default();
        let threads = threads.max(1);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done: Vec<Vec<(usize, Option<Star>)>> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads)
                .map(|_| {
                    sc.spawn(|| {
                        let mut local = Vec::new();
                        loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if i >= pts.len() {
                                break;
                            }
                            local.push((i, self.pick_near(pts[i], stream, i as u64, &cache)));
                        }
                        local
                    })
                })
                .collect();
            hs.into_iter()
                .map(|h| h.join().expect("notable worker"))
                .collect()
        });
        for (i, s) in done.into_iter().flatten() {
            res[i] = s;
        }
        res
    }

    /// One star near `p`, chosen ∝ luminosity^NOTABLE_LUM_BIAS.
    fn pick_near(
        &self,
        p: [f64; 3],
        stream: u64,
        i: u64,
        cache: &crate::catalog::ClusterCache,
    ) -> Option<Star> {
        let mut rng = Rng::new(hash(&[self.seed, 0x4E07_AB1E, stream, i]));
        let rho = self.model.total_density(p).max(1e-9);
        let mut h = (0.5 * libm::cbrt(NOTABLE_NEIGHBOURS / rho)).clamp(1.0, 150.0);
        let mut stars = Vec::new();
        for _ in 0..6 {
            stars = self.stars_in_box_cached(p.map(|v| v - h), p.map(|v| v + h), Some(cache));
            if !stars.is_empty() {
                break;
            }
            h *= 2.0;
        }
        if stars.is_empty() {
            return None;
        }
        let w: Vec<f64> = stars
            .iter()
            .map(|s| libm::pow(s.luminosity, NOTABLE_LUM_BIAS))
            .collect();
        let total: f64 = w.iter().sum();
        let mut u = rng.f64() * total;
        let mut pick = stars.len() - 1;
        for (k, wk) in w.iter().enumerate() {
            if u < *wk {
                pick = k;
                break;
            }
            u -= wk;
        }
        Some(stars.swap_remove(pick))
    }
}

fn default_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}

/// Share of each kind in a list of stars (reports and tests).
pub fn kind_mix(stars: &[Star]) -> [f64; 10] {
    let mut n = [0.0; 10];
    for s in stars {
        n[s.kind.idx()] += 1.0;
    }
    let t = stars.len().max(1) as f64;
    n.map(|v| v / t)
}

/// Kind names in index order (reports).
pub fn kind_names() -> [&'static str; 10] {
    std::array::from_fn(|i| KINDS[i].name)
}
