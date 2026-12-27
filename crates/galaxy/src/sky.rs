//! Per-mission skybox: the brightest stars seen from one position, splatted
//! into a cubemap, over a diffuse glow layer integrated from the density
//! model (the galactic band, bulge and arm haze). Built once at mission load.
//!
//! Units: pixel values are radiance in V-band flux (1 = a magnitude-0 star)
//! per face-centre texel solid angle, times `exposure`. The glow layer only adds the light of stars too faint to be
//! drawn individually, so stars + glow = the model's total starlight.

use crate::catalog::Visible;
use crate::model::{Geo, Kind, KINDS};
use crate::Galaxy;
use std::time::Instant;

/// Cubemap face order +X, -X, +Y, -Y, +Z, -Z (GPU convention).
pub const FACES: usize = 6;

#[derive(Clone, Debug)]
pub struct SkyParams {
    /// Pixels per cubemap face edge.
    pub face_res: usize,
    /// Faintest apparent magnitude gathered as an individual star.
    pub mag_limit: f64,
    /// At most this many stars are drawn (brightest first).
    pub max_stars: usize,
    /// Stars closer than this (pc) are local objects, not sky.
    pub min_star_distance: f64,
    /// Gaussian size of a faint star, pixels.
    pub star_sigma_px: f64,
    /// Overall brightness: pixel = flux × exposure.
    pub exposure: f64,
    /// Extra gain on the diffuse layer (placeholder until Art sets the look).
    pub glow_gain: f64,
    /// Emission-nebula haze, in units of the local B-star light.
    pub nebula_gain: f64,
    /// Glow layer samples per face edge (bilinearly upsampled).
    pub glow_res: usize,
    /// Glow ray step: `clamp(s × glow_step_frac, 1, glow_step_max)` pc.
    pub glow_step_frac: f64,
    pub glow_step_max: f64,
    /// Rotation from cubemap lookup space to the galactic frame (rows: galactic x, y, z).
    pub to_galaxy: [[f64; 3]; 3],
}

impl Default for SkyParams {
    fn default() -> Self {
        SkyParams {
            face_res: 1024,
            mag_limit: 7.5,
            max_stars: 40_000,
            min_star_distance: 0.2,
            star_sigma_px: 0.6,
            exposure: 40.0,
            glow_gain: 2.0,
            nebula_gain: 0.6,
            glow_res: 48,
            glow_step_frac: 0.1,
            glow_step_max: 300.0,
            to_galaxy: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SkyStats {
    pub stars_gathered: usize,
    pub stars_drawn: usize,
    pub gather_ms: f64,
    pub glow_ms: f64,
    pub splat_ms: f64,
    pub total_ms: f64,
    /// Magnitude of the faintest star drawn.
    pub faintest_drawn: f64,
}

pub struct SkyCube {
    pub res: usize,
    /// Linear RGB per face, row-major, row 0 at the top.
    pub faces: Vec<Vec<[f32; 3]>>,
    pub stats: SkyStats,
    pub brightest: Vec<Visible>,
}

/// Lookup direction of face `f` at `u, v` ∈ [-1, 1] (v grows downwards).
#[inline]
pub fn cube_dir(f: usize, u: f64, v: f64) -> [f64; 3] {
    match f {
        0 => [1.0, -v, -u],
        1 => [-1.0, -v, u],
        2 => [u, 1.0, v],
        3 => [u, -1.0, -v],
        4 => [u, -v, 1.0],
        _ => [-u, -v, -1.0],
    }
}

/// Inverse of [`cube_dir`] onto face `f` (not clamped to the face).
#[inline]
pub fn cube_project(f: usize, l: [f64; 3]) -> Option<(f64, f64)> {
    let a = match f {
        0 => l[0],
        1 => -l[0],
        2 => l[1],
        3 => -l[1],
        4 => l[2],
        _ => -l[2],
    };
    if a <= 1e-6 {
        return None;
    }
    let (u, v) = match f {
        0 => (-l[2], -l[1]),
        1 => (l[2], -l[1]),
        2 => (l[0], l[2]),
        3 => (l[0], -l[2]),
        4 => (l[0], -l[1]),
        _ => (-l[0], -l[1]),
    };
    Some((u / a, v / a))
}

#[inline]
fn norm(v: [f64; 3]) -> [f64; 3] {
    let l = libm::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
    v.map(|c| c / l)
}

#[inline]
fn mul(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])
}

#[inline]
fn mul_t(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|c| m[0][c] * v[0] + m[1][c] * v[1] + m[2][c] * v[2])
}

/// Relative extinction per channel (R, G, B) for 1 mag of V.
pub const REDDEN: [f64; 3] = [0.75, 1.0, 1.3];
/// Placeholder emission-nebula colour (H-alpha pink).
pub const NEBULA_RGB: [f64; 3] = [1.0, 0.35, 0.45];

/// Colour scaled to unit luminance, so drawn brightness = V flux.
fn unit_lum(c: [f32; 3]) -> [f64; 3] {
    let c = c.map(|v| v as f64);
    let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    c.map(|v| v / y.max(1e-6))
}

/// Mean placeholder colour of each kind (unit luminance).
pub fn kind_colors() -> [[f64; 3]; 10] {
    let mut kind_rgb = [[0.0; 3]; 10];
    for (i, k) in KINDS.iter().enumerate() {
        let t = if i == Kind::Giant.idx() {
            4500.0
        } else if i == Kind::Supergiant.idx() {
            9000.0
        } else {
            0.5 * (k.temp_hot + k.temp_cool)
        };
        kind_rgb[i] = unit_lum(crate::catalog::color_of_temperature(t));
    }
    kind_rgb
}

impl Galaxy {
    /// Diffuse light per steradian (flux units) along one ray, of stars fainter
    /// than `mag_limit` plus nebula haze, dimmed and reddened by dust.
    pub fn glow_ray(
        &self,
        obs: [f64; 3],
        dir: [f64; 3],
        p: &SkyParams,
        kind_rgb: &[[f64; 3]; 10],
    ) -> [f64; 3] {
        let m = &self.model;
        let mut out = [0.0; 3];
        let mut av = 0.0;
        let mut s = 0.5;
        let b_flux = m.lum[Kind::B.idx()].mean_flux;
        loop {
            let ds = (s * p.glow_step_frac).clamp(1.0, p.glow_step_max);
            let sm = s + 0.5 * ds;
            let pt = [
                obs[0] + dir[0] * sm,
                obs[1] + dir[1] * sm,
                obs[2] + dir[2] * sm,
            ];
            let g = Geo::new(pt);
            let outward = pt[0] * dir[0] + pt[1] * dir[1] + pt[2] * dir[2] > 0.0;
            if outward && (g.r_cyl > 22000.0 || g.z.abs() > 8000.0) {
                break;
            }
            if sm > 60000.0 {
                break;
            }
            let d = m.densities(pt);
            let dust = m.dust(&g, d.arm, d.fade) * ds;
            let av_mid = av + 0.5 * dust;
            let thr = p.mag_limit - 5.0 * libm::log10(sm / 10.0) - av_mid;
            let mut e = [0.0; 3];
            for (i, rho) in d.kind.iter().enumerate() {
                if *rho <= 0.0 {
                    continue;
                }
                let t = &m.lum[i];
                let j = rho * t.mean_flux * t.fainter_than(thr);
                for c in 0..3 {
                    e[c] += j * kind_rgb[i][c];
                }
            }
            let neb = p.nebula_gain * d.kind[Kind::B.idx()] * b_flux;
            for c in 0..3 {
                let tr = libm::exp10(-0.4 * av_mid * REDDEN[c]);
                out[c] += 100.0 * (e[c] + neb * NEBULA_RGB[c]) * tr * ds;
            }
            av += dust;
            s += ds;
        }
        out
    }

    /// Build the skybox seen from `obs` (galactocentric pc).
    pub fn build_sky(&self, obs: [f64; 3], p: &SkyParams) -> SkyCube {
        let t0 = Instant::now();
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .max(1);

        // 1. stars
        let mut stars = self.visible_stars(obs, p.mag_limit, p.min_star_distance);
        let gathered = stars.len();
        stars.truncate(p.max_stars);
        let t_gather = t0.elapsed().as_secs_f64() * 1000.0;

        // 2. glow grid: G×G samples per face including the edges, so faces meet.
        let t1 = Instant::now();
        let gres = p.glow_res.max(2);
        let kind_rgb = kind_colors();
        let n_rays = FACES * gres * gres;
        let mut glow = vec![[0.0f64; 3]; n_rays];
        let chunk = n_rays.div_ceil(threads);
        std::thread::scope(|sc| {
            for (ci, part) in glow.chunks_mut(chunk).enumerate() {
                let kind_rgb = &kind_rgb;
                sc.spawn(move || {
                    for (k, px) in part.iter_mut().enumerate() {
                        let idx = ci * chunk + k;
                        let f = idx / (gres * gres);
                        let r = idx % (gres * gres);
                        let (iy, ix) = (r / gres, r % gres);
                        let u = -1.0 + 2.0 * ix as f64 / (gres - 1) as f64;
                        let v = -1.0 + 2.0 * iy as f64 / (gres - 1) as f64;
                        let dir = norm(mul(&p.to_galaxy, cube_dir(f, u, v)));
                        *px = self.glow_ray(obs, dir, p, kind_rgb);
                    }
                });
            }
        });
        // upsample into the faces, × pixel solid angle
        let res = p.face_res;
        let mut faces: Vec<Vec<[f32; 3]>> = vec![vec![[0.0; 3]; res * res]; FACES];
        let gain = p.exposure * p.glow_gain;
        std::thread::scope(|sc| {
            for (f, face) in faces.iter_mut().enumerate() {
                let glow = &glow;
                sc.spawn(move || {
                    let g = &glow[f * gres * gres..(f + 1) * gres * gres];
                    let px_w = 2.0 / res as f64;
                    for y in 0..res {
                        let v = (y as f64 + 0.5) * px_w - 1.0;
                        let gy = (v + 1.0) * 0.5 * (gres - 1) as f64;
                        let y0 = (gy as usize).min(gres - 2);
                        let fy = gy - y0 as f64;
                        for x in 0..res {
                            let u = (x as f64 + 0.5) * px_w - 1.0;
                            let gx = (u + 1.0) * 0.5 * (gres - 1) as f64;
                            let x0 = (gx as usize).min(gres - 2);
                            let fx = gx - x0 as f64;
                            // radiance × the solid angle of a face-centre texel
                            let omega = px_w * px_w;
                            let a = g[y0 * gres + x0];
                            let b = g[y0 * gres + x0 + 1];
                            let c = g[(y0 + 1) * gres + x0];
                            let d = g[(y0 + 1) * gres + x0 + 1];
                            let out = &mut face[y * res + x];
                            for ch in 0..3 {
                                let top = a[ch] + (b[ch] - a[ch]) * fx;
                                let bot = c[ch] + (d[ch] - c[ch]) * fx;
                                out[ch] = ((top + (bot - top) * fy) * omega * gain) as f32;
                            }
                        }
                    }
                });
            }
        });
        let t_glow = t1.elapsed().as_secs_f64() * 1000.0;

        // 3. splat stars (energy-conserving Gaussians; a star near an edge
        //    is drawn into every face its footprint touches)
        let t2 = Instant::now();
        let mut faintest = f64::NEG_INFINITY;
        for s in &stars {
            faintest = faintest.max(s.app_mag);
            let l = mul_t(&p.to_galaxy, s.dir);
            let flux = libm::exp10(-0.4 * s.app_mag) * p.exposure;
            let base = unit_lum(s.star.color);
            let col = [0, 1, 2].map(|c| base[c] * libm::exp10(-0.4 * s.av * (REDDEN[c] - 1.0)));
            let sigma = p.star_sigma_px * (1.0 + 0.2 * (2.0 - s.app_mag).max(0.0)).min(4.0);
            let rad = libm::ceil(3.0 * sigma) as i64;
            let norm_k = 1.0 / (2.0 * core::f64::consts::PI * sigma * sigma);
            for (f, face) in faces.iter_mut().enumerate() {
                let Some((u, v)) = cube_project(f, l) else {
                    continue;
                };
                let cx = (u + 1.0) * 0.5 * res as f64 - 0.5;
                let cy = (v + 1.0) * 0.5 * res as f64 - 0.5;
                let (ix, iy) = (libm::round(cx) as i64, libm::round(cy) as i64);
                // texels shrink towards the corners: store radiance, not flux per texel
                let q = 1.0 + u * u + v * v;
                let flux = flux * q * libm::sqrt(q);
                if ix < -rad || iy < -rad || ix >= res as i64 + rad || iy >= res as i64 + rad {
                    continue;
                }
                for y in (iy - rad).max(0)..=(iy + rad).min(res as i64 - 1) {
                    for x in (ix - rad).max(0)..=(ix + rad).min(res as i64 - 1) {
                        let dx = x as f64 - cx;
                        let dy = y as f64 - cy;
                        let w =
                            norm_k * libm::exp(-(dx * dx + dy * dy) / (2.0 * sigma * sigma)) * flux;
                        let o = &mut face[y as usize * res + x as usize];
                        for c in 0..3 {
                            o[c] += (w * col[c]) as f32;
                        }
                    }
                }
            }
        }
        let t_splat = t2.elapsed().as_secs_f64() * 1000.0;
        let drawn = stars.len();
        stars.truncate(64);
        SkyCube {
            res,
            faces,
            stats: SkyStats {
                stars_gathered: gathered,
                stars_drawn: drawn,
                gather_ms: t_gather,
                glow_ms: t_glow,
                splat_ms: t_splat,
                total_ms: t0.elapsed().as_secs_f64() * 1000.0,
                faintest_drawn: faintest,
            },
            brightest: stars,
        }
    }
}

impl SkyCube {
    /// Nearest-texel sample in cubemap lookup space.
    pub fn sample(&self, l: [f64; 3]) -> [f32; 3] {
        let ax = [l[0].abs(), l[1].abs(), l[2].abs()];
        let f = if ax[0] >= ax[1] && ax[0] >= ax[2] {
            if l[0] > 0.0 {
                0
            } else {
                1
            }
        } else if ax[1] >= ax[2] {
            if l[1] > 0.0 {
                2
            } else {
                3
            }
        } else if l[2] > 0.0 {
            4
        } else {
            5
        };
        let (u, v) = cube_project(f, l).unwrap_or((0.0, 0.0));
        let x = (((u + 1.0) * 0.5 * self.res as f64) as usize).min(self.res - 1);
        let y = (((v + 1.0) * 0.5 * self.res as f64) as usize).min(self.res - 1);
        self.faces[f][y * self.res + x]
    }

    /// Equirectangular panorama in the galactic frame, centred on the
    /// direction from `obs` to the galactic centre; north galactic pole up.
    /// Each output pixel averages a few cube samples. Returns sRGB bytes.
    pub fn panorama(
        &self,
        obs: [f64; 3],
        to_galaxy: &[[f64; 3]; 3],
        width: usize,
    ) -> (usize, usize, Vec<u8>) {
        let h = width / 2;
        let l0 = libm::atan2(-obs[1], -obs[0]);
        let mut out = vec![0u8; width * h * 3];
        let ss = 3;
        for y in 0..h {
            for x in 0..width {
                let mut acc = [0.0f32; 3];
                for sy in 0..ss {
                    for sx in 0..ss {
                        let fx = (x as f64 + (sx as f64 + 0.5) / ss as f64) / width as f64;
                        let fy = (y as f64 + (sy as f64 + 0.5) / ss as f64) / h as f64;
                        let lon = l0 + (0.5 - fx) * core::f64::consts::TAU;
                        let lat = (0.5 - fy) * core::f64::consts::PI;
                        let d = [
                            libm::cos(lat) * libm::cos(lon),
                            libm::cos(lat) * libm::sin(lon),
                            libm::sin(lat),
                        ];
                        let c = self.sample(mul_t(to_galaxy, d));
                        for i in 0..3 {
                            acc[i] += c[i];
                        }
                    }
                }
                for i in 0..3 {
                    // a few cube texels per output pixel: sum keeps point stars visible
                    let v = acc[i] / (ss * ss) as f32 * 2.0;
                    out[(y * width + x) * 3 + i] = to_srgb8(v / (1.0 + v));
                }
            }
        }
        (width, h, out)
    }
}

pub fn to_srgb8(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * libm::powf(v, 1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5) as u8
}
