//! 3D void fissure (TAKOAI-154): a real object you can fly around, replacing
//! the round-2 capsule + torus marker. Throwaway like the rest of proto_flight;
//! the real one lands in the core battle (plan milestone M8).
//!
//! Layers (all rendering, nothing here affects gameplay):
//! 1. Shape: a few twisted, cupped ribbon sheets with jagged spines
//!    (procedural mesh), so it has depth and parallax from every side.
//! 2. Glowing edges: `shaders/fissure.wgsl` cuts a crawling ragged lip, paints
//!    the pearly rim and a narrow coloured seam.
//! 3. Portal inside: the same shader fills the sheet with a second, darker
//!    "void" cubemap looked up by view direction.
//! 4. Space bending: `shaders/fissure_lens.wgsl` in the transmissive pass
//!    re-draws the scene behind a lumpy shell and wider halo sheets with a
//!    screen-space offset.
//! 5. Haze and debris: additive glow billboards, drifting sparks and dark
//!    rocks pulled toward the tear.
//! 6. Readability: lips widen and brighten with distance, and a far glow
//!    billboard fades in past ~600 m so the tear still reads at 2 km.
//! 7. Rings (TAKOAI-160): thin glowing loops expand from the centre at random
//!    angles, thin out and vanish at a third of the old 300 m tear size. Layers 1-6 are
//!    scaled together to about three mech heights ([`TEAR_SCALE`]).
//!
//! Every colour and intensity lives in [`FissureParams`]. Three moods follow
//! `design/art/space-sky/palette-rules-v1.md`; `--fissure-params FILE`
//! overrides any key (`--fissure-dump MOOD` prints a complete file), T reloads
//! that file live, M cycles the moods, F hides the fissure, O orbits it.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, Face, RenderPipelineDescriptor, ShaderType,
    SpecializedMeshPipelineError, TextureDimension, TextureFormat, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::shader::ShaderRef;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::{Cfg, MainCam, FISSURE};

/// Length of the main tear sheet in the sheets' own (unscaled) units. It
/// was the world size until TAKOAI-160; the rings now reach a third of the
/// old 300 m tear ([`RING_MAX_D`]).
pub const TEAR_LEN: f32 = 300.0;
/// Player mech height in world units: `mech.glb` mesh bounds are y 0.04..2.68
/// (feet to cat-ear tips, 2.64 model units; 3.42 wide, 1.48 deep), times
/// `MECH_SCALE` 0.5 in main.rs. Engine glow excluded. Measured for TAKOAI-160.
pub const ROBOT_H: f32 = 1.32;
/// TAKOAI-160: the central tear is about three robot heights tip to tip. All
/// tear layers (sheets, halo, shell, haze, far glow, debris) sit under one
/// node with this uniform scale so they keep their proportions.
pub const TEAR_SCALE: f32 = 3.0 * ROBOT_H / TEAR_LEN;
/// Ring diameter at birth (the central opening) and at the end of its life,
/// where rings reach zero opacity. Wei's playtest (TAKOAI-160) cut the max
/// from the old 300 m tear length to a third of it.
pub const RING_START_D: f32 = 3.0 * ROBOT_H;
pub const RING_MAX_D: f32 = TEAR_LEN / 3.0;
/// `haze_strength` is the palette's 0–1 layer weight; this maps it to HDR.
const HAZE_GAIN: f32 = 2.5;

// ---------------------------------------------------------------- params

/// Everything Art (and later a per-region / per-mission mood preset) tunes.
/// Colours are sRGB art targets; brightnesses are HDR multipliers tuned
/// against the proto camera's exposure and `Bloom`.
#[derive(Resource, Clone, Debug)]
pub struct FissureParams {
    pub mood: String,
    /// Dark inside of the tear.
    pub core: Color,
    /// Pearly lips.
    pub rim: Color,
    /// Narrow coloured inner seam (and sparks, light).
    pub accent: Color,
    /// Glow cloud colours (two layers).
    pub haze: Color,
    pub haze2: Color,
    /// "Somewhere else" sky seen through the tear: background and wisps.
    pub void_bg: Color,
    pub void_wisp: Color,
    pub core_brightness: f32,
    pub rim_brightness: f32,
    pub seam_brightness: f32,
    pub void_brightness: f32,
    /// Rim band width as a fraction of the sheet half-width.
    pub rim_width: f32,
    /// How deep the ragged lip bites into the sheet (0..1).
    pub jag: f32,
    /// Speed of the crawling edge noise.
    pub flow_speed: f32,
    /// Nacre shift on the rim by view angle (0 = flat rim colour).
    pub iridescence: f32,
    /// Extra lip brightness at `far_full` distance, and its ramp.
    pub far_boost: f32,
    pub far_start: f32,
    pub far_full: f32,
    /// Screen-space bend strength (fraction of screen height).
    pub distortion: f32,
    /// Halo sheet width in tear widths (>1).
    pub halo_width: f32,
    pub wobble: f32,
    /// Brightness of the near glow cloud and of the far glow (2 km readability).
    pub haze_strength: f32,
    pub far_glow: f32,
    pub light_intensity: f32,
    pub debris: usize,
    pub sparks: usize,
    /// Pull speed of debris toward the tear.
    pub pull: f32,
    /// Camera bloom intensity (Bevy `Bloom::intensity`).
    pub bloom: f32,
    /// Expanding rings (TAKOAI-160): seconds per ring, seconds between births,
    /// world stroke width at birth and at the end (tapers linearly), HDR
    /// brightness of the accent core, and the rim-coloured soft edge's width
    /// (in core widths) and relative brightness. `ring_life = 0` turns them off.
    pub ring_life: f32,
    pub ring_interval: f32,
    pub ring_width: f32,
    pub ring_end_width: f32,
    pub ring_brightness: f32,
    pub ring_halo: f32,
    pub ring_halo_brightness: f32,
    /// Bumped on every change; the scene is rebuilt when it moves.
    pub version: u32,
}

pub const MOODS: [&str; 5] = ["pearl", "violet", "natural", "yellow", "pink"];

/// Art's TAKOAI-159 exploratory presets, loaded as delivered.
const YELLOW_PARAMS: &str = include_str!("../../../design/art/space-sky/fissure-yellow-v1.params");
const PINK_PARAMS: &str = include_str!("../../../design/art/space-sky/fissure-pink-v1.params");

fn hex(s: &str) -> Color {
    Srgba::hex(s).map(Color::from).unwrap_or(Color::WHITE)
}

impl FissureParams {
    /// Starting points from palette-rules-v1.md (core / rim / accent / haze).
    pub fn mood(name: &str) -> FissureParams {
        let base = FissureParams {
            mood: "pearl".into(),
            core: hex("#071012"),
            rim: hex("#D2CFBA"),
            accent: hex("#6BAA9C"),
            haze: hex("#376D69"),
            haze2: hex("#8D7045"),
            void_bg: hex("#05090B"),
            void_wisp: hex("#2C5A55"),
            core_brightness: 0.6,
            rim_brightness: 6.0,
            seam_brightness: 4.0,
            void_brightness: 1.0,
            rim_width: 0.09,
            jag: 0.35,
            flow_speed: 1.0,
            iridescence: 0.6,
            far_boost: 2.0,
            far_start: 600.0,
            far_full: 2000.0,
            distortion: 0.04,
            halo_width: 1.8,
            wobble: 0.6,
            haze_strength: 0.15,
            far_glow: 1.2,
            light_intensity: 1.0e9,
            debris: 140,
            sparks: 500,
            pull: 18.0,
            bloom: 0.12,
            // Playtest: ~30x slower expansion than the first 3 s / 0.8 s
            // pass (with a 3x smaller max, the mean growth speed drops
            // from ~99 to ~3.3 m/s of diameter); births keep 3-4 visible.
            ring_life: 30.0,
            ring_interval: 8.0,
            ring_width: 0.25,
            ring_end_width: 0.04,
            ring_brightness: 2.5,
            ring_halo: 2.5,
            ring_halo_brightness: 0.1,
            version: 0,
        };
        match name {
            "violet" => FissureParams {
                mood: "violet".into(),
                core: hex("#100713"),
                rim: hex("#D2B7B2"),
                accent: hex("#C02780"),
                haze: hex("#68425F"),
                haze2: hex("#75425E"),
                void_bg: hex("#07040A"),
                void_wisp: hex("#4A1F44"),
                haze_strength: 0.18,
                ..base
            },
            "natural" => FissureParams {
                mood: "natural".into(),
                core: hex("#080D12"),
                rim: hex("#C4C3AC"),
                accent: hex("#668B85"),
                haze: hex("#50656B"),
                haze2: hex("#805F58"),
                void_bg: hex("#05080B"),
                void_wisp: hex("#33434A"),
                haze_strength: 0.13,
                ..base
            },
            "yellow" | "pink" => {
                let mut p = base;
                let text = if name == "yellow" {
                    YELLOW_PARAMS
                } else {
                    PINK_PARAMS
                };
                p.apply_text(text).expect("Art fissure preset");
                p.mood = name.into();
                p
            }
            _ => base,
        }
    }

    /// Apply `key = value` lines (`//` comments). `mood = X` resets to that
    /// mood first, so put it on top.
    pub fn apply_text(&mut self, text: &str) -> Result<(), String> {
        for (n, line) in text.lines().enumerate() {
            let line = line.split("//").next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                return Err(format!("line {}: expected key = value", n + 1));
            };
            let (k, v) = (k.trim(), v.trim());
            let num = || {
                v.parse::<f32>()
                    .map_err(|_| format!("line {}: {k} wants a number", n + 1))
            };
            let col = || {
                Srgba::hex(v)
                    .map(Color::from)
                    .map_err(|_| format!("line {}: {k} wants #RRGGBB", n + 1))
            };
            match k {
                "mood" => {
                    let version = self.version;
                    *self = FissureParams::mood(v);
                    self.version = version;
                }
                "core" => self.core = col()?,
                "rim" => self.rim = col()?,
                "accent" => self.accent = col()?,
                "haze" => self.haze = col()?,
                "haze2" => self.haze2 = col()?,
                "void_bg" => self.void_bg = col()?,
                "void_wisp" => self.void_wisp = col()?,
                "core_brightness" => self.core_brightness = num()?,
                "rim_brightness" => self.rim_brightness = num()?,
                "seam_brightness" => self.seam_brightness = num()?,
                "void_brightness" => self.void_brightness = num()?,
                "rim_width" => self.rim_width = num()?,
                "jag" => self.jag = num()?,
                "flow_speed" => self.flow_speed = num()?,
                "iridescence" => self.iridescence = num()?,
                "far_boost" => self.far_boost = num()?,
                "far_start" => self.far_start = num()?,
                "far_full" => self.far_full = num()?,
                "distortion" => self.distortion = num()?,
                "halo_width" => self.halo_width = num()?.max(1.05),
                "wobble" => self.wobble = num()?,
                "haze_strength" => self.haze_strength = num()?,
                "far_glow" => self.far_glow = num()?,
                "light_intensity" => self.light_intensity = num()?,
                "debris" => self.debris = num()? as usize,
                "sparks" => self.sparks = num()? as usize,
                "pull" => self.pull = num()?,
                "bloom" => self.bloom = num()?,
                "ring_life" => self.ring_life = num()?.max(0.0),
                "ring_interval" => self.ring_interval = num()?.max(0.05),
                "ring_width" => self.ring_width = num()?.max(0.0),
                "ring_end_width" => self.ring_end_width = num()?.max(0.0),
                "ring_brightness" => self.ring_brightness = num()?,
                "ring_halo" => self.ring_halo = num()?.max(1.0),
                "ring_halo_brightness" => self.ring_halo_brightness = num()?,
                _ => return Err(format!("line {}: unknown key {k}", n + 1)),
            }
        }
        Ok(())
    }

    /// A complete params file (what `--fissure-dump` prints).
    pub fn to_text(&self) -> String {
        let c = |c: Color| c.to_srgba().to_hex();
        format!(
            "// proto_flight void fissure parameters (TAKOAI-154).\n\
             // Load with --fissure-params FILE, press T in game to reload.\n\
             // Colours are sRGB #RRGGBB; brightnesses are HDR multipliers.\n\
             mood = {}\n\
             core = {}\nrim = {}\naccent = {}\nhaze = {}\nhaze2 = {}\nvoid_bg = {}\nvoid_wisp = {}\n\
             core_brightness = {}\nrim_brightness = {}\nseam_brightness = {}\nvoid_brightness = {}\n\
             rim_width = {}   // fraction of sheet half-width\n\
             jag = {}         // 0..1, how deep the ragged lip bites\n\
             flow_speed = {}\niridescence = {}\n\
             far_boost = {}\nfar_start = {}\nfar_full = {}\n\
             distortion = {}  // fraction of screen height\n\
             halo_width = {}  // in tear widths, > 1\n\
             wobble = {}\n\
             haze_strength = {}\nfar_glow = {}\nlight_intensity = {}\n\
             debris = {}\nsparks = {}\npull = {}\n\
             bloom = {}\n\
             ring_life = {}  // seconds; 0 = no rings\n\
             ring_interval = {}\n\
             ring_width = {}  // world units at birth, tapers to ring_end_width\n\
             ring_end_width = {}\n\
             ring_brightness = {}\n\
             ring_halo = {}  // soft edge width in core widths\n\
             ring_halo_brightness = {}\n",
            self.mood,
            c(self.core),
            c(self.rim),
            c(self.accent),
            c(self.haze),
            c(self.haze2),
            c(self.void_bg),
            c(self.void_wisp),
            self.core_brightness,
            self.rim_brightness,
            self.seam_brightness,
            self.void_brightness,
            self.rim_width,
            self.jag,
            self.flow_speed,
            self.iridescence,
            self.far_boost,
            self.far_start,
            self.far_full,
            self.distortion,
            self.halo_width,
            self.wobble,
            self.haze_strength,
            self.far_glow,
            self.light_intensity,
            self.debris,
            self.sparks,
            self.pull,
            self.bloom,
            self.ring_life,
            self.ring_interval,
            self.ring_width,
            self.ring_end_width,
            self.ring_brightness,
            self.ring_halo,
            self.ring_halo_brightness,
        )
    }
}

/// Build the starting params from the command line.
pub fn params_from_cfg(cfg: &Cfg) -> FissureParams {
    let mut p = FissureParams::mood(cfg.fissure_mood.as_deref().unwrap_or("pearl"));
    if let Some(path) = &cfg.fissure_params {
        let text = std::fs::read_to_string(path).expect("--fissure-params FILE");
        p.apply_text(&text).expect("fissure params");
    }
    p
}

// ---------------------------------------------------------------- materials

#[derive(Clone, Copy, Debug, ShaderType)]
pub struct FissureUniform {
    core: Vec4,
    rim: Vec4,
    accent: Vec4,
    shape: Vec4,
    far: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct FissureMaterial {
    #[uniform(0)]
    u: FissureUniform,
    #[texture(1, dimension = "cube")]
    #[sampler(2)]
    void_sky: Handle<Image>,
}

impl Material for FissureMaterial {
    fn fragment_shader() -> ShaderRef {
        "crates/proto_flight/shaders/fissure.wgsl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, ShaderType)]
pub struct LensUniform {
    p: Vec4,
    tint: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
#[bind_group_data(LensKey)]
pub struct LensMaterial {
    #[uniform(0)]
    u: LensUniform,
    shell: bool,
}

#[repr(C)]
#[derive(Eq, PartialEq, Hash, Copy, Clone)]
pub struct LensKey {
    shell: bool,
}

impl From<&LensMaterial> for LensKey {
    fn from(m: &LensMaterial) -> Self {
        LensKey { shell: m.shell }
    }
}

impl Material for LensMaterial {
    fn fragment_shader() -> ShaderRef {
        "crates/proto_flight/shaders/fissure_lens.wgsl".into()
    }
    fn reads_view_transmission_texture(&self) -> bool {
        true
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn depth_bias(&self) -> f32 {
        // Sit just behind the coplanar tear sheets so the tear wins.
        if self.shell {
            0.0
        } else {
            -2.0
        }
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = if key.bind_group_data.shell {
            Some(Face::Back)
        } else {
            None
        };
        // Bent space must not hide the haze and sparks drawn after it.
        if let Some(ds) = descriptor.depth_stencil.as_mut() {
            ds.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

fn lin(c: Color, a: f32) -> Vec4 {
    let l = c.to_linear();
    Vec4::new(l.red, l.green, l.blue, a)
}

fn fissure_uniform(p: &FissureParams) -> FissureUniform {
    FissureUniform {
        core: lin(p.core, p.core_brightness),
        rim: lin(p.rim, p.rim_brightness),
        accent: lin(p.accent, p.seam_brightness),
        shape: Vec4::new(p.rim_width, p.jag, p.flow_speed, p.void_brightness),
        far: Vec4::new(p.far_boost, p.far_start, p.far_full, p.iridescence),
    }
}

// ---------------------------------------------------------------- noise

/// Small seeded generator for the procedural shape (render-only).
struct R(u64);
impl R {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    fn s(&mut self) -> f32 {
        self.f() * 2.0 - 1.0
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

/// Piecewise-linear random curve on 0..1 with `n` knots, values in -1..1.
struct Curve(Vec<f32>);
impl Curve {
    fn new(r: &mut R, n: usize) -> Curve {
        Curve((0..=n).map(|_| r.s()).collect())
    }
    fn at(&self, v: f32) -> f32 {
        let n = self.0.len() - 1;
        let x = (v.clamp(0.0, 1.0) * n as f32).min(n as f32 - 1e-4);
        let i = x as usize;
        let f = x - i as f32;
        self.0[i] * (1.0 - f) + self.0[i + 1] * f
    }
}

fn hash3(i: IVec3) -> f32 {
    let mut h = (i.x as u32).wrapping_mul(0x8DA6_B343)
        ^ (i.y as u32).wrapping_mul(0xD816_3841)
        ^ (i.z as u32).wrapping_mul(0xCB1A_B31F);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5BD1_E995);
    h ^= h >> 15;
    (h & 0xFFFF) as f32 / 65535.0
}

fn noise3(p: Vec3) -> f32 {
    let i = p.floor();
    let f = p - i;
    let w = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let i = i.as_ivec3();
    let c = |x, y, z| hash3(i + IVec3::new(x, y, z));
    let x00 = c(0, 0, 0) + (c(1, 0, 0) - c(0, 0, 0)) * w.x;
    let x10 = c(0, 1, 0) + (c(1, 1, 0) - c(0, 1, 0)) * w.x;
    let x01 = c(0, 0, 1) + (c(1, 0, 1) - c(0, 0, 1)) * w.x;
    let x11 = c(0, 1, 1) + (c(1, 1, 1) - c(0, 1, 1)) * w.x;
    let y0 = x00 + (x10 - x00) * w.y;
    let y1 = x01 + (x11 - x01) * w.y;
    y0 + (y1 - y0) * w.z
}

fn fbm3(p: Vec3) -> f32 {
    let (mut s, mut a, mut q) = (0.0, 0.5, p);
    for _ in 0..5 {
        s += a * noise3(q);
        q = q * 2.02 + Vec3::new(11.3, 5.1, 7.7);
        a *= 0.5;
    }
    s
}

// ---------------------------------------------------------------- shape

/// One twisted, cupped ribbon of the tear.
#[derive(Clone, Copy)]
struct Sheet {
    len: f32,
    width: f32,
    twist: f32,
    phase: f32,
    cup: f32,
    offset: Vec3,
    tilt: f32,
    seed: u64,
}

const SHEETS: [Sheet; 4] = [
    Sheet {
        len: TEAR_LEN,
        width: 120.0,
        twist: 1.1,
        phase: 0.0,
        cup: 0.35,
        offset: Vec3::ZERO,
        tilt: 0.08,
        seed: 11,
    },
    Sheet {
        len: TEAR_LEN * 0.72,
        width: 66.0,
        twist: -1.5,
        phase: 1.0,
        cup: -0.3,
        offset: Vec3::new(26.0, 18.0, -22.0),
        tilt: -0.22,
        seed: 23,
    },
    Sheet {
        len: TEAR_LEN * 0.55,
        width: 48.0,
        twist: 2.0,
        phase: -0.9,
        cup: 0.4,
        offset: Vec3::new(-24.0, -34.0, 16.0),
        tilt: 0.3,
        seed: 37,
    },
    Sheet {
        len: TEAR_LEN * 0.3,
        width: 30.0,
        twist: -2.6,
        phase: 2.1,
        cup: 0.2,
        offset: Vec3::new(10.0, 92.0, 30.0),
        tilt: -0.4,
        seed: 41,
    },
];

/// Ribbon mesh: uv.x across (0..1, lips at the ends), uv.y along. `widen`
/// scales the width (halo sheets) while keeping the same curved surface.
fn sheet_mesh(s: &Sheet, widen: f32) -> Mesh {
    const NV: usize = 96;
    const NU: usize = 10;
    let mut r = R(0x9E37_79B9_7F4A_7C15 ^ s.seed.wrapping_mul(0x2545_F491_4F6C_DD1D));
    let jx = Curve::new(&mut r, 11);
    let jz = Curve::new(&mut r, 7);
    let jw = Curve::new(&mut r, 9);
    let jt = Curve::new(&mut r, 6);
    let zig = Curve::new(&mut r, 23);
    let tilt = Quat::from_rotation_z(s.tilt);
    let mut pos = Vec::with_capacity((NV + 1) * (NU + 1));
    let mut uvs = Vec::with_capacity(pos.capacity());
    for i in 0..=NV {
        let v = i as f32 / NV as f32;
        let y = (v - 0.5) * s.len;
        // Jagged spine: slow wander plus a sharp zigzag.
        let spine = Vec3::new(
            jx.at(v) * s.width * 0.45 + zig.at(v) * s.width * 0.12,
            y,
            jz.at(v) * s.width * 0.35,
        );
        // Lens-shaped, asymmetric width, pointed ends.
        let w = s.width
            * (PI * v).sin().max(0.0).powf(0.65)
            * (0.75 + 0.35 * jw.at(v))
            * (1.0 + 0.35 * (v - 0.5));
        let th = s.phase + s.twist * (v - 0.5) + 0.35 * jt.at(v);
        let across = Vec3::new(th.cos(), 0.0, th.sin());
        let normal = Vec3::new(-th.sin(), 0.0, th.cos());
        for j in 0..=NU {
            let u = j as f32 / NU as f32;
            let x = (u - 0.5) * 2.0 * widen; // in half-widths
            let p = spine + across * x * w * 0.5 + normal * s.cup * w * 0.5 * x * x * 0.5;
            pos.push((tilt * p + s.offset).to_array());
            uvs.push([u, v]);
        }
    }
    let mut idx = Vec::with_capacity(NV * NU * 6);
    for i in 0..NV {
        for j in 0..NU {
            let a = (i * (NU + 1) + j) as u32;
            let b = a + (NU + 1) as u32;
            idx.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(idx))
    .with_computed_smooth_normals()
}

/// Lumpy ellipsoid around the whole tear for the bending shell.
fn shell_mesh() -> Mesh {
    let mut m = Sphere::new(1.0).mesh().uv(48, 32);
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(ps)) =
        m.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for p in ps.iter_mut() {
            let v = Vec3::from_array(*p);
            let k = 1.0 + 0.18 * (fbm3(v * 2.3) - 0.5);
            let q = v * k * Vec3::new(95.0, TEAR_LEN * 0.6, 75.0);
            *p = q.to_array();
        }
    }
    m.compute_smooth_normals();
    m
}

/// The "somewhere else" sky: a small cubemap of near-black void, slow wisps
/// and a few cold stars.
fn void_cubemap(p: &FissureParams) -> Image {
    const RES: usize = 96;
    let bg = p.void_bg.to_linear();
    let wisp = p.void_wisp.to_linear();
    let accent = p.accent.to_linear();
    let mut data = Vec::with_capacity(RES * RES * 6 * 8);
    for face in 0..6 {
        for y in 0..RES {
            for x in 0..RES {
                let a = 2.0 * (x as f32 + 0.5) / RES as f32 - 1.0;
                let b = 2.0 * (y as f32 + 0.5) / RES as f32 - 1.0;
                let d = match face {
                    0 => Vec3::new(1.0, -b, -a),
                    1 => Vec3::new(-1.0, -b, a),
                    2 => Vec3::new(a, 1.0, b),
                    3 => Vec3::new(a, -1.0, -b),
                    4 => Vec3::new(a, -b, 1.0),
                    _ => Vec3::new(-a, -b, -1.0),
                }
                .normalize();
                let n = fbm3(d * 2.5);
                let w = ((n - 0.45) * 3.0).clamp(0.0, 1.0).powi(2);
                let seam = ((fbm3(d * 5.0 + Vec3::splat(3.0)) - 0.62) * 8.0).clamp(0.0, 1.0);
                let star = hash3((d * 300.0).as_ivec3());
                let st = if star > 0.9985 { 3.0 } else { 0.0 };
                let c = [
                    bg.red + wisp.red * w + accent.red * seam * 0.6 + st * 0.7,
                    bg.green + wisp.green * w + accent.green * seam * 0.6 + st * 0.8,
                    bg.blue + wisp.blue * w + accent.blue * seam * 0.6 + st,
                    1.0,
                ];
                for v in c {
                    data.extend_from_slice(&half::f16::from_f32(v).to_le_bytes());
                }
            }
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: RES as u32,
            height: (RES * 6) as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    image
        .reinterpret_stacked_2d_as_array(6)
        .expect("six stacked faces");
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image
}

/// Soft round glow sprite with a little noise, for haze billboards.
fn glow_texture() -> Image {
    const RES: usize = 128;
    let mut data = Vec::with_capacity(RES * RES * 4);
    for y in 0..RES {
        for x in 0..RES {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / RES as f32 * 2.0 - Vec2::ONE;
            let r = p.length();
            let n = fbm3(Vec3::new(p.x * 3.0, p.y * 3.0, 0.5));
            let a = ((1.0 - r).max(0.0)).powf(2.2) * (0.55 + 0.9 * n);
            let v = (a.clamp(0.0, 1.0) * 255.0) as u8;
            data.extend_from_slice(&[255, 255, 255, v]);
        }
    }
    Image::new(
        Extent3d {
            width: RES as u32,
            height: RES as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

// ---------------------------------------------------------------- scene

/// Everything spawned for the fissure (rebuilt on a params change).
#[derive(Component)]
pub struct FissurePart;

/// Camera-facing glow quad; `far` ones fade in with distance.
#[derive(Component)]
pub struct Haze {
    far: bool,
    base: LinearRgba,
}

/// Debris rock or spark drifting into the tear (fissure-local position).
#[derive(Component)]
pub struct Drift {
    vel: Vec3,
    spin: Vec3,
    rock: bool,
}

/// The scaled node holding every central tear layer (see [`TEAR_SCALE`]).
#[derive(Component)]
pub struct TearNode;

/// One expanding ring's thin accent core or its rim-coloured soft edge.
#[derive(Component)]
pub struct Ring {
    slot: usize,
    halo: bool,
}

/// A ring slot: `age` in seconds (≥ `ring_life` = dead) and its plane.
#[derive(Clone, Copy)]
struct RingSlot {
    age: f32,
    rot: Quat,
}

#[derive(Resource, Default)]
pub struct FissureState {
    built: u32,
    pub hidden: bool,
    pub info: String,
    void_sky: Option<Handle<Image>>,
    glow: Option<Handle<Image>>,
    rng: u64,
    rings: Vec<RingSlot>,
    ring_clock: f32,
}

/// O: orbit camera around the fissure.
#[derive(Resource)]
pub struct Orbit {
    pub on: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub spin: bool,
}

impl Default for Orbit {
    fn default() -> Self {
        Orbit {
            on: false,
            yaw: 0.0,
            pitch: 0.1,
            dist: 650.0,
            spin: true,
        }
    }
}

impl Orbit {
    pub fn transform(&self) -> Transform {
        let off = Quat::from_euler(EulerRot::YXZ, self.yaw, -self.pitch, 0.0) * Vec3::Z * self.dist;
        Transform::from_translation(FISSURE + off).looking_at(FISSURE, Vec3::Y)
    }
}

pub struct FissurePlugin;

impl Plugin for FissurePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            MaterialPlugin::<FissureMaterial>::default(),
            MaterialPlugin::<LensMaterial>::default(),
        ))
        .init_resource::<FissureState>()
        .init_resource::<Orbit>();
    }
}

/// (Re)build the fissure scene whenever the params version moved.
pub fn rebuild(
    mut commands: Commands,
    params: Res<FissureParams>,
    cfg: Res<Cfg>,
    mut st: ResMut<FissureState>,
    parts: Query<Entity, With<FissurePart>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut fmats: ResMut<Assets<FissureMaterial>>,
    mut lmats: ResMut<Assets<LensMaterial>>,
    mut smats: ResMut<Assets<StandardMaterial>>,
    mut bloom: Single<&mut Bloom, With<MainCam>>,
) {
    if st.built == params.version + 1 {
        return;
    }
    st.built = params.version + 1;
    for e in &parts {
        commands.entity(e).despawn();
    }
    bloom.intensity = params.bloom;
    if !cfg.fissure {
        st.info = "fissure: off (--no-fissure)".into();
        return;
    }
    let p = &*params;
    if let Some(old) = st.void_sky.take() {
        images.remove(&old);
    }
    let void_sky = images.add(void_cubemap(p));
    st.void_sky = Some(void_sky.clone());
    let glow = st
        .glow
        .get_or_insert_with(|| images.add(glow_texture()))
        .clone();
    let vis = if st.hidden {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    let root = commands
        .spawn((FissurePart, Transform::from_translation(FISSURE), vis))
        .id();
    let tear = commands
        .spawn((
            TearNode,
            Transform::from_scale(Vec3::splat(TEAR_SCALE)),
            Visibility::Inherited,
            ChildOf(root),
        ))
        .id();

    // 1-3: tear sheets with rim and portal.
    let tear_mat = fmats.add(FissureMaterial {
        u: fissure_uniform(p),
        void_sky,
    });
    let halo_mat = lmats.add(LensMaterial {
        u: LensUniform {
            p: Vec4::new(p.distortion, 1.0, p.halo_width, p.wobble),
            tint: lin(p.haze, 0.25),
        },
        shell: false,
    });
    let shell_mat = lmats.add(LensMaterial {
        u: LensUniform {
            p: Vec4::new(p.distortion * 0.6, 0.0, 1.0, p.wobble),
            tint: lin(p.haze, 0.15),
        },
        shell: true,
    });
    for s in &SHEETS {
        commands.spawn((
            Mesh3d(meshes.add(sheet_mesh(s, 1.0))),
            MeshMaterial3d(tear_mat.clone()),
            Transform::default(),
            ChildOf(tear),
        ));
        // 4: bent space at the lips.
        commands.spawn((
            Mesh3d(meshes.add(sheet_mesh(s, p.halo_width))),
            MeshMaterial3d(halo_mat.clone()),
            Transform::default(),
            ChildOf(tear),
        ));
    }
    commands.spawn((
        Mesh3d(meshes.add(shell_mesh())),
        MeshMaterial3d(shell_mat),
        Transform::default(),
        ChildOf(tear),
    ));

    // Light spilling from the seam (lights the debris and nearby ships).
    commands.spawn((
        PointLight {
            // Scaled with the tear (inverse square) so the light spill keeps
            // the same look relative to the tear's size.
            intensity: p.light_intensity * TEAR_SCALE * TEAR_SCALE,
            range: 1500.0 * TEAR_SCALE,
            color: p.accent.mix(&p.rim, 0.5),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, 30.0 * TEAR_SCALE),
        ChildOf(root),
    ));

    // 5: haze. Near cloud along the tear + one far glow.
    let quad = meshes.add(Rectangle::new(1.0, 1.0));
    let mut r = R(0xC0FF_EE11);
    let haze_mat = |smats: &mut Assets<StandardMaterial>, c: LinearRgba| {
        smats.add(StandardMaterial {
            base_color: Color::from(c),
            base_color_texture: Some(glow.clone()),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            double_sided: true,
            cull_mode: None,
            fog_enabled: false,
            ..default()
        })
    };
    for k in 0..14 {
        let v = r.s() * 0.5;
        let c = if k % 3 == 2 { p.haze2 } else { p.haze };
        let base = c.to_linear() * (p.haze_strength * HAZE_GAIN);
        let size = r.range(110.0, 230.0);
        commands.spawn((
            Mesh3d(quad.clone()),
            MeshMaterial3d(haze_mat(&mut smats, base)),
            Transform::from_xyz(r.s() * 40.0, v * TEAR_LEN, r.s() * 40.0).with_scale(Vec3::new(
                size,
                size * r.range(1.0, 1.8),
                1.0,
            )),
            Haze { far: false, base },
            ChildOf(tear),
        ));
    }
    let far_base = p.rim.to_linear().mix(&p.accent.to_linear(), 0.5) * p.far_glow;
    commands.spawn((
        Mesh3d(quad.clone()),
        MeshMaterial3d(haze_mat(&mut smats, far_base * 0.0)),
        Transform::from_scale(Vec3::new(TEAR_LEN * 0.9, TEAR_LEN * 1.5, 1.0)),
        Haze {
            far: true,
            base: far_base,
        },
        ChildOf(tear),
    ));

    // 5: sparks and rocks pulled into the tear.
    let spark_mesh = meshes.add(Sphere::new(0.5).mesh().ico(0).unwrap());
    let spark_mat = smats.add(StandardMaterial {
        base_color: p.accent,
        emissive: p.accent.to_linear() * 8.0 + p.rim.to_linear() * 2.0,
        unlit: true,
        ..default()
    });
    let rock_mesh = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    let rock_mat = smats.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.15, 0.17),
        perceptual_roughness: 0.95,
        ..default()
    });
    for i in 0..p.debris + p.sparks {
        let rock = i < p.debris;
        let pos = drift_spawn(&mut r, rock);
        let scale = if rock {
            Vec3::new(r.range(1.0, 6.0), r.range(0.8, 4.0), r.range(1.0, 5.0))
        } else {
            Vec3::splat(r.range(0.6, 1.6))
        };
        commands.spawn((
            Mesh3d(if rock {
                rock_mesh.clone()
            } else {
                spark_mesh.clone()
            }),
            MeshMaterial3d(if rock {
                rock_mat.clone()
            } else {
                spark_mat.clone()
            }),
            Transform::from_translation(pos)
                .with_scale(scale)
                .with_rotation(Quat::from_euler(EulerRot::XYZ, r.s() * PI, r.s() * PI, 0.0)),
            Drift {
                vel: Vec3::ZERO,
                spin: Vec3::new(r.s(), r.s(), r.s()) * if rock { 0.6 } else { 0.0 },
                rock,
            },
            ChildOf(tear),
        ));
    }
    // TAKOAI-160: thin luminous loops expanding from the centre at random
    // plane angles. A pool of slots is reused; births are staggered so 3-4
    // are visible at once. Meshes are rewritten every frame in `animate`.
    let slots = ring_slots(p);
    st.rings.clear();
    st.ring_clock = 0.0;
    for k in 0..slots {
        // Pre-age so the effect is already in its steady state on frame one.
        let age = k as f32 * p.ring_interval;
        st.rings.push(RingSlot {
            age: if age < p.ring_life { age } else { f32::MAX },
            rot: random_plane(&mut r),
        });
        for halo in [false, true] {
            commands.spawn((
                Mesh3d(meshes.add(ring_mesh(RING_START_D * 0.5, p.ring_width))),
                MeshMaterial3d(smats.add(StandardMaterial {
                    base_color: Color::BLACK,
                    alpha_mode: AlphaMode::Add,
                    unlit: true,
                    double_sided: true,
                    cull_mode: None,
                    fog_enabled: false,
                    ..default()
                })),
                Transform::default(),
                Visibility::Hidden,
                Ring { slot: k, halo },
                ChildOf(root),
            ));
        }
    }
    st.rng = r.0;
    st.info = format!(
        "fissure: mood {}  sheets {}  debris {}  sparks {}  bloom {:.2}  rings {}",
        p.mood,
        SHEETS.len(),
        p.debris,
        p.sparks,
        p.bloom,
        slots
    );
}

/// Enough slots that a ring is never reborn while still visible.
fn ring_slots(p: &FissureParams) -> usize {
    if p.ring_life <= 0.0 {
        return 0;
    }
    ((p.ring_life / p.ring_interval).ceil() as usize + 1).min(16)
}

/// Uniformly random ring plane (rotation of the XZ-plane torus).
fn random_plane(r: &mut R) -> Quat {
    let z = r.s();
    let a = r.f() * TAU;
    let k = (1.0 - z * z).max(0.0).sqrt();
    let n = Vec3::new(k * a.cos(), z, k * a.sin());
    Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(r.f() * TAU)
}

const RING_SEG: usize = 160;
const RING_TUBE: usize = 6;

/// Torus in the XZ plane: major radius `rad`, stroke (tube) width `w`.
fn ring_positions(rad: f32, w: f32) -> Vec<[f32; 3]> {
    let mut pos = Vec::with_capacity((RING_SEG + 1) * (RING_TUBE + 1));
    for i in 0..=RING_SEG {
        let a = i as f32 / RING_SEG as f32 * TAU;
        for j in 0..=RING_TUBE {
            let b = j as f32 / RING_TUBE as f32 * TAU;
            let q = rad + 0.5 * w * b.cos();
            pos.push([a.cos() * q, 0.5 * w * b.sin(), a.sin() * q]);
        }
    }
    pos
}

fn ring_mesh(rad: f32, w: f32) -> Mesh {
    let mut nrm = Vec::with_capacity((RING_SEG + 1) * (RING_TUBE + 1));
    for i in 0..=RING_SEG {
        let a = i as f32 / RING_SEG as f32 * TAU;
        for j in 0..=RING_TUBE {
            let b = j as f32 / RING_TUBE as f32 * TAU;
            nrm.push([a.cos() * b.cos(), b.sin(), a.sin() * b.cos()]);
        }
    }
    let mut idx = Vec::with_capacity(RING_SEG * RING_TUBE * 6);
    for i in 0..RING_SEG {
        for j in 0..RING_TUBE {
            let a = (i * (RING_TUBE + 1) + j) as u32;
            let b = a + (RING_TUBE + 1) as u32;
            idx.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, ring_positions(rad, w))
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
    .with_inserted_indices(Indices::U32(idx))
}

/// Ring look at life fraction `t` (0..1): (diameter, stroke width, opacity).
/// Fast-then-slow growth from the opening to the old tear size, linear width
/// taper, a short fade-in (no pop at birth) and zero opacity at full size.
pub fn ring_shape(p: &FissureParams, t: f32) -> (f32, f32, f32) {
    let t = t.clamp(0.0, 1.0);
    let grow = 1.0 - (1.0 - t) * (1.0 - t);
    let d = RING_START_D + (RING_MAX_D - RING_START_D) * grow;
    let w = p.ring_width + (p.ring_end_width - p.ring_width) * t;
    let fade_in = (t / 0.06).min(1.0);
    let a = fade_in * fade_in * (3.0 - 2.0 * fade_in) * (1.0 - t).powf(1.3);
    (d, w, a)
}

fn drift_spawn(r: &mut R, rock: bool) -> Vec3 {
    let a = r.f() * TAU;
    let rad = if rock {
        r.range(140.0, 520.0)
    } else {
        r.range(70.0, 380.0)
    };
    Vec3::new(a.cos() * rad, r.s() * TEAR_LEN * 0.75, a.sin() * rad)
}

/// Per-frame: billboards face the camera, far glow fades in, debris drifts.
pub fn animate(
    time: Res<Time>,
    params: Res<FissureParams>,
    mut st: ResMut<FissureState>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut haze: Query<
        (&mut Transform, &Haze, &MeshMaterial3d<StandardMaterial>),
        (Without<Drift>, Without<Ring>),
    >,
    mut drift: Query<(&mut Transform, &mut Drift), (Without<Haze>, Without<Ring>)>,
    mut rings: Query<
        (
            &mut Transform,
            &mut Visibility,
            &Ring,
            &Mesh3d,
            &MeshMaterial3d<StandardMaterial>,
        ),
        (Without<Haze>, Without<Drift>),
    >,
    mut smats: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let dt = time.delta_secs().min(0.05);
    let dist = (cam.translation() - FISSURE).length();
    // Billboards live under the scaled tear node.
    let cam_local = (cam.translation() - FISSURE) / TEAR_SCALE;
    for (mut tf, h, mat) in &mut haze {
        let to = (cam_local - tf.translation).normalize_or_zero();
        // Long axis stays along the tear (world Y) where possible.
        let up = if to.y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
        let scale = tf.scale;
        *tf = Transform::from_translation(tf.translation)
            .looking_to(-to, up)
            .with_scale(scale);
        if h.far {
            let k =
                ((dist - params.far_start) / (params.far_full - params.far_start)).clamp(0.0, 1.0);
            if let Some(mut m) = smats.get_mut(&mat.0) {
                m.base_color = Color::from(h.base * (k * k * (3.0 - 2.0 * k)));
            }
        }
    }
    let mut r = R(st.rng | 1);
    for (mut tf, mut d) in &mut drift {
        let p = tf.translation;
        let flat = Vec2::new(p.x, p.z);
        let rad = flat.length().max(1.0);
        let inward = -Vec3::new(flat.x, 0.0, flat.y) / rad;
        let swirl = Vec3::new(-flat.y, 0.0, flat.x) / rad;
        let speed = params.pull * (1.0 + 120.0 / rad) * if d.rock { 0.5 } else { 1.0 };
        let want = inward * speed + swirl * speed * 0.35 + Vec3::Y * (-p.y * 0.02);
        d.vel = d.vel.lerp(want, (1.5 * dt).min(1.0));
        tf.translation += d.vel * dt;
        if d.rock {
            let s = d.spin * dt;
            tf.rotate(Quat::from_euler(EulerRot::XYZ, s.x, s.y, s.z));
        }
        if rad < 10.0 || p.y.abs() > TEAR_LEN {
            tf.translation = drift_spawn(&mut r, d.rock);
            d.vel = Vec3::ZERO;
        }
    }
    // Rings: age, rebirth into the oldest slot, then reshape and fade.
    let life = params.ring_life;
    if life > 0.0 && !st.rings.is_empty() {
        for s in &mut st.rings {
            if s.age < life {
                s.age += dt;
            }
        }
        st.ring_clock += dt;
        while st.ring_clock >= params.ring_interval {
            st.ring_clock -= params.ring_interval;
            let rot = random_plane(&mut r);
            let age = st.ring_clock;
            if let Some(s) = st
                .rings
                .iter_mut()
                .max_by(|a, b| a.age.min(life).total_cmp(&b.age.min(life)))
            {
                *s = RingSlot { age, rot };
            }
        }
    }
    let core = params.accent.to_linear() * params.ring_brightness;
    let edge = params.rim.to_linear() * (params.ring_brightness * params.ring_halo_brightness);
    for (mut tf, mut vis, ring, mesh, mat) in &mut rings {
        let Some(s) = st.rings.get(ring.slot) else {
            continue;
        };
        if s.age >= life {
            *vis = Visibility::Hidden;
            continue;
        }
        let (d, w, a) = ring_shape(&params, s.age / life);
        let w = if ring.halo { w * params.ring_halo } else { w };
        *vis = Visibility::Inherited;
        tf.rotation = s.rot;
        if let Some(mut m) = meshes.get_mut(&mesh.0) {
            m.insert_attribute(Mesh::ATTRIBUTE_POSITION, ring_positions(d * 0.5, w));
        }
        if let Some(mut m) = smats.get_mut(&mat.0) {
            m.base_color = Color::from(if ring.halo { edge * a } else { core * a });
        }
    }
    st.rng = r.0;
}

/// Keys: M mood, T reload params file, F hide/show, O orbit (arrows rotate,
/// = / - zoom, Backspace toggles the slow auto-spin).
pub fn fissure_input(
    keys: Res<ButtonInput<KeyCode>>,
    cfg: Res<Cfg>,
    mut params: ResMut<FissureParams>,
    mut st: ResMut<FissureState>,
    mut orbit: ResMut<Orbit>,
    mut roots: Query<&mut Visibility, (With<FissurePart>, Without<ChildOf>)>,
) {
    if keys.just_pressed(KeyCode::KeyM) {
        let i = MOODS.iter().position(|m| *m == params.mood).unwrap_or(0);
        let v = params.version;
        *params = FissureParams::mood(MOODS[(i + 1) % MOODS.len()]);
        params.version = v + 1;
    }
    if keys.just_pressed(KeyCode::KeyT) {
        if let Some(path) = &cfg.fissure_params {
            match std::fs::read_to_string(path)
                .map_err(|e| e.to_string())
                .and_then(|t| {
                    let mut p = params.clone();
                    p.apply_text(&t).map(|_| p)
                }) {
                Ok(p) => {
                    let v = params.version;
                    *params = p;
                    params.version = v + 1;
                }
                Err(e) => println!("fissure params: {e}"),
            }
        }
    }
    if keys.just_pressed(KeyCode::KeyF) {
        st.hidden = !st.hidden;
        for mut v in &mut roots {
            *v = if st.hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
    }
    if keys.just_pressed(KeyCode::KeyO) {
        orbit.on = !orbit.on;
    }
    if keys.just_pressed(KeyCode::Backspace) {
        orbit.spin = !orbit.spin;
    }
}

/// Runs after `follow_camera`: in orbit mode the camera circles the fissure.
pub fn orbit_camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut orbit: ResMut<Orbit>,
    mut cam: Single<&mut Transform, With<MainCam>>,
) {
    if !orbit.on {
        return;
    }
    let dt = time.delta_secs().min(0.05);
    let ax = |a: KeyCode, b: KeyCode| keys.pressed(a) as i32 as f32 - keys.pressed(b) as i32 as f32;
    orbit.yaw += ax(KeyCode::ArrowRight, KeyCode::ArrowLeft) * 1.2 * dt
        + if orbit.spin { 0.12 * dt } else { 0.0 };
    orbit.pitch =
        (orbit.pitch + ax(KeyCode::ArrowUp, KeyCode::ArrowDown) * 1.0 * dt).clamp(-1.5, 1.5);
    let zoom = ax(KeyCode::Minus, KeyCode::Equal);
    orbit.dist = (orbit.dist * (1.0 + zoom * 1.2 * dt)).clamp(4.0, 3000.0);
    **cam = orbit.transform();
}

/// Named camera placements for `--fissure-shots`.
pub const SHOTS: [(&str, f32, f32, f32); 7] = [
    ("front", 0.0, 0.08, 650.0),
    ("three_quarter", 0.8, 0.1, 650.0),
    ("side", 1.15, 0.05, 650.0),
    ("edge_on", FRAC_PI_2, 0.0, 650.0),
    ("end_on_above", 0.3, 1.35, 650.0),
    ("back", PI, 0.1, 650.0),
    ("far_2km", 0.35, 0.05, 2000.0),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// World-space bounds of every central tear sheet (rims and halo sheets
    /// excluded), at the given uniform scale.
    fn sheet_bounds(scale: f32) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for s in &SHEETS {
            let m = sheet_mesh(s, 1.0);
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(ps)) =
                m.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("positions");
            };
            for p in ps {
                let p = Vec3::from_array(*p) * scale;
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        (lo, hi)
    }

    #[test]
    fn central_tear_is_about_three_robot_heights() {
        let (lo, hi) = sheet_bounds(1.0);
        let old = hi - lo;
        println!("old tear sheet bounds (m): {old:?}  lo {lo:?} hi {hi:?}");
        // The rings reach a third of the old effect's tip-to-tip length.
        assert!((old.y - 3.0 * RING_MAX_D).abs() < 0.1 * old.y, "{old:?}");
        let (lo, hi) = sheet_bounds(TEAR_SCALE);
        let new = hi - lo;
        println!("new tear sheet bounds (m): {new:?}  robot H {ROBOT_H}");
        let ratio = new.y / ROBOT_H;
        assert!((2.7..3.3).contains(&ratio), "tear/robot = {ratio}");
    }

    #[test]
    fn rings_grow_from_the_opening_to_a_third_of_the_old_tear_and_fade_out() {
        for mood in MOODS {
            let p = FissureParams::mood(mood);
            let (d0, w0, a0) = ring_shape(&p, 0.0);
            let (d1, w1, a1) = ring_shape(&p, 1.0);
            assert_eq!(d0, RING_START_D);
            assert_eq!(d1, RING_MAX_D);
            assert_eq!(a0, 0.0, "no pop at birth");
            assert_eq!(a1, 0.0, "gone at full size");
            assert!(w1 < w0, "stroke thins");
            let mut last = 0.0;
            for i in 1..=100 {
                let (d, _, a) = ring_shape(&p, i as f32 / 100.0);
                assert!(d >= last && a <= 1.0);
                last = d;
            }
            // Never reborn while visible, and 3-4 visible at once.
            let n = ring_slots(&p);
            assert!(n as f32 * p.ring_interval > p.ring_life);
            let visible = p.ring_life / p.ring_interval;
            assert!((3.0..=4.0).contains(&visible), "{visible}");
        }
    }

    #[test]
    fn yellow_and_pink_moods_are_arts_presets_as_delivered() {
        for (mood, text) in [("yellow", YELLOW_PARAMS), ("pink", PINK_PARAMS)] {
            let p = FissureParams::mood(mood);
            let mut q = FissureParams::mood("pearl");
            q.apply_text(text).unwrap();
            assert_eq!(p.mood, mood);
            assert_eq!(p.accent.to_srgba().to_hex(), q.accent.to_srgba().to_hex());
            assert_eq!(p.rim.to_srgba().to_hex(), q.rim.to_srgba().to_hex());
            assert_eq!(p.rim_brightness, q.rim_brightness);
        }
        assert_eq!(
            FissureParams::mood("yellow").accent.to_srgba().to_hex(),
            "#E5B959"
        );
        assert_eq!(
            FissureParams::mood("pink").accent.to_srgba().to_hex(),
            "#DA829F"
        );
    }
}
