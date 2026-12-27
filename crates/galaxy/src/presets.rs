//! Galaxy types (TAKOAI-155): one parameterised galaxy model, many presets.
//! The TAKOAI-150 Milky-Way-like settings (`GalaxyParams::default()`) are the
//! home galaxy; every other galaxy draws its parameters from its type's ranges
//! with its own seed.
//!
//! Sizes are a scale factor `s` on every length of the Milky-Way preset
//! (scale lengths, disk edge, bar, halo core, arm fade); masses are set with
//! `total_stars` relative to the Milky Way's field-star count.

use crate::model::{GalaxyParams, Model};
use crate::rng::Rng;
use std::sync::OnceLock;

/// Morphological type. Dwarfs are separate types because they are placed
/// differently (as satellites of the big galaxies).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GalaxyType {
    /// SBb/SBc: bar, 2 or 4 arms (the home galaxy is one).
    BarredSpiral,
    /// Sa–Sc / flocculent: round bulge, 2–5 arms.
    Spiral,
    /// S0: disk and bulge, no arms, almost no young stars.
    Lenticular,
    /// E0–E6: a triaxial spheroid of old stars.
    Elliptical,
    /// Magellanic irregular: one wide lopsided arm mode, a small bar, many star-forming clusters.
    Irregular,
    /// dE / dSph satellites.
    DwarfElliptical,
    /// dIrr satellites.
    DwarfIrregular,
}

impl GalaxyType {
    pub const ALL: [GalaxyType; 7] = [
        GalaxyType::BarredSpiral,
        GalaxyType::Spiral,
        GalaxyType::Lenticular,
        GalaxyType::Elliptical,
        GalaxyType::Irregular,
        GalaxyType::DwarfElliptical,
        GalaxyType::DwarfIrregular,
    ];
    pub fn name(self) -> &'static str {
        match self {
            GalaxyType::BarredSpiral => "barred spiral",
            GalaxyType::Spiral => "spiral",
            GalaxyType::Lenticular => "lenticular",
            GalaxyType::Elliptical => "elliptical",
            GalaxyType::Irregular => "irregular",
            GalaxyType::DwarfElliptical => "dwarf elliptical",
            GalaxyType::DwarfIrregular => "dwarf irregular",
        }
    }
    pub fn is_dwarf(self) -> bool {
        matches!(
            self,
            GalaxyType::DwarfElliptical | GalaxyType::DwarfIrregular
        )
    }
    /// Placeholder map colour (universe map legend).
    pub fn color(self) -> [u8; 3] {
        match self {
            GalaxyType::BarredSpiral => [255, 170, 60],
            GalaxyType::Spiral => [255, 235, 90],
            GalaxyType::Lenticular => [150, 230, 140],
            GalaxyType::Elliptical => [255, 80, 70],
            GalaxyType::Irregular => [80, 220, 255],
            GalaxyType::DwarfElliptical => [230, 130, 220],
            GalaxyType::DwarfIrregular => [110, 130, 255],
        }
    }
    /// Intrinsic thickness (minor/major axis ratio) used to project the
    /// galaxy when it is seen from outside.
    pub fn thickness(self, p: &GalaxyParams) -> f64 {
        match self {
            GalaxyType::Elliptical | GalaxyType::DwarfElliptical => p.bar_axes[2] / p.bar_axes[0],
            GalaxyType::Lenticular => 0.25,
            GalaxyType::Irregular | GalaxyType::DwarfIrregular => 0.35,
            _ => 0.12,
        }
    }
}

/// Field stars in the TAKOAI-150 Milky Way (`GalaxyParams::default()`).
pub fn milky_way_stars() -> f64 {
    static N: OnceLock<f64> = OnceLock::new();
    *N.get_or_init(|| {
        let m = Model::new(GalaxyParams::default());
        m.n_thin + m.n_thick + m.n_bulge
    })
}

/// Parameters of a galaxy of type `t`, drawn from `r`. Returns the params and
/// the size scale `s` (1 = Milky Way).
pub fn params_for(t: GalaxyType, r: &mut Rng) -> (GalaxyParams, f64) {
    let lerp_log = |a: f64, b: f64, u: f64| a * libm::pow(b / a, u);
    let base = GalaxyParams::default();
    let s = match t {
        GalaxyType::BarredSpiral | GalaxyType::Spiral => lerp_log(0.55, 1.5, r.f64()),
        GalaxyType::Lenticular => lerp_log(0.6, 1.4, r.f64()),
        GalaxyType::Elliptical => lerp_log(0.8, 2.2, r.f64()),
        GalaxyType::Irregular => lerp_log(0.25, 0.55, r.f64()),
        GalaxyType::DwarfElliptical | GalaxyType::DwarfIrregular => lerp_log(0.06, 0.2, r.f64()),
    };
    // mass ~ s² (constant surface density), with scatter; dwarfs are diffuse
    let mass = s
        * s
        * match t {
            GalaxyType::Elliptical => r.range(1.2, 2.5),
            GalaxyType::Lenticular => r.range(0.9, 1.4),
            GalaxyType::Irregular => r.range(0.2, 0.4),
            GalaxyType::DwarfElliptical => r.range(0.1, 0.3),
            GalaxyType::DwarfIrregular => r.range(0.06, 0.15),
            _ => r.range(0.7, 1.3),
        };
    // dwarfs and irregulars are thick for their size
    let hs = match t {
        GalaxyType::Irregular => 1.6,
        GalaxyType::DwarfElliptical | GalaxyType::DwarfIrregular => libm::pow(s, 0.5) * 1.5,
        _ => libm::pow(s, 0.5),
    };
    let mut p = GalaxyParams {
        sun: [base.sun[0] * s, 0.0, base.sun[2]],
        thin_scale_length: base.thin_scale_length * s,
        thick_scale_length: base.thick_scale_length * s,
        thick_scale_height: base.thick_scale_height * hs,
        disk_edge: base.disk_edge * s,
        disk_edge_width: base.disk_edge_width * s,
        bar_axes: base.bar_axes.map(|v| v * s),
        bar_angle_deg: r.range(0.0, 180.0),
        halo_core: base.halo_core * s,
        arm_fade: base.arm_fade.map(|v| v * s),
        dust_scale_height: base.dust_scale_height * hs,
        dust_scale_length: base.dust_scale_length * s,
        dust_av_per_kpc: base.dust_av_per_kpc * r.range(0.6, 1.4),
        cluster_scale_height: base.cluster_scale_height * hs,
        height_scale: hs,
        total_stars: Some(milky_way_stars() * mass),
        extent: [base.extent[0] * s, base.extent[1] * hs],
        ..base.clone()
    };
    match t {
        GalaxyType::BarredSpiral => {
            p.arms = if r.f64() < 0.6 { 2 } else { 4 };
            p.arm_pitch_deg = r.range(9.0, 22.0);
            p.arm_sharpness = 4 + (r.f64() * 5.0) as u32;
            p.bulge_fraction = r.range(0.12, 0.3);
            let bar = r.range(0.8, 1.5);
            p.bar_axes[0] *= bar;
            p.arm_fade = p.arm_fade.map(|v| v * bar);
        }
        GalaxyType::Spiral => {
            p.arms = 2 + (r.f64() * 4.0) as u32;
            p.arm_pitch_deg = r.range(8.0, 30.0);
            // many-armed spirals are flocculent (soft arms)
            p.arm_sharpness = if p.arms >= 4 {
                2 + (r.f64() * 2.0) as u32
            } else {
                4 + (r.f64() * 5.0) as u32
            };
            p.bulge_fraction = r.range(0.05, 0.3);
            p.bar_axes = [700.0 * s, 700.0 * s, 480.0 * s];
            p.arm_fade = [1200.0 * s, 2500.0 * s];
        }
        GalaxyType::Lenticular => {
            p.arms = 0;
            p.young_factor = 0.03;
            p.bulge_fraction = r.range(0.35, 0.55);
            p.bar_axes = [1200.0 * s, 1100.0 * s, 700.0 * s];
            p.dust_av_per_kpc *= 0.15;
        }
        GalaxyType::Elliptical | GalaxyType::DwarfElliptical => {
            let a = if t == GalaxyType::Elliptical {
                3000.0 * s
            } else {
                2500.0 * s
            };
            p.arms = 0;
            p.young_factor = 0.0;
            p.bulge_fraction = 0.97;
            p.bar_axes = [a, a * r.range(0.75, 1.0), a * r.range(0.45, 0.9)];
            p.dust_av_per_kpc *= 0.03;
            p.halo_core = a;
            p.extent = [
                p.extent[0].max(10.0 * a),
                p.extent[1].max(10.0 * p.bar_axes[2]),
            ];
        }
        GalaxyType::Irregular | GalaxyType::DwarfIrregular => {
            p.arms = 1;
            p.arm_pitch_deg = r.range(38.0, 55.0);
            p.arm_sharpness = 1 + (r.f64() * 2.0) as u32;
            p.arm_fade = [0.0, 600.0 * s];
            p.bulge_fraction = 0.03;
            // Magellanic-type small, thin bar
            p.bar_axes = [600.0 * s, 250.0 * s, 250.0 * s];
            p.young_factor = r.range(1.5, 3.0);
            // star-forming complexes, mostly on one side (lopsided)
            let side = r.range(0.0, core::f64::consts::TAU);
            let n = 4 + (r.f64() * 5.0) as usize;
            p.clumps = (0..n)
                .map(|_| {
                    let a = side + r.normal() * 1.1;
                    let rad = p.disk_edge * libm::sqrt(r.f64()) * 0.55;
                    [
                        rad * libm::cos(a),
                        rad * libm::sin(a),
                        p.disk_edge * r.range(0.04, 0.12),
                        r.range(2.0, 6.0),
                    ]
                })
                .collect();
        }
    }
    (p, s)
}
