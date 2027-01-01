//! Zoom-in images (TAKOAI-199, `design/STAR_SYSTEM_PLAN.md` § 3.3, milestone
//! G5): the close-up the telescope pops out for a system (an orrery) or a
//! galaxy (a detailed face-on render), drawn on the CPU into an RGBA buffer
//! that any screen can upload as an `Image`.
//!
//! * **Observation level hiding** (plan § 3.2). A render at level `L` reads
//!   only what level `L` reveals, so nothing leaks: level 0 a dot and the
//!   designation; 1 the spectral colour, the class and a companion; 2 the
//!   star's size, the habitable zone, the snow line and one "?" silhouette per
//!   planet, belt and station; 3 every body on its orbit and the name. Galaxy
//!   close-ups are a blurred smudge below level 2 and the full detail image
//!   with the notable systems marked from level 2 (the name at 3).
//! * **Placeholder look.** Flat colours and thin lines from the constants
//!   below. Art designs the final style (palette per planet class, star disc
//!   and corona, line weights, icons, frame) in its own issue; bump
//!   [`ZOOM_STYLE_VERSION`] whenever the look changes.
//! * **Deterministic.** `libm` maths only and no clock, so the golden hashes
//!   in `tests/galaxy_tests/zoom.rs` hold on every machine. Presentation
//!   only: never part of any mission simulation.
//! * **Caching** ([`ZoomCache`]): an in-memory LRU of [`ZOOM_CACHE`] images
//!   plus an optional on-disk PNG cache keyed by `(target, level, size)` and
//!   the versions that decide the pixels ([`ZoomKey::file_name`]). Both can be
//!   deleted at any time; they are rebuilt on demand.

use crate::atlas::{Atlas, SystemId, GENERATOR_VERSION};
use crate::map::spectral_color;
use crate::model::Kind;
use crate::system::{BeltKind, PlanetClass, StationRole, System, SYSTEM_RULES_VERSION};
use crate::universe::GalaxyId;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Version of the zoom-in look. Bump it (and the golden hashes) when a
/// change to this file changes pixels on purpose; the disk cache keys on it.
pub const ZOOM_STYLE_VERSION: u32 = 1;
/// Default image size, px (plan § 5.3 `ZOOM_RES`).
pub const ZOOM_RES: usize = 512;
/// In-memory cache capacity, images (plan § 5.3 `ZOOM_CACHE`).
pub const ZOOM_CACHE: usize = 32;
/// Highest observation level (3 = surveyed, everything shown).
pub const MAX_LEVEL: u8 = 3;

// ---- placeholder style (Art replaces these, § 3.3) ----

/// Vertical squash of the orbit ellipses (1 = seen face-on).
pub const ORBIT_TILT: f64 = 0.5;
const BACKGROUND: [u8; 3] = [6, 8, 16];
const ORBIT_RGB: [u8; 3] = [70, 80, 110];
const COMPANION_ORBIT_RGB: [u8; 3] = [120, 110, 80];
const HZ_RGB: [u8; 3] = [60, 200, 110];
const SNOW_RGB: [u8; 3] = [150, 200, 255];
const UNKNOWN_RGB: [u8; 3] = [95, 100, 115];
const LABEL_RGB: [u8; 3] = [225, 230, 240];
const SUBLABEL_RGB: [u8; 3] = [150, 160, 180];

/// Placeholder colour of a planet class.
pub fn planet_color(c: PlanetClass) -> [u8; 3] {
    match c {
        PlanetClass::Lava => [235, 95, 45],
        PlanetClass::Rocky => [155, 135, 115],
        PlanetClass::Temperate => [70, 150, 225],
        PlanetClass::Ice => [205, 225, 240],
        PlanetClass::GasGiant => [215, 175, 120],
        PlanetClass::IceGiant => [110, 175, 215],
    }
}

/// Placeholder colour of a belt kind.
pub fn belt_color(k: BeltKind) -> [u8; 3] {
    match k {
        BeltKind::Rocky => [160, 140, 110],
        BeltKind::Icy => [175, 205, 235],
        BeltKind::Debris => [210, 125, 90],
    }
}

/// Placeholder colour of a station role.
pub fn station_color(r: StationRole) -> [u8; 3] {
    match r {
        StationRole::Trade => [255, 210, 80],
        StationRole::Military => [255, 85, 85],
        StationRole::Research => [120, 220, 255],
        StationRole::Mining => [205, 160, 95],
    }
}

/// A square RGBA8 image, rows top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoomImage {
    pub size: usize,
    pub rgba: Vec<u8>,
}

/// What a zoom-in image shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ZoomTarget {
    System(SystemId),
    Galaxy(GalaxyId),
}

/// Cache key: the target, the observation level (clamped to 0–3) and the size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ZoomKey {
    pub target: ZoomTarget,
    pub level: u8,
    pub size: usize,
}

impl ZoomKey {
    pub fn system(id: SystemId, level: u8, size: usize) -> ZoomKey {
        ZoomKey {
            target: ZoomTarget::System(id),
            level: level.min(MAX_LEVEL),
            size,
        }
    }

    pub fn galaxy(g: GalaxyId, level: u8, size: usize) -> ZoomKey {
        ZoomKey {
            target: ZoomTarget::Galaxy(g),
            level: level.min(MAX_LEVEL),
            size,
        }
    }

    /// Disk-cache file name. It carries every version that decides the
    /// pixels (style, system rules, generator), so a stale file is never read.
    pub fn file_name(&self) -> String {
        let v = format!("v{ZOOM_STYLE_VERSION}.{SYSTEM_RULES_VERSION}.{GENERATOR_VERSION}");
        match self.target {
            ZoomTarget::System(id) => {
                let s = id.star;
                format!(
                    "sys_g{}_{}_{}_{}_{}_{}_l{}_{}_{v}.png",
                    id.galaxy.0,
                    s.grid,
                    s.sector[0],
                    s.sector[1],
                    s.sector[2],
                    s.index,
                    self.level,
                    self.size
                )
            }
            ZoomTarget::Galaxy(g) => {
                format!("gal_g{}_l{}_{}_{v}.png", g.0, self.level, self.size)
            }
        }
    }
}

/// Render `key` without any cache, or `None` if its target doesn't exist.
pub fn render(atlas: &Atlas, key: &ZoomKey) -> Option<ZoomImage> {
    match key.target {
        ZoomTarget::System(id) => render_system(atlas, id, key.level, key.size),
        ZoomTarget::Galaxy(g) => render_galaxy(atlas, g, key.level, key.size),
    }
}

/// The orrery of a system at an observation level.
pub fn render_system(atlas: &Atlas, id: SystemId, level: u8, size: usize) -> Option<ZoomImage> {
    Some(render_system_record(&atlas.system(id)?, level, size))
}

/// The orrery of a generated record (pure: the same record, level and size
/// always give the same pixels). Reads only what `level` reveals.
pub fn render_system_record(sys: &System, level: u8, size: usize) -> ZoomImage {
    let level = level.min(MAX_LEVEL);
    let n = size.max(16);
    let nf = n as f64;
    let mut cv = Canvas::new(n, BACKGROUND);
    let (cx, cy) = (0.5 * nf, 0.53 * nf);
    let p = &sys.physics;
    let star = &sys.star;
    let text_scale = (n / 256).max(1);

    // the star's disc: a fixed placeholder size until level 2 reveals the radius
    let star_r = match level {
        0 => (nf * 0.012).max(1.5),
        1 => nf * 0.03,
        _ => nf * (0.03 + 0.02 * libm::log10(p.radius_sun)).clamp(0.008, 0.09),
    };
    let star_r = star_r.max(1.5);
    let r_in = star_r * 1.8 + nf * 0.02;
    let r_out = nf * 0.47;

    // log-scale orbits between the innermost and outermost things shown
    let scale = if level >= 2 {
        let mut lo = p.habitable_au[0];
        let mut hi = p.snow_line_au.max(p.habitable_au[1]);
        if level >= 3 {
            let b = &sys.bodies;
            let orbits = b
                .planets
                .iter()
                .map(|x| x.orbit_au)
                .chain(b.belts.iter().flat_map(|x| [x.inner_au, x.outer_au]))
                .chain(b.stations.iter().map(|x| x.orbit_au))
                .chain(p.companion.iter().map(|c| c.separation_au));
            for a in orbits {
                lo = lo.min(a);
                hi = hi.max(a);
            }
        }
        let l0 = libm::log10(lo) - 0.25;
        let mut l1 = libm::log10(hi) + 0.15;
        if l1 - l0 < 1.0 {
            l1 = l0 + 1.0;
        }
        Some(LogScale {
            l0,
            l1,
            r_in,
            r_out,
        })
    } else {
        None
    };

    if let Some(s) = &scale {
        // habitable zone band and snow line (level 2: they follow from L)
        let [h0, h1] = [s.px(p.habitable_au[0]), s.px(p.habitable_au[1])];
        cv.annulus(cx, cy, h0, h1, ORBIT_TILT, HZ_RGB, 0.16);
        cv.ellipse(cx, cy, h0, ORBIT_TILT, HZ_RGB, 0.45, None);
        cv.ellipse(cx, cy, h1, ORBIT_TILT, HZ_RGB, 0.45, None);
        cv.ellipse(
            cx,
            cy,
            s.px(p.snow_line_au),
            ORBIT_TILT,
            SNOW_RGB,
            0.7,
            Some((6, 5)),
        );
    }

    // star colour: white at level 0, spectral from level 1
    let star_col = if level == 0 {
        [230, 230, 230]
    } else {
        spectral_color(star.spectral)
    };
    if level >= 2 {
        cv.glow(cx, cy, star_r, star_r * 2.4, star_col, 0.45);
    }
    cv.disc(cx, cy, star_r, star_col, 1.0);

    // companion: beside the star at levels 1–2, on its orbit at 3
    if let (true, Some(c)) = (level >= 1, &p.companion) {
        let ratio = (c.mass_sun / p.mass_sun.max(1e-6)).clamp(0.05, 1.0);
        let cr = (star_r * libm::pow(ratio, 0.6)).max(1.5);
        let col = if level >= 2 {
            spectral_color(c.spectral)
        } else {
            UNKNOWN_RGB
        };
        match (&scale, level >= 3) {
            (Some(s), true) => {
                let r = s.px(c.separation_au);
                cv.ellipse(
                    cx,
                    cy,
                    r,
                    ORBIT_TILT,
                    COMPANION_ORBIT_RGB,
                    0.8,
                    Some((3, 4)),
                );
                let t = -0.75 * core::f64::consts::PI;
                let (x, y) = on_orbit(cx, cy, r, t);
                cv.glow(x, y, cr, cr * 2.0, col, 0.35);
                cv.disc(x, y, cr, col, 1.0);
            }
            _ => {
                let (x, y) = (cx + star_r * 1.6 + cr * 1.6, cy - star_r * 1.2);
                cv.disc(x, y, cr, col, 1.0);
            }
        }
    }

    let b = &sys.bodies;
    if let (Some(s), true) = (&scale, level >= 3) {
        for belt in &b.belts {
            let col = belt_color(belt.kind);
            let (a0, a1) = (s.px(belt.inner_au), s.px(belt.outer_au));
            for k in 0..3 {
                let r = a0 + (a1 - a0) * k as f64 / 2.0;
                cv.ellipse(cx, cy, r, ORBIT_TILT, col, 0.85, Some((1, 3 + k)));
            }
        }
        for pl in &b.planets {
            cv.ellipse(cx, cy, s.px(pl.orbit_au), ORBIT_TILT, ORBIT_RGB, 0.7, None);
        }
        for pl in &b.planets {
            let (x, y) = on_orbit(cx, cy, s.px(pl.orbit_au), pl.phase);
            let pr = planet_radius(nf, pl.radius_earth);
            if pl.rings {
                cv.ellipse(x, y, pr * 1.9, 0.35, [200, 190, 160], 0.9, None);
            }
            cv.shaded_disc(x, y, pr, planet_color(pl.class));
        }
        for (i, st) in b.stations.iter().enumerate() {
            // stations have no phase in the record: spread them by the golden angle
            let t = 0.6 + 2.399_963 * (i as f64 + 1.0);
            let (x, y) = on_orbit(cx, cy, s.px(st.orbit_au), t);
            let h = (nf * 0.008).max(1.5);
            cv.rect(
                x - h - 1.0,
                y - h - 1.0,
                2.0 * h + 2.0,
                2.0 * h + 2.0,
                [0, 0, 0],
                1.0,
            );
            cv.rect(x - h, y - h, 2.0 * h, 2.0 * h, station_color(st.role), 1.0);
        }
    } else if level == 2 {
        // counts only: one "?" silhouette per body, in a row under the star
        let y = nf * 0.9;
        let step = nf * 0.055;
        let count = b.planets.len() + b.belts.len() + b.stations.len();
        let mut x = cx - step * (count as f64 - 1.0) * 0.5;
        let r = (nf * 0.018).max(2.0);
        for _ in &b.planets {
            cv.disc(x, y, r, UNKNOWN_RGB, 1.0);
            cv.text_centered(x, y, "?", text_scale, BACKGROUND);
            x += step;
        }
        for _ in &b.belts {
            cv.ellipse(x, y, r, 1.0, UNKNOWN_RGB, 1.0, Some((1, 2)));
            cv.text_centered(x, y, "?", text_scale, UNKNOWN_RGB);
            x += step;
        }
        for _ in &b.stations {
            cv.rect(x - r, y - r, 2.0 * r, 2.0 * r, UNKNOWN_RGB, 1.0);
            cv.text_centered(x, y, "?", text_scale, BACKGROUND);
            x += step;
        }
    }

    // labels
    let pad = (nf * 0.025).round();
    let title = match (&sys.name, level >= 3) {
        (Some(name), true) => format!("{}  {}", name, sys.designation),
        _ => sys.designation.clone(),
    };
    cv.text(pad, pad, &title, text_scale, LABEL_RGB);
    if level >= 1 {
        let mut sub = class_label(star.kind, star.spectral);
        if p.companion.is_some() || star.binary {
            sub.push_str(" BINARY");
        }
        cv.text(
            pad,
            pad + (9 * text_scale) as f64,
            &sub,
            text_scale,
            SUBLABEL_RGB,
        );
    }
    cv.into_image()
}

/// The face-on close-up of a galaxy at an observation level: a blurred
/// smudge below level 2, the detail render with its notable systems marked
/// (spectral colours) from level 2.
pub fn render_galaxy(atlas: &Atlas, g: GalaxyId, level: u8, size: usize) -> Option<ZoomImage> {
    if g.0 as usize >= atlas.galaxy_count() {
        return None;
    }
    let level = level.min(MAX_LEVEL);
    let n = size.max(16);
    let rec = atlas.galaxy(g);
    let model = atlas.galaxy_model(g);
    let half = 0.75 * rec.params.extent[0];
    let rgb = if level >= 2 {
        let dots: Vec<_> = atlas
            .systems(g)
            .iter()
            .map(|s| (s.pos, spectral_color(s.spectral)))
            .collect();
        model.render_map_with(n, half, &[], &dots)
    } else {
        let low = (n / 8).max(8);
        upscale(&model.render_map(low, half, &[]), low, n)
    };
    let mut cv = Canvas::from_rgb(n, &rgb);
    let ts = (n / 256).max(1);
    let pad = (n as f64 * 0.025).round();
    let title = match (&rec.lore.name, level >= 3) {
        (Some(name), true) => format!("{}  {}", name, crate::atlas::galaxy_designation(g)),
        _ => crate::atlas::galaxy_designation(g),
    };
    cv.text(pad, pad, &title, ts, LABEL_RGB);
    if level >= 1 {
        cv.text(
            pad,
            pad + (9 * ts) as f64,
            rec.kind.name(),
            ts,
            SUBLABEL_RGB,
        );
    }
    Some(cv.into_image())
}

/// "CLASS G", "K GIANT", "WHITE DWARF", ...
fn class_label(kind: Kind, spectral: crate::Spectral) -> String {
    let letter = format!("{spectral:?}");
    match kind {
        Kind::Giant => format!("{letter} GIANT"),
        Kind::Supergiant => format!("{letter} SUPERGIANT"),
        Kind::WhiteDwarf => "WHITE DWARF".into(),
        _ => format!("CLASS {letter}"),
    }
}

/// Planet disc radius, px: log scale in Earth radii.
fn planet_radius(n: f64, radius_earth: f64) -> f64 {
    (n * (0.006 + 0.007 * libm::log10(radius_earth.max(0.1)))).max(1.2)
}

fn on_orbit(cx: f64, cy: f64, r: f64, t: f64) -> (f64, f64) {
    (cx + r * libm::cos(t), cy + r * ORBIT_TILT * libm::sin(t))
}

/// AU → px radius on a log scale.
struct LogScale {
    l0: f64,
    l1: f64,
    r_in: f64,
    r_out: f64,
}

impl LogScale {
    fn px(&self, au: f64) -> f64 {
        let t = ((libm::log10(au.max(1e-6)) - self.l0) / (self.l1 - self.l0)).clamp(0.0, 1.0);
        self.r_in + t * (self.r_out - self.r_in)
    }
}

/// Bilinear upscale of a `low`² RGB8 image to `n`².
fn upscale(src: &[u8], low: usize, n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 3];
    let f = low as f64 / n as f64;
    for y in 0..n {
        let sy = ((y as f64 + 0.5) * f - 0.5).clamp(0.0, (low - 1) as f64);
        let (y0, ty) = (sy as usize, sy - libm::floor(sy));
        let y1 = (y0 + 1).min(low - 1);
        for x in 0..n {
            let sx = ((x as f64 + 0.5) * f - 0.5).clamp(0.0, (low - 1) as f64);
            let (x0, tx) = (sx as usize, sx - libm::floor(sx));
            let x1 = (x0 + 1).min(low - 1);
            for c in 0..3 {
                let at = |xx: usize, yy: usize| src[(yy * low + xx) * 3 + c] as f64;
                let v = (at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx) * (1.0 - ty)
                    + (at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx) * ty;
                out[(y * n + x) * 3 + c] = (v + 0.5) as u8;
            }
        }
    }
    out
}

// ---- a tiny software canvas ----

struct Canvas {
    n: usize,
    px: Vec<[f32; 3]>,
}

impl Canvas {
    fn new(n: usize, bg: [u8; 3]) -> Canvas {
        Canvas {
            n,
            px: vec![bg.map(|c| c as f32); n * n],
        }
    }

    fn from_rgb(n: usize, rgb: &[u8]) -> Canvas {
        Canvas {
            n,
            px: rgb
                .chunks_exact(3)
                .map(|c| [c[0] as f32, c[1] as f32, c[2] as f32])
                .collect(),
        }
    }

    fn into_image(self) -> ZoomImage {
        let mut rgba = Vec::with_capacity(self.n * self.n * 4);
        for p in &self.px {
            for c in p {
                rgba.push((c.clamp(0.0, 255.0) + 0.5) as u8);
            }
            rgba.push(255);
        }
        ZoomImage { size: self.n, rgba }
    }

    fn blend(&mut self, x: i64, y: i64, c: [u8; 3], a: f32) {
        if a <= 0.0 || x < 0 || y < 0 || x as usize >= self.n || y as usize >= self.n {
            return;
        }
        let p = &mut self.px[y as usize * self.n + x as usize];
        let a = a.min(1.0);
        for i in 0..3 {
            p[i] += (c[i] as f32 - p[i]) * a;
        }
    }

    /// Pixels whose centres lie within `r` of `(cx, cy)` (with a margin).
    fn each_near(&self, cx: f64, cy: f64, r: f64, mut f: impl FnMut(i64, i64, f64)) {
        let (x0, x1) = (
            libm::floor(cx - r - 1.0) as i64,
            libm::ceil(cx + r + 1.0) as i64,
        );
        let (y0, y1) = (
            libm::floor(cy - r - 1.0) as i64,
            libm::ceil(cy + r + 1.0) as i64,
        );
        for y in y0.max(0)..=y1.min(self.n as i64 - 1) {
            for x in x0.max(0)..=x1.min(self.n as i64 - 1) {
                let (dx, dy) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
                f(x, y, libm::sqrt(dx * dx + dy * dy));
            }
        }
    }

    /// Antialiased filled disc.
    fn disc(&mut self, cx: f64, cy: f64, r: f64, c: [u8; 3], a: f32) {
        let mut hits = Vec::new();
        self.each_near(cx, cy, r, |x, y, d| {
            let cov = (r + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                hits.push((x, y, cov as f32));
            }
        });
        for (x, y, cov) in hits {
            self.blend(x, y, c, a * cov);
        }
    }

    /// Disc darkened towards its limb (a placeholder for shading).
    fn shaded_disc(&mut self, cx: f64, cy: f64, r: f64, c: [u8; 3]) {
        let mut hits = Vec::new();
        self.each_near(cx, cy, r, |x, y, d| {
            let cov = (r + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                let k = 1.0
                    - 0.45 * {
                        let q = (d / r.max(1e-6)).min(1.0);
                        q * q
                    };
                hits.push((x, y, cov as f32, k as f32));
            }
        });
        for (x, y, cov, k) in hits {
            let col = c.map(|v| (v as f32 * k) as u8);
            self.blend(x, y, col, cov);
        }
    }

    /// Soft glow from radius `r0` (alpha `a`) fading to 0 at `r1`.
    fn glow(&mut self, cx: f64, cy: f64, r0: f64, r1: f64, c: [u8; 3], a: f32) {
        let mut hits = Vec::new();
        self.each_near(cx, cy, r1, |x, y, d| {
            if d < r1 {
                let t = ((d - r0) / (r1 - r0)).clamp(0.0, 1.0);
                hits.push((x, y, ((1.0 - t) * (1.0 - t)) as f32));
            }
        });
        for (x, y, k) in hits {
            self.blend(x, y, c, a * k);
        }
    }

    /// Filled elliptical annulus between radii `r0` and `r1` (x semi-axes,
    /// y squashed by `tilt`).
    #[allow(clippy::too_many_arguments)]
    fn annulus(&mut self, cx: f64, cy: f64, r0: f64, r1: f64, tilt: f64, c: [u8; 3], a: f32) {
        let mut hits = Vec::new();
        self.each_near(cx, cy, r1, |x, y, _| {
            let dx = x as f64 + 0.5 - cx;
            let dy = (y as f64 + 0.5 - cy) / tilt;
            let rho = libm::sqrt(dx * dx + dy * dy);
            if rho >= r0 && rho <= r1 {
                hits.push((x, y));
            }
        });
        for (x, y) in hits {
            self.blend(x, y, c, a);
        }
    }

    /// Bilinear point splat.
    fn plot(&mut self, x: f64, y: f64, c: [u8; 3], a: f32) {
        let (fx, fy) = (x - 0.5, y - 0.5);
        let (x0, y0) = (libm::floor(fx), libm::floor(fy));
        let (tx, ty) = ((fx - x0) as f32, (fy - y0) as f32);
        let (x0, y0) = (x0 as i64, y0 as i64);
        self.blend(x0, y0, c, a * (1.0 - tx) * (1.0 - ty));
        self.blend(x0 + 1, y0, c, a * tx * (1.0 - ty));
        self.blend(x0, y0 + 1, c, a * (1.0 - tx) * ty);
        self.blend(x0 + 1, y0 + 1, c, a * tx * ty);
    }

    /// Thin ellipse outline (x semi-axis `r`, y `r × tilt`), optionally
    /// dashed as `(on, off)` sample runs (a sample is about half a pixel).
    #[allow(clippy::too_many_arguments)]
    fn ellipse(
        &mut self,
        cx: f64,
        cy: f64,
        r: f64,
        tilt: f64,
        c: [u8; 3],
        a: f32,
        dash: Option<(u32, u32)>,
    ) {
        let steps = ((core::f64::consts::TAU * r * 2.0) as usize).max(32);
        for i in 0..steps {
            if let Some((on, off)) = dash {
                if (i as u32) % (on + off) >= on {
                    continue;
                }
            }
            let t = core::f64::consts::TAU * i as f64 / steps as f64;
            self.plot(
                cx + r * libm::cos(t),
                cy + r * tilt * libm::sin(t),
                c,
                a * 0.6,
            );
        }
    }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: [u8; 3], a: f32) {
        let (x0, y0) = (libm::round(x) as i64, libm::round(y) as i64);
        let (x1, y1) = (libm::round(x + w) as i64, libm::round(y + h) as i64);
        for yy in y0..y1.max(y0 + 1) {
            for xx in x0..x1.max(x0 + 1) {
                self.blend(xx, yy, c, a);
            }
        }
    }

    /// 5×7 bitmap text, upper-cased, `scale` px per font pixel, with a dark
    /// shadow so it reads on any background. Unknown characters are spaces.
    fn text(&mut self, x: f64, y: f64, s: &str, scale: usize, c: [u8; 3]) {
        let (x0, y0) = (libm::round(x) as i64, libm::round(y) as i64);
        let sc = scale as i64;
        for pass in 0..2 {
            let (off, col) = if pass == 0 { (sc, [0, 0, 0]) } else { (0, c) };
            for (k, ch) in s.chars().enumerate() {
                let Some(g) = glyph(ch.to_ascii_uppercase()) else {
                    continue;
                };
                let gx = x0 + k as i64 * 6 * sc;
                for (row, bits) in g.iter().enumerate() {
                    for colb in 0..5 {
                        if bits & (0x10 >> colb) == 0 {
                            continue;
                        }
                        for dy in 0..sc {
                            for dx in 0..sc {
                                self.blend(
                                    gx + colb * sc + dx + off,
                                    y0 + row as i64 * sc + dy + off,
                                    col,
                                    if pass == 0 { 0.7 } else { 1.0 },
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    fn text_centered(&mut self, cx: f64, cy: f64, s: &str, scale: usize, c: [u8; 3]) {
        let w = (s.chars().count() * 6 - 1) * scale;
        let h = 7 * scale;
        self.text(cx - w as f64 / 2.0, cy - h as f64 / 2.0, s, scale, c);
    }
}

/// 5×7 font rows (bit 4 = leftmost column) for the placeholder labels.
fn glyph(c: char) -> Option<[u8; 7]> {
    Some(match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '?' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04],
        _ => return None,
    })
}

// ---- cache ----

/// Hit counters of a [`ZoomCache`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub memory_hits: u64,
    pub disk_hits: u64,
    pub renders: u64,
}

/// In-memory LRU of zoom-in images, optionally backed by a PNG folder.
/// Shared by reference (`&self`); renders run outside the lock.
pub struct ZoomCache {
    capacity: usize,
    disk: Option<PathBuf>,
    /// Most recently used first.
    mem: Mutex<Vec<(ZoomKey, Arc<ZoomImage>)>>,
    memory_hits: AtomicU64,
    disk_hits: AtomicU64,
    renders: AtomicU64,
}

impl ZoomCache {
    /// `capacity` images in memory ([`ZOOM_CACHE`] by default); `disk` is
    /// the PNG folder, or `None` for memory only.
    pub fn new(capacity: usize, disk: Option<PathBuf>) -> ZoomCache {
        ZoomCache {
            capacity: capacity.max(1),
            disk,
            mem: Mutex::new(Vec::new()),
            memory_hits: AtomicU64::new(0),
            disk_hits: AtomicU64::new(0),
            renders: AtomicU64::new(0),
        }
    }

    /// The default cache: [`ZOOM_CACHE`] images plus [`default_disk_dir`].
    pub fn with_default_disk() -> ZoomCache {
        ZoomCache::new(ZOOM_CACHE, default_disk_dir())
    }

    pub fn disk_dir(&self) -> Option<&Path> {
        self.disk.as_deref()
    }

    /// The image for `key`: from memory, else from disk, else rendered (and
    /// written to disk). `None` if the target doesn't exist.
    pub fn get(&self, atlas: &Atlas, key: &ZoomKey) -> Option<Arc<ZoomImage>> {
        let key = ZoomKey {
            level: key.level.min(MAX_LEVEL),
            ..*key
        };
        {
            let mut mem = self.mem.lock().expect("zoom cache lock");
            if let Some(i) = mem.iter().position(|(k, _)| *k == key) {
                let e = mem.remove(i);
                let img = e.1.clone();
                mem.insert(0, e);
                self.memory_hits.fetch_add(1, Ordering::Relaxed);
                return Some(img);
            }
        }
        let path = self.disk.as_ref().map(|d| d.join(key.file_name()));
        let from_disk = path.as_deref().and_then(|p| load_png(p, key.size));
        let img = match from_disk {
            Some(img) => {
                self.disk_hits.fetch_add(1, Ordering::Relaxed);
                img
            }
            None => {
                let img = render(atlas, &key)?;
                self.renders.fetch_add(1, Ordering::Relaxed);
                if let Some(p) = &path {
                    // a failed write only costs a re-render next time
                    let _ = save_png(p, &img);
                }
                img
            }
        };
        let img = Arc::new(img);
        let mut mem = self.mem.lock().expect("zoom cache lock");
        mem.retain(|(k, _)| *k != key);
        mem.insert(0, (key, img.clone()));
        mem.truncate(self.capacity);
        Some(img)
    }

    /// Images held in memory.
    pub fn len(&self) -> usize {
        self.mem.lock().expect("zoom cache lock").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Drop the in-memory images (the disk cache stays).
    pub fn clear_memory(&self) {
        self.mem.lock().expect("zoom cache lock").clear();
    }

    pub fn stats(&self) -> CacheStats {
        CacheStats {
            memory_hits: self.memory_hits.load(Ordering::Relaxed),
            disk_hits: self.disk_hits.load(Ordering::Relaxed),
            renders: self.renders.load(Ordering::Relaxed),
        }
    }
}

/// The per-user zoom cache folder: `$ONI_CACHE_DIR/zoom`, else the platform
/// cache folder (`~/Library/Caches`, `%LOCALAPPDATA%`, `$XDG_CACHE_HOME` or
/// `~/.cache`) + `oni-spacewar/zoom`. `None` if no home folder is known.
pub fn default_disk_dir() -> Option<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(d) = env("ONI_CACHE_DIR") {
        return Some(d.join("zoom"));
    }
    let base = if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library").join("Caches"))
    } else if cfg!(windows) {
        env("LOCALAPPDATA")
    } else {
        env("XDG_CACHE_HOME").or_else(|| env("HOME").map(|h| h.join(".cache")))
    }?;
    Some(base.join("oni-spacewar").join("zoom"))
}

fn load_png(p: &Path, size: usize) -> Option<ZoomImage> {
    let img = image::open(p).ok()?.to_rgba8();
    if img.width() as usize != size || img.height() as usize != size {
        return None;
    }
    Some(ZoomImage {
        size,
        rgba: img.into_raw(),
    })
}

/// Write `img` as a PNG (to a temporary name first, so a reader never sees
/// half a file).
pub fn save_png(p: &Path, img: &ZoomImage) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    image::save_buffer_with_format(
        &tmp,
        &img.rgba,
        img.size as u32,
        img.size as u32,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .map_err(std::io::Error::other)?;
    std::fs::rename(&tmp, p)
}
