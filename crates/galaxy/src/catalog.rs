//! Stars, generated per sector on demand. Nothing is stored: a sector's stars
//! are a pure function of `(seed, grid, sector)`, and a star of
//! `(seed, grid, sector, index)`.
//!
//! Field stars of each [`Kind`] live in that kind's cube grid. A sector holds
//! `Poisson(λ)` candidates, `λ` = the kind's density bound in the sector ×
//! volume; candidate `i` is placed uniformly and kept with probability
//! `density / bound` (an exact sample of the density, so sector edges are
//! seamless). Clusters and associations have their own grid
//! ([`CLUSTER_GRID`]); their members are scattered around the centre.

use crate::model::{mag_to_flux, sample_mag, Kind, Model, Spectral, KINDS};
use crate::rng::{hash, Rng};
use crate::Galaxy;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Grid id of the cluster/association grid (field kinds use `Kind as u8`).
pub const CLUSTER_GRID: u8 = 10;

/// Stable star id: which grid, which sector, which candidate. For cluster
/// members `index = cluster_index << 16 | member`.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct StarId {
    pub grid: u8,
    pub sector: [i32; 3],
    pub index: u32,
}

/// Open slots for later designs (travel targets). Generation never fills them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lore {
    pub name: Option<String>,
    pub faction: Option<u32>,
    pub threat: Option<u8>,
    pub resources: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Star {
    pub id: StarId,
    /// Galactocentric position, pc.
    pub pos: [f64; 3],
    pub kind: Kind,
    pub spectral: Spectral,
    /// Absolute V magnitude.
    pub abs_mag: f64,
    /// V-band luminosity in solar units.
    pub luminosity: f64,
    /// Effective temperature, K.
    pub temperature: f64,
    /// Placeholder linear RGB from the spectral class (Art owns the final look).
    pub color: [f32; 3],
    pub binary: bool,
    /// Member of this cluster/association (`StarId` of the cluster centre: index = cluster index).
    pub cluster: Option<StarId>,
    pub lore: Lore,
}

/// A star as seen from an observer.
#[derive(Clone, Debug)]
pub struct Visible {
    pub star: Star,
    /// Unit vector observer → star (galactic frame).
    pub dir: [f64; 3],
    pub dist: f64,
    /// Apparent V magnitude including extinction.
    pub app_mag: f64,
    /// V extinction on the way, magnitudes.
    pub av: f64,
}

#[derive(Clone, Debug)]
pub struct Cluster {
    pub id: StarId,
    pub center: [f64; 3],
    pub association: bool,
    pub age_myr: f64,
    pub members: u32,
    pub radius_pc: f64,
}

/// Placeholder star colours (sRGB) at anchor temperatures, interpolated.
const COLOR_ANCHORS: [(f64, [f64; 3]); 8] = [
    (40000.0, [155.0, 176.0, 255.0]),
    (20000.0, [170.0, 191.0, 255.0]),
    (9000.0, [202.0, 215.0, 255.0]),
    (6750.0, [248.0, 247.0, 255.0]),
    (5600.0, [255.0, 244.0, 234.0]),
    (4450.0, [255.0, 210.0, 161.0]),
    (3300.0, [255.0, 190.0, 120.0]),
    (2400.0, [255.0, 160.0, 90.0]),
];

/// Linear RGB (max channel 1) for a temperature.
pub fn color_of_temperature(t: f64) -> [f32; 3] {
    let lin = |c: f64| libm::pow(c / 255.0, 2.2) as f32;
    let a = &COLOR_ANCHORS;
    if t >= a[0].0 {
        return a[0].1.map(lin);
    }
    for w in a.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t <= t0 && t >= t1 {
            let f = (t0 - t) / (t0 - t1);
            return [0, 1, 2].map(|i| lin(c0[i] + (c1[i] - c0[i]) * f));
        }
    }
    a[a.len() - 1].1.map(lin)
}

#[inline]
fn sector_box(s: [i32; 3], size: f64) -> ([f64; 3], [f64; 3]) {
    let lo = s.map(|v| v as f64 * size);
    (lo, lo.map(|v| v + size))
}

#[inline]
fn box_dist2(p: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> f64 {
    let mut d = 0.0;
    for i in 0..3 {
        let c = p[i].clamp(lo[i], hi[i]) - p[i];
        d += c * c;
    }
    d
}

#[inline]
fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}

/// Raw random draws of one candidate, in a fixed order.
struct Draws {
    pos: [f64; 3],
    u_mag: f64,
    u_temp: f64,
    u_bin: f64,
    u_accept: f64,
}

/// Distance (pc) within which a star of absolute magnitude `abs` is brighter than `mag_limit`.
pub fn reach(abs: f64, mag_limit: f64) -> f64 {
    libm::exp10((mag_limit - abs) / 5.0 + 1.0)
}

impl Galaxy {
    fn sector_key(&self, grid: u8, s: [i32; 3]) -> [u64; 5] {
        [
            self.seed,
            grid as u64,
            s[0] as i64 as u64,
            s[1] as i64 as u64,
            s[2] as i64 as u64,
        ]
    }

    /// Candidate count and density bound of a field sector.
    fn field_sector_count(&self, kind: Kind, s: [i32; 3]) -> (u32, f64) {
        let size = kind.info().sector_pc;
        let (lo, hi) = sector_box(s, size);
        let bound = self.model.density_bound(kind, lo, hi);
        let lambda = bound * size * size * size;
        if lambda < 1e-12 {
            return (0, bound);
        }
        let k = self.sector_key(kind as u8, s);
        let n = Rng::new(hash(&[k[0], k[1], k[2], k[3], k[4], u64::MAX])).poisson(lambda);
        (n, bound)
    }

    fn draws(&self, grid: u8, s: [i32; 3], index: u32, size: f64) -> Draws {
        let k = self.sector_key(grid, s);
        let mut r = Rng::new(hash(&[k[0], k[1], k[2], k[3], k[4], index as u64]));
        let pos = [
            (s[0] as f64 + r.f64()) * size,
            (s[1] as f64 + r.f64()) * size,
            (s[2] as f64 + r.f64()) * size,
        ];
        Draws {
            pos,
            u_mag: r.f64(),
            u_temp: r.f64(),
            u_bin: r.f64(),
            u_accept: r.f64(),
        }
    }

    fn make_star(
        &self,
        id: StarId,
        kind: Kind,
        pos: [f64; 3],
        u_mag: f64,
        u_temp: f64,
        u_bin: f64,
    ) -> Star {
        let info = kind.info();
        let abs_mag = sample_mag(info, u_mag);
        let temperature = if info.temp_follows_mag {
            let f = (abs_mag - info.mag_bright) / (info.mag_faint - info.mag_bright);
            info.temp_hot + (info.temp_cool - info.temp_hot) * f
        } else {
            info.temp_cool + (info.temp_hot - info.temp_cool) * u_temp * u_temp
        };
        let spectral = if kind == Kind::WhiteDwarf {
            Spectral::D
        } else {
            Spectral::from_temperature(temperature)
        };
        Star {
            id,
            pos,
            kind,
            spectral,
            abs_mag,
            luminosity: mag_to_flux(abs_mag - 4.83),
            temperature,
            color: color_of_temperature(temperature),
            binary: u_bin < self.model.p.binary_fraction,
            cluster: None,
            lore: Lore::default(),
        }
    }

    /// All field stars of one kind in one sector.
    pub fn field_sector(&self, kind: Kind, s: [i32; 3]) -> Vec<Star> {
        let (n, bound) = self.field_sector_count(kind, s);
        let size = kind.info().sector_pc;
        let mut out = Vec::new();
        for i in 0..n {
            let d = self.draws(kind as u8, s, i, size);
            if d.u_accept * bound < self.model.density(kind, d.pos) {
                let id = StarId {
                    grid: kind as u8,
                    sector: s,
                    index: i,
                };
                out.push(self.make_star(id, kind, d.pos, d.u_mag, d.u_temp, d.u_bin));
            }
        }
        out
    }

    /// The field stars of one kind in one sector that lie inside `[lo, hi)`.
    /// Same stars as filtering [`Galaxy::field_sector`], but the (cheap)
    /// position draw is checked against the box before the (costly) density
    /// acceptance test, so a small box in a big, dense sector stays cheap.
    pub fn field_sector_in_box(
        &self,
        kind: Kind,
        s: [i32; 3],
        lo: [f64; 3],
        hi: [f64; 3],
    ) -> Vec<Star> {
        let (n, bound) = self.field_sector_count(kind, s);
        let size = kind.info().sector_pc;
        let mut out = Vec::new();
        for i in 0..n {
            let d = self.draws(kind as u8, s, i, size);
            if !(0..3).all(|k| d.pos[k] >= lo[k] && d.pos[k] < hi[k]) {
                continue;
            }
            if d.u_accept * bound < self.model.density(kind, d.pos) {
                let id = StarId {
                    grid: kind as u8,
                    sector: s,
                    index: i,
                };
                out.push(self.make_star(id, kind, d.pos, d.u_mag, d.u_temp, d.u_bin));
            }
        }
        out
    }

    /// Sector of a kind containing `p`.
    pub fn sector_of(kind: Kind, p: [f64; 3]) -> [i32; 3] {
        let s = kind.info().sector_pc;
        p.map(|v| libm::floor(v / s) as i32)
    }

    // ------------------------------------------------------------ clusters

    fn cluster_sector_count(&self, s: [i32; 3]) -> (u32, f64) {
        let size = self.model.p.cluster_sector_pc;
        let (lo, hi) = sector_box(s, size);
        let bound = self.model.cluster_density_bound(lo, hi);
        let lambda = bound * size * size * size;
        if lambda < 1e-12 {
            return (0, bound);
        }
        let k = self.sector_key(CLUSTER_GRID, s);
        (
            Rng::new(hash(&[k[0], k[1], k[2], k[3], k[4], u64::MAX])).poisson(lambda),
            bound,
        )
    }

    /// Clusters/associations whose centre lies in cluster sector `s`.
    pub fn clusters_in_sector(&self, s: [i32; 3]) -> Vec<Cluster> {
        self.clusters_in_sector_if(s, |_, _| true)
    }

    /// The clusters of sector `s` whose members can reach into `[lo, hi)`
    /// (centre within 4 radii of the box). Same clusters as filtering
    /// [`Galaxy::clusters_in_sector`], but the reach is checked before the
    /// (costly) density acceptance test.
    pub fn clusters_near_box(&self, s: [i32; 3], lo: [f64; 3], hi: [f64; 3]) -> Vec<Cluster> {
        self.clusters_in_sector_if(s, |c, r| {
            (0..3).all(|i| c[i] + 4.0 * r >= lo[i] && c[i] - 4.0 * r < hi[i])
        })
    }

    /// The clusters of sector `s` whose (centre, radius) pass `keep`.
    fn clusters_in_sector_if(
        &self,
        s: [i32; 3],
        keep: impl Fn([f64; 3], f64) -> bool,
    ) -> Vec<Cluster> {
        let (n, bound) = self.cluster_sector_count(s);
        let size = self.model.p.cluster_sector_pc;
        let mut out = Vec::new();
        for i in 0..n.min(0xFFFF) {
            let d = self.draws(CLUSTER_GRID, s, i << 16 | 0xFFFF, size);
            let association = d.u_bin < self.model.p.association_fraction;
            // cheap reach test with the largest radius of the class first,
            // then the density acceptance, then the exact radius
            if !keep(d.pos, if association { 50.0 } else { 5.0 }) {
                continue;
            }
            if d.u_accept * bound >= self.model.cluster_density(d.pos) {
                continue;
            }
            let lerp_log = |a: f64, b: f64, u: f64| a * libm::pow(b / a, u);
            let radius_pc = if association {
                lerp_log(15.0, 50.0, d.u_mag)
            } else {
                lerp_log(1.0, 5.0, d.u_mag)
            };
            if !keep(d.pos, radius_pc) {
                continue;
            }
            let (age_myr, members) = if association {
                (
                    lerp_log(1.0, 20.0, d.u_temp),
                    lerp_log(300.0, 3000.0, d.u_mag),
                )
            } else {
                (
                    lerp_log(1.0, 3000.0, d.u_temp),
                    lerp_log(50.0, 1500.0, d.u_mag * d.u_mag),
                )
            };
            out.push(Cluster {
                id: StarId {
                    grid: CLUSTER_GRID,
                    sector: s,
                    index: i << 16 | 0xFFFF,
                },
                center: d.pos,
                association,
                age_myr,
                members: members as u32,
                radius_pc,
            });
        }
        out
    }

    /// Number weights of member kinds for a cluster of this age.
    fn cluster_mix(age_myr: f64) -> [f64; 10] {
        let mut w = [3e-4, 8e-3, 0.02, 0.04, 0.08, 0.12, 0.73, 0.0, 0.0, 0.0];
        if age_myr > 8.0 {
            w[Kind::O.idx()] = 0.0;
        }
        if age_myr > 150.0 {
            w[Kind::B.idx()] = 0.0;
        }
        if age_myr > 1500.0 {
            w[Kind::A.idx()] = 0.0;
        }
        if age_myr > 100.0 {
            w[Kind::Giant.idx()] = 0.01;
        }
        if age_myr < 30.0 {
            w[Kind::Supergiant.idx()] = 5e-4;
        }
        if age_myr > 200.0 {
            w[Kind::WhiteDwarf.idx()] = 0.05;
        }
        let s: f64 = w.iter().sum();
        w.map(|v| v / s)
    }

    /// Member index ranges per kind: members are grouped by kind (systematic
    /// sampling of the cluster's mix with one random offset), so a distant
    /// cluster only generates the kinds bright enough to be seen.
    pub fn cluster_kind_ranges(&self, c: &Cluster) -> [(u32, u32); 10] {
        let k = self.sector_key(CLUSTER_GRID, c.id.sector);
        let off = Rng::new(hash(&[k[0], k[1], k[2], k[3], k[4], c.id.index as u64, 1])).f64();
        let w = Self::cluster_mix(c.age_myr);
        let n = c.members as f64;
        let mut out = [(0, 0); 10];
        let mut acc = 0.0;
        let mut start = 0u32;
        for i in 0..10 {
            acc += w[i];
            let end = if i == 9 {
                c.members
            } else {
                (libm::floor(n * acc + off) as u32).min(c.members)
            };
            out[i] = (start, end.max(start));
            start = end.max(start);
        }
        out
    }

    /// Member `j` of a cluster, of the kind whose range holds `j`.
    pub fn cluster_member(&self, c: &Cluster, j: u32) -> Star {
        let ranges = self.cluster_kind_ranges(c);
        let kind = (0..10)
            .find(|&i| j >= ranges[i].0 && j < ranges[i].1)
            .map(Kind::from_idx)
            .unwrap_or(Kind::M);
        self.cluster_member_of(c, j, kind)
    }

    fn cluster_member_of(&self, c: &Cluster, j: u32, kind: Kind) -> Star {
        let key = self.sector_key(CLUSTER_GRID, c.id.sector);
        self.cluster_member_if(c, &key, j, kind, |_, _| true)
            .expect("no filter")
    }

    /// Member `j` of `c`, or `None` when a coordinate fails `keep(axis, value)`.
    /// The position is drawn first, axis by axis, so a rejected member costs
    /// only the coordinates up to the first one that fails.
    fn cluster_member_if(
        &self,
        c: &Cluster,
        k: &[u64; 5],
        j: u32,
        kind: Kind,
        keep: impl Fn(usize, f64) -> bool,
    ) -> Option<Star> {
        let cluster_index = c.id.index >> 16;
        let index = cluster_index << 16 | j;
        let mut r = Rng::new(hash(&[k[0], k[1], k[2], k[3], k[4], index as u64]));
        let flat = if c.association { 0.6 } else { 1.0 };
        let lim = 4.0 * c.radius_pc;
        // one axis at a time, so a member outside the box costs one normal
        // (same operation order as before the split: normal × radius × flat)
        let flat = [1.0, 1.0, flat];
        let mut pos = [0.0; 3];
        for a in 0..3 {
            pos[a] = c.center[a] + (r.normal() * c.radius_pc * flat[a]).clamp(-lim, lim);
            if !keep(a, pos[a]) {
                return None;
            }
        }
        let (um, ut, ub) = (r.f64(), r.f64(), r.f64());
        let id = StarId {
            grid: CLUSTER_GRID,
            sector: c.id.sector,
            index,
        };
        let mut s = self.make_star(id, kind, pos, um, ut, ub);
        s.cluster = Some(c.id);
        Some(s)
    }

    /// All members of a cluster, in index order.
    pub fn cluster_members(&self, c: &Cluster) -> Vec<Star> {
        self.cluster_members_in_box(c, [f64::NEG_INFINITY; 3], [f64::INFINITY; 3])
    }

    /// The members of a cluster inside `[lo, hi)`, in index order.
    pub fn cluster_members_in_box(&self, c: &Cluster, lo: [f64; 3], hi: [f64; 3]) -> Vec<Star> {
        let ranges = self.cluster_kind_ranges(c);
        let key = self.sector_key(CLUSTER_GRID, c.id.sector);
        let inside = |a: usize, v: f64| v >= lo[a] && v < hi[a];
        let mut out = Vec::new();
        for (i, &(a, b)) in ranges.iter().enumerate() {
            for j in a..b {
                out.extend(self.cluster_member_if(c, &key, j, Kind::from_idx(i), inside));
            }
        }
        out
    }

    /// Regenerate any star from its id.
    pub fn star(&self, id: StarId) -> Option<Star> {
        if id.grid == CLUSTER_GRID {
            let ci = id.index >> 16;
            let j = id.index & 0xFFFF;
            let c = self
                .clusters_in_sector(id.sector)
                .into_iter()
                .find(|c| c.id.index >> 16 == ci)?;
            return (j < c.members).then(|| self.cluster_member(&c, j));
        }
        if id.grid as usize >= KINDS.len() {
            return None;
        }
        let kind = Kind::from_idx(id.grid as usize);
        let (n, bound) = self.field_sector_count(kind, id.sector);
        if id.index >= n {
            return None;
        }
        let d = self.draws(id.grid, id.sector, id.index, kind.info().sector_pc);
        (d.u_accept * bound < self.model.density(kind, d.pos))
            .then(|| self.make_star(id, kind, d.pos, d.u_mag, d.u_temp, d.u_bin))
    }

    /// Every star (field and cluster members) inside the box `[lo, hi)`, sorted by id.
    pub fn stars_in_box(&self, lo: [f64; 3], hi: [f64; 3]) -> Vec<Star> {
        self.stars_in_box_cached(lo, hi, None)
    }

    /// [`Galaxy::stars_in_box`] with an optional cache of whole cluster
    /// sectors, for many queries in one region (the notable-system picks).
    /// The cache only memoises a pure function of the sector, so the result
    /// is the same with or without it, on any thread.
    pub fn stars_in_box_cached(
        &self,
        lo: [f64; 3],
        hi: [f64; 3],
        cache: Option<&ClusterCache>,
    ) -> Vec<Star> {
        let mut out = Vec::new();
        for kind in Kind::ALL {
            let a = Self::sector_of(kind, lo);
            let b = Self::sector_of(kind, hi);
            for sx in a[0]..=b[0] {
                for sy in a[1]..=b[1] {
                    for sz in a[2]..=b[2] {
                        out.extend(self.field_sector_in_box(kind, [sx, sy, sz], lo, hi));
                    }
                }
            }
        }
        // members lie within 4 radii (≤ 4 × 50 pc) of their centre
        const MAX_REACH: f64 = 200.0;
        let cs = self.model.p.cluster_sector_pc;
        let a = lo.map(|v| libm::floor((v - MAX_REACH) / cs) as i32);
        let b = hi.map(|v| libm::floor((v + MAX_REACH) / cs) as i32);
        for sx in a[0]..=b[0] {
            for sy in a[1]..=b[1] {
                for sz in a[2]..=b[2] {
                    let near = |c: &Cluster| {
                        let r = 4.0 * c.radius_pc;
                        (0..3).all(|i| c.center[i] + r >= lo[i] && c.center[i] - r < hi[i])
                    };
                    let clusters = match cache {
                        Some(cache) => cache
                            .get(self, [sx, sy, sz])
                            .get()
                            .expect("computed")
                            .iter()
                            .filter(|c| near(c))
                            .cloned()
                            .collect(),
                        None => self.clusters_near_box([sx, sy, sz], lo, hi),
                    };
                    for c in clusters {
                        out.extend(self.cluster_members_in_box(&c, lo, hi));
                    }
                }
            }
        }
        out.sort_by_key(|s| s.id);
        out
    }

    // ------------------------------------------------------------ sky query

    /// Sector range `[a, b]` of a kind's grid that can hold visible stars.
    fn field_range(kind: Kind, obs: [f64; 3], mag_limit: f64) -> ([i32; 3], [i32; 3]) {
        let dmax = reach(kind.info().mag_bright, mag_limit);
        (
            Self::sector_of(kind, obs.map(|v| v - dmax)),
            Self::sector_of(kind, obs.map(|v| v + dmax)),
        )
    }

    fn cluster_range(&self, obs: [f64; 3], mag_limit: f64) -> ([i32; 3], [i32; 3]) {
        let size = self.model.p.cluster_sector_pc;
        let dmax = self.cluster_reach(mag_limit);
        (
            obs.map(|v| libm::floor((v - dmax) / size) as i32),
            obs.map(|v| libm::floor((v + dmax) / size) as i32),
        )
    }

    fn cluster_reach(&self, mag_limit: f64) -> f64 {
        let brightest = KINDS
            .iter()
            .map(|k| k.mag_bright)
            .fold(f64::INFINITY, f64::min);
        reach(brightest, mag_limit) + 200.0
    }

    fn visible_field(
        &self,
        kind: Kind,
        obs: [f64; 3],
        mag_limit: f64,
        min_dist: f64,
        xs: (i32, i32),
    ) -> Vec<Visible> {
        let info = kind.info();
        let size = info.sector_pc;
        let dmax = reach(info.mag_bright, mag_limit);
        let dmax2 = dmax * dmax;
        let (a, b) = Self::field_range(kind, obs, mag_limit);
        let mut out = Vec::new();
        for sx in xs.0..=xs.1 {
            for sy in a[1]..=b[1] {
                for sz in a[2]..=b[2] {
                    let s = [sx, sy, sz];
                    let (lo, hi) = sector_box(s, size);
                    if box_dist2(obs, lo, hi) > dmax2 {
                        continue;
                    }
                    let (n, bound) = self.field_sector_count(kind, s);
                    for i in 0..n {
                        let d = self.draws(kind as u8, s, i, size);
                        let r2 = dist2(d.pos, obs);
                        if r2 > dmax2 || r2 < min_dist * min_dist {
                            continue;
                        }
                        let abs = sample_mag(info, d.u_mag);
                        let dist = libm::sqrt(r2);
                        let m0 = abs + 5.0 * libm::log10(dist / 10.0);
                        if m0 > mag_limit {
                            continue;
                        }
                        if d.u_accept * bound >= self.model.density(kind, d.pos) {
                            continue;
                        }
                        let av = self.model.extinction(obs, d.pos);
                        if m0 + av > mag_limit {
                            continue;
                        }
                        let id = StarId {
                            grid: kind as u8,
                            sector: s,
                            index: i,
                        };
                        let star = self.make_star(id, kind, d.pos, d.u_mag, d.u_temp, d.u_bin);
                        out.push(visible(star, obs, dist, m0 + av, av));
                    }
                }
            }
        }
        out
    }

    fn visible_clusters(
        &self,
        obs: [f64; 3],
        mag_limit: f64,
        min_dist: f64,
        xs: (i32, i32),
    ) -> Vec<Visible> {
        let size = self.model.p.cluster_sector_pc;
        let dmax = self.cluster_reach(mag_limit);
        let (a, b) = self.cluster_range(obs, mag_limit);
        let mut out = Vec::new();
        for sx in xs.0..=xs.1 {
            for sy in a[1]..=b[1] {
                for sz in a[2]..=b[2] {
                    let s = [sx, sy, sz];
                    let (lo, hi) = sector_box(s, size);
                    if box_dist2(obs, lo, hi) > dmax * dmax {
                        continue;
                    }
                    for c in self.clusters_in_sector(s) {
                        let cd = libm::sqrt(dist2(c.center, obs));
                        let near = (cd - 4.0 * c.radius_pc).max(min_dist).max(1e-3);
                        let ranges = self.cluster_kind_ranges(&c);
                        let bright_enough = |i: usize, av: f64| {
                            ranges[i].1 > ranges[i].0
                                && KINDS[i].mag_bright + 5.0 * libm::log10(near / 10.0) + av
                                    <= mag_limit
                        };
                        if !(0..10).any(|i| bright_enough(i, 0.0)) {
                            continue;
                        }
                        // extinction to the centre is shared by all members
                        let av = self.model.extinction(obs, c.center);
                        for (i, &(first, end)) in ranges.iter().enumerate() {
                            if !bright_enough(i, av) {
                                continue;
                            }
                            for j in first..end {
                                let m = self.cluster_member_of(&c, j, Kind::from_idx(i));
                                let dist = libm::sqrt(dist2(m.pos, obs));
                                if dist < min_dist {
                                    continue;
                                }
                                let app = m.abs_mag + 5.0 * libm::log10(dist / 10.0) + av;
                                if app <= mag_limit {
                                    out.push(visible(m, obs, dist, app, av));
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Every star brighter than `mag_limit` (apparent V, with extinction) seen
    /// from `obs`, brightest first (ties by id). Stars closer than `min_dist`
    /// pc are skipped (they are local objects, not sky). Work is split across
    /// threads by grid; the result does not depend on the thread count.
    pub fn visible_stars(&self, obs: [f64; 3], mag_limit: f64, min_dist: f64) -> Vec<Visible> {
        // Work units: (grid, x-slab of sectors), pulled by a small pool.
        const SLABS: i32 = 16;
        let mut tasks: Vec<(u8, (i32, i32))> = Vec::new();
        let mut push = |grid: u8, a: i32, b: i32| {
            let n = b - a + 1;
            let step = (n + SLABS - 1) / SLABS;
            let mut x = a;
            while x <= b {
                tasks.push((grid, (x, (x + step - 1).min(b))));
                x += step;
            }
        };
        for kind in Kind::ALL {
            let (a, b) = Self::field_range(kind, obs, mag_limit);
            push(kind as u8, a[0], b[0]);
        }
        let (a, b) = self.cluster_range(obs, mag_limit);
        push(CLUSTER_GRID, a[0], b[0]);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let mut parts: Vec<Vec<Visible>> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads)
                .map(|_| {
                    sc.spawn(|| {
                        let mut out = Vec::new();
                        loop {
                            let t = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some(&(grid, xs)) = tasks.get(t) else {
                                break;
                            };
                            if grid == CLUSTER_GRID {
                                out.extend(self.visible_clusters(obs, mag_limit, min_dist, xs));
                            } else {
                                out.extend(self.visible_field(
                                    Kind::from_idx(grid as usize),
                                    obs,
                                    mag_limit,
                                    min_dist,
                                    xs,
                                ));
                            }
                        }
                        out
                    })
                })
                .collect();
            hs.into_iter()
                .map(|h| h.join().expect("sky worker"))
                .collect()
        });
        let mut all: Vec<Visible> = parts.drain(..).flatten().collect();
        all.sort_by(|a, b| {
            a.app_mag
                .total_cmp(&b.app_mag)
                .then(a.star.id.cmp(&b.star.id))
        });
        all
    }
}

fn visible(star: Star, obs: [f64; 3], dist: f64, app_mag: f64, av: f64) -> Visible {
    let d = [
        star.pos[0] - obs[0],
        star.pos[1] - obs[1],
        star.pos[2] - obs[2],
    ];
    let inv = 1.0 / dist;
    Visible {
        dir: d.map(|v| v * inv),
        star,
        dist,
        app_mag,
        av,
    }
}

/// Field-sector stats without building `Star`s (used by tests and reports).
pub fn expected_count(
    model: &Model,
    kind: Kind,
    lo: [f64; 3],
    hi: [f64; 3],
    samples: usize,
) -> f64 {
    // midpoint rule over a samples³ grid
    let mut sum = 0.0;
    let n = samples;
    let d = [0, 1, 2].map(|i| (hi[i] - lo[i]) / n as f64);
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                let p = [
                    lo[0] + (i as f64 + 0.5) * d[0],
                    lo[1] + (j as f64 + 0.5) * d[1],
                    lo[2] + (k as f64 + 0.5) * d[2],
                ];
                sum += model.density(kind, p);
            }
        }
    }
    sum * d[0] * d[1] * d[2]
}

/// Memo of [`Galaxy::clusters_in_sector`] shared by the threads of one batch
/// of box queries. Only ever holds values of a pure function of the sector;
/// each sector is computed once (other threads wait for it).
#[derive(Default)]
pub struct ClusterCache {
    map: Mutex<HashMap<[i32; 3], SectorClusters>>,
}

/// One cluster sector's clusters, computed once.
type SectorClusters = Arc<OnceLock<Vec<Cluster>>>;

impl ClusterCache {
    fn get(&self, g: &Galaxy, s: [i32; 3]) -> SectorClusters {
        let cell = self
            .map
            .lock()
            .expect("cluster cache")
            .entry(s)
            .or_default()
            .clone();
        cell.get_or_init(|| g.clusters_in_sector(s));
        cell
    }
}
