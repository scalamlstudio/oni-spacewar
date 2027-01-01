//! System records (TAKOAI-197, `design/STAR_SYSTEM_PLAN.md` § 2, milestone
//! G2): the generated physics, bodies, traits and name of every notable
//! system. A [`System`] is a pure function of the universe seed and its
//! [`SystemId`] (through [`Atlas::system`](crate::Atlas::system)); nothing
//! here is ever stored, the save keeps only the id.
//!
//! * **Placeholder rules.** Every rule below is a stand-in until design sets
//!   it (factions wait for TAKOAI-6, missions per system for G9). The tuning
//!   constants are at the top of this file and in ARCHITECTURE.md
//!   § Procedural galaxy.
//! * **One RNG stream per value group** ([`stream`]): physics, companion,
//!   planets, belts, fissures, threat, faction, stations, resources and names
//!   each draw from `hash(universe seed, galaxy seed, star id, stream)`, so a
//!   change to one group's rule never reshuffles another group.
//! * **Deterministic maths.** `f64` with `libm` only (no platform `sqrt`,
//!   `pow`, `log`), no clock, no unseeded randomness.
//! * [`SYSTEM_RULES_VERSION`] pins the records (a golden hash in the tests).
//!   Changing a rule on purpose bumps it; saves are unaffected because they
//!   only store `SystemId`s ([`GENERATOR_VERSION`](crate::GENERATOR_VERSION)
//!   covers those).

use crate::catalog::Star;
use crate::model::{Kind, Spectral};
use crate::presets::GalaxyType;
use crate::rng::{hash, Rng};
use crate::universe::GalaxyRecord;
use crate::SystemId;

/// Version of the record rules in this file. Bump it (and the golden record
/// hash in `tests/galaxy_tests/system.rs`) when a rule changes on purpose.
/// Saves never need a migration for it: they store ids, not records.
pub const SYSTEM_RULES_VERSION: u32 = 1;

// ---- tuning (placeholders; ARCHITECTURE.md § Procedural galaxy) ----

/// Age of every galaxy's oldest stars, Myr.
pub const GALAXY_AGE_MYR: f64 = 12_000.0;
/// Main-sequence lifetime at one solar mass, Myr (`life = 10 Gyr × M^-2.5`).
pub const SUN_LIFETIME_MYR: f64 = 10_000.0;
/// Radial [Fe/H] gradient, dex per galaxy radius.
pub const METALLICITY_GRADIENT: f64 = 0.3;
/// [Fe/H] scatter (1 sigma), dex.
pub const METALLICITY_SCATTER: f64 = 0.15;
/// Companion mass ratio range and log-uniform separation range, AU.
pub const COMPANION_Q: [f64; 2] = [0.1, 1.0];
pub const COMPANION_SEP_AU: [f64; 2] = [0.1, 1000.0];
/// Planets are stable around the primary inside `sep × STABLE_INSIDE` and
/// around both stars outside `sep × STABLE_OUTSIDE` (circumbinary).
pub const STABLE_INSIDE: f64 = 0.3;
pub const STABLE_OUTSIDE: f64 = 3.5;
/// Mean planet count by star kind (`Kind::ALL` order: O B A F G K M giant supergiant WD).
pub const PLANET_LAMBDA: [f64; 10] = [0.5, 0.5, 2.0, 4.5, 5.0, 5.0, 3.0, 1.5, 0.5, 0.5];
pub const MAX_PLANETS: usize = 10;
/// Innermost orbit: `INNER_EDGE_AU × sqrt(L) × 1–3` (dust sublimation
/// scales with luminosity), at least `INNER_EDGE_MIN_AU` and this many star radii out.
pub const INNER_EDGE_AU: f64 = 0.1;
pub const INNER_EDGE_MIN_AU: f64 = 0.02;
pub const INNER_EDGE_STAR_RADII: f64 = 3.0;
pub const AU_PER_SUN_RADIUS: f64 = 0.004_65;
/// Period-ratio-like spacing between neighbouring orbits.
pub const ORBIT_SPACING: [f64; 2] = [1.5, 2.4];
pub const MAX_ORBIT_AU: f64 = 5_000.0;
/// Habitable zone: flux limits in Earth units (`a = sqrt(L / S)`).
pub const HZ_FLUX: [f64; 2] = [1.1, 0.53];
/// Snow line, AU at one solar luminosity (`a = 2.7 sqrt(L)`).
pub const SNOW_LINE_AU: f64 = 2.7;
/// Inside `LAVA_HZ × hz_inner` rocky planets are lava worlds.
pub const LAVA_HZ: f64 = 0.4;
/// Temperate planets need a star cooler than this and older than this.
pub const TEMPERATE_MAX_TEMP_K: f64 = 10_000.0;
pub const TEMPERATE_MIN_AGE_MYR: f64 = 1_000.0;
/// Chance of a giant planet inside / outside the snow line.
pub const GIANT_INNER_P: f64 = 0.08;
pub const GIANT_OUTER_P: f64 = 0.55;
/// Beyond `ICE_GIANT_SNOW × snow line`, giants are ice giants.
pub const ICE_GIANT_SNOW: f64 = 4.0;
/// Belt chances: past the last rocky planet, past the outermost planet.
pub const INNER_BELT_P: f64 = 0.45;
pub const OUTER_BELT_P: f64 = 0.55;
/// Systems younger than this get debris belts more often.
pub const DEBRIS_AGE_MYR: f64 = 500.0;
pub const DEBRIS_P: f64 = 0.6;
/// Placeholder factions (ids `0..PLACEHOLDER_FACTIONS`), regions per galaxy,
/// and the threat at which space has no faction.
pub const PLACEHOLDER_FACTIONS: u8 = 6;
pub const FACTION_REGIONS: usize = 3;
pub const FACTION_MAX_THREAT: u8 = 4;
/// Mean station count at threat 0 (falls linearly to 0 at `FACTION_MAX_THREAT`).
pub const STATION_LAMBDA: f64 = 1.8;
pub const MAX_STATIONS: usize = 3;
/// Threat in the home galaxy: `log2(1 + d / THREAT_SCALE_PC)` from home, at most 3.
pub const THREAT_SCALE_PC: f64 = 2_000.0;
pub const HOME_GALAXY_MAX_BASE_THREAT: u8 = 3;
/// Other galaxies: base threat `1 + min(2, floor(3 × hazard))`, hazard 0–1.
pub const FOREIGN_BASE_THREAT: u8 = 1;
/// Fissure activity: chance per level step = base + bulge + galaxy hazard terms.
pub const FISSURE_BASE_P: f64 = 0.2;
pub const FISSURE_BULGE_P: f64 = 0.35;
pub const FISSURE_HAZARD_P: f64 = 0.3;
/// Share of systems with a generated name.
pub const NAME_SHARE: f64 = 0.25;

/// RNG stream per value group (see the module docs). Never renumber.
pub mod stream {
    pub const PHYSICS: u64 = 0x5959_0001;
    pub const COMPANION: u64 = 0x5959_0002;
    pub const PLANETS: u64 = 0x5959_0003;
    pub const BELTS: u64 = 0x5959_0004;
    pub const FISSURE: u64 = 0x5959_0005;
    pub const THREAT: u64 = 0x5959_0006;
    pub const FACTION: u64 = 0x5959_0007;
    pub const STATIONS: u64 = 0x5959_0008;
    pub const RESOURCES: u64 = 0x5959_0009;
    pub const NAME: u64 = 0x5959_000A;
    /// Galaxy-level draws (hazard, faction regions).
    pub const GALAXY_HAZARD: u64 = 0x5959_0101;
    pub const GALAXY_FACTIONS: u64 = 0x5959_0102;
}

/// Placeholder faction id until factions are designed (TAKOAI-6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FactionId(pub u8);

/// Content id of a resource (`core.resource.*`), lined up with the economy
/// when it lands. Placeholders today.
pub type ResourceId = &'static str;

pub mod resource {
    use super::ResourceId;
    pub const ORE: ResourceId = "core.resource.ore";
    pub const GAS: ResourceId = "core.resource.gas";
    pub const ICE: ResourceId = "core.resource.ice";
    pub const STELLAR_PLASMA: ResourceId = "core.resource.stellar_plasma";
    pub const DEGENERATE_MATTER: ResourceId = "core.resource.degenerate_matter";
    pub const VOID_CRYSTAL: ResourceId = "core.resource.void_crystal";
}

#[derive(Clone, Debug, PartialEq)]
pub struct System {
    pub id: SystemId,
    /// Catalogue label `G00-017` (always known).
    pub designation: String,
    /// Generated name for about one system in four (revealed at level 3).
    /// Authored names (by designation) arrive with content later.
    pub name: Option<String>,
    pub star: Star,
    pub physics: Physics,
    pub bodies: Bodies,
    pub traits: Traits,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Physics {
    pub mass_sun: f64,
    pub radius_sun: f64,
    /// Bolometric luminosity from radius and temperature, L☉.
    pub luminosity_bol: f64,
    pub age_myr: f64,
    /// [Fe/H], dex.
    pub metallicity: f64,
    pub companion: Option<Companion>,
    /// Inner and outer edge, AU.
    pub habitable_au: [f64; 2],
    pub snow_line_au: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Companion {
    pub spectral: Spectral,
    pub mass_sun: f64,
    pub separation_au: f64,
}

impl Companion {
    /// Orbits between these radii (AU) are unstable.
    pub fn unstable_au(&self) -> [f64; 2] {
        [
            self.separation_au * STABLE_INSIDE,
            self.separation_au * STABLE_OUTSIDE,
        ]
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bodies {
    /// Innermost first.
    pub planets: Vec<Planet>,
    /// Innermost first.
    pub belts: Vec<Belt>,
    /// Innermost first.
    pub stations: Vec<Station>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlanetClass {
    Lava,
    Rocky,
    Temperate,
    Ice,
    GasGiant,
    IceGiant,
}

impl PlanetClass {
    pub const ALL: [PlanetClass; 6] = [
        PlanetClass::Lava,
        PlanetClass::Rocky,
        PlanetClass::Temperate,
        PlanetClass::Ice,
        PlanetClass::GasGiant,
        PlanetClass::IceGiant,
    ];
    pub fn name(self) -> &'static str {
        match self {
            PlanetClass::Lava => "lava",
            PlanetClass::Rocky => "rocky",
            PlanetClass::Temperate => "temperate",
            PlanetClass::Ice => "ice",
            PlanetClass::GasGiant => "gas giant",
            PlanetClass::IceGiant => "ice giant",
        }
    }
    /// One-letter code for tables.
    pub fn code(self) -> char {
        match self {
            PlanetClass::Lava => 'L',
            PlanetClass::Rocky => 'R',
            PlanetClass::Temperate => 'T',
            PlanetClass::Ice => 'I',
            PlanetClass::GasGiant => 'G',
            PlanetClass::IceGiant => 'N',
        }
    }
    pub fn is_giant(self) -> bool {
        matches!(self, PlanetClass::GasGiant | PlanetClass::IceGiant)
    }
    pub fn is_rocky(self) -> bool {
        matches!(
            self,
            PlanetClass::Lava | PlanetClass::Rocky | PlanetClass::Temperate
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Planet {
    pub orbit_au: f64,
    pub class: PlanetClass,
    pub radius_earth: f64,
    pub rings: bool,
    pub moons: u8,
    /// Orbital phase, radians (presentation).
    pub phase: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BeltKind {
    Rocky,
    Icy,
    Debris,
}

impl BeltKind {
    pub fn name(self) -> &'static str {
        match self {
            BeltKind::Rocky => "rocky",
            BeltKind::Icy => "icy",
            BeltKind::Debris => "debris",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Belt {
    pub inner_au: f64,
    pub outer_au: f64,
    pub kind: BeltKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StationRole {
    Trade,
    Military,
    Research,
    Mining,
}

impl StationRole {
    pub fn name(self) -> &'static str {
        match self {
            StationRole::Trade => "trade",
            StationRole::Military => "military",
            StationRole::Research => "research",
            StationRole::Mining => "mining",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Station {
    pub orbit_au: f64,
    pub role: StationRole,
    pub faction: FactionId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Traits {
    /// Placeholder region owner; `None` in high-threat space.
    pub faction: Option<FactionId>,
    /// 0–5.
    pub threat: u8,
    /// 0 none … 3 heavy.
    pub fissure_activity: u8,
    /// Resource content ids with richness 1–3, sorted by id.
    pub resources: Vec<(ResourceId, u8)>,
}

/// Everything about a system's surroundings the rules read (the atlas fills it).
pub struct Context<'a> {
    pub universe_seed: u64,
    pub galaxy: &'a GalaxyRecord,
    pub id: SystemId,
    pub designation: String,
    pub star: &'a Star,
    /// Age of the star's cluster, when it is a member.
    pub cluster_age_myr: Option<f64>,
    /// Distance from the home system, pc (universe frame).
    pub home_distance_pc: f64,
    /// True for the home galaxy.
    pub home_galaxy: bool,
}

impl Context<'_> {
    fn rng(&self, stream: u64) -> Rng {
        let s = self.id.star;
        Rng::new(hash(&[
            self.universe_seed,
            self.galaxy.seed,
            s.grid as u64,
            s.sector[0] as u64,
            s.sector[1] as u64,
            s.sector[2] as u64,
            s.index as u64,
            stream,
        ]))
    }

    /// Cylindrical radius of the star as a share of the galaxy's radius.
    fn radial(&self) -> f64 {
        let p = self.star.pos;
        libm::sqrt(p[0] * p[0] + p[1] * p[1]) / self.galaxy.radius.max(1.0)
    }
}

/// Main-sequence lifetime, Myr.
pub fn lifetime_myr(mass_sun: f64) -> f64 {
    SUN_LIFETIME_MYR * libm::pow(mass_sun, -2.5)
}

/// Main-sequence temperature from mass (`L ∝ M^3.5`, `R ∝ M^0.8`).
fn ms_temperature(mass_sun: f64) -> f64 {
    5772.0 * libm::pow(mass_sun, (3.5 - 1.6) / 4.0)
}

/// Main-sequence mass range by kind, M☉.
fn ms_mass_range(k: Kind) -> [f64; 2] {
    match k {
        Kind::O => [16.0, 90.0],
        Kind::B => [2.1, 16.0],
        Kind::A => [1.4, 2.1],
        Kind::F => [1.04, 1.4],
        Kind::G => [0.8, 1.04],
        Kind::K => [0.45, 0.8],
        _ => [0.08, 0.45],
    }
}

fn metallicity_mean(t: GalaxyType) -> f64 {
    match t {
        GalaxyType::BarredSpiral | GalaxyType::Spiral => 0.05,
        GalaxyType::Lenticular => 0.05,
        GalaxyType::Elliptical => 0.1,
        GalaxyType::Irregular => -0.4,
        GalaxyType::DwarfElliptical => -0.8,
        GalaxyType::DwarfIrregular => -1.0,
    }
}

/// Galaxy hazard 0–1 (0 for the home galaxy): raises foreign threat and fissures.
pub fn galaxy_hazard(universe_seed: u64, g: &GalaxyRecord, home_galaxy: bool) -> f64 {
    if home_galaxy {
        return 0.0;
    }
    let skew = match g.kind {
        GalaxyType::Elliptical => 0.3,
        GalaxyType::Irregular | GalaxyType::DwarfIrregular => 0.2,
        GalaxyType::Lenticular | GalaxyType::DwarfElliptical => 0.1,
        GalaxyType::BarredSpiral | GalaxyType::Spiral => 0.0,
    };
    let mut r = Rng::new(hash(&[universe_seed, g.seed, stream::GALAXY_HAZARD]));
    (0.35 + skew + r.range(0.0, 0.3)).min(1.0)
}

/// Seeded faction regions of a galaxy: `(x, y, faction)` in its frame.
pub fn faction_regions(universe_seed: u64, g: &GalaxyRecord) -> [([f64; 2], FactionId); 3] {
    let mut r = Rng::new(hash(&[universe_seed, g.seed, stream::GALAXY_FACTIONS]));
    std::array::from_fn(|_| {
        let rad = 0.8 * g.radius * libm::sqrt(r.f64());
        let th = r.range(0.0, core::f64::consts::TAU);
        let f = FactionId((r.next_u64() % PLACEHOLDER_FACTIONS as u64) as u8);
        ([rad * libm::cos(th), rad * libm::sin(th)], f)
    })
}

const _: () = assert!(FACTION_REGIONS == 3);

const SYLLABLES: [&str; 24] = [
    "ka", "ri", "to", "ne", "vo", "shi", "ra", "mu", "ze", "lo", "an", "dor", "eth", "ix", "yu",
    "ko", "sa", "te", "mi", "ga", "ul", "ven", "or", "tha",
];

/// Generate the record (the atlas calls this; see [`Atlas::system`](crate::Atlas::system)).
pub fn generate(c: &Context) -> System {
    let physics = physics(c);
    let planets = planets(c, &physics);
    let belts = belts(c, &physics, &planets);
    let fissure_activity = fissure(c);
    let threat = threat(c, fissure_activity);
    let faction = faction(c, threat);
    let stations = stations(c, &physics, &planets, &belts, faction, threat);
    let resources = resources(c, &planets, &belts, fissure_activity);
    let bodies = Bodies {
        planets,
        belts,
        stations,
    };
    System {
        id: c.id,
        designation: c.designation.clone(),
        name: name(c),
        star: c.star.clone(),
        physics,
        bodies,
        traits: Traits {
            faction,
            threat,
            fissure_activity,
            resources,
        },
    }
}

fn physics(c: &Context) -> Physics {
    let s = c.star;
    let mut r = c.rng(stream::PHYSICS);
    let t = s.temperature;
    let (mass, radius) = match s.kind {
        Kind::Giant => {
            let m = r.range(0.8, 3.0);
            (m, libm::sqrt(s.luminosity) * (5772.0 / t) * (5772.0 / t))
        }
        Kind::Supergiant => {
            let m = r.range(8.0, 40.0);
            (m, libm::sqrt(s.luminosity) * (5772.0 / t) * (5772.0 / t))
        }
        Kind::WhiteDwarf => {
            let m = r.range(0.5, 1.0);
            (m, 0.0126 * libm::cbrt(0.6 / m))
        }
        k => {
            let [lo, hi] = ms_mass_range(k);
            let m = libm::pow(s.luminosity.max(1e-6), 1.0 / 3.5).clamp(lo, hi);
            (m, libm::pow(m, 0.8))
        }
    };
    let luminosity_bol = radius * radius * libm::pow(t / 5772.0, 4.0);
    let elliptical = matches!(
        c.galaxy.kind,
        GalaxyType::Elliptical | GalaxyType::DwarfElliptical
    );
    let u = if elliptical {
        r.f64().max(r.f64())
    } else {
        r.f64()
    };
    let age = match s.kind {
        Kind::WhiteDwarf => 1_000.0 + u * (GALAXY_AGE_MYR - 1_000.0),
        Kind::Giant | Kind::Supergiant => {
            let life = lifetime_myr(mass) * (1.0 + 0.15 * u);
            c.cluster_age_myr.unwrap_or(life).min(GALAXY_AGE_MYR)
        }
        _ => {
            let life = lifetime_myr(mass).min(GALAXY_AGE_MYR);
            c.cluster_age_myr.map_or(u * life, |a| a.min(life))
        }
    }
    .max(1.0);
    let metallicity = (metallicity_mean(c.galaxy.kind) - METALLICITY_GRADIENT * c.radial()
        + METALLICITY_SCATTER * r.normal())
    .clamp(-2.5, 0.6);
    let companion = s.binary.then(|| {
        let mut r = c.rng(stream::COMPANION);
        let m = mass * r.range(COMPANION_Q[0], COMPANION_Q[1]);
        let [a, b] = COMPANION_SEP_AU;
        let sep = a * libm::pow(b / a, r.f64());
        Companion {
            spectral: Spectral::from_temperature(ms_temperature(m)),
            mass_sun: m,
            separation_au: sep,
        }
    });
    let sl = libm::sqrt(luminosity_bol);
    Physics {
        mass_sun: mass,
        radius_sun: radius,
        luminosity_bol,
        age_myr: age,
        metallicity,
        companion,
        habitable_au: [
            libm::sqrt(luminosity_bol / HZ_FLUX[0]),
            libm::sqrt(luminosity_bol / HZ_FLUX[1]),
        ],
        snow_line_au: SNOW_LINE_AU * sl,
    }
}

/// True when the star can host a temperate planet (placeholder rule).
pub fn allows_temperate(star: &Star, p: &Physics) -> bool {
    star.temperature < TEMPERATE_MAX_TEMP_K && p.age_myr >= TEMPERATE_MIN_AGE_MYR
}

fn planets(c: &Context, p: &Physics) -> Vec<Planet> {
    let mut r = c.rng(stream::PLANETS);
    let n = (r.poisson(PLANET_LAMBDA[c.star.kind.idx()]) as usize).min(MAX_PLANETS);
    let temperate_ok = allows_temperate(c.star, p);
    let unstable = p.companion.as_ref().map(Companion::unstable_au);
    let mut a = (INNER_EDGE_AU * libm::sqrt(p.luminosity_bol) * r.range(1.0, 3.0))
        .max(INNER_EDGE_MIN_AU)
        .max(INNER_EDGE_STAR_RADII * p.radius_sun * AU_PER_SUN_RADIUS);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        if i > 0 {
            a *= r.range(ORBIT_SPACING[0], ORBIT_SPACING[1]);
        }
        if let Some([lo, hi]) = unstable {
            if a > lo && a < hi {
                a = hi * r.range(1.05, 1.5);
            }
        }
        if a > MAX_ORBIT_AU {
            break;
        }
        let [hz0, hz1] = p.habitable_au;
        let class = if a < p.snow_line_au {
            if r.f64() < GIANT_INNER_P {
                PlanetClass::GasGiant
            } else if a < LAVA_HZ * hz0 {
                PlanetClass::Lava
            } else if temperate_ok && a >= hz0 && a <= hz1 {
                PlanetClass::Temperate
            } else {
                PlanetClass::Rocky
            }
        } else if r.f64() < GIANT_OUTER_P {
            if a < ICE_GIANT_SNOW * p.snow_line_au {
                PlanetClass::GasGiant
            } else {
                PlanetClass::IceGiant
            }
        } else {
            PlanetClass::Ice
        };
        let radius_earth = match class {
            PlanetClass::GasGiant => r.range(6.0, 16.0),
            PlanetClass::IceGiant => r.range(3.0, 6.0),
            PlanetClass::Ice => r.range(0.2, 1.5),
            _ => r.range(0.4, 2.0),
        };
        let giant = class.is_giant();
        let rings = r.f64() < if giant { 0.4 } else { 0.03 };
        let moons = r.poisson(if giant { 6.0 } else { 0.6 }).min(60) as u8;
        out.push(Planet {
            orbit_au: a,
            class,
            radius_earth,
            rings,
            moons,
            phase: r.range(0.0, core::f64::consts::TAU),
        });
    }
    out
}

fn belts(c: &Context, p: &Physics, planets: &[Planet]) -> Vec<Belt> {
    let mut r = c.rng(stream::BELTS);
    let young = p.age_myr < DEBRIS_AGE_MYR;
    let kind = |r: &mut Rng, k: BeltKind| {
        if young && r.f64() < DEBRIS_P {
            BeltKind::Debris
        } else {
            k
        }
    };
    let mut out = Vec::new();
    // past the last rocky planet, before the next planet out
    if let Some(i) = planets.iter().rposition(|pl| pl.class.is_rocky()) {
        if r.f64() < INNER_BELT_P {
            let inner = planets[i].orbit_au * 1.25;
            let outer = planets
                .get(i + 1)
                .map_or(inner * 1.6, |n| (n.orbit_au * 0.8).min(inner * 1.6));
            if outer > inner * 1.05 {
                let k = kind(&mut r, BeltKind::Rocky);
                out.push(Belt {
                    inner_au: inner,
                    outer_au: outer,
                    kind: k,
                });
            }
        }
    }
    // past the outermost planet (a Kuiper-like belt), likelier with giants
    let giants = planets.iter().any(|pl| pl.class.is_giant());
    let pb = if giants {
        OUTER_BELT_P
    } else {
        OUTER_BELT_P * 0.5
    };
    if r.f64() < pb {
        let inner = planets
            .last()
            .map_or(p.snow_line_au * r.range(1.0, 2.0), |l| l.orbit_au * 1.5);
        let inner = match p.companion.as_ref().map(Companion::unstable_au) {
            Some([lo, hi]) if inner * 2.0 > lo && inner < hi => hi * 1.1,
            _ => inner,
        };
        let outer = inner * r.range(1.3, 2.0);
        if out.last().is_none_or(|b| inner > b.outer_au) && outer < MAX_ORBIT_AU * 2.0 {
            let k = kind(&mut r, BeltKind::Icy);
            out.push(Belt {
                inner_au: inner,
                outer_au: outer,
                kind: k,
            });
        }
    }
    out
}

fn fissure(c: &Context) -> u8 {
    let mut r = c.rng(stream::FISSURE);
    let bulge = (1.0 - c.radial() / 0.25).clamp(0.0, 1.0);
    let hazard = galaxy_hazard(c.universe_seed, c.galaxy, c.home_galaxy);
    let p = FISSURE_BASE_P + FISSURE_BULGE_P * bulge + FISSURE_HAZARD_P * hazard;
    let mut level = 0u8;
    for step in 0..3 {
        // each further level is half as likely
        if r.f64() < p / (1 << step) as f64 {
            level += 1;
        } else {
            break;
        }
    }
    level
}

fn threat(c: &Context, fissure: u8) -> u8 {
    let mut r = c.rng(stream::THREAT);
    let base = if c.home_galaxy {
        (libm::floor(libm::log2(1.0 + c.home_distance_pc / THREAT_SCALE_PC)) as u8)
            .min(HOME_GALAXY_MAX_BASE_THREAT)
    } else {
        let h = galaxy_hazard(c.universe_seed, c.galaxy, false);
        FOREIGN_BASE_THREAT + libm::floor(3.0 * h).min(2.0) as u8
    };
    let core = match c.galaxy.kind {
        GalaxyType::Elliptical | GalaxyType::DwarfElliptical => (c.radial() < 0.25) as u8,
        // starbursts: irregulars are the star-forming galaxies here
        GalaxyType::Irregular | GalaxyType::DwarfIrregular => (r.f64() < 0.5) as u8,
        _ => 0,
    };
    let jitter: i32 = match r.f64() {
        u if u < 0.2 => -1,
        u if u > 0.8 => 1,
        _ => 0,
    };
    (base as i32 + core as i32 + (fissure as i32 + 1) / 2 + jitter).clamp(0, 5) as u8
}

fn faction(c: &Context, threat: u8) -> Option<FactionId> {
    if threat >= FACTION_MAX_THREAT {
        return None;
    }
    let p = c.star.pos;
    let regions = faction_regions(c.universe_seed, c.galaxy);
    let d2 = |q: [f64; 2]| (p[0] - q[0]) * (p[0] - q[0]) + (p[1] - q[1]) * (p[1] - q[1]);
    // nearest region (stream::FACTION is reserved for later rules, e.g. contested space)
    regions
        .iter()
        .min_by(|a, b| d2(a.0).total_cmp(&d2(b.0)))
        .map(|r| r.1)
}

fn stations(
    c: &Context,
    p: &Physics,
    planets: &[Planet],
    belts: &[Belt],
    faction: Option<FactionId>,
    threat: u8,
) -> Vec<Station> {
    let Some(f) = faction else {
        return Vec::new();
    };
    let mut r = c.rng(stream::STATIONS);
    let lambda = STATION_LAMBDA * (FACTION_MAX_THREAT - threat.min(FACTION_MAX_THREAT)) as f64
        / FACTION_MAX_THREAT as f64;
    let n = (r.poisson(lambda) as usize).min(MAX_STATIONS);
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let spots = planets.len() + belts.len();
        let (orbit_au, role) = if spots == 0 {
            (
                r.range(p.habitable_au[0], p.habitable_au[1]),
                [
                    StationRole::Trade,
                    StationRole::Military,
                    StationRole::Research,
                ][(r.next_u64() % 3) as usize],
            )
        } else {
            let i = (r.next_u64() % spots as u64) as usize;
            if let Some(pl) = planets.get(i) {
                (
                    pl.orbit_au,
                    [
                        StationRole::Trade,
                        StationRole::Military,
                        StationRole::Research,
                    ][(r.next_u64() % 3) as usize],
                )
            } else {
                let b = &belts[i - planets.len()];
                (0.5 * (b.inner_au + b.outer_au), StationRole::Mining)
            }
        };
        out.push(Station {
            orbit_au,
            role,
            faction: f,
        });
    }
    out.sort_by(|a, b| a.orbit_au.total_cmp(&b.orbit_au));
    out
}

fn resources(
    c: &Context,
    planets: &[Planet],
    belts: &[Belt],
    fissure: u8,
) -> Vec<(ResourceId, u8)> {
    let mut r = c.rng(stream::RESOURCES);
    let count = |f: &dyn Fn(&Planet) -> bool| planets.iter().filter(|p| f(p)).count();
    let belts_of = |k: BeltKind| belts.iter().filter(|b| b.kind == k).count();
    let ore = 2 * belts_of(BeltKind::Rocky)
        + belts_of(BeltKind::Debris)
        + count(&|p| p.class == PlanetClass::Lava);
    let gas = count(&|p| p.class == PlanetClass::GasGiant);
    let ice = 2 * belts_of(BeltKind::Icy)
        + count(&|p| matches!(p.class, PlanetClass::Ice | PlanetClass::IceGiant));
    let mut out: Vec<(ResourceId, u8)> = Vec::new();
    for (id, n) in [
        (resource::ORE, ore),
        (resource::GAS, gas),
        (resource::ICE, ice),
    ] {
        if n > 0 {
            out.push((id, n.min(3) as u8));
        }
    }
    let rich = |r: &mut Rng| 1 + (r.next_u64() % 3) as u8;
    if matches!(c.star.spectral, Spectral::O | Spectral::B) || c.star.kind == Kind::Supergiant {
        out.push((resource::STELLAR_PLASMA, rich(&mut r)));
    }
    if c.star.kind == Kind::WhiteDwarf {
        out.push((resource::DEGENERATE_MATTER, rich(&mut r)));
    }
    if fissure >= 2 {
        out.push((resource::VOID_CRYSTAL, fissure - 1));
    }
    out.sort_by_key(|x| x.0);
    out
}

fn name(c: &Context) -> Option<String> {
    let mut r = c.rng(stream::NAME);
    if r.f64() >= NAME_SHARE {
        return None;
    }
    let n = 2 + (r.next_u64() % 2) as usize;
    let mut s = String::new();
    for _ in 0..n {
        s.push_str(SYLLABLES[(r.next_u64() % SYLLABLES.len() as u64) as usize]);
    }
    let mut ch = s.chars();
    let first = ch.next().map(|f| f.to_ascii_uppercase());
    Some(first.into_iter().chain(ch).collect())
}

impl System {
    /// Every rule a record must satisfy; `Err` names the first broken one.
    pub fn validate(&self) -> Result<(), String> {
        let p = &self.physics;
        let fin = |v: f64| v.is_finite() && v > 0.0;
        if !(fin(p.mass_sun) && fin(p.radius_sun) && fin(p.luminosity_bol) && fin(p.age_myr)) {
            return Err(format!("physics not positive: {p:?}"));
        }
        if !(-2.5..=0.6).contains(&p.metallicity) {
            return Err(format!("metallicity {}", p.metallicity));
        }
        let [hz0, hz1] = p.habitable_au;
        if !(fin(hz0) && hz0 < hz1 && hz1 < p.snow_line_au) {
            return Err(format!(
                "habitable zone {hz0}–{hz1} AU, snow line {}",
                p.snow_line_au
            ));
        }
        // the HZ brackets the 1 Earth-flux distance, sqrt(L)
        let earth = libm::sqrt(p.luminosity_bol);
        if !(hz0 < earth && earth < hz1) {
            return Err(format!("habitable zone {hz0}–{hz1} misses {earth} AU"));
        }
        if self.star.binary != p.companion.is_some() {
            return Err("companion does not match binary".into());
        }
        let b = &self.bodies;
        if b.planets.len() > MAX_PLANETS || b.belts.len() > 2 || b.stations.len() > MAX_STATIONS {
            return Err("too many bodies".into());
        }
        let unstable = p.companion.as_ref().map(Companion::unstable_au);
        let temperate_ok = allows_temperate(&self.star, p);
        for (i, pl) in b.planets.iter().enumerate() {
            if !fin(pl.orbit_au) || !fin(pl.radius_earth) {
                return Err(format!("planet {i} not positive"));
            }
            if i > 0 && pl.orbit_au <= b.planets[i - 1].orbit_au {
                return Err(format!("planet {i} orbit out of order"));
            }
            if pl.orbit_au < p.radius_sun * AU_PER_SUN_RADIUS {
                return Err(format!("planet {i} inside its star"));
            }
            if let Some([lo, hi]) = unstable {
                if pl.orbit_au > lo && pl.orbit_au < hi {
                    return Err(format!("planet {i} in the companion's unstable zone"));
                }
            }
            match pl.class {
                PlanetClass::Temperate
                    if !(temperate_ok && pl.orbit_au >= hz0 && pl.orbit_au <= hz1) =>
                {
                    return Err(format!("planet {i} temperate outside the rules"));
                }
                PlanetClass::Lava if pl.orbit_au >= LAVA_HZ * hz0 => {
                    return Err(format!("planet {i} lava too far out"));
                }
                PlanetClass::Ice | PlanetClass::IceGiant if pl.orbit_au < p.snow_line_au => {
                    return Err(format!("planet {i} icy inside the snow line"));
                }
                PlanetClass::Rocky | PlanetClass::Lava if pl.orbit_au >= p.snow_line_au => {
                    return Err(format!("planet {i} rocky past the snow line"));
                }
                _ => {}
            }
        }
        for (i, belt) in b.belts.iter().enumerate() {
            if !(fin(belt.inner_au) && belt.inner_au < belt.outer_au) {
                return Err(format!("belt {i} edges"));
            }
            if i > 0 && belt.inner_au <= b.belts[i - 1].outer_au {
                return Err(format!("belt {i} overlaps the previous belt"));
            }
            if b.planets
                .iter()
                .any(|pl| pl.orbit_au >= belt.inner_au && pl.orbit_au <= belt.outer_au)
            {
                return Err(format!("belt {i} contains a planet"));
            }
        }
        if !b.stations.is_empty() && self.traits.faction.is_none() {
            return Err("stations without a faction".into());
        }
        if b.stations.windows(2).any(|w| w[1].orbit_au < w[0].orbit_au)
            || b.stations
                .iter()
                .any(|s| !fin(s.orbit_au) || Some(s.faction) != self.traits.faction)
        {
            return Err("stations out of order or faction mismatch".into());
        }
        let t = &self.traits;
        if t.threat > 5 || t.fissure_activity > 3 {
            return Err("threat or fissure out of range".into());
        }
        if t.faction.is_some() && t.threat >= FACTION_MAX_THREAT {
            return Err("faction in high-threat space".into());
        }
        if t.resources.windows(2).any(|w| w[0].0 >= w[1].0)
            || t.resources.iter().any(|r| !(1..=3).contains(&r.1))
        {
            return Err("resources unsorted or richness out of 1–3".into());
        }
        Ok(())
    }

    /// Planet classes innermost first as one-letter codes (`"LRTGGN"`).
    pub fn planet_codes(&self) -> String {
        self.bodies.planets.iter().map(|p| p.class.code()).collect()
    }
}
