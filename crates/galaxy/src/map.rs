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
        if g.r_cyl < 10000.0 {
            let n = 24;
            let dz = 3000.0 / n as f64;
            for i in 0..n {
                let z = -1500.0 + (i as f64 + 0.5) * dz;
                bulge += m.bulge_shape(&Geo::new([x, y, z])) * dz;
            }
            bulge *= m.bulge_c;
        }
        let mut out = [0.0; 3];
        let mut b_col = 0.0;
        for (i, k) in KINDS.iter().enumerate() {
            let thin = m.thin_c[i]
                * thin_r
                * 2.0
                * k.scale_height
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
        let r_ref = (sun[0] + sun[1] + sun[2]) / 3.0 * 0.05;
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
        let cs = self.model.p.cluster_sector_pc;
        let n = libm::ceil(half_extent / cs) as i32;
        for sx in -n..n {
            for sy in -n..n {
                for sz in -2..2 {
                    for c in self.clusters_in_sector([sx, sy, sz]) {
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
                            out[o + ch] =
                                out[o + ch].max(col[ch] / if c.age_myr > 300.0 { 3 } else { 1 });
                        }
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
