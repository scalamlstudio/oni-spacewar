//! The smooth galaxy model: stellar populations ("kinds"), tuning constants
//! and the density of each kind at any point. Units: parsecs, galactocentric
//! coordinates, +z = north galactic pole. All maths is `f64` with `libm`.

use core::f64::consts::{PI, TAU};

/// Stellar population. Each kind has its own sector grid (rare, bright kinds
/// use large sectors) so a sky query only visits the sectors that can hold a
/// star bright enough to see.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    O,
    B,
    A,
    F,
    G,
    K,
    M,
    /// G/K/M giants (luminosity class III).
    Giant,
    /// Supergiants and bright giants (I/II), any temperature.
    Supergiant,
    WhiteDwarf,
}

impl Kind {
    pub const ALL: [Kind; 10] = [
        Kind::O,
        Kind::B,
        Kind::A,
        Kind::F,
        Kind::G,
        Kind::K,
        Kind::M,
        Kind::Giant,
        Kind::Supergiant,
        Kind::WhiteDwarf,
    ];
    pub const MAIN_SEQUENCE: [Kind; 7] = [
        Kind::O,
        Kind::B,
        Kind::A,
        Kind::F,
        Kind::G,
        Kind::K,
        Kind::M,
    ];
    #[inline]
    pub fn idx(self) -> usize {
        self as usize
    }
    pub fn info(self) -> &'static KindInfo {
        &KINDS[self.idx()]
    }
    pub fn from_idx(i: usize) -> Kind {
        Kind::ALL[i]
    }
}

/// Spectral letter shown to players (`D` = white dwarf).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Spectral {
    O,
    B,
    A,
    F,
    G,
    K,
    M,
    D,
}

impl Spectral {
    pub fn from_temperature(t: f64) -> Spectral {
        if t >= 30000.0 {
            Spectral::O
        } else if t >= 10000.0 {
            Spectral::B
        } else if t >= 7500.0 {
            Spectral::A
        } else if t >= 6000.0 {
            Spectral::F
        } else if t >= 5200.0 {
            Spectral::G
        } else if t >= 3700.0 {
            Spectral::K
        } else {
            Spectral::M
        }
    }
}

/// Fixed per-kind data. `mix` is the share of field stars at the Sun's
/// position (sums to 1). Main-sequence shares are the TAKOAI-150 targets
/// (M 76 %, K 12 %, G 7.6 %, F 3 %, A 0.6 %, B 0.13 %, O 0.00003 % of
/// main-sequence stars) scaled by `MS_SHARE`.
pub struct KindInfo {
    pub name: &'static str,
    /// Share of all local field stars.
    pub mix: f64,
    /// Side of this kind's sector cube, pc.
    pub sector_pc: f64,
    /// Absolute V magnitude range, brightest..faintest.
    pub mag_bright: f64,
    pub mag_faint: f64,
    /// >1 makes the faint end more common (IMF within the class).
    pub mag_skew: f64,
    /// Temperature range, hottest..coolest (K).
    pub temp_hot: f64,
    pub temp_cool: f64,
    /// Temperature follows magnitude (main sequence, white dwarfs) or is random (giants).
    pub temp_follows_mag: bool,
    /// Thin-disk scale height, pc (young stars sit closer to the plane).
    pub scale_height: f64,
    /// Spiral-arm contrast 0..1 (young stars trace the arms).
    pub arm_amp: f64,
    /// Present only in the young thin disk (not thick disk, bulge or halo).
    pub young: bool,
}

/// Share of field stars that are on the main sequence (rest: WD, giants, supergiants).
pub const MS_SHARE: f64 = 1.0 - WD_SHARE - GIANT_SHARE - SUPERGIANT_SHARE;
pub const WD_SHARE: f64 = 0.06;
pub const GIANT_SHARE: f64 = 0.002;
pub const SUPERGIANT_SHARE: f64 = 1.0e-6;
/// Main-sequence target mix (fractions of main-sequence stars), TAKOAI-150.
pub const MS_TARGET: [f64; 7] = [3.0e-7, 0.0013, 0.006, 0.03, 0.076, 0.12, 0.76];
const MS_SUM: f64 = 3.0e-7 + 0.0013 + 0.006 + 0.03 + 0.076 + 0.12 + 0.76;

const fn ms(i: usize) -> f64 {
    MS_TARGET[i] / MS_SUM * MS_SHARE
}

pub static KINDS: [KindInfo; 10] = [
    KindInfo {
        name: "O",
        mix: ms(0),
        sector_pc: 250.0,
        mag_bright: -6.0,
        mag_faint: -4.0,
        mag_skew: 1.5,
        temp_hot: 45000.0,
        temp_cool: 30000.0,
        temp_follows_mag: true,
        scale_height: 50.0,
        arm_amp: 0.95,
        young: true,
    },
    KindInfo {
        name: "B",
        mix: ms(1),
        sector_pc: 100.0,
        mag_bright: -4.0,
        mag_faint: 1.2,
        mag_skew: 4.0,
        temp_hot: 30000.0,
        temp_cool: 10000.0,
        temp_follows_mag: true,
        scale_height: 90.0,
        arm_amp: 0.9,
        young: true,
    },
    KindInfo {
        name: "A",
        mix: ms(2),
        sector_pc: 50.0,
        mag_bright: 0.6,
        mag_faint: 2.5,
        mag_skew: 1.5,
        temp_hot: 10000.0,
        temp_cool: 7500.0,
        temp_follows_mag: true,
        scale_height: 150.0,
        arm_amp: 0.6,
        young: true,
    },
    KindInfo {
        name: "F",
        mix: ms(3),
        sector_pc: 40.0,
        mag_bright: 2.5,
        mag_faint: 4.4,
        mag_skew: 1.0,
        temp_hot: 7500.0,
        temp_cool: 6000.0,
        temp_follows_mag: true,
        scale_height: 230.0,
        arm_amp: 0.35,
        young: false,
    },
    KindInfo {
        name: "G",
        mix: ms(4),
        sector_pc: 20.0,
        mag_bright: 4.4,
        mag_faint: 5.9,
        mag_skew: 1.0,
        temp_hot: 6000.0,
        temp_cool: 5200.0,
        temp_follows_mag: true,
        scale_height: 300.0,
        arm_amp: 0.2,
        young: false,
    },
    KindInfo {
        name: "K",
        mix: ms(5),
        sector_pc: 20.0,
        mag_bright: 5.9,
        mag_faint: 8.8,
        mag_skew: 1.0,
        temp_hot: 5200.0,
        temp_cool: 3700.0,
        temp_follows_mag: true,
        scale_height: 300.0,
        arm_amp: 0.2,
        young: false,
    },
    KindInfo {
        name: "M",
        mix: ms(6),
        sector_pc: 10.0,
        mag_bright: 8.8,
        mag_faint: 16.0,
        mag_skew: 1.5,
        temp_hot: 3700.0,
        temp_cool: 2400.0,
        temp_follows_mag: true,
        scale_height: 300.0,
        arm_amp: 0.2,
        young: false,
    },
    KindInfo {
        name: "giant",
        mix: GIANT_SHARE,
        sector_pc: 50.0,
        mag_bright: -1.0,
        mag_faint: 1.5,
        mag_skew: 1.0,
        temp_hot: 5500.0,
        temp_cool: 3300.0,
        temp_follows_mag: false,
        scale_height: 300.0,
        arm_amp: 0.2,
        young: false,
    },
    KindInfo {
        name: "supergiant",
        mix: SUPERGIANT_SHARE,
        sector_pc: 500.0,
        mag_bright: -8.0,
        mag_faint: -5.0,
        mag_skew: 2.0,
        temp_hot: 30000.0,
        temp_cool: 3500.0,
        temp_follows_mag: false,
        scale_height: 60.0,
        arm_amp: 0.9,
        young: true,
    },
    KindInfo {
        name: "white dwarf",
        mix: WD_SHARE,
        sector_pc: 20.0,
        mag_bright: 10.0,
        mag_faint: 16.0,
        mag_skew: 1.0,
        temp_hot: 30000.0,
        temp_cool: 5000.0,
        temp_follows_mag: true,
        scale_height: 300.0,
        arm_amp: 0.2,
        young: false,
    },
];

/// Tuning constants (Milky Way reference values). Changing any of them
/// changes the generated galaxy for every seed.
#[derive(Clone, Debug)]
pub struct GalaxyParams {
    /// Reference "Sun-like" position, pc. The local mix and density are pinned here.
    pub sun: [f64; 3],
    /// Field stars per pc³ at `sun`.
    pub local_density: f64,
    pub thin_scale_length: f64,
    pub thick_scale_length: f64,
    pub thick_scale_height: f64,
    /// Thick disk share of all disk stars (integrated).
    pub thick_fraction: f64,
    /// Outer disk edge (logistic cut-off radius and width), pc.
    pub disk_edge: f64,
    pub disk_edge_width: f64,
    /// Bulge/bar share of all stars (integrated).
    pub bulge_fraction: f64,
    /// Bar exponential scale lengths along its long, middle and vertical axes, pc.
    pub bar_axes: [f64; 3],
    /// Bar long-axis angle from the Sun–centre line, degrees.
    pub bar_angle_deg: f64,
    /// Halo share of the local density, and its profile `(1+(r/core)²)^(-power/2)`.
    pub halo_local_fraction: f64,
    pub halo_core: f64,
    pub halo_power: f64,
    /// Spiral arms: count, pitch angle, sharpness (power of the cosine profile)
    /// and the radius band over which they fade in beyond the bar.
    pub arms: u32,
    pub arm_pitch_deg: f64,
    pub arm_sharpness: u32,
    pub arm_fade: [f64; 2],
    pub binary_fraction: f64,
    /// Dust: V extinction per kpc in the plane at the Sun, scale height/length, arm contrast.
    pub dust_av_per_kpc: f64,
    pub dust_scale_height: f64,
    pub dust_scale_length: f64,
    pub dust_arm_amp: f64,
    /// Clusters and associations: count per pc³ in the plane at the Sun, scale height, sector size.
    pub cluster_local_density: f64,
    pub cluster_scale_height: f64,
    pub cluster_sector_pc: f64,
    /// Share of cluster-grid objects that are loose OB associations.
    pub association_fraction: f64,
    /// Multiplier on the young kinds (O, B, A, supergiants) and on clusters:
    /// 0 for ellipticals (no star formation), > 1 for star-bursting irregulars.
    pub young_factor: f64,
    /// Multiplier on every kind's thin-disk scale height (dwarfs and irregulars are puffier).
    pub height_scale: f64,
    /// If set, every component (and the cluster and dust densities with it) is
    /// rescaled so the galaxy holds this many field stars in total (the local
    /// density at `sun` then follows). `None` keeps
    /// the `local_density` normalisation (the TAKOAI-150 Milky Way).
    pub total_stars: Option<f64>,
    /// Outer radius and half-height (pc) of the region that holds visible light:
    /// glow rays stop here, maps and notable-system picking cover it.
    pub extent: [f64; 2],
    /// Star-forming clumps `[x, y, sigma, amplitude]` (pc): Gaussian
    /// enhancements of the young population in the plane (irregulars).
    /// The young kinds' thin-disk density is × `1 + arm_amp × Σ clumps`.
    pub clumps: Vec<[f64; 4]>,
}

impl Default for GalaxyParams {
    fn default() -> Self {
        GalaxyParams {
            sun: [8200.0, 0.0, 20.0],
            local_density: 0.1,
            thin_scale_length: 2600.0,
            thick_scale_length: 2000.0,
            thick_scale_height: 900.0,
            thick_fraction: 0.10,
            disk_edge: 15000.0,
            disk_edge_width: 800.0,
            bulge_fraction: 0.20,
            bar_axes: [900.0, 350.0, 280.0],
            bar_angle_deg: 27.0,
            halo_local_fraction: 0.005,
            halo_core: 1000.0,
            halo_power: 3.5,
            arms: 4,
            arm_pitch_deg: 12.0,
            arm_sharpness: 6,
            arm_fade: [2500.0, 4000.0],
            binary_fraction: 0.5,
            dust_av_per_kpc: 1.0,
            dust_scale_height: 100.0,
            dust_scale_length: 3200.0,
            dust_arm_amp: 0.5,
            cluster_local_density: 1.0e-6,
            cluster_scale_height: 70.0,
            cluster_sector_pc: 500.0,
            association_fraction: 0.15,
            young_factor: 1.0,
            height_scale: 1.0,
            total_stars: None,
            extent: [22000.0, 8000.0],
            clumps: Vec::new(),
        }
    }
}

/// Clump contrast of cluster/association centres (field young stars use their `arm_amp`).
pub const CLUMP_CLUSTER_AMP: f64 = 0.3;

/// Model-derived constants (normalisations), computed once from the params.
#[derive(Clone, Debug)]
pub struct Model {
    pub p: GalaxyParams,
    /// Thin-disk amplitude per kind (stars/pc³ before radial/vertical/arm factors).
    pub thin_c: [f64; 10],
    pub thick_c: f64,
    pub bulge_c: f64,
    pub halo_c: f64,
    /// Kind mix for the old components (thick disk, halo) and the bulge.
    pub old_mix: [f64; 10],
    pub bulge_mix: [f64; 10],
    pub cluster_c: f64,
    pub dust_c: f64,
    pub arm_phase0: f64,
    pub arm_mean: f64,
    pub tan_pitch: f64,
    pub bar_cos: f64,
    pub bar_sin: f64,
    /// Per-kind luminosity table (see `LumTable`).
    pub lum: Vec<LumTable>,
    /// Integrated star counts (for reports).
    pub n_thin: f64,
    pub n_thick: f64,
    pub n_bulge: f64,
}

/// Cumulative V-band luminosity of a kind against absolute magnitude, so the
/// glow layer can add only the light of stars too faint to be drawn.
#[derive(Clone, Debug)]
pub struct LumTable {
    /// Mean flux per star (flux 1 = M_V 0 at 10 pc).
    pub mean_flux: f64,
    /// `frac[i]`: share of the kind's light from stars fainter than `mag_at(i)`.
    pub frac: Vec<f64>,
    pub m0: f64,
    pub m1: f64,
}

impl LumTable {
    fn new(info: &KindInfo) -> LumTable {
        const N: usize = 512;
        let mut mags: Vec<f64> = (0..N)
            .map(|i| sample_mag(info, (i as f64 + 0.5) / N as f64))
            .collect();
        mags.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let flux: Vec<f64> = mags.iter().map(|&m| mag_to_flux(m)).collect();
        let total: f64 = flux.iter().sum();
        let bins = 64;
        let (m0, m1) = (info.mag_bright, info.mag_faint);
        let frac = (0..=bins)
            .map(|b| {
                let t = m0 + (m1 - m0) * b as f64 / bins as f64;
                flux.iter()
                    .zip(&mags)
                    .filter(|(_, &m)| m > t)
                    .map(|(f, _)| f)
                    .sum::<f64>()
                    / total
            })
            .collect();
        LumTable {
            mean_flux: total / N as f64,
            frac,
            m0,
            m1,
        }
    }
    /// Share of the light from stars fainter than absolute magnitude `t`.
    #[inline]
    pub fn fainter_than(&self, t: f64) -> f64 {
        if t <= self.m0 {
            return 1.0;
        }
        if t >= self.m1 {
            return 0.0;
        }
        let n = (self.frac.len() - 1) as f64;
        let x = (t - self.m0) / (self.m1 - self.m0) * n;
        let i = (x as usize).min(self.frac.len() - 2);
        let f = x - i as f64;
        self.frac[i] * (1.0 - f) + self.frac[i + 1] * f
    }
}

/// Absolute magnitude for a uniform `u`: `mag_skew` > 1 favours the faint end.
#[inline]
pub fn sample_mag(info: &KindInfo, u: f64) -> f64 {
    let v = libm::pow(u, info.mag_skew);
    info.mag_faint - (info.mag_faint - info.mag_bright) * v
}

/// Flux relative to a M_V = 0 star at 10 pc.
#[inline]
pub fn mag_to_flux(m: f64) -> f64 {
    libm::exp10(-0.4 * m)
}

#[inline]
fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn ipow(x: f64, n: u32) -> f64 {
    let mut r = 1.0;
    for _ in 0..n {
        r *= x;
    }
    r
}

/// Cylindrical/spherical view of a point, computed once per density call.
#[derive(Clone, Copy, Debug)]
pub struct Geo {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub r_cyl: f64,
    pub r3: f64,
    pub theta: f64,
}

impl Geo {
    #[inline]
    pub fn new(p: [f64; 3]) -> Geo {
        let r2 = p[0] * p[0] + p[1] * p[1];
        Geo {
            x: p[0],
            y: p[1],
            z: p[2],
            r_cyl: libm::sqrt(r2),
            r3: libm::sqrt(r2 + p[2] * p[2]),
            theta: libm::atan2(p[1], p[0]),
        }
    }
}

/// Densities of every kind at one point plus the shared factors.
#[derive(Clone, Copy, Debug, Default)]
pub struct Densities {
    pub kind: [f64; 10],
    /// Arm profile normalised to mean 1 (before per-kind contrast), with inner fade.
    pub arm: f64,
    pub fade: f64,
}

impl Model {
    pub fn new(p: GalaxyParams) -> Model {
        let tan_pitch = libm::tan(p.arm_pitch_deg * PI / 180.0);
        let k = p.arm_sharpness;
        // mean of ((1+cos φ)/2)^k over φ = C(2k, k) / 4^k
        let mut binom = 1.0;
        for i in 0..k {
            binom = binom * (2 * k - i) as f64 / (i + 1) as f64;
        }
        let arm_mean = binom / libm::pow(4.0, k as f64);
        // Put the Sun where the arm profile equals its mean, so the local mix and
        // density are the targets (the Sun sits at the edge of an arm).
        let sun_r = libm::sqrt(p.sun[0] * p.sun[0] + p.sun[1] * p.sun[1]);
        let sun_th = libm::atan2(p.sun[1], p.sun[0]);
        let phi_sun = libm::acos(2.0 * libm::pow(arm_mean, 1.0 / k as f64) - 1.0);
        let m = p.arms as f64;
        // φ = m (θ - ln(R)/tan p) - phase0
        let arm_phase0 = m * (sun_th - libm::log(sun_r) / tan_pitch) - phi_sun;
        let ang = p.bar_angle_deg * PI / 180.0;

        let mut model = Model {
            thin_c: [0.0; 10],
            thick_c: 0.0,
            bulge_c: 0.0,
            halo_c: 0.0,
            old_mix: [0.0; 10],
            bulge_mix: [0.0; 10],
            cluster_c: 0.0,
            dust_c: 0.0,
            arm_phase0,
            arm_mean,
            tan_pitch,
            bar_cos: libm::cos(sun_th + ang),
            bar_sin: libm::sin(sun_th + ang),
            lum: KINDS.iter().map(LumTable::new).collect(),
            n_thin: 0.0,
            n_thick: 0.0,
            n_bulge: 0.0,
            p,
        };
        let p = model.p.clone();

        // Old mixes: young kinds removed; the bulge has twice the giants.
        let mut old = [0.0; 10];
        let mut bulge = [0.0; 10];
        for (i, k) in KINDS.iter().enumerate() {
            if !k.young {
                old[i] = k.mix;
                bulge[i] = k.mix * if i == Kind::Giant.idx() { 2.0 } else { 1.0 };
            }
        }
        let so: f64 = old.iter().sum();
        let sb: f64 = bulge.iter().sum();
        old.iter_mut().for_each(|v| *v /= so);
        bulge.iter_mut().for_each(|v| *v /= sb);
        model.old_mix = old;
        model.bulge_mix = bulge;

        // Radial integrals ∫ exp(-R/L) edge(R) 2πR dR.
        let radial = |l: f64| {
            let n = 8000;
            let dr = 40000.0f64.max(2.5 * p.disk_edge) / n as f64;
            (0..n)
                .map(|i| {
                    let r = (i as f64 + 0.5) * dr;
                    libm::exp(-r / l) * model.edge(r) * TAU * r * dr
                })
                .sum::<f64>()
        };
        let i_thin = radial(p.thin_scale_length);
        let i_thick = radial(p.thick_scale_length);
        let r0 = sun_r;
        let z0 = p.sun[2].abs();
        // Thin disk per unit local thin density T: amplitude per kind and integrated count.
        let mut thin_unit = [0.0; 10];
        let mut g = 0.0;
        for (i, k) in KINDS.iter().enumerate() {
            let h = k.scale_height * p.height_scale;
            let shape_sun =
                libm::exp(-r0 / p.thin_scale_length) * model.edge(r0) * libm::exp(-z0 / h);
            let young = if k.young { p.young_factor } else { 1.0 };
            thin_unit[i] = k.mix / shape_sun * young;
            g += thin_unit[i] * i_thin * 2.0 * h;
        }
        // Thick disk: N_thick = f/(1-f) N_thin.
        let thick_unit = p.thick_fraction / (1.0 - p.thick_fraction) * g
            / (i_thick * 2.0 * p.thick_scale_height);
        let alpha = thick_unit
            * libm::exp(-r0 / p.thick_scale_length)
            * model.edge(r0)
            * libm::exp(-z0 / p.thick_scale_height);
        // Bulge: N_bulge = b/(1-b) (N_thin + N_thick); ∫ exp(-m) dV = 8π abc.
        let [a, b, c] = p.bar_axes;
        let n_disk_unit = g / (1.0 - p.thick_fraction);
        let bulge_unit =
            p.bulge_fraction / (1.0 - p.bulge_fraction) * n_disk_unit / (8.0 * PI * a * b * c);
        let gamma = bulge_unit * model.bulge_shape(&Geo::new(p.sun));
        let halo_loc = p.halo_local_fraction * p.local_density;
        let t = (p.local_density - halo_loc) / (1.0 + alpha + gamma);
        model.thin_c = thin_unit.map(|u| u * t);
        model.thick_c = thick_unit * t;
        model.bulge_c = bulge_unit * t;
        model.halo_c = halo_loc
            / model.halo_shape(libm::sqrt(
                p.sun[0] * p.sun[0] + p.sun[1] * p.sun[1] + p.sun[2] * p.sun[2],
            ));
        model.n_thin = g * t;
        model.n_thick = n_disk_unit * t - g * t;
        model.n_bulge = bulge_unit * t * 8.0 * PI * a * b * c;
        // Clusters and dust are pinned to their local values.
        model.cluster_c = p.cluster_local_density * p.young_factor
            / (libm::exp(-r0 / p.thin_scale_length)
                * model.edge(r0)
                * libm::exp(-z0 / p.cluster_scale_height));
        if let Some(total) = p.total_stars {
            let f = total / (model.n_thin + model.n_thick + model.n_bulge);
            model.thin_c = model.thin_c.map(|v| v * f);
            model.thick_c *= f;
            model.bulge_c *= f;
            model.halo_c *= f;
            model.n_thin *= f;
            model.n_thick *= f;
            model.n_bulge *= f;
            // clusters and dust follow the stellar density
            model.cluster_c *= f;
            model.dust_c *= f;
        }
        model.dust_c = p.dust_av_per_kpc
            / 1000.0
            / (libm::exp(-r0 / p.dust_scale_length)
                * model.edge(r0)
                * libm::exp(-z0 / p.dust_scale_height));
        model
    }

    /// Logistic outer edge of the disk.
    #[inline]
    pub fn edge(&self, r: f64) -> f64 {
        1.0 / (1.0 + libm::exp((r - self.p.disk_edge) / self.p.disk_edge_width))
    }

    #[inline]
    pub fn bulge_shape(&self, g: &Geo) -> f64 {
        let [a, b, c] = self.p.bar_axes;
        let xb = g.x * self.bar_cos + g.y * self.bar_sin;
        let yb = -g.x * self.bar_sin + g.y * self.bar_cos;
        let m = libm::sqrt((xb / a) * (xb / a) + (yb / b) * (yb / b) + (g.z / c) * (g.z / c));
        libm::exp(-m)
    }

    #[inline]
    pub fn halo_shape(&self, r: f64) -> f64 {
        let q = r / self.p.halo_core;
        libm::pow(1.0 + q * q, -self.p.halo_power / 2.0)
    }

    /// Arm profile (mean 1 over azimuth) and its inner fade.
    #[inline]
    pub fn arm(&self, g: &Geo) -> (f64, f64) {
        if self.p.arms == 0 {
            return (1.0, 0.0);
        }
        let fade = smoothstep(self.p.arm_fade[0], self.p.arm_fade[1], g.r_cyl);
        if fade <= 0.0 {
            return (1.0, 0.0);
        }
        let m = self.p.arms as f64;
        let phi = m * (g.theta - libm::log(g.r_cyl) / self.tan_pitch) - self.arm_phase0;
        let s = ipow(0.5 * (1.0 + libm::cos(phi)), self.p.arm_sharpness);
        (s / self.arm_mean, fade)
    }

    /// Sum of the clump profiles at `(x, y)`.
    #[inline]
    pub fn clump(&self, x: f64, y: f64) -> f64 {
        let mut c = 0.0;
        for k in &self.p.clumps {
            let (dx, dy) = (x - k[0], y - k[1]);
            c += k[3] * libm::exp(-(dx * dx + dy * dy) / (2.0 * k[2] * k[2]));
        }
        c
    }

    /// Upper bound of [`Model::clump`] over the box `[lo, hi]`.
    pub fn clump_bound(&self, lo: [f64; 3], hi: [f64; 3]) -> f64 {
        let mut c = 0.0;
        for k in &self.p.clumps {
            let dx = k[0].clamp(lo[0], hi[0]) - k[0];
            let dy = k[1].clamp(lo[1], hi[1]) - k[1];
            c += k[3] * libm::exp(-(dx * dx + dy * dy) / (2.0 * k[2] * k[2]));
        }
        c
    }

    /// Arm factor of a kind with contrast `amp`.
    #[inline]
    pub fn arm_factor(amp: f64, arm: f64, fade: f64) -> f64 {
        1.0 + amp * fade * (arm - 1.0)
    }

    /// Density of every kind (stars/pc³) at `p`.
    pub fn densities(&self, p: [f64; 3]) -> Densities {
        let g = Geo::new(p);
        let (arm, fade) = self.arm(&g);
        let az = g.z.abs();
        let edge = self.edge(g.r_cyl);
        let thin_r = libm::exp(-g.r_cyl / self.p.thin_scale_length) * edge;
        let thick = self.thick_c
            * libm::exp(-g.r_cyl / self.p.thick_scale_length)
            * edge
            * libm::exp(-az / self.p.thick_scale_height);
        let bulge = self.bulge_c * self.bulge_shape(&g);
        let halo = self.halo_c * self.halo_shape(g.r3);
        let mut d = Densities {
            kind: [0.0; 10],
            arm,
            fade,
        };
        let mut last_h = -1.0;
        let mut vert = 0.0;
        let clump = if self.p.clumps.is_empty() {
            0.0
        } else {
            self.clump(g.x, g.y)
        };
        for (i, k) in KINDS.iter().enumerate() {
            if k.scale_height != last_h {
                last_h = k.scale_height;
                vert = libm::exp(-az / (k.scale_height * self.p.height_scale));
            }
            let mut thin = self.thin_c[i] * thin_r * vert * Self::arm_factor(k.arm_amp, arm, fade);
            if k.young && clump > 0.0 {
                thin *= 1.0 + k.arm_amp * clump;
            }
            d.kind[i] = thin + (thick + halo) * self.old_mix[i] + bulge * self.bulge_mix[i];
        }
        d
    }

    /// Density of one kind (stars/pc³) at `p`.
    pub fn density(&self, kind: Kind, p: [f64; 3]) -> f64 {
        let g = Geo::new(p);
        let i = kind.idx();
        let k = kind.info();
        let az = g.z.abs();
        let edge = self.edge(g.r_cyl);
        let mut d = 0.0;
        if self.thin_c[i] > 0.0 {
            let (arm, fade) = self.arm(&g);
            let mut thin = self.thin_c[i]
                * libm::exp(-g.r_cyl / self.p.thin_scale_length)
                * edge
                * libm::exp(-az / (k.scale_height * self.p.height_scale))
                * Self::arm_factor(k.arm_amp, arm, fade);
            if k.young && !self.p.clumps.is_empty() {
                thin *= 1.0 + k.arm_amp * self.clump(g.x, g.y);
            }
            d += thin;
        }
        if self.old_mix[i] > 0.0 {
            let thick = self.thick_c
                * libm::exp(-g.r_cyl / self.p.thick_scale_length)
                * edge
                * libm::exp(-az / self.p.thick_scale_height);
            let halo = self.halo_c * self.halo_shape(g.r3);
            d += (thick + halo) * self.old_mix[i];
        }
        if self.bulge_mix[i] > 0.0 {
            d += self.bulge_c * self.bulge_shape(&g) * self.bulge_mix[i];
        }
        d
    }

    /// Total field-star density at `p`.
    pub fn total_density(&self, p: [f64; 3]) -> f64 {
        self.densities(p).kind.iter().sum()
    }

    /// Upper bound of a kind's density anywhere in the box `[lo, hi]`
    /// (every component decreases with R, |z| and r, so evaluate at the
    /// box's closest point to the axis / plane / centre).
    pub fn density_bound(&self, kind: Kind, lo: [f64; 3], hi: [f64; 3]) -> f64 {
        let i = kind.idx();
        let k = kind.info();
        let cx = 0.0f64.clamp(lo[0], hi[0]);
        let cy = 0.0f64.clamp(lo[1], hi[1]);
        let cz = 0.0f64.clamp(lo[2], hi[2]);
        let r_min = libm::sqrt(cx * cx + cy * cy);
        let z_min = cz.abs();
        let r3_min = libm::sqrt(cx * cx + cy * cy + cz * cz);
        let edge = self.edge(r_min);
        let arm_max = if self.p.arms == 0 {
            1.0
        } else {
            1.0 + k.arm_amp * (1.0 / self.arm_mean - 1.0)
        };
        let mut d = 0.0;
        if self.thin_c[i] > 0.0 {
            let mut thin = self.thin_c[i]
                * libm::exp(-r_min / self.p.thin_scale_length)
                * edge
                * libm::exp(-z_min / (k.scale_height * self.p.height_scale))
                * arm_max;
            if k.young && !self.p.clumps.is_empty() {
                thin *= 1.0 + k.arm_amp * self.clump_bound(lo, hi);
            }
            d += thin;
        }
        if self.old_mix[i] > 0.0 {
            d += (self.thick_c
                * libm::exp(-r_min / self.p.thick_scale_length)
                * edge
                * libm::exp(-z_min / self.p.thick_scale_height)
                + self.halo_c * self.halo_shape(r3_min))
                * self.old_mix[i];
        }
        if self.bulge_mix[i] > 0.0 {
            let amax = self.p.bar_axes.iter().cloned().fold(0.0, f64::max);
            d += self.bulge_c * libm::exp(-r3_min / amax) * self.bulge_mix[i];
        }
        d
    }

    /// Cluster/association centres per pc³ (young thin disk, strong arms).
    pub fn cluster_density(&self, p: [f64; 3]) -> f64 {
        let g = Geo::new(p);
        let (arm, fade) = self.arm(&g);
        self.cluster_c
            * libm::exp(-g.r_cyl / self.p.thin_scale_length)
            * self.edge(g.r_cyl)
            * libm::exp(-g.z.abs() / self.p.cluster_scale_height)
            * Self::arm_factor(0.95, arm, fade)
            * (1.0 + CLUMP_CLUSTER_AMP * self.clump(g.x, g.y))
    }

    pub fn cluster_density_bound(&self, lo: [f64; 3], hi: [f64; 3]) -> f64 {
        let cx = 0.0f64.clamp(lo[0], hi[0]);
        let cy = 0.0f64.clamp(lo[1], hi[1]);
        let cz = 0.0f64.clamp(lo[2], hi[2]);
        let r_min = libm::sqrt(cx * cx + cy * cy);
        self.cluster_c
            * libm::exp(-r_min / self.p.thin_scale_length)
            * self.edge(r_min)
            * libm::exp(-cz.abs() / self.p.cluster_scale_height)
            * if self.p.arms == 0 {
                1.0
            } else {
                1.0 + 0.95 * (1.0 / self.arm_mean - 1.0)
            }
            * (1.0 + CLUMP_CLUSTER_AMP * self.clump_bound(lo, hi))
    }

    /// V extinction per pc (magnitudes) at a point.
    #[inline]
    pub fn dust(&self, g: &Geo, arm: f64, fade: f64) -> f64 {
        self.dust_c
            * libm::exp(-g.r_cyl / self.p.dust_scale_length)
            * self.edge(g.r_cyl)
            * libm::exp(-g.z.abs() / self.p.dust_scale_height)
            * Self::arm_factor(self.p.dust_arm_amp, arm, fade)
    }

    /// V extinction (magnitudes) along the straight line `a` → `b`.
    pub fn extinction(&self, a: [f64; 3], b: [f64; 3]) -> f64 {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let len = libm::sqrt(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
        if len < 1.0 {
            return 0.0;
        }
        let n = ((len / 60.0) as usize).clamp(3, 48);
        let ds = len / n as f64;
        let mut av = 0.0;
        for i in 0..n {
            let t = (i as f64 + 0.5) / n as f64;
            let p = [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t];
            let g = Geo::new(p);
            let (arm, fade) = self.arm(&g);
            av += self.dust(&g, arm, fade) * ds;
        }
        av
    }
}
