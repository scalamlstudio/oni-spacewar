//! The atlas (TAKOAI-196, `design/STAR_SYSTEM_PLAN.md` § 1.3, milestone G1):
//! the universe plus every galaxy's notable systems, and the queries the
//! game, the tools and later the telescope ask of them.
//!
//! * A **system** is one of a galaxy's [`NOTABLE_COUNT`] notable stars,
//!   addressed by [`SystemId`] `{ galaxy, star }`. Saves store `SystemId`s,
//!   so the generator must keep producing the same ones: the golden test in
//!   `tests/atlas.rs` fails when it doesn't, and [`GENERATOR_VERSION`] is
//!   bumped (with a migration) when that is on purpose.
//! * Each galaxy's systems are computed once, on first use
//!   ([`Atlas::systems`]), or for many galaxies at once on all cores
//!   ([`Atlas::warm`]). The result never depends on the thread count or on
//!   the order galaxies were asked for.
//! * Every list is sorted by a stable key (`SystemId`, `GalaxyId`, or a
//!   distance with the id as tie-break), so results never depend on hash or
//!   thread order.
//! * No clock, no unseeded randomness; `libm` maths as in the rest of the crate.

use crate::catalog::{Star, Visible};
use crate::model::{Kind, Spectral};
use crate::notable::NOTABLE_COUNT;
use crate::sky::{NeighbourSystems, Scene, SkyCube, SkyParams, LOD_FULL_PC};
use crate::system::{self, FactionId, ResourceId, System};
use crate::universe::{dist, Distant, GalaxyId, GalaxyRecord, Universe, UniverseParams};
use crate::{Galaxy, StarId};
use std::sync::OnceLock;

/// Version of everything that decides which systems exist and their ids
/// (universe layout, galaxy models, notable picking). Saves record it; bump
/// it, add a migration and update the golden test when ids change on purpose.
pub const GENERATOR_VERSION: u32 = 1;

/// The universe every player shares (plan § 8 D3, default: a game constant).
/// Seed 1 keeps the TAKOAI-150 home galaxy.
pub const UNIVERSE_SEED: u64 = 1;

/// A travel target: a notable system of a galaxy.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct SystemId {
    pub galaxy: GalaxyId,
    pub star: StarId,
}

/// Which systems a distance query looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Only systems in the same galaxy.
    Galaxy,
    /// Every system in the universe.
    Universe,
}

/// Search filter over generated values; `None` = no constraint. Filters on
/// player state (observation level, visited) on the `StarChart` come with
/// the telescope (G7).
/// The record filters (faction onward, TAKOAI-197) generate each candidate's
/// [`System`].
#[derive(Clone, Debug, Default)]
pub struct Filter {
    pub galaxies: Option<Vec<GalaxyId>>,
    pub spectral: Option<Vec<Spectral>>,
    pub kinds: Option<Vec<Kind>>,
    pub binary: Option<bool>,
    /// Case-insensitive substring of the designation (`"G03-"`).
    pub designation: Option<String>,
    /// `Some(None)` = unclaimed space.
    pub faction: Option<Option<FactionId>>,
    /// Inclusive threat range.
    pub threat: Option<(u8, u8)>,
    pub min_fissure_activity: Option<u8>,
    pub has_planets: Option<bool>,
    pub has_belts: Option<bool>,
    pub has_stations: Option<bool>,
    pub resource: Option<ResourceId>,
}

impl Filter {
    fn needs_record(&self) -> bool {
        self.faction.is_some()
            || self.threat.is_some()
            || self.min_fissure_activity.is_some()
            || self.has_planets.is_some()
            || self.has_belts.is_some()
            || self.has_stations.is_some()
            || self.resource.is_some()
    }

    fn accepts(&self, s: &System) -> bool {
        let (t, b) = (&s.traits, &s.bodies);
        self.faction.is_none_or(|f| f == t.faction)
            && self
                .threat
                .is_none_or(|(lo, hi)| (lo..=hi).contains(&t.threat))
            && self
                .min_fissure_activity
                .is_none_or(|m| t.fissure_activity >= m)
            && self.has_planets.is_none_or(|h| h != b.planets.is_empty())
            && self.has_belts.is_none_or(|h| h != b.belts.is_empty())
            && self.has_stations.is_none_or(|h| h != b.stations.is_empty())
            && self
                .resource
                .is_none_or(|r| t.resources.iter().any(|x| x.0 == r))
    }
}

/// A system as seen from an observer (host galactic frame).
#[derive(Clone, Debug)]
pub struct SkyTarget {
    pub id: SystemId,
    pub seen: Visible,
}

/// What a telescope at a system can pick: the same lists the sky draws.
#[derive(Clone, Debug)]
pub struct SkyView {
    /// The host galaxy's other systems, sorted by `SystemId`.
    pub systems: Vec<SkyTarget>,
    /// Every other galaxy, sorted by `GalaxyId`.
    pub galaxies: Vec<Distant>,
}

pub struct Atlas {
    universe: Universe,
    systems: Vec<OnceLock<Vec<Star>>>,
    galaxies: Vec<OnceLock<Galaxy>>,
}

impl Atlas {
    /// The shared universe ([`UNIVERSE_SEED`]) with the default tuning.
    pub fn shared() -> Atlas {
        Atlas::new(UNIVERSE_SEED)
    }

    pub fn new(universe_seed: u64) -> Atlas {
        Atlas::from_universe(Universe::new(universe_seed, UniverseParams::default()))
    }

    pub fn from_universe(universe: Universe) -> Atlas {
        let n = universe.galaxies.len();
        Atlas {
            universe,
            systems: (0..n).map(|_| OnceLock::new()).collect(),
            galaxies: (0..n).map(|_| OnceLock::new()).collect(),
        }
    }

    pub fn universe(&self) -> &Universe {
        &self.universe
    }

    pub fn galaxy_count(&self) -> usize {
        self.universe.galaxies.len()
    }

    pub fn galaxy(&self, g: GalaxyId) -> &GalaxyRecord {
        self.universe.record_of(g)
    }

    /// Every galaxy id, in order.
    pub fn galaxy_ids(&self) -> impl Iterator<Item = GalaxyId> {
        (0..self.galaxy_count() as u16).map(GalaxyId)
    }

    /// A galaxy's notable systems in draw order (the designation order),
    /// computed on first use.
    pub fn systems(&self, g: GalaxyId) -> &[Star] {
        self.systems[g.0 as usize].get_or_init(|| self.compute(g))
    }

    fn compute(&self, g: GalaxyId) -> Vec<Star> {
        self.galaxy_model(g).notable_systems(NOTABLE_COUNT)
    }

    /// The galaxy instance (seed + density model), built once.
    pub fn galaxy_model(&self, g: GalaxyId) -> &Galaxy {
        self.galaxies[g.0 as usize].get_or_init(|| self.universe.galaxy(g))
    }

    /// The full generated record of a system (plan § 2, TAKOAI-197), or
    /// `None` if `id` is not a system. Pure: the same id always gives the same
    /// record; nothing is cached or stored.
    pub fn system(&self, id: SystemId) -> Option<System> {
        let rank = self.rank(id)?;
        let star = &self.systems(id.galaxy)[rank];
        let home = self.home();
        let cluster_age_myr = star.cluster.and_then(|c| {
            self.galaxy_model(id.galaxy)
                .clusters_in_sector(c.sector)
                .into_iter()
                .find(|x| x.id == c)
                .map(|x| x.age_myr)
        });
        let ctx = system::Context {
            universe_seed: self.universe.seed,
            galaxy: self.galaxy(id.galaxy),
            id,
            designation: format!("{}-{:03}", galaxy_designation(id.galaxy), rank),
            star,
            cluster_age_myr,
            home_distance_pc: self.distance(home, id)?,
            home_galaxy: id.galaxy == home.galaxy,
        };
        Some(system::generate(&ctx))
    }

    /// Compute the systems of `galaxies` on all cores (already computed ones
    /// are skipped). Each galaxy's list is a pure function of its seed.
    pub fn warm(&self, galaxies: &[GalaxyId]) {
        let todo: Vec<GalaxyId> = galaxies
            .iter()
            .copied()
            .filter(|g| self.systems[g.0 as usize].get().is_none())
            .collect();
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(todo.len());
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&g) = todo.get(i) else { break };
                    // each galaxy also spreads its picks over the cores:
                    // a few big galaxies are the long pole otherwise
                    self.systems(g);
                });
            }
        });
    }

    /// Compute every galaxy's systems (see [`Atlas::warm`]).
    pub fn warm_all(&self) {
        let all: Vec<GalaxyId> = self.galaxy_ids().collect();
        self.warm(&all);
    }

    /// Every system id in the universe, sorted (computes every galaxy).
    pub fn all_systems(&self) -> Vec<SystemId> {
        self.warm_all();
        let mut out: Vec<SystemId> = self
            .galaxy_ids()
            .flat_map(|g| {
                self.systems(g).iter().map(move |s| SystemId {
                    galaxy: g,
                    star: s.id,
                })
            })
            .collect();
        out.sort();
        out
    }

    /// The star of a system, or `None` if `id` is not a system.
    pub fn star(&self, id: SystemId) -> Option<&Star> {
        if id.galaxy.0 as usize >= self.galaxy_count() {
            return None;
        }
        self.systems(id.galaxy).iter().find(|s| s.id == id.star)
    }

    /// Place of a system in its galaxy's list (0-based), which its designation shows.
    pub fn rank(&self, id: SystemId) -> Option<usize> {
        if id.galaxy.0 as usize >= self.galaxy_count() {
            return None;
        }
        self.systems(id.galaxy).iter().position(|s| s.id == id.star)
    }

    /// Catalogue label `G{galaxy:02}-{rank:03}` (plan § 2.3). Labels only:
    /// saves store the `SystemId`.
    pub fn designation(&self, id: SystemId) -> Option<String> {
        self.rank(id)
            .map(|r| format!("{}-{:03}", galaxy_designation(id.galaxy), r))
    }

    /// The system with this designation (case-insensitive).
    pub fn by_designation(&self, d: &str) -> Option<SystemId> {
        let d = d.trim().to_ascii_uppercase();
        let (g, r) = d.strip_prefix('G')?.split_once('-')?;
        let g = GalaxyId(g.parse().ok()?);
        let r: usize = r.parse().ok()?;
        if g.0 as usize >= self.galaxy_count() {
            return None;
        }
        self.systems(g).get(r).map(|s| SystemId {
            galaxy: g,
            star: s.id,
        })
    }

    /// The start system: the home galaxy's system nearest the Sun-like
    /// position (plan § 4.1 default; ties to the lower id).
    pub fn home(&self) -> SystemId {
        let sun = crate::positions::SUN_LIKE;
        let g = GalaxyId::HOME;
        let s = self
            .systems(g)
            .iter()
            .min_by(|a, b| {
                dist(a.pos, sun)
                    .total_cmp(&dist(b.pos, sun))
                    .then(a.id.cmp(&b.id))
            })
            .expect("the home galaxy has systems");
        SystemId {
            galaxy: g,
            star: s.id,
        }
    }

    /// Universe-frame position of a system, pc.
    pub fn position(&self, id: SystemId) -> Option<[f64; 3]> {
        let s = self.star(id)?;
        Some(self.universe.to_universe(id.galaxy, s.pos))
    }

    /// Distance between two systems, pc, universe frame. Systems in the same
    /// galaxy are measured in its own frame (exactly the galactic distance).
    pub fn distance(&self, a: SystemId, b: SystemId) -> Option<f64> {
        if a.galaxy == b.galaxy {
            return Some(dist(self.star(a)?.pos, self.star(b)?.pos));
        }
        Some(dist(self.position(a)?, self.position(b)?))
    }

    /// Systems matching `f`, sorted by `SystemId`. Computes the galaxies the
    /// filter allows (all of them when it has no galaxy list).
    pub fn search(&self, f: &Filter) -> Vec<SystemId> {
        let galaxies: Vec<GalaxyId> = match &f.galaxies {
            Some(g) => {
                let mut g: Vec<GalaxyId> = g
                    .iter()
                    .copied()
                    .filter(|g| (g.0 as usize) < self.galaxy_count())
                    .collect();
                g.sort();
                g.dedup();
                g
            }
            None => self.galaxy_ids().collect(),
        };
        self.warm(&galaxies);
        let needle = f.designation.as_ref().map(|d| d.to_ascii_uppercase());
        let records = f.needs_record();
        let mut out = Vec::new();
        for g in galaxies {
            for (rank, s) in self.systems(g).iter().enumerate() {
                let ok = f.spectral.as_ref().is_none_or(|v| v.contains(&s.spectral))
                    && f.kinds.as_ref().is_none_or(|v| v.contains(&s.kind))
                    && f.binary.is_none_or(|b| b == s.binary)
                    && needle.as_ref().is_none_or(|n| {
                        format!("{}-{:03}", galaxy_designation(g), rank).contains(n.as_str())
                    });
                let id = SystemId {
                    galaxy: g,
                    star: s.id,
                };
                if ok && (!records || self.system(id).is_some_and(|r| f.accepts(&r))) {
                    out.push(id);
                }
            }
        }
        out.sort();
        out
    }

    /// The `n` systems nearest `from` (never `from` itself), closest first
    /// (ties by `SystemId`), optionally within `max_pc`.
    pub fn nearest(
        &self,
        from: SystemId,
        n: usize,
        max_pc: Option<f64>,
        scope: Scope,
    ) -> Vec<(SystemId, f64)> {
        let Some(origin) = self.position(from) else {
            return Vec::new();
        };
        let galaxies: Vec<GalaxyId> = match scope {
            Scope::Galaxy => vec![from.galaxy],
            Scope::Universe => self.galaxy_ids().collect(),
        };
        self.warm(&galaxies);
        let mut out: Vec<(SystemId, f64)> = Vec::new();
        for g in galaxies {
            for s in self.systems(g) {
                let id = SystemId {
                    galaxy: g,
                    star: s.id,
                };
                if id == from {
                    continue;
                }
                let d = if g == from.galaxy {
                    dist(s.pos, self.star(from).expect("from").pos)
                } else {
                    dist(self.universe.to_universe(g, s.pos), origin)
                };
                if max_pc.is_none_or(|m| d <= m) {
                    out.push((id, d));
                }
            }
        }
        out.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        out.truncate(n);
        out
    }

    /// The `n` galaxies nearest galaxy `g` (centre to centre), closest first.
    pub fn galaxies_near(&self, g: GalaxyId, n: usize) -> Vec<(GalaxyId, f64)> {
        let c = self.galaxy(g).pos;
        let mut out: Vec<(GalaxyId, f64)> = self
            .universe
            .galaxies
            .iter()
            .filter(|r| r.id != g)
            .map(|r| (r.id, dist(r.pos, c)))
            .collect();
        out.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        out.truncate(n);
        out
    }

    /// What can be seen and picked from system `at`: the host galaxy's other
    /// systems (with the extinction the sky uses) and every other galaxy.
    pub fn visible_from(&self, at: SystemId) -> Option<SkyView> {
        let obs = self.star(at)?.pos;
        let g = self.universe.galaxy(at.galaxy);
        let min = SkyParams::default().min_star_distance;
        let mut systems = Vec::new();
        for s in self.systems(at.galaxy) {
            let dv = [0, 1, 2].map(|c| s.pos[c] - obs[c]);
            let d = dist(s.pos, obs);
            if d < min {
                continue;
            }
            let av = g.model.extinction(obs, s.pos);
            systems.push(SkyTarget {
                id: SystemId {
                    galaxy: at.galaxy,
                    star: s.id,
                },
                seen: Visible {
                    star: s.clone(),
                    dir: dv.map(|c| c / d),
                    dist: d,
                    app_mag: s.abs_mag + 5.0 * libm::log10(d / 10.0) + av,
                    av,
                },
            });
        }
        systems.sort_by_key(|t| t.id);
        Some(SkyView {
            systems,
            galaxies: self.universe.distant_from(at.galaxy, obs),
        })
    }

    /// The sky cubemap seen from system `at` (its own star is left out by
    /// `min_star_distance`). Presentation only, never mission simulation.
    pub fn sky(&self, at: SystemId, p: &SkyParams) -> Option<SkyCube> {
        let obs = self.star(at)?.pos;
        let g = self.universe.galaxy(at.galaxy);
        let distant = self.universe.distant_from(at.galaxy, obs);
        let neighbours = self.neighbours(at.galaxy, &distant);
        let scene = Scene {
            notables: self.systems(at.galaxy),
            distant: &distant,
            face_on: self.universe.face_on(),
            mood: self.galaxy(at.galaxy).mood.mood(),
            neighbours: &neighbours,
        };
        Some(g.build_sky_scene(obs, p, &scene))
    }

    /// The notable systems of every galaxy in `distant` closer than
    /// [`LOD_FULL_PC`] (far-galaxy LOD "full", plan § 5.2), moved into the
    /// host galaxy's frame. Sorted by `GalaxyId`, as `distant` is.
    pub fn neighbours(&self, host: GalaxyId, distant: &[Distant]) -> Vec<NeighbourSystems> {
        let near: Vec<GalaxyId> = distant
            .iter()
            .filter(|d| d.dist < LOD_FULL_PC && d.id != host)
            .map(|d| d.id)
            .collect();
        self.warm(&near);
        let origin = self.galaxy(host).pos;
        near.into_iter()
            .map(|g| NeighbourSystems {
                galaxy: g,
                stars: self
                    .systems(g)
                    .iter()
                    .map(|s| {
                        let u = self.universe.to_universe(g, s.pos);
                        let v = [0, 1, 2].map(|c| u[c] - origin[c]);
                        Star {
                            pos: self.universe.vec_to_local(host, v),
                            ..s.clone()
                        }
                    })
                    .collect(),
            })
            .collect()
    }
}

/// `G{id:02}`: a galaxy's catalogue label.
pub fn galaxy_designation(g: GalaxyId) -> String {
    format!("G{:02}", g.0)
}
