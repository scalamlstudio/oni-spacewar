//! Procedural galaxy (TAKOAI-150).
//!
//! Our own galaxy with a Milky-Way-like structure: exponential thin and thick
//! disks, a triaxial bulge/bar, a stellar halo, logarithmic spiral arms that
//! the young stars trace, open clusters and OB associations, and a dust layer.
//! Star kinds follow the local present-day mix (mostly M dwarfs).
//!
//! * **Deterministic from one seed.** Every star is a pure function of
//!   `(seed, grid, sector, index)`; maths is `f64` with `libm` (no platform
//!   `sin`/`exp`), hashing is integer splitmix64. Same seed + position = same
//!   sky on every machine.
//! * **On demand.** Nothing is stored for the whole galaxy: each kind has its
//!   own sector grid and a sector's stars are generated when asked for.
//! * **Stable ids.** [`StarId`] regenerates its [`Star`] via [`Galaxy::star`].
//!
//! TAKOAI-155 adds the universe around it ([`universe`]): 20 galaxies
//! (TAKOAI-196; 100 before) of different types ([`presets`]) in a cosmic
//! web, each with its own seed, mood ([`mood`]) and 40 notable systems
//! ([`notable`]); the sky from inside one galaxy shows its notable systems
//! with halos over its glow, and the other galaxies at their true direction,
//! size and brightness.
//!
//! TAKOAI-196 (star system plan G1) adds the [`Atlas`]: the query API over
//! the universe and its systems, addressed by a stable [`SystemId`].
//! TAKOAI-197 (G2) adds the generated [`System`] record of each one
//! ([`system`]): physics, planets, belts, stations, traits and names.
//! TAKOAI-200 (G4) adds the player's [`StarChart`] ([`chart`]): the
//! current system, observation levels, visited systems and links.
//! TAKOAI-199 (G5) adds the zoom-in images ([`zoom`]): a system orrery and a
//! galaxy close-up per observation level, with an in-memory and disk cache.
//! TAKOAI-205 (G8) adds the wormhole network ([`wormhole`]): tunnel rules,
//! routes and travel.
//! TAKOAI-207 (G9) adds the missions on offer at a system ([`missions`]).
//!
//! The skybox build ([`Galaxy::build_sky_scene`]) is presentation, not mission
//! simulation: it runs at mission load, outside any rollback schedule.

pub mod atlas;
pub mod catalog;
pub mod chart;
pub mod map;
pub mod missions;
pub mod model;
pub mod mood;
pub mod notable;
pub mod presets;
pub mod rng;
pub mod sky;
pub mod system;
pub mod universe;
pub mod wormhole;
pub mod zoom;

pub use atlas::{
    Atlas, Filter, Scope, SkyTarget, SkyView, SystemId, GENERATOR_VERSION, UNIVERSE_SEED,
};
pub use catalog::{Cluster, Lore, Star, StarId, Visible, CLUSTER_GRID};
pub use chart::{starter_links, ChartError, Link, StarChart, MAX_LEVEL, STARTER_LINKS};
pub use missions::{missions_at, offers, MissionOffer, OfferKind};
pub use model::{GalaxyParams, Kind, Model, Spectral};
pub use mood::{Mood, MoodId, MOODS};
pub use notable::NOTABLE_COUNT;
pub use presets::GalaxyType;
pub use sky::{
    galaxy_lod, galaxy_radius_px, lod_points, lod_stars, GalaxyLod, NeighbourSystems, Scene,
    SkyCube, SkyParams, SkyStats, BACKGROUND_PRESETS, BACKGROUND_STARS, LOD_FULL_PC, LOD_MAX_STARS,
    LOD_POINT_PX, LOD_STARS_FULL_PX, LOD_STARS_MIN_PX, LOD_STAR_SHARE,
};
pub use system::{
    BeltKind, FactionId, PlanetClass, ResourceId, StationRole, System, SYSTEM_RULES_VERSION,
};
pub use universe::{GalaxyId, GalaxyRecord, Universe, UniverseParams};
pub use zoom::{
    ZoomCache, ZoomImage, ZoomKey, ZoomTarget, ZOOM_CACHE, ZOOM_RES, ZOOM_STYLE_VERSION,
};

/// One galaxy: a seed plus the model derived from the tuning constants.
#[derive(Clone, Debug)]
pub struct Galaxy {
    pub seed: u64,
    pub model: Model,
}

impl Galaxy {
    pub fn new(seed: u64, params: GalaxyParams) -> Galaxy {
        Galaxy {
            seed,
            model: Model::new(params),
        }
    }
}

/// Named observer positions used by tools, tests and the prototype's debug key.
pub mod positions {
    /// Inner disk, just outside the bar (R = 3 kpc), in the plane.
    pub const INNER_DISK: [f64; 3] = [3000.0, 0.0, 15.0];
    /// Sun-like: R = 8.2 kpc, 20 pc above the plane.
    pub const SUN_LIKE: [f64; 3] = [8200.0, 0.0, 20.0];
    /// Above the disk: over the Sun-like radius, 3 kpc up.
    pub const ABOVE_DISK: [f64; 3] = [8200.0, 0.0, 3000.0];
    /// Seeded random disk position `i` (R 2.5–14 kpc, any azimuth, |z| ~ 250 pc).
    pub fn random_disk(seed: u64, i: u64) -> [f64; 3] {
        let mut r = crate::rng::Rng::new(crate::rng::hash(&[seed, i, 0x5c1]));
        let rad = r.range(2500.0, 14000.0);
        let th = r.range(0.0, core::f64::consts::TAU);
        [rad * libm::cos(th), rad * libm::sin(th), r.normal() * 250.0]
    }
    pub const ALL: [(&str, [f64; 3]); 3] = [
        ("inner disk", INNER_DISK),
        ("sun-like", SUN_LIKE),
        ("above disk", ABOVE_DISK),
    ];

    /// The three named positions scaled to a galaxy's size (its `sun`
    /// reference radius and vertical scale). For the Milky-Way preset these
    /// are exactly [`ALL`].
    pub fn scaled(p: &crate::GalaxyParams) -> [(&'static str, [f64; 3]); 3] {
        let s = p.sun[0] / SUN_LIKE[0];
        let h = p.height_scale;
        [
            ("inner disk", [INNER_DISK[0] * s, 0.0, INNER_DISK[2] * h]),
            ("sun-like", [SUN_LIKE[0] * s, 0.0, SUN_LIKE[2] * h]),
            (
                "above disk",
                [ABOVE_DISK[0] * s, 0.0, ABOVE_DISK[2] * h.max(s)],
            ),
        ]
    }
}
