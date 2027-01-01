//! Top-down (face-on) map of the galaxy's starlight, for tuning and reports.

use crate::model::{Geo, Kind, Model, KINDS};
use crate::sky::{kind_colors, to_srgb8, NEBULA_RGB, REDDEN};
use crate::Galaxy;

impl Galaxy {
    /// Face-on surface brightness (flux per pc², linear RGB) at `(x, y)`,
    /// with half the dust column in front (seen from above).
    pub fn face_on(&self, x: f64, y: f64, rgb: &[[f64; 3]; 10], nebula_gain: f64) -> [f64; 3] {
        let m: &Model = &self.model;
        let g = Geo::new([x, y, 0.0]);
        let (arm, fade) = m.arm(&g);
        let edge = m.edge(g.r_cyl);
        let thin_r = libm::exp(-g.r_cyl / m.p.thin_scale_length) * edge;
        let thick = m.thick_c
            * libm::exp(-g.r_cyl / m.p.thick_scale_length)
            * edge
            * 2.0
            * m.p.thick_scale_height;
        let mut bulge = 0.0;
        let [ba, _, bc] = m.p.bar_axes;
        let zmax = (6.0 * bc).max(1500.0);
        if g.r_cyl < (12.0 * ba).max(10000.0) {
            let n = 24;
            let dz = 2.0 * zmax / n as f64;
            for i in 0..n {
                let z = -zmax + (i as f64 + 0.5) * dz;
                bulge += m.bulge_shape(&Geo::new([x, y, z])) * dz;
            }
            bulge *= m.bulge_c;
        }
        let mut out = [0.0; 3];
        let mut b_col = 0.0;
        let clump = m.clump(x, y);
        for (i, k) in KINDS.iter().enumerate() {
            let young = if k.young {
                1.0 + k.arm_amp * clump
            } else {
                1.0
            };
            let thin = young
                * m.thin_c[i]
                * thin_r
                * 2.0
                * k.scale_height
                * m.p.height_scale
                * Model::arm_factor(k.arm_amp, arm, fade);
            let col = thin + thick * m.old_mix[i] + bulge * m.bulge_mix[i];
            if i == Kind::B.idx() {
                b_col = col;
            }
            let j = col * m.lum[i].mean_flux;
            for c in 0..3 {
                out[c] += j * rgb[i][c];
            }
        }
        let neb = nebula_gain * b_col * m.lum[Kind::B.idx()].mean_flux;
        let av_half = m.dust(&g, arm, fade) * m.p.dust_scale_height;
        for c in 0..3 {
            out[c] = (out[c] + neb * NEBULA_RGB[c]) * libm::exp10(-0.4 * av_half * REDDEN[c]);
        }
        out
    }

    /// Face-on map, `size`² sRGB pixels over ±`half_extent` pc, galactic +y up,
    /// with ring markers. Log-scaled so the disk edge and the bulge both read.
    pub fn render_map(
        &self,
        size: usize,
        half_extent: f64,
        markers: &[([f64; 3], [u8; 3])],
    ) -> Vec<u8> {
        self.render_map_with(size, half_extent, markers, &[])
    }

    /// [`Galaxy::render_map`] plus `dots`: small filled discs with a dark
    /// outline (notable systems).
    pub fn render_map_with(
        &self,
        size: usize,
        half_extent: f64,
        markers: &[([f64; 3], [u8; 3])],
        dots: &[([f64; 3], [u8; 3])],
    ) -> Vec<u8> {
        let rgb = kind_colors();
        let px = 2.0 * half_extent / size as f64;
        let mut lum = vec![[0.0f64; 3]; size * size];
        std::thread::scope(|sc| {
            let rows = size.div_ceil(8);
            for (ci, part) in lum.chunks_mut(rows * size).enumerate() {
                let rgb = &rgb;
                sc.spawn(move || {
                    for (k, o) in part.iter_mut().enumerate() {
                        let idx = ci * rows * size + k;
                        let (iy, ix) = (idx / size, idx % size);
                        let x = -half_extent + (ix as f64 + 0.5) * px;
                        let y = half_extent - (iy as f64 + 0.5) * px;
                        *o = self.face_on(x, y, rgb, 0.6);
                    }
                });
            }
        });
        let sun = self.face_on(self.model.p.sun[0], self.model.p.sun[1], &rgb, 0.6);
        let mut r_ref = (sun[0] + sun[1] + sun[2]) / 3.0 * 0.05;
        if r_ref <= 0.0 {
            r_ref = 1e-12;
        }
        let peak = lum
            .iter()
            .map(|c| (c[0] + c[1] + c[2]) / 3.0)
            .fold(0.0, f64::max);
        let scale = libm::log(1.0 + peak / r_ref);
        let mut out = vec![0u8; size * size * 3];
        for (i, c) in lum.iter().enumerate() {
            let y = (c[0] + c[1] + c[2]) / 3.0;
            let v = libm::log(1.0 + y / r_ref) / scale;
            for ch in 0..3 {
                let t = if y > 0.0 { v * c[ch] / y } else { 0.0 };
                out[i * 3 + ch] = to_srgb8(t as f32);
            }
        }
        // clusters and associations as dots (the clumping the smooth model lacks)
        // (gathered on all cores, one x column of sectors per task; the
        // drawing below only takes per-pixel maxima, so order doesn't matter)
        let cs = self.model.p.cluster_sector_pc;
        let n = libm::ceil(half_extent / cs) as i32;
        let next = std::sync::atomic::AtomicI32::new(-n);
        let threads = std::thread::available_parallelism()
            .map(|t| t.get())
            .unwrap_or(4)
            .min((2 * n).max(1) as usize);
        let mut columns: Vec<(i32, Vec<crate::Cluster>)> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads)
                .map(|_| {
                    sc.spawn(|| {
                        let mut got = Vec::new();
                        loop {
                            let sx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if sx >= n {
                                break;
                            }
                            let mut col = Vec::new();
                            for sy in -n..n {
                                for sz in -2..2 {
                                    col.extend(self.clusters_in_sector([sx, sy, sz]));
                                }
                            }
                            got.push((sx, col));
                        }
                        got
                    })
                })
                .collect();
            hs.into_iter()
                .flat_map(|h| h.join().expect("cluster task"))
                .collect()
        });
        columns.sort_by_key(|c| c.0);
        for c in columns.into_iter().flat_map(|c| c.1) {
            let x = ((c.center[0] + half_extent) / px) as i64;
            let y = ((half_extent - c.center[1]) / px) as i64;
            if x < 0 || y < 0 || x as usize >= size || y as usize >= size {
                continue;
            }
            let o = (y as usize * size + x as usize) * 3;
            let col: [u8; 3] = if c.association {
                [140, 190, 255]
            } else {
                [200, 200, 200]
            };
            for ch in 0..3 {
                out[o + ch] = out[o + ch].max(col[ch] / if c.age_myr > 300.0 { 3 } else { 1 });
            }
        }
        let dot_r = (size as f64 / 300.0).max(2.0);
        for (p, col) in dots {
            let cx = (p[0] + half_extent) / px;
            let cy = (half_extent - p[1]) / px;
            let r = libm::ceil(dot_r + 1.5) as i64;
            for dy in -r..=r {
                for dx in -r..=r {
                    let x = libm::floor(cx) as i64 + dx;
                    let y = libm::floor(cy) as i64 + dy;
                    if x < 0 || y < 0 || x as usize >= size || y as usize >= size {
                        continue;
                    }
                    let d = libm::sqrt((dx * dx + dy * dy) as f64);
                    let o = (y as usize * size + x as usize) * 3;
                    if d <= dot_r {
                        out[o..o + 3].copy_from_slice(col);
                    } else if d <= dot_r + 1.5 {
                        out[o..o + 3].copy_from_slice(&[0, 0, 0]);
                    }
                }
            }
        }
        for (k, (p, col)) in markers.iter().enumerate() {
            let cx = (p[0] + half_extent) / px;
            let cy = (half_extent - p[1]) / px;
            for a in 0..360 {
                let t = a as f64 * core::f64::consts::PI / 180.0;
                for r in [6.0 + 4.0 * k as f64, 7.0 + 4.0 * k as f64] {
                    let x = (cx + r * libm::cos(t)) as i64;
                    let y = (cy + r * libm::sin(t)) as i64;
                    if x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
                        let o = (y as usize * size + x as usize) * 3;
                        out[o..o + 3].copy_from_slice(col);
                    }
                }
            }
        }
        out
    }
}

/// Placeholder map colour of a notable system by spectral letter.
pub fn spectral_color(s: crate::Spectral) -> [u8; 3] {
    use crate::Spectral::*;
    match s {
        O => [150, 170, 255],
        B => [170, 200, 255],
        A => [235, 240, 255],
        F => [255, 250, 220],
        G => [255, 235, 120],
        K => [255, 170, 80],
        M => [255, 90, 60],
        D => [120, 255, 230],
    }
}

/// Pixel projection of [`crate::Universe::render_map`]: universe position →
/// image pixel in panel 0 (x–y) or 1 (x–z). Tools use it to mark and pick
/// galaxies on the map.
#[derive(Clone, Copy, Debug)]
pub struct UniverseProjection {
    pub size: usize,
    span: f64,
    mid: [f64; 3],
}

impl UniverseProjection {
    /// Image width of the two panels.
    pub fn width(&self) -> usize {
        self.size * 2 + 8
    }

    /// `p` (universe pc) → pixel `(x, y)` in the whole image.
    pub fn px(&self, p: [f64; 3], panel: usize) -> (f64, f64) {
        let size = self.size as f64;
        let (a, b) = if panel == 0 { (0, 1) } else { (0, 2) };
        let x = (p[a] - self.mid[a]) / self.span * size + size * 0.5;
        let y = size * 0.5 - (p[b] - self.mid[b]) / self.span * size;
        (x + (panel * (self.size + 8)) as f64, y)
    }
}

impl crate::Universe {
    /// The projection [`Universe::render_map`](crate::Universe::render_map) draws with.
    pub fn map_projection(&self, size: usize) -> UniverseProjection {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for g in &self.galaxies {
            for c in 0..3 {
                lo[c] = lo[c].min(g.pos[c]);
                hi[c] = hi[c].max(g.pos[c]);
            }
        }
        let span = (0..3).map(|c| hi[c] - lo[c]).fold(0.0, f64::max) * 1.08;
        let mid = [0, 1, 2].map(|c| 0.5 * (lo[c] + hi[c]));
        UniverseProjection { size, span, mid }
    }

    /// Universe map: two panels (x–y and x–z projections, `size`² each, side
    /// by side) of the whole web: filaments as faint lines, node radii as
    /// faint rings, galaxies as dots coloured by type (`GalaxyType::color`),
    /// sized by light; the home galaxy gets a white ring.
    pub fn render_map(&self, size: usize) -> (usize, usize, Vec<u8>) {
        let w = size * 2 + 8;
        let h = size;
        let mut out = vec![8u8; w * h * 3];
        let proj = self.map_projection(size);
        let span = proj.span;
        let to_px = |p: [f64; 3], panel: usize| proj.px(p, panel);
        let put = |out: &mut Vec<u8>, x: i64, y: i64, col: [u8; 3], add: bool| {
            if x < 0 || y < 0 || x as usize >= w || y as usize >= h {
                return;
            }
            let o = (y as usize * w + x as usize) * 3;
            for c in 0..3 {
                out[o + c] = if add {
                    out[o + c].saturating_add(col[c])
                } else {
                    col[c]
                };
            }
        };
        // separator
        for y in 0..h {
            for x in size..size + 8 {
                put(&mut out, x as i64, y as i64, [40, 40, 40], false);
            }
        }
        let km = self.galaxies.iter().map(|g| g.stars).fold(0.0, f64::max);
        for panel in 0..2 {
            for &(a, b) in &self.filaments {
                let (x0, y0) = to_px(self.nodes[a as usize].pos, panel);
                let (x1, y1) = to_px(self.nodes[b as usize].pos, panel);
                let n = (libm::fabs(x1 - x0).max(libm::fabs(y1 - y0)) as usize).max(1);
                for i in 0..=n {
                    let t = i as f64 / n as f64;
                    put(
                        &mut out,
                        (x0 + (x1 - x0) * t) as i64,
                        (y0 + (y1 - y0) * t) as i64,
                        [22, 22, 30],
                        true,
                    );
                }
            }
            for nd in &self.nodes {
                let (cx, cy) = to_px(nd.pos, panel);
                let r = nd.radius / span * size as f64;
                for a in 0..720 {
                    let t = a as f64 * core::f64::consts::PI / 360.0;
                    put(
                        &mut out,
                        (cx + r * libm::cos(t)) as i64,
                        (cy + r * libm::sin(t)) as i64,
                        [30, 30, 45],
                        false,
                    );
                }
            }
            for g in &self.galaxies {
                let (cx, cy) = to_px(g.pos, panel);
                let r = (2.0 + 7.0 * libm::pow(g.stars / km, 0.25)) * size as f64 / 1024.0;
                let col = g.kind.color();
                let ri = libm::ceil(r) as i64 + 4;
                for dy in -ri..=ri {
                    for dx in -ri..=ri {
                        let d = libm::sqrt((dx * dx + dy * dy) as f64);
                        let (x, y) = (cx as i64 + dx, cy as i64 + dy);
                        if d <= r {
                            put(&mut out, x, y, col, false);
                        } else if g.id == crate::GalaxyId::HOME && d > r + 2.0 && d <= r + 3.5 {
                            put(&mut out, x, y, [255, 255, 255], false);
                        }
                    }
                }
            }
        }
        (w, h, out)
    }
}
