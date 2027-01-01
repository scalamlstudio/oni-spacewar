//! Per-mission skybox: the brightest stars seen from one position, splatted
//! into a cubemap, over a diffuse glow layer integrated from the density
//! model (the galactic band, bulge and arm haze). Built once at mission load.
//!
//! Units: pixel values are radiance in V-band flux (1 = a magnitude-0 star)
//! per face-centre texel solid angle, times `exposure`. The glow layer only adds the light of stars too faint to be
//! drawn individually, so stars + glow = the model's total starlight.

use crate::catalog::{Star, Visible};
use crate::model::{Geo, Kind, KINDS};
use crate::mood::{hex_linear, unit_luminance, Mood, RAW};
use crate::universe::{Distant, FaceOn};
use crate::Galaxy;
use std::time::Instant;

/// Cubemap face order +X, -X, +Y, -Y, +Z, -Z (GPU convention).
pub const FACES: usize = 6;

#[derive(Clone, Debug)]
pub struct SkyParams {
    /// Pixels per cubemap face edge.
    pub face_res: usize,
    /// Faintest apparent magnitude ever gathered as an individual star.
    pub mag_limit: f64,
    /// First gather limit; raised by 1 mag until `background_stars` are found
    /// (or `mag_limit` is reached), so a sparse sky gathers little.
    pub gather_mag_start: f64,
    /// Resolved background stars drawn (brightest first). The light of every
    /// fainter star goes into the diffuse glow instead (TAKOAI-155 tuning constant).
    pub background_stars: usize,
    /// The glow holds stars fainter than the faintest drawn star, but never
    /// brighter than this: undrawn stars brighter than `glow_floor_mag` are
    /// left out rather than smeared into a haze that greys the whole sky.
    pub glow_floor_mag: f64,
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
    /// Notable systems: apparent magnitudes fainter than `notable_soft_mag`
    /// are compressed by `notable_compress` and capped at `notable_faint_mag`
    /// (so every system reads as a glowing point, brighter ones bigger and
    /// stronger), then × `notable_gain`.
    pub notable_soft_mag: f64,
    pub notable_compress: f64,
    pub notable_faint_mag: f64,
    pub notable_gain: f64,
    /// Notable halo: Gaussian of `notable_halo_px` × size(brightness) pixels
    /// holding `notable_halo_share` of the light, and a wide glow
    /// `notable_glow_scale` × larger holding `notable_glow_share`.
    pub notable_halo_px: f64,
    pub notable_halo_share: f64,
    pub notable_glow_scale: f64,
    pub notable_glow_share: f64,
    /// Other galaxies: gain on top of `exposure × glow_gain` (1 = same
    /// surface-brightness scale as our own band).
    pub galaxies_gain: f64,
    /// Mood background floor, × the mood's background colour (linear).
    pub background_gain: f64,
    /// Rotation from cubemap lookup space to the galactic frame (rows: galactic x, y, z).
    pub to_galaxy: [[f64; 3]; 3],
}

impl Default for SkyParams {
    fn default() -> Self {
        SkyParams {
            face_res: 1024,
            mag_limit: 7.5,
            gather_mag_start: 4.5,
            background_stars: BACKGROUND_STARS,
            glow_floor_mag: 6.5,
            min_star_distance: 0.2,
            star_sigma_px: 0.6,
            exposure: 40.0,
            glow_gain: 2.0,
            nebula_gain: 0.6,
            glow_res: 48,
            glow_step_frac: 0.1,
            glow_step_max: 300.0,
            notable_soft_mag: 1.5,
            notable_compress: 0.1,
            notable_faint_mag: 2.5,
            notable_gain: 1.0,
            notable_halo_px: 3.0,
            notable_halo_share: 0.3,
            notable_glow_scale: 5.0,
            notable_glow_share: 0.15,
            galaxies_gain: 3.0,
            background_gain: 0.15,
            to_galaxy: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }
}

/// Default resolved background star count (TAKOAI-150 drew 40 000).
pub const BACKGROUND_STARS: usize = 500;
/// The settings shown in the TAKOAI-155 report and cycled by proto_flight's B key.
pub const BACKGROUND_PRESETS: [usize; 3] = [0, 500, 2000];

// ---------------------------------------------------------------- far-galaxy LOD
// design/STAR_SYSTEM_PLAN.md § 5.2 / § 5.3 (TAKOAI-198). Each other galaxy
// is drawn by its apparent radius in cubemap pixels and its distance.

/// Below this apparent radius (cubemap px) a galaxy is one point.
pub const LOD_POINT_PX: f64 = 1.5;
/// Stylised bright points on a far galaxy: none at `LOD_STARS_MIN_PX`,
/// rising linearly to `LOD_MAX_STARS` at `LOD_STARS_FULL_PX` (cubemap px).
pub const LOD_STARS_MIN_PX: f64 = 4.0;
pub const LOD_STARS_FULL_PX: f64 = 64.0;
pub const LOD_MAX_STARS: usize = 20;
/// Galaxies closer than this (pc, observer to centre) get their real notable
/// systems drawn (a satellite you are near), like the host galaxy.
pub const LOD_FULL_PC: f64 = 50_000.0;
/// Light of each stylised point, as a share of its galaxy's total light.
pub const LOD_STAR_SHARE: f64 = 0.02;

/// How one other galaxy is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GalaxyLod {
    /// One point with the galaxy's total light.
    Point,
    /// The face-on glow shape plus `stars` stylised bright points sampled
    /// from it (not real stars, not pickable; plan § 8 D10).
    Glow { stars: usize },
    /// Glow plus the galaxy's real notable systems (`Scene::neighbours`).
    Full,
}

/// Stylised bright points for a galaxy of apparent radius `r_px`:
/// `round(clamp((r_px − MIN) / (FULL − MIN), 0, 1) × LOD_MAX_STARS)`.
pub fn lod_stars(r_px: f64) -> usize {
    let t = ((r_px - LOD_STARS_MIN_PX) / (LOD_STARS_FULL_PX - LOD_STARS_MIN_PX)).clamp(0.0, 1.0);
    libm::round(t * LOD_MAX_STARS as f64) as usize
}

/// The LOD rule (plan § 5.2): within `LOD_FULL_PC` full; else a point below
/// `LOD_POINT_PX`; else the glow with [`lod_stars`] points.
pub fn galaxy_lod(r_px: f64, dist_pc: f64) -> GalaxyLod {
    if dist_pc < LOD_FULL_PC {
        GalaxyLod::Full
    } else if r_px < LOD_POINT_PX {
        GalaxyLod::Point
    } else {
        GalaxyLod::Glow {
            stars: lod_stars(r_px),
        }
    }
}

/// Apparent radius of a galaxy in cubemap pixels at `face_res`.
pub fn galaxy_radius_px(d: &Distant, face_res: usize) -> f64 {
    d.ang_radius / (2.0 / face_res as f64)
}

/// A near galaxy's notable systems with positions in the **host** galactic
/// frame (pc), for [`GalaxyLod::Full`].
#[derive(Clone, Debug)]
pub struct NeighbourSystems {
    pub galaxy: crate::GalaxyId,
    pub stars: Vec<Star>,
}

/// What else is in the sky besides the host galaxy's own stars and glow.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    /// The host galaxy's notable systems (drawn with halos).
    pub notables: &'a [Star],
    /// Other galaxies seen from the observer, and their face-on looks (by `GalaxyId`).
    pub distant: &'a [Distant],
    pub face_on: &'a [FaceOn],
    pub mood: &'a Mood,
    /// Notable systems of the galaxies at [`GalaxyLod::Full`]. A full-LOD
    /// galaxy missing here is drawn as [`GalaxyLod::Glow`] instead.
    pub neighbours: &'a [NeighbourSystems],
}

impl Scene<'_> {
    pub const EMPTY: Scene<'static> = Scene {
        notables: &[],
        distant: &[],
        face_on: &[],
        mood: &RAW,
        neighbours: &[],
    };
}

#[derive(Clone, Debug, Default)]
pub struct SkyStats {
    pub stars_gathered: usize,
    pub stars_drawn: usize,
    pub notables_drawn: usize,
    pub galaxies_drawn: usize,
    /// Galaxies large enough to be drawn as a shape (the rest are points).
    pub galaxies_resolved: usize,
    /// Galaxies per LOD: point, glow (+ stylised points), full.
    pub galaxies_lod: [usize; 3],
    /// Stylised bright points drawn on far galaxies.
    pub lod_stars_drawn: usize,
    /// Notable systems of full-LOD neighbour galaxies drawn.
    pub neighbour_systems_drawn: usize,
    pub gather_ms: f64,
    pub glow_ms: f64,
    pub splat_ms: f64,
    pub notables_ms: f64,
    pub galaxies_ms: f64,
    pub total_ms: f64,
    /// Magnitude of the faintest background star drawn.
    pub faintest_drawn: f64,
    /// Stars fainter than this (apparent) are in the glow layer.
    pub glow_limit: f64,
}

pub struct SkyCube {
    pub res: usize,
    /// Linear RGB per face, row-major, row 0 at the top.
    pub faces: Vec<Vec<[f32; 3]>>,
    pub stats: SkyStats,
    pub brightest: Vec<Visible>,
    /// Every notable system drawn, as seen (apparent magnitude before compression).
    pub notables: Vec<Visible>,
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

/// Diffuse light along one ray, split so the mood can tint the starlight
/// but not the emission haze.
#[derive(Clone, Copy, Debug, Default)]
pub struct GlowSample {
    /// Starlight of stars fainter than the limit, per steradian, after dust.
    pub stars: [f64; 3],
    /// Emission haze, per steradian, after dust.
    pub nebula: [f64; 3],
    /// V extinction along the whole ray (to the galaxy's edge).
    pub av: f64,
}

/// Energy-conserving Gaussian splat of `flux` (pixel units at the face
/// centre) at lookup direction `l` into every face its footprint touches.
fn splat(
    faces: &mut [Vec<[f32; 3]>],
    res: usize,
    l: [f64; 3],
    flux: f64,
    col: [f64; 3],
    sigma: f64,
) {
    let rad = libm::ceil(3.0 * sigma) as i64;
    let norm_k = 1.0 / (2.0 * core::f64::consts::PI * sigma * sigma);
    let inv2s2 = 1.0 / (2.0 * sigma * sigma);
    for (f, face) in faces.iter_mut().enumerate() {
        let Some((u, v)) = cube_project(f, l) else {
            continue;
        };
        let cx = (u + 1.0) * 0.5 * res as f64 - 0.5;
        let cy = (v + 1.0) * 0.5 * res as f64 - 0.5;
        if !cx.is_finite()
            || !cy.is_finite()
            || cx.abs() > 4.0 * res as f64
            || cy.abs() > 4.0 * res as f64
        {
            continue;
        }
        let (ix, iy) = (libm::round(cx) as i64, libm::round(cy) as i64);
        if ix < -rad || iy < -rad || ix >= res as i64 + rad || iy >= res as i64 + rad {
            continue;
        }
        // texels shrink towards the corners: store radiance, not flux per texel
        let q = 1.0 + u * u + v * v;
        let flux = flux * q * libm::sqrt(q);
        for y in (iy - rad).max(0)..=(iy + rad).min(res as i64 - 1) {
            let dy = y as f64 - cy;
            for x in (ix - rad).max(0)..=(ix + rad).min(res as i64 - 1) {
                let dx = x as f64 - cx;
                let w = norm_k * libm::exp(-(dx * dx + dy * dy) * inv2s2) * flux;
                let o = &mut face[y as usize * res + x as usize];
                for c in 0..3 {
                    o[c] += (w * col[c]) as f32;
                }
            }
        }
    }
}

/// Unit-luminance colour of a face-on look (its mean colour).
fn face_on_color(f: &FaceOn) -> [f64; 3] {
    let mut s = [0.0; 3];
    for p in &f.rad {
        for c in 0..3 {
            s[c] += p[c] as f64;
        }
    }
    unit_luminance(s)
}

/// Luminance of the TAKOAI-150 nebula colour: mood haze colours are scaled to it.
const NEBULA_Y: f64 = 0.2126 * NEBULA_RGB[0] + 0.7152 * NEBULA_RGB[1] + 0.0722 * NEBULA_RGB[2];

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
        let g = self.glow_sample(
            obs,
            dir,
            p,
            kind_rgb,
            p.mag_limit,
            NEBULA_RGB,
            p.nebula_gain,
        );
        [0, 1, 2].map(|c| g.stars[c] + g.nebula[c])
    }

    /// [`Galaxy::glow_ray`] with an explicit faint limit and nebula colour/gain.
    #[allow(clippy::too_many_arguments)]
    pub fn glow_sample(
        &self,
        obs: [f64; 3],
        dir: [f64; 3],
        p: &SkyParams,
        kind_rgb: &[[f64; 3]; 10],
        mag_limit: f64,
        nebula_rgb: [f64; 3],
        nebula_gain: f64,
    ) -> GlowSample {
        let m = &self.model;
        let [r_max, z_max] = m.p.extent;
        let s_max = r_max * (60000.0 / 22000.0);
        let mut out = GlowSample::default();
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
            if outward && (g.r_cyl > r_max || g.z.abs() > z_max) {
                break;
            }
            if sm > s_max {
                break;
            }
            let d = m.densities(pt);
            let dust = m.dust(&g, d.arm, d.fade) * ds;
            let av_mid = av + 0.5 * dust;
            let thr = mag_limit - 5.0 * libm::log10(sm / 10.0) - av_mid;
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
            let neb = nebula_gain * d.kind[Kind::B.idx()] * b_flux;
            for c in 0..3 {
                let tr = libm::exp10(-0.4 * av_mid * REDDEN[c]);
                out.stars[c] += 100.0 * e[c] * tr * ds;
                out.nebula[c] += 100.0 * neb * nebula_rgb[c] * tr * ds;
            }
            av += dust;
            s += ds;
        }
        out.av = av;
        out
    }

    /// Build the skybox seen from `obs` (galactocentric pc): stars and glow only.
    pub fn build_sky(&self, obs: [f64; 3], p: &SkyParams) -> SkyCube {
        self.build_sky_scene(obs, p, &Scene::EMPTY)
    }

    /// Build the skybox seen from `obs` with the notable systems, the other
    /// galaxies and the mood of `scene`.
    pub fn build_sky_scene(&self, obs: [f64; 3], p: &SkyParams, scene: &Scene) -> SkyCube {
        let t0 = Instant::now();
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .max(1);
        let mood = scene.mood;
        let exposure = p.exposure * mood.exposure;
        let res = p.face_res;
        let px_w = 2.0 / res as f64;
        let omega = px_w * px_w;

        // 1. background stars: the brightest `background_stars`, gathering
        //    deeper only as far as needed (notable systems are drawn separately)
        let notable_ids: std::collections::BTreeSet<_> =
            scene.notables.iter().map(|s| s.id).collect();
        let want = p.background_stars;
        let mut stars: Vec<Visible> = Vec::new();
        let mut lim = p.gather_mag_start.min(p.mag_limit);
        if want > 0 {
            loop {
                stars = self.visible_stars(obs, lim, p.min_star_distance);
                stars.retain(|v| !notable_ids.contains(&v.star.id));
                if stars.len() >= want || lim >= p.mag_limit {
                    break;
                }
                lim = (lim + 1.0).min(p.mag_limit);
            }
        }
        let gathered = stars.len();
        stars.truncate(want);
        // every star not drawn goes into the glow
        let glow_limit = if want == 0 {
            p.glow_floor_mag
        } else if stars.len() == want {
            stars.last().map(|v| v.app_mag).unwrap_or(lim)
        } else {
            lim
        }
        .max(p.glow_floor_mag.min(p.mag_limit));
        let t_gather = t0.elapsed().as_secs_f64() * 1000.0;

        // 2. glow grid: G×G samples per face including the edges, so faces meet.
        let t1 = Instant::now();
        let gres = p.glow_res.max(2);
        let kind_rgb = kind_colors();
        let neb_rgb = unit_luminance(hex_linear(mood.haze[0])).map(|v| v * NEBULA_Y);
        let band = unit_luminance(hex_linear(mood.band));
        let haze = unit_luminance(hex_linear(mood.haze[1]));
        let neb_gain = p.nebula_gain * mood.nebula;
        let n_rays = FACES * gres * gres;
        let mut glow = vec![[0.0f64; 3]; n_rays];
        let chunk = n_rays.div_ceil(threads);
        std::thread::scope(|sc| {
            for (ci, part) in glow.chunks_mut(chunk).enumerate() {
                let kind_rgb = &kind_rgb;
                let (band, haze) = (&band, &haze);
                sc.spawn(move || {
                    for (k, px) in part.iter_mut().enumerate() {
                        let idx = ci * chunk + k;
                        let f = idx / (gres * gres);
                        let r = idx % (gres * gres);
                        let (iy, ix) = (r / gres, r % gres);
                        let u = -1.0 + 2.0 * ix as f64 / (gres - 1) as f64;
                        let v = -1.0 + 2.0 * iy as f64 / (gres - 1) as f64;
                        let dir = norm(mul(&p.to_galaxy, cube_dir(f, u, v)));
                        let g =
                            self.glow_sample(obs, dir, p, kind_rgb, glow_limit, neb_rgb, neb_gain);
                        let st = mood.tint_glow(g.stars, band, haze);
                        *px = [0, 1, 2].map(|c| st[c] + g.nebula[c]);
                    }
                });
            }
        });
        // upsample into the faces, × pixel solid angle, over the mood's floor
        let mut faces: Vec<Vec<[f32; 3]>> = vec![vec![[0.0; 3]; res * res]; FACES];
        let gain = exposure * p.glow_gain;
        let floor = hex_linear(mood.background).map(|v| v * p.background_gain);
        std::thread::scope(|sc| {
            for (f, face) in faces.iter_mut().enumerate() {
                let glow = &glow;
                let floor = &floor;
                sc.spawn(move || {
                    let g = &glow[f * gres * gres..(f + 1) * gres * gres];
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
                            let a = g[y0 * gres + x0];
                            let b = g[y0 * gres + x0 + 1];
                            let c = g[(y0 + 1) * gres + x0];
                            let d = g[(y0 + 1) * gres + x0 + 1];
                            let out = &mut face[y * res + x];
                            for ch in 0..3 {
                                let top = a[ch] + (b[ch] - a[ch]) * fx;
                                let bot = c[ch] + (d[ch] - c[ch]) * fx;
                                out[ch] =
                                    ((top + (bot - top) * fy) * omega * gain + floor[ch]) as f32;
                            }
                        }
                    }
                });
            }
        });
        let t_glow = t1.elapsed().as_secs_f64() * 1000.0;

        // 3. other galaxies (under the stars)
        let t3 = Instant::now();
        let mut resolved = 0;
        let mut lod_count = [0usize; 3];
        let mut lod_stars_drawn = 0;
        let ggain = exposure * p.glow_gain * p.galaxies_gain;
        for d in scene.distant {
            let Some(fo) = scene.face_on.get(d.id.0 as usize) else {
                continue;
            };
            let lod = match galaxy_lod(d.ang_radius / px_w, d.dist) {
                GalaxyLod::Full if !scene.neighbours.iter().any(|n| n.galaxy == d.id) => {
                    galaxy_lod(d.ang_radius / px_w, f64::INFINITY)
                }
                l => l,
            };
            lod_count[match lod {
                GalaxyLod::Point => 0,
                GalaxyLod::Glow { .. } => 1,
                GalaxyLod::Full => 2,
            }] += 1;
            let far = d.dir.map(|v| v * self.model.p.extent[0] * 2.0);
            let av = self
                .model
                .extinction(obs, [obs[0] + far[0], obs[1] + far[1], obs[2] + far[2]]);
            let tr = [0, 1, 2].map(|c| libm::exp10(-0.4 * av * REDDEN[c]));
            let l = mul_t(&p.to_galaxy, d.dir);
            let r_px = d.ang_radius / px_w;
            if r_px < LOD_POINT_PX {
                let col = face_on_color(fo);
                let flux = libm::exp10(-0.4 * d.app_mag) * ggain;
                let sigma = p.star_sigma_px.max(0.5 * r_px);
                splat(
                    &mut faces,
                    res,
                    l,
                    flux,
                    [0, 1, 2].map(|c| col[c] * tr[c]),
                    sigma,
                );
                continue;
            }
            resolved += 1;
            if let GalaxyLod::Glow { stars } = lod {
                let col = face_on_color(fo);
                let flux = libm::exp10(-0.4 * d.app_mag) * ggain * LOD_STAR_SHARE;
                for dir in lod_points(d, fo, stars) {
                    let l = mul_t(&p.to_galaxy, dir);
                    let c = [0, 1, 2].map(|c| col[c] * tr[c]);
                    let core = p.star_sigma_px * 1.5;
                    splat(&mut faces, res, l, flux * 0.7, c, core);
                    splat(&mut faces, res, l, flux * 0.3, c, p.notable_halo_px);
                    lod_stars_drawn += 1;
                }
            }
            let ss = if r_px < 8.0 { 3 } else { 1 };
            let inv_q = 1.0 / d.q;
            for (f, face) in faces.iter_mut().enumerate() {
                let Some((u, v)) = cube_project(f, l) else {
                    continue;
                };
                let cx = (u + 1.0) * 0.5 * res as f64;
                let cy = (v + 1.0) * 0.5 * res as f64;
                let half = r_px * 2.6 + 2.0;
                let x0 = libm::floor(cx - half).max(0.0) as usize;
                let y0 = libm::floor(cy - half).max(0.0) as usize;
                let x1 = (libm::ceil(cx + half).max(0.0) as usize).min(res);
                let y1 = (libm::ceil(cy + half).max(0.0) as usize).min(res);
                for y in y0..y1 {
                    for x in x0..x1 {
                        let mut acc = [0.0; 3];
                        for sy in 0..ss {
                            for sx in 0..ss {
                                let uu = (x as f64 + (sx as f64 + 0.5) / ss as f64) * px_w - 1.0;
                                let vv = (y as f64 + (sy as f64 + 0.5) / ss as f64) * px_w - 1.0;
                                let r = norm(mul(&p.to_galaxy, cube_dir(f, uu, vv)));
                                let rw = r[0] * d.dir[0] + r[1] * d.dir[1] + r[2] * d.dir[2];
                                if rw <= 0.0 {
                                    continue;
                                }
                                let dl = [0, 1, 2].map(|c| r[c] / rw - d.dir[c]);
                                let a = d.dist
                                    * (dl[0] * d.e_maj[0]
                                        + dl[1] * d.e_maj[1]
                                        + dl[2] * d.e_maj[2]);
                                let b = d.dist
                                    * (dl[0] * d.e_min[0]
                                        + dl[1] * d.e_min[1]
                                        + dl[2] * d.e_min[2]);
                                let lx = d.to_local[0][0] * a + d.to_local[0][1] * b;
                                let ly = d.to_local[1][0] * a + d.to_local[1][1] * b;
                                let rad = fo.at(lx, ly);
                                for c in 0..3 {
                                    acc[c] += rad[c];
                                }
                            }
                        }
                        let k = omega * ggain * inv_q / (ss * ss) as f64;
                        let o = &mut face[y * res + x];
                        for c in 0..3 {
                            o[c] += (acc[c] * k * tr[c]) as f32;
                        }
                    }
                }
            }
        }
        let t_gal = t3.elapsed().as_secs_f64() * 1000.0;

        // 4. background stars (energy-conserving Gaussians)
        let t2 = Instant::now();
        let mut faintest = f64::NEG_INFINITY;
        for s in &stars {
            faintest = faintest.max(s.app_mag);
            let l = mul_t(&p.to_galaxy, s.dir);
            let flux = libm::exp10(-0.4 * s.app_mag) * exposure;
            let col = star_color(s);
            let sigma = p.star_sigma_px * (1.0 + 0.2 * (2.0 - s.app_mag).max(0.0)).min(4.0);
            splat(&mut faces, res, l, flux, col, sigma);
        }
        let t_splat = t2.elapsed().as_secs_f64() * 1000.0;

        // 5. notable systems: core + halo + wide glow
        let t4 = Instant::now();
        let mut notables = Vec::new();
        let mut neighbour_drawn = 0;
        let host_count = scene.notables.len();
        let neighbour_stars = scene.neighbours.iter().flat_map(|n| n.stars.iter());
        for (i, st) in scene.notables.iter().chain(neighbour_stars).enumerate() {
            let dv = [st.pos[0] - obs[0], st.pos[1] - obs[1], st.pos[2] - obs[2]];
            let dist = libm::sqrt(dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]);
            if dist < p.min_star_distance {
                continue;
            }
            let av = self.model.extinction(obs, st.pos);
            let app = st.abs_mag + 5.0 * libm::log10(dist / 10.0) + av;
            let v = Visible {
                star: st.clone(),
                dir: dv.map(|c| c / dist),
                dist,
                app_mag: app,
                av,
            };
            let m = if app > p.notable_soft_mag {
                (p.notable_soft_mag + (app - p.notable_soft_mag) * p.notable_compress)
                    .min(p.notable_faint_mag)
            } else {
                app
            };
            let flux = libm::exp10(-0.4 * m) * exposure * p.notable_gain;
            let col = star_color(&v);
            let l = mul_t(&p.to_galaxy, v.dir);
            let size = libm::exp10(-0.2 * (m - 2.5)).clamp(1.0, 3.0);
            let core = p.star_sigma_px * (1.0 + 0.2 * (2.0 - m).max(0.0)).min(4.0);
            let halo = p.notable_halo_px * size;
            let wide = halo * p.notable_glow_scale;
            let core_share = (1.0 - p.notable_halo_share - p.notable_glow_share).max(0.0);
            splat(&mut faces, res, l, flux * core_share, col, core);
            splat(&mut faces, res, l, flux * p.notable_halo_share, col, halo);
            splat(&mut faces, res, l, flux * p.notable_glow_share, col, wide);
            if i < host_count {
                notables.push(v);
            } else {
                neighbour_drawn += 1;
            }
        }
        let t_not = t4.elapsed().as_secs_f64() * 1000.0;

        let drawn = stars.len();
        stars.truncate(64);
        SkyCube {
            res,
            faces,
            stats: SkyStats {
                stars_gathered: gathered,
                stars_drawn: drawn,
                notables_drawn: notables.len(),
                galaxies_drawn: scene.distant.len(),
                galaxies_resolved: resolved,
                galaxies_lod: lod_count,
                lod_stars_drawn,
                neighbour_systems_drawn: neighbour_drawn,
                gather_ms: t_gather,
                glow_ms: t_glow,
                splat_ms: t_splat,
                notables_ms: t_not,
                galaxies_ms: t_gal,
                total_ms: t0.elapsed().as_secs_f64() * 1000.0,
                faintest_drawn: faintest,
                glow_limit,
            },
            brightest: stars,
            notables,
        }
    }
}

/// Directions (host galactic frame) of `n` stylised bright points on a far
/// galaxy: face-on texels picked ∝ their brightness with the galaxy's seed,
/// jittered inside the texel, then projected onto the sky like the glow.
/// Deterministic; no stars are generated.
pub fn lod_points(d: &Distant, fo: &FaceOn, n: usize) -> Vec<[f64; 3]> {
    if n == 0 || fo.rad.is_empty() {
        return Vec::new();
    }
    let mut cdf = Vec::with_capacity(fo.rad.len());
    let mut total = 0.0;
    for c in &fo.rad {
        total += (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).max(0.0) as f64;
        cdf.push(total);
    }
    if total <= 0.0 {
        return Vec::new();
    }
    // (major, minor) sky offset → local (x, y) is `to_local`; invert it
    let m = d.to_local;
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    if det.abs() < 1e-12 {
        return Vec::new();
    }
    let mut rng = crate::rng::Rng::new(crate::rng::hash(&[d.seed, 0x10d5_7a25]));
    let px = 2.0 * fo.half / fo.n as f64;
    (0..n)
        .map(|_| {
            let u = rng.f64() * total;
            let k = cdf.partition_point(|&c| c < u).min(cdf.len() - 1);
            let (ix, iy) = (k % fo.n, k / fo.n);
            let x = -fo.half + (ix as f64 + rng.f64()) * px;
            let y = fo.half - (iy as f64 + rng.f64()) * px;
            let a = (m[1][1] * x - m[0][1] * y) / det;
            let b = (-m[1][0] * x + m[0][0] * y) / det;
            norm([0, 1, 2].map(|c| d.dir[c] * d.dist + a * d.e_maj[c] + b * d.e_min[c]))
        })
        .collect()
}

/// Extinction beyond this many magnitudes no longer changes a star's colour.
const REDDEN_COLOR_CAP: f64 = 3.0;

/// Colour of a seen star, reddened by its extinction, at unit luminance
/// (the brightness comes from its magnitude, which already includes A_V).
fn star_color(s: &Visible) -> [f64; 3] {
    let base = unit_lum(s.star.color);
    let av = s.av.min(REDDEN_COLOR_CAP);
    unit_luminance([0, 1, 2].map(|c| base[c] * libm::exp10(-0.4 * av * (REDDEN[c] - 1.0))))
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
