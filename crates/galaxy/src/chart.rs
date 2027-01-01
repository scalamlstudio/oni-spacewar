//! The player's star chart (TAKOAI-200, `design/STAR_SYSTEM_PLAN.md` § 2.4,
//! milestone G4): everything the player did in the universe, and nothing
//! generated. The client stores it in the save (v7).
//!
//! * `current`: the system the carrier is at; it picks the mission sky.
//! * Observation levels per system and per galaxy (1–3; 0 is never stored,
//!   § 3.2), visited systems, and the player's wormhole links (§ 4; G8 adds
//!   the rules that open them).
//! * The **starter links** (§ 4.1, decision D7) are generated, not stored:
//!   [`starter_links`] gives the home system's links to its
//!   [`STARTER_LINKS`] nearest systems, and [`StarChart::all_links`] adds
//!   them to the chart's own.
//! * **Byte-stable:** every collection is a `BTreeMap` / `BTreeSet`, and the
//!   maps keyed by an id serialise as a sorted list of `[id, level]` pairs
//!   (JSON map keys must be strings), so the same chart always writes the
//!   same bytes.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::atlas::{Atlas, Scope, SystemId, GENERATOR_VERSION};
use crate::universe::GalaxyId;

/// Generated links from the home system to its nearest systems (plan § 4.1).
pub const STARTER_LINKS: usize = 2;
/// The highest observation level (surveyed, § 3.2).
pub const MAX_LEVEL: u8 = 3;

/// A two-way wormhole link between two systems, stored as the sorted pair
/// (`a < b`), so a link and its reverse are the same value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Link {
    pub a: SystemId,
    pub b: SystemId,
}

impl Link {
    /// The link between `x` and `y`; `None` for a system and itself.
    pub fn new(x: SystemId, y: SystemId) -> Option<Link> {
        match x.cmp(&y) {
            std::cmp::Ordering::Less => Some(Link { a: x, b: y }),
            std::cmp::Ordering::Greater => Some(Link { a: y, b: x }),
            std::cmp::Ordering::Equal => None,
        }
    }

    /// Whether the link ends at `s`.
    pub fn touches(&self, s: SystemId) -> bool {
        self.a == s || self.b == s
    }
}

/// The home system's generated links to its [`STARTER_LINKS`] nearest
/// systems in the home galaxy (ties by `SystemId`), sorted.
pub fn starter_links(atlas: &Atlas) -> Vec<Link> {
    let home = atlas.home();
    let mut out: Vec<Link> = atlas
        .nearest(home, STARTER_LINKS, None, Scope::Galaxy)
        .into_iter()
        .filter_map(|(s, _)| Link::new(home, s))
        .collect();
    out.sort();
    out
}

/// Why a saved chart can't be used as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChartError {
    /// Made for another universe.
    UniverseSeed {
        found: u64,
        expected: u64,
    },
    /// Made by another generator version (its ids may not exist any more;
    /// a generator bump comes with a migration, § 2.4).
    Generator {
        found: u32,
        expected: u32,
    },
    /// An id that is not a system (or galaxy) of this universe.
    UnknownSystem(SystemId),
    UnknownGalaxy(GalaxyId),
    /// A link whose ends are not sorted or are the same system.
    BadLink(Link),
}

/// The player's state in the universe (plan § 2.4). See the module docs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarChart {
    /// The universe this chart is of (plan § 8 D3: the shared constant).
    pub universe_seed: u64,
    /// The [`GENERATOR_VERSION`] the chart was made with.
    pub generator: u32,
    /// Where the carrier is; the next mission flies here.
    pub current: SystemId,
    /// Observation level per system (1–3).
    #[serde(default, with = "pairs")]
    pub observed: BTreeMap<SystemId, u8>,
    /// Observation level per galaxy (1–3).
    #[serde(default, with = "pairs")]
    pub galaxies_observed: BTreeMap<GalaxyId, u8>,
    /// Every system the carrier has been at.
    #[serde(default)]
    pub visited: BTreeSet<SystemId>,
    /// The player's wormhole tunnels (the starter links are not stored).
    #[serde(default)]
    pub links: BTreeSet<Link>,
}

impl StarChart {
    /// A new player's chart: at the atlas's home system, which counts as
    /// visited (and so surveyed, § 3.2). The starter links come from
    /// [`starter_links`].
    pub fn at_home(atlas: &Atlas) -> StarChart {
        let mut chart = StarChart {
            universe_seed: atlas.universe().seed,
            generator: GENERATOR_VERSION,
            current: atlas.home(),
            observed: BTreeMap::new(),
            galaxies_observed: BTreeMap::new(),
            visited: BTreeSet::new(),
            links: BTreeSet::new(),
        };
        chart.arrive(chart.current);
        chart
    }

    /// The carrier arrives at `s` (plan § 4.3 step 1): it becomes the current
    /// system, is visited and surveyed. No rules: callers check the route.
    pub fn arrive(&mut self, s: SystemId) {
        self.current = s;
        self.visited.insert(s);
        self.observe(s, MAX_LEVEL);
    }

    /// Observation level of system `s` (0 = uncharted).
    pub fn level(&self, s: SystemId) -> u8 {
        self.observed.get(&s).copied().unwrap_or(0)
    }

    /// Observation level of galaxy `g` (0 = uncharted).
    pub fn galaxy_level(&self, g: GalaxyId) -> u8 {
        self.galaxies_observed.get(&g).copied().unwrap_or(0)
    }

    /// Raises system `s` to at least `level` (capped at [`MAX_LEVEL`]);
    /// never lowers it.
    pub fn observe(&mut self, s: SystemId, level: u8) {
        raise(&mut self.observed, s, level);
    }

    /// Raises galaxy `g` to at least `level` (capped at [`MAX_LEVEL`]).
    pub fn observe_galaxy(&mut self, g: GalaxyId, level: u8) {
        raise(&mut self.galaxies_observed, g, level);
    }

    pub fn is_visited(&self, s: SystemId) -> bool {
        self.visited.contains(&s)
    }

    /// Adds a player link between `x` and `y` (no rules: G8's `can_open`
    /// checks them). Returns whether it is new.
    pub fn add_link(&mut self, x: SystemId, y: SystemId) -> bool {
        Link::new(x, y).is_some_and(|l| self.links.insert(l))
    }

    /// The starter links plus the player's, sorted and without repeats.
    pub fn all_links(&self, atlas: &Atlas) -> BTreeSet<Link> {
        let mut all = self.links.clone();
        all.extend(starter_links(atlas));
        all
    }

    /// Drops stored zero levels and caps levels at [`MAX_LEVEL`]; the
    /// current system is visited and surveyed. Idempotent.
    pub fn normalize(&mut self) {
        clamp_levels(&mut self.observed);
        clamp_levels(&mut self.galaxies_observed);
        self.arrive(self.current);
    }

    /// Checks the chart against `atlas`: same universe and generator, and
    /// every id is a system (or galaxy) of it. Computes the galaxies it
    /// mentions.
    pub fn validate(&self, atlas: &Atlas) -> Result<(), ChartError> {
        let seed = atlas.universe().seed;
        if self.universe_seed != seed {
            return Err(ChartError::UniverseSeed {
                found: self.universe_seed,
                expected: seed,
            });
        }
        if self.generator != GENERATOR_VERSION {
            return Err(ChartError::Generator {
                found: self.generator,
                expected: GENERATOR_VERSION,
            });
        }
        let known = |s: &SystemId| -> Result<(), ChartError> {
            match atlas.star(*s) {
                Some(_) => Ok(()),
                None => Err(ChartError::UnknownSystem(*s)),
            }
        };
        known(&self.current)?;
        self.observed.keys().try_for_each(known)?;
        self.visited.iter().try_for_each(known)?;
        for l in &self.links {
            if l.a >= l.b {
                return Err(ChartError::BadLink(*l));
            }
            known(&l.a)?;
            known(&l.b)?;
        }
        for g in self.galaxies_observed.keys() {
            if g.0 as usize >= atlas.galaxy_count() {
                return Err(ChartError::UnknownGalaxy(*g));
            }
        }
        Ok(())
    }
}

fn clamp_levels<K: Ord>(m: &mut BTreeMap<K, u8>) {
    m.retain(|_, v| *v > 0);
    m.values_mut().for_each(|v| *v = (*v).min(MAX_LEVEL));
}

fn raise<K: Ord>(m: &mut BTreeMap<K, u8>, k: K, level: u8) {
    let level = level.min(MAX_LEVEL);
    if level == 0 {
        return;
    }
    let v = m.entry(k).or_insert(0);
    *v = (*v).max(level);
}

/// Serde for a `BTreeMap<K, V>` as a sorted list of `[key, value]` pairs, so
/// struct keys work in JSON and the output is in key order.
mod pairs {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S, K, V>(m: &BTreeMap<K, V>, s: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
        K: Serialize,
        V: Serialize,
    {
        s.collect_seq(m.iter())
    }

    pub fn deserialize<'de, D, K, V>(d: D) -> Result<BTreeMap<K, V>, D::Error>
    where
        D: Deserializer<'de>,
        K: Deserialize<'de> + Ord,
        V: Deserialize<'de>,
    {
        Ok(Vec::<(K, V)>::deserialize(d)?.into_iter().collect())
    }
}
