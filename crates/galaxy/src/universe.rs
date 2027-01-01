//! The universe layer (TAKOAI-155): 20 galaxies (TAKOAI-196; 100 before) in a small cosmic web.
//!
//! Large-scale structure, built from one seed:
//! * **Nodes** (groups and one or two rich clusters) are spread through a cube
//!   with a minimum spacing; each has a lognormal richness.
//! * **Filaments** join every node to its nearest neighbours.
//! * **Major galaxies** sit in nodes (Gaussian around the node, wider for rich
//!   nodes), along filaments (transverse Gaussian) or, rarely, in the field.
//!   Their type follows the morphology–density relation: ellipticals and
//!   lenticulars in rich node cores, spirals and irregulars along filaments
//!   and in the field.
//! * **Dwarfs** are satellites of the major galaxies (picked ∝ host mass),
//!   30–300 kpc out, so groups look like the Local Group.
//! * **Every type at least once** (TAKOAI-196): a universe this small can
//!   miss a type by chance, so a missing type replaces the best-placed
//!   galaxy of a type that occurs more than once (early types in the richest
//!   nodes, the others on filaments; dE near old hosts, dIrr far out).
//!
//! Units: parsecs, universe frame. Each galaxy has its own orientation: its
//! galactic frame (x, y, z = spin axis) in universe coordinates.
//! Galaxy 0 is the home galaxy: the TAKOAI-150 Milky-Way preset with the
//! universe seed as its galaxy seed (so universe seed 1 → the TAKOAI-150 sky).

use crate::model::GalaxyParams;
use crate::mood::{MoodId, MOODS};
use crate::presets::{params_for, GalaxyType};
use crate::rng::{hash, Rng};
use crate::Galaxy;
use std::sync::OnceLock;

/// Stable galaxy id (index into `Universe::galaxies`).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct GalaxyId(pub u16);

impl GalaxyId {
    pub const HOME: GalaxyId = GalaxyId(0);
}

/// Open slots for later designs. Generation never fills them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GalaxyLore {
    pub name: Option<String>,
    pub faction: Option<u32>,
    pub threat: Option<u8>,
}

/// Where a galaxy sits in the web.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Environment {
    /// In node `n`; `core` = inside the node radius of a rich node.
    Node {
        node: u16,
        core: bool,
    },
    Filament {
        from: u16,
        to: u16,
    },
    Field,
    /// Satellite of a major galaxy.
    Satellite {
        host: GalaxyId,
    },
}

#[derive(Clone, Debug)]
pub struct GalaxyRecord {
    pub id: GalaxyId,
    pub kind: GalaxyType,
    /// Centre, universe frame, pc.
    pub pos: [f64; 3],
    /// Galactic x, y and z (spin axis) in the universe frame (orthonormal).
    pub axes: [[f64; 3]; 3],
    /// Size scale relative to the Milky Way preset.
    pub scale: f64,
    /// Visible radius, pc (disk edge, or 4 bulge scale lengths for spheroids).
    pub radius: f64,
    /// Field stars.
    pub stars: f64,
    pub seed: u64,
    pub mood: MoodId,
    pub env: Environment,
    pub params: GalaxyParams,
    pub lore: GalaxyLore,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub pos: [f64; 3],
    pub richness: f64,
    /// Gaussian radius of the node's members, pc.
    pub radius: f64,
}

/// Tuning constants of the universe layer.
#[derive(Clone, Debug)]
pub struct UniverseParams {
    pub galaxies: usize,
    /// Side of the cube holding the nodes, pc.
    pub box_pc: f64,
    pub nodes: usize,
    /// Minimum distance between node centres, pc.
    pub node_spacing: f64,
    /// Lognormal sigma of node richness.
    pub richness_sigma: f64,
    /// Node member radius at richness 1, pc (∝ richness^(1/3)).
    pub node_radius: f64,
    /// Each node links to this many nearest neighbours.
    pub filament_links: usize,
    /// Transverse Gaussian width of a filament, pc.
    pub filament_width: f64,
    /// Share of major galaxies in nodes and on filaments (rest: field).
    pub node_share: f64,
    pub filament_share: f64,
    /// Share of all galaxies that are dwarf satellites.
    pub dwarf_share: f64,
    /// Satellite distance range (log-uniform), pc, × host size scale.
    pub satellite_range: [f64; 2],
}

impl Default for UniverseParams {
    fn default() -> Self {
        UniverseParams {
            galaxies: 20,
            box_pc: 8.0e6,
            nodes: 4,
            node_spacing: 2.5e6,
            richness_sigma: 0.6,
            node_radius: 0.35e6,
            filament_links: 2,
            filament_width: 0.2e6,
            node_share: 0.55,
            filament_share: 0.37,
            dwarf_share: 0.45,
            satellite_range: [30.0e3, 300.0e3],
        }
    }
}

/// A galaxy's face-on look: radiance per steradian (flux units) on a grid
/// over its own galactic x, y (row 0 at +y), and its total light.
#[derive(Clone, Debug)]
pub struct FaceOn {
    pub half: f64,
    pub n: usize,
    pub rad: Vec<[f32; 3]>,
    /// Total V light in flux units at 10 pc (absolute magnitude = -2.5 log10).
    pub light: f64,
}

impl FaceOn {
    pub const RES: usize = 96;
    pub fn abs_mag(&self) -> f64 {
        -2.5 * libm::log10(self.light.max(1e-30))
    }
    /// Bilinear radiance at galactic (x, y) pc; zero outside.
    #[inline]
    pub fn at(&self, x: f64, y: f64) -> [f64; 3] {
        let px = 2.0 * self.half / self.n as f64;
        let gx = (x + self.half) / px - 0.5;
        let gy = (self.half - y) / px - 0.5;
        if gx < -0.5 || gy < -0.5 || gx > self.n as f64 - 0.5 || gy > self.n as f64 - 0.5 {
            return [0.0; 3];
        }
        let x0 = (libm::floor(gx) as i64).clamp(0, self.n as i64 - 2) as usize;
        let y0 = (libm::floor(gy) as i64).clamp(0, self.n as i64 - 2) as usize;
        let fx = (gx - x0 as f64).clamp(0.0, 1.0);
        let fy = (gy - y0 as f64).clamp(0.0, 1.0);
        let g = |x: usize, y: usize| self.rad[y * self.n + x];
        let (a, b, c, d) = (g(x0, y0), g(x0 + 1, y0), g(x0, y0 + 1), g(x0 + 1, y0 + 1));
        [0, 1, 2].map(|i| {
            let top = a[i] as f64 + (b[i] as f64 - a[i] as f64) * fx;
            let bot = c[i] as f64 + (d[i] as f64 - c[i] as f64) * fx;
            top + (bot - top) * fy
        })
    }
}

pub struct Universe {
    pub seed: u64,
    pub params: UniverseParams,
    pub nodes: Vec<Node>,
    pub filaments: Vec<(u16, u16)>,
    pub galaxies: Vec<GalaxyRecord>,
    face_on: OnceLock<Vec<FaceOn>>,
}

/// Another galaxy as seen from an observer inside the host galaxy. Vectors
/// are in the host's galactic frame.
#[derive(Clone, Debug)]
pub struct Distant {
    pub id: GalaxyId,
    pub kind: GalaxyType,
    pub dir: [f64; 3],
    pub dist: f64,
    /// Sky-plane unit vectors along the apparent major and minor axes.
    pub e_maj: [f64; 3],
    pub e_min: [f64; 3],
    /// Apparent axis ratio.
    pub q: f64,
    /// (major, minor) sky offset in pc at the galaxy → its galactic (x, y), pc.
    pub to_local: [[f64; 2]; 2],
    /// Angular radius of the visible disk, radians.
    pub ang_radius: f64,
    /// Total apparent V magnitude (no extinction).
    pub app_mag: f64,
    /// The galaxy's seed (stylised far-galaxy points, `sky::GalaxyLod`).
    pub seed: u64,
}

#[inline]
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
#[inline]
fn norm(v: [f64; 3]) -> [f64; 3] {
    let l = libm::sqrt(dot(v, v)).max(1e-300);
    v.map(|c| c / l)
}
#[inline]
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
pub fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = sub(a, b);
    libm::sqrt(dot(d, d))
}

fn random_unit(r: &mut Rng) -> [f64; 3] {
    let z = r.range(-1.0, 1.0);
    let phi = r.range(0.0, core::f64::consts::TAU);
    let s = libm::sqrt((1.0 - z * z).max(0.0));
    [s * libm::cos(phi), s * libm::sin(phi), z]
}

fn random_axes(r: &mut Rng) -> [[f64; 3]; 3] {
    let n = random_unit(r);
    let a = if n[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let e1 = norm(cross(a, n));
    let e1b = cross(n, e1);
    let psi = r.range(0.0, core::f64::consts::TAU);
    let (c, s) = (libm::cos(psi), libm::sin(psi));
    let x = [0, 1, 2].map(|i| e1[i] * c + e1b[i] * s);
    let y = cross(n, x);
    [x, y, n]
}

/// Pick an index with probability ∝ `w`.
fn pick_weighted(r: &mut Rng, w: &[f64]) -> usize {
    let total: f64 = w.iter().sum();
    let mut u = r.f64() * total;
    for (i, wi) in w.iter().enumerate() {
        if u < *wi {
            return i;
        }
        u -= wi;
    }
    w.len() - 1
}

fn pick_type(r: &mut Rng, table: &[(GalaxyType, f64)]) -> GalaxyType {
    let w: Vec<f64> = table.iter().map(|t| t.1).collect();
    table[pick_weighted(r, &w)].0
}

use GalaxyType as T;
/// Major-galaxy type mix by environment (morphology–density relation).
const RICH_CORE: [(T, f64); 5] = [
    (T::Elliptical, 0.45),
    (T::Lenticular, 0.3),
    (T::BarredSpiral, 0.1),
    (T::Spiral, 0.1),
    (T::Irregular, 0.05),
];
const GROUP: [(T, f64); 5] = [
    (T::Elliptical, 0.15),
    (T::Lenticular, 0.2),
    (T::BarredSpiral, 0.3),
    (T::Spiral, 0.25),
    (T::Irregular, 0.1),
];
const FILAMENT: [(T, f64); 5] = [
    (T::Elliptical, 0.05),
    (T::Lenticular, 0.1),
    (T::BarredSpiral, 0.4),
    (T::Spiral, 0.3),
    (T::Irregular, 0.15),
];

/// The major and dwarf types every universe holds at least once (when it has
/// enough galaxies), in the order they are filled in.
const MAJOR_TYPES: [T; 5] = [
    T::Elliptical,
    T::Lenticular,
    T::Spiral,
    T::BarredSpiral,
    T::Irregular,
];
const DWARF_TYPES: [T; 2] = [T::DwarfElliptical, T::DwarfIrregular];

/// How well a major galaxy's place suits each type (index by
/// `GalaxyType::ALL`): early types want rich node cores, the others the
/// filaments and the field.
fn major_fit(g: &GalaxyRecord, nodes: &[Node]) -> [f64; 7] {
    let dense = match g.env {
        Environment::Node { node, core } => {
            nodes[node as usize].richness + if core { 10.0 } else { 0.0 }
        }
        Environment::Filament { .. } => 0.5,
        _ => 0.0,
    };
    let mut f = [0.0; 7];
    for (i, t) in GalaxyType::ALL.iter().enumerate() {
        f[i] = match t {
            T::Elliptical | T::Lenticular => dense,
            _ => -dense,
        };
    }
    f
}

/// Dwarf ellipticals suit old and close hosts, dwarf irregulars far ones.
fn dwarf_fit(g: &GalaxyRecord, majors: &[GalaxyRecord]) -> [f64; 7] {
    let Environment::Satellite { host } = g.env else {
        return [0.0; 7];
    };
    let h = &majors[host.0 as usize];
    let near = -dist(g.pos, h.pos) / 1.0e5
        + if matches!(h.kind, T::Elliptical | T::Lenticular) {
            10.0
        } else {
            0.0
        };
    let mut f = [0.0; 7];
    f[5] = near;
    f[6] = -near;
    f
}

impl Universe {
    pub fn new(seed: u64, params: UniverseParams) -> Universe {
        let mut r = Rng::new(hash(&[seed, 0x0C05_A1C0]));
        let l = params.box_pc;

        // nodes: uniform with a minimum spacing (relaxed if the box is full)
        let mut nodes: Vec<Node> = Vec::new();
        let mut spacing = params.node_spacing;
        let mut tries = 0;
        while nodes.len() < params.nodes {
            let p = [r.f64() * l, r.f64() * l, r.f64() * l];
            tries += 1;
            if tries % 2000 == 0 {
                spacing *= 0.9;
            }
            if nodes.iter().any(|n| dist(n.pos, p) < spacing) {
                continue;
            }
            // node 0 is the home group: richness 1
            let richness = if nodes.is_empty() {
                1.0
            } else {
                libm::exp(r.normal() * params.richness_sigma)
            };
            nodes.push(Node {
                pos: p,
                richness,
                radius: params.node_radius * libm::cbrt(richness),
            });
        }
        let mut rich: Vec<f64> = nodes.iter().map(|n| n.richness).collect();
        rich.sort_by(|a, b| a.total_cmp(b));
        let rich_cut = rich[rich.len() * 2 / 3];

        // filaments: each node to its nearest neighbours
        let mut filaments: Vec<(u16, u16)> = Vec::new();
        for i in 0..nodes.len() {
            let mut d: Vec<(f64, usize)> = (0..nodes.len())
                .filter(|&j| j != i)
                .map(|j| (dist(nodes[i].pos, nodes[j].pos), j))
                .collect();
            d.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for &(_, j) in d.iter().take(params.filament_links) {
                let e = (i.min(j) as u16, i.max(j) as u16);
                if !filaments.contains(&e) {
                    filaments.push(e);
                }
            }
        }
        filaments.sort();

        let n_total = params.galaxies.max(1);
        let n_dwarf = ((n_total as f64 * params.dwarf_share).round() as usize).min(n_total - 1);
        let n_major = n_total - n_dwarf;
        let mut galaxies: Vec<GalaxyRecord> = Vec::with_capacity(n_total);

        let node_w: Vec<f64> = nodes.iter().map(|n| n.richness).collect();
        let fil_w: Vec<f64> = filaments
            .iter()
            .map(|&(a, b)| dist(nodes[a as usize].pos, nodes[b as usize].pos))
            .collect();
        for i in 0..n_major {
            let id = GalaxyId(i as u16);
            let mut g = Rng::new(hash(&[seed, 0x6A1A, i as u64]));
            let (pos, env) = if i == 0 {
                (
                    nodes[0].pos,
                    Environment::Node {
                        node: 0,
                        core: false,
                    },
                )
            } else {
                let u = g.f64();
                if u < params.node_share {
                    let k = pick_weighted(&mut g, &node_w);
                    let n = &nodes[k];
                    let off = [g.normal(), g.normal(), g.normal()].map(|v| v * n.radius);
                    let core = n.richness >= rich_cut && libm::sqrt(dot(off, off)) < n.radius;
                    (
                        [0, 1, 2].map(|c| n.pos[c] + off[c]),
                        Environment::Node {
                            node: k as u16,
                            core,
                        },
                    )
                } else if u < params.node_share + params.filament_share && !filaments.is_empty() {
                    let k = pick_weighted(&mut g, &fil_w);
                    let (a, b) = filaments[k];
                    let (pa, pb) = (nodes[a as usize].pos, nodes[b as usize].pos);
                    let t = g.range(0.12, 0.88);
                    let off =
                        [g.normal(), g.normal(), g.normal()].map(|v| v * params.filament_width);
                    (
                        [0, 1, 2].map(|c| pa[c] + (pb[c] - pa[c]) * t + off[c]),
                        Environment::Filament { from: a, to: b },
                    )
                } else {
                    ([g.f64() * l, g.f64() * l, g.f64() * l], Environment::Field)
                }
            };
            let kind = match env {
                _ if i == 0 => T::BarredSpiral,
                Environment::Node { core: true, .. } => pick_type(&mut g, &RICH_CORE),
                Environment::Node { .. } => pick_type(&mut g, &GROUP),
                _ => pick_type(&mut g, &FILAMENT),
            };
            galaxies.push(Self::record(seed, id, kind, pos, env, &mut g));
        }
        Self::cover_types(seed, &mut galaxies, &MAJOR_TYPES, |g| major_fit(g, &nodes));
        // dwarf satellites of the majors, hosts ∝ mass
        let host_w: Vec<f64> = galaxies.iter().map(|g| g.stars).collect();
        for i in n_major..n_total {
            let id = GalaxyId(i as u16);
            let mut g = Rng::new(hash(&[seed, 0x6A1A, i as u64]));
            let h = pick_weighted(&mut g, &host_w);
            let host = &galaxies[h];
            let [a, b] = params.satellite_range;
            let d = a * libm::pow(b / a, g.f64()) * libm::sqrt(host.scale);
            let dir = random_unit(&mut g);
            let pos = [0, 1, 2].map(|c| host.pos[c] + dir[c] * d);
            // dE near big and old hosts, dIrr further out
            let p_de = if matches!(host.kind, T::Elliptical | T::Lenticular) {
                0.8
            } else if d < 120.0e3 {
                0.6
            } else {
                0.3
            };
            let kind = if g.f64() < p_de {
                T::DwarfElliptical
            } else {
                T::DwarfIrregular
            };
            let env = Environment::Satellite { host: host.id };
            galaxies.push(Self::record(seed, id, kind, pos, env, &mut g));
        }
        if n_dwarf >= DWARF_TYPES.len() {
            let (majors, dwarfs) = galaxies.split_at_mut(n_major);
            Self::cover_types(seed, dwarfs, &DWARF_TYPES, |g| dwarf_fit(g, majors));
        }
        Universe {
            seed,
            params,
            nodes,
            filaments,
            galaxies,
            face_on: OnceLock::new(),
        }
    }

    /// A small universe can miss a type by chance. For each type of `types`
    /// that is missing, the galaxy that suits it best (`fit(galaxy)[type]`,
    /// higher is better; ties to the lowest id) among the galaxies whose type
    /// occurs more than once becomes that type, with its record redrawn from
    /// its own RNG stream. The home galaxy never changes. Deterministic.
    fn cover_types(
        seed: u64,
        galaxies: &mut [GalaxyRecord],
        types: &[GalaxyType],
        fit: impl Fn(&GalaxyRecord) -> [f64; 7],
    ) {
        for &t in types {
            if galaxies.iter().any(|g| g.kind == t) {
                continue;
            }
            let ti = GalaxyType::ALL.iter().position(|x| *x == t).expect("type");
            let count =
                |k: GalaxyType, gs: &[GalaxyRecord]| gs.iter().filter(|g| g.kind == k).count();
            let best = galaxies
                .iter()
                .enumerate()
                .filter(|(_, g)| g.id != GalaxyId::HOME && count(g.kind, galaxies) > 1)
                .max_by(|(_, a), (_, b)| fit(a)[ti].total_cmp(&fit(b)[ti]).then(b.id.cmp(&a.id)))
                .map(|(i, _)| i);
            let Some(i) = best else { continue };
            let g = &galaxies[i];
            let mut r = Rng::new(hash(&[seed, 0x6A1A, g.id.0 as u64, 0xC0DE]));
            galaxies[i] = Self::record(seed, g.id, t, g.pos, g.env, &mut r);
        }
    }

    fn record(
        seed: u64,
        id: GalaxyId,
        kind: GalaxyType,
        pos: [f64; 3],
        env: Environment,
        g: &mut Rng,
    ) -> GalaxyRecord {
        let (params, scale) = if id == GalaxyId::HOME {
            (GalaxyParams::default(), 1.0)
        } else {
            params_for(kind, g)
        };
        let axes = random_axes(g);
        let mood = if id == GalaxyId::HOME {
            MoodId::NATURAL
        } else {
            MoodId((g.next_u64() % MOODS.len() as u64) as u8)
        };
        let gseed = if id == GalaxyId::HOME {
            seed
        } else {
            hash(&[seed, 0x5EED, id.0 as u64])
        };
        let radius = match kind {
            T::Elliptical | T::DwarfElliptical => 4.0 * params.bar_axes[0],
            _ => params.disk_edge,
        };
        let stars = params
            .total_stars
            .unwrap_or_else(crate::presets::milky_way_stars);
        GalaxyRecord {
            id,
            kind,
            pos,
            axes,
            scale,
            radius,
            stars,
            seed: gseed,
            mood,
            env,
            params,
            lore: GalaxyLore::default(),
        }
    }

    pub fn record_of(&self, id: GalaxyId) -> &GalaxyRecord {
        &self.galaxies[id.0 as usize]
    }

    /// The galaxy instance (seed + model) of a record.
    pub fn galaxy(&self, id: GalaxyId) -> Galaxy {
        let r = self.record_of(id);
        Galaxy::new(r.seed, r.params.clone())
    }

    /// Face-on looks of every galaxy, computed once (threaded) on first use.
    pub fn face_on(&self) -> &[FaceOn] {
        self.face_on.get_or_init(|| {
            let n = self.galaxies.len();
            let mut out: Vec<Option<FaceOn>> = (0..n).map(|_| None).collect();
            let threads = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4);
            let chunk = n.div_ceil(threads).max(1);
            std::thread::scope(|sc| {
                for (ci, part) in out.chunks_mut(chunk).enumerate() {
                    sc.spawn(move || {
                        for (k, o) in part.iter_mut().enumerate() {
                            *o = Some(self.compute_face_on(GalaxyId((ci * chunk + k) as u16)));
                        }
                    });
                }
            });
            out.into_iter().map(|f| f.expect("face-on")).collect()
        })
    }

    fn compute_face_on(&self, id: GalaxyId) -> FaceOn {
        let g = self.galaxy(id);
        let rgb = crate::sky::kind_colors();
        let n = FaceOn::RES;
        let half = 0.8 * g.model.p.extent[0];
        let px = 2.0 * half / n as f64;
        let mut rad = Vec::with_capacity(n * n);
        let mut light = 0.0;
        for iy in 0..n {
            for ix in 0..n {
                let x = -half + (ix as f64 + 0.5) * px;
                let y = half - (iy as f64 + 0.5) * px;
                let c = g.face_on(x, y, &rgb, 0.6);
                light += (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) * px * px;
                rad.push(c.map(|v| (v * 100.0) as f32));
            }
        }
        FaceOn {
            half,
            n,
            rad,
            light,
        }
    }

    /// Universe-frame position of a point given in a galaxy's own frame (pc).
    pub fn to_universe(&self, id: GalaxyId, local: [f64; 3]) -> [f64; 3] {
        let r = self.record_of(id);
        let a = &r.axes;
        [0, 1, 2].map(|c| r.pos[c] + local[0] * a[0][c] + local[1] * a[1][c] + local[2] * a[2][c])
    }

    /// A universe-frame vector in a galaxy's frame.
    pub fn vec_to_local(&self, id: GalaxyId, v: [f64; 3]) -> [f64; 3] {
        let a = &self.record_of(id).axes;
        [dot(v, a[0]), dot(v, a[1]), dot(v, a[2])]
    }

    /// Every other galaxy as seen from `obs` (pc, host galactic frame), sorted by id.
    pub fn distant_from(&self, host: GalaxyId, obs: [f64; 3]) -> Vec<Distant> {
        let o = self.to_universe(host, obs);
        let face = self.face_on();
        let mut out = Vec::new();
        for b in &self.galaxies {
            if b.id == host {
                continue;
            }
            let d = dist(b.pos, o);
            let w = norm(sub(b.pos, o));
            let n = b.axes[2];
            let cos_i = dot(n, w).abs().min(1.0);
            let mut e_maj = cross(w, n);
            if dot(e_maj, e_maj) < 1e-12 {
                e_maj = b.axes[0];
                let k = dot(e_maj, w);
                e_maj = [0, 1, 2].map(|c| e_maj[c] - k * w[c]);
            }
            let e_maj = norm(e_maj);
            let e_perp = cross(n, e_maj);
            let k = dot(e_perp, w);
            let mut e_min = [0, 1, 2].map(|c| e_perp[c] - k * w[c]);
            if dot(e_min, e_min) < 1e-12 {
                e_min = cross(w, e_maj);
            }
            let e_min = norm(e_min);
            let q0 = b.kind.thickness(&b.params);
            let q = libm::sqrt(cos_i * cos_i + q0 * q0 * (1.0 - cos_i * cos_i));
            let to_local = [
                [dot(e_maj, b.axes[0]), dot(e_perp, b.axes[0]) / q],
                [dot(e_maj, b.axes[1]), dot(e_perp, b.axes[1]) / q],
            ];
            let light = face[b.id.0 as usize].light;
            out.push(Distant {
                id: b.id,
                kind: b.kind,
                dir: self.vec_to_local(host, w),
                dist: d,
                e_maj: self.vec_to_local(host, e_maj),
                e_min: self.vec_to_local(host, e_min),
                q,
                to_local,
                ang_radius: b.radius / d,
                app_mag: -2.5 * libm::log10((light * 100.0 / (d * d)).max(1e-30)),
                seed: b.seed,
            });
        }
        out
    }

    /// Count of each type, in `GalaxyType::ALL` order.
    pub fn type_counts(&self) -> [usize; 7] {
        let mut n = [0; 7];
        for g in &self.galaxies {
            n[GalaxyType::ALL.iter().position(|t| *t == g.kind).unwrap()] += 1;
        }
        n
    }

    /// Mean nearest-neighbour distance of the galaxy centres, pc.
    pub fn mean_nn_distance(&self) -> f64 {
        let p: Vec<[f64; 3]> = self.galaxies.iter().map(|g| g.pos).collect();
        mean_nn(&p)
    }
}

/// Mean nearest-neighbour distance of a point set.
pub fn mean_nn(p: &[[f64; 3]]) -> f64 {
    let mut s = 0.0;
    for (i, a) in p.iter().enumerate() {
        let mut best = f64::INFINITY;
        for (j, b) in p.iter().enumerate() {
            if i != j {
                best = best.min(dist(*a, *b));
            }
        }
        s += best;
    }
    s / p.len() as f64
}
