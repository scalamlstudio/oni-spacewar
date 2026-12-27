//! The 3D battle's enemy density curve (design/BATTLE_3D_PLAN.md § 4, M4).
//!
//! A [`DensityProfile`] says how crowded a mission gets: how much trash is
//! alive at most, how fast and in what packs it arrives, from where, and
//! how many priority targets the goal asks for. It lives in
//! [`super::SpaceParams`], so it is part of the launch config and of the
//! rolled-back [`super::SpaceState`], identical on every peer.
//!
//! Across missions the profile comes from a **density tier** 1–5
//! ([`TIER_PROFILES`], the plan's placeholder table; design replaces the
//! numbers, OPEN_QUESTIONS "Early-game density curve"). Within a mission the
//! [`Director`] ramps the cap from `ramp_start_pct` of `max_alive` up to all
//! of it over `ramp_ticks`, then holds, and releases trash in **pulses**:
//! spawn credit builds at `spawn_rate`, and once it covers the next pack
//! (rolled in `pack_size`) the pack comes out of one place at once.

use super::roles::{ALL_ROLES, ROLE_BLOATER, ROLE_LANCER, ROLE_WARDEN};
use super::{m, FLANK_RANGE, FRONT_SHARE, SPAWN_BUDGET, TICKS};

/// The most trash alive at once, after multiplayer scaling (plan § 4: the
/// benchmark's worst case, 500 × 4 players).
pub const MAX_ALIVE_CAP: u32 = 500;
/// Each player after the first adds this percent of the tier's
/// `max_alive` (plan § 4: × (1 + 0.25 × (players − 1)), capped at
/// [`MAX_ALIVE_CAP`]). The spawn rate scales the same way so the ramp
/// still fills in time.
pub const EXTRA_PLAYER_PCT: u32 = 25;
/// The tier missions fly when nothing picks one (the plan's "prototype
/// default", 300 alive: what M1–M3 flew).
pub const DEFAULT_TIER: u8 = 4;
/// Tiers are 1..=TIERS.
pub const TIERS: u8 = 5;
/// The cap starts at this percent of `max_alive` and ramps to all of it.
pub const RAMP_START_PCT: u8 = 25;
/// A flank pack spreads this far around its centre.
pub const FLANK_PACK_SPREAD: (i32, i32) = (m(3), m(25));

/// How crowded a 3D mission gets. Every field is tunable by name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DensityProfile {
    /// The tier this came from (1..=5), or 0 for a fixed count
    /// ([`DensityProfile::fixed`], `--enemies N`).
    pub tier: u8,
    /// Most trash alive at once once the ramp is done. Priority targets
    /// don't count against it.
    pub max_alive: u32,
    /// The cap at frame 0, in percent of `max_alive`.
    pub ramp_start_pct: u8,
    /// Ticks from `ramp_start_pct` to the full `max_alive`; 0 = full from
    /// the start.
    pub ramp_ticks: u32,
    /// Trash released per second, on average (in packs).
    pub spawn_rate: u32,
    /// Pack size, rolled per pack (inclusive, at most `SPAWN_BUDGET`).
    pub pack_size: (u8, u8),
    /// Percent of packs out of a fissure; the rest flank a ship.
    pub front_share: u8,
    /// How far from its ship a flank pack's centre is.
    pub flank_range: (i32, i32),
    /// Percent of trash that are Spitters.
    pub shooter_pct: u8,
    /// Percent of packs led by an elite (M5: the pack's role enemy, else a
    /// Spitter, else a Swarmer becomes it, like the 2D elite packs).
    pub elite_pct: u8,
    /// Affixes each elite rolls (design: 1, 2 at higher Threat).
    pub elite_affixes: u8,
    /// Percent of packs that bring one role enemy (Lancer / Bloater /
    /// Warden / Brood, picked evenly among `roles`).
    pub role_pct: u8,
    /// Which roles packs can bring (`roles::ROLE_*` bits); the roster grows
    /// with the tier like the 2D unlock order.
    pub roles: u8,
    /// Place the roster fleet at the start (one of each role, one elite per
    /// affix, `roles::place_fleet`): the SyncTest gate and captures.
    pub fleet: bool,
    /// The goal: destroy this many priority targets. 0 = no goal.
    pub priority_targets: u8,
}

/// The plan's § 4 table (placeholder numbers). Index = tier − 1.
pub const TIER_PROFILES: [DensityProfile; TIERS as usize] = [
    // 1: first missions.
    DensityProfile {
        tier: 1,
        max_alive: 30,
        ramp_start_pct: RAMP_START_PCT,
        ramp_ticks: 30 * TICKS as u32,
        spawn_rate: 4,
        pack_size: (3, 6),
        front_share: FRONT_SHARE as u8,
        flank_range: FLANK_RANGE,
        shooter_pct: 10,
        elite_pct: 0,
        elite_affixes: 1,
        role_pct: 15,
        roles: ROLE_LANCER | ROLE_BLOATER,
        fleet: false,
        priority_targets: 1,
    },
    // 2: early.
    DensityProfile {
        tier: 2,
        max_alive: 80,
        ramp_start_pct: RAMP_START_PCT,
        ramp_ticks: 40 * TICKS as u32,
        spawn_rate: 8,
        pack_size: (4, 8),
        front_share: FRONT_SHARE as u8,
        flank_range: FLANK_RANGE,
        shooter_pct: 15,
        elite_pct: 2,
        elite_affixes: 1,
        role_pct: 25,
        roles: ROLE_LANCER | ROLE_BLOATER | ROLE_WARDEN,
        fleet: false,
        priority_targets: 1,
    },
    // 3: early-mid.
    DensityProfile {
        tier: 3,
        max_alive: 150,
        ramp_start_pct: RAMP_START_PCT,
        ramp_ticks: 45 * TICKS as u32,
        spawn_rate: 15,
        pack_size: (6, 12),
        front_share: FRONT_SHARE as u8,
        flank_range: FLANK_RANGE,
        shooter_pct: 20,
        elite_pct: 5,
        elite_affixes: 1,
        role_pct: 35,
        roles: ALL_ROLES,
        fleet: false,
        priority_targets: 1,
    },
    // 4: mid-late, the prototype default.
    DensityProfile {
        tier: 4,
        max_alive: 300,
        ramp_start_pct: RAMP_START_PCT,
        ramp_ticks: 60 * TICKS as u32,
        spawn_rate: 30,
        pack_size: (10, 20),
        front_share: FRONT_SHARE as u8,
        flank_range: FLANK_RANGE,
        shooter_pct: 23,
        elite_pct: 10,
        elite_affixes: 1,
        role_pct: 50,
        roles: ALL_ROLES,
        fleet: false,
        priority_targets: 2,
    },
    // 5: late, the prototype max.
    DensityProfile {
        tier: 5,
        max_alive: 500,
        ramp_start_pct: RAMP_START_PCT,
        ramp_ticks: 60 * TICKS as u32,
        spawn_rate: 50,
        pack_size: (12, 24),
        front_share: FRONT_SHARE as u8,
        flank_range: FLANK_RANGE,
        shooter_pct: 23,
        elite_pct: 10,
        elite_affixes: 2,
        role_pct: 50,
        roles: ALL_ROLES,
        fleet: false,
        priority_targets: 2,
    },
];

impl DensityProfile {
    /// Tier `tier`'s profile for one player (clamped to 1..=5).
    pub fn tier(tier: u8) -> Self {
        TIER_PROFILES[tier.clamp(1, TIERS) as usize - 1]
    }

    /// A fixed count with no ramp, refilled as fast as the spawner allows
    /// (`SPAWN_BUDGET` a tick): M1–M3's spawner, for `--enemies N`, the
    /// determinism gate and tests. Tier 4's mix and goal, plus the roster
    /// fleet, so the gate's short SyncTest runs every role and affix.
    pub fn fixed(alive: u32) -> Self {
        Self {
            tier: 0,
            fleet: true,
            max_alive: alive,
            ramp_start_pct: 100,
            ramp_ticks: 0,
            spawn_rate: SPAWN_BUDGET as u32 * TICKS as u32,
            pack_size: (SPAWN_BUDGET as u8, SPAWN_BUDGET as u8),
            ..Self::tier(DEFAULT_TIER)
        }
    }

    /// Scaled for `players` ships: `max_alive` and `spawn_rate` ×
    /// (1 + `EXTRA_PLAYER_PCT`% × (players − 1)), `max_alive` capped at
    /// [`MAX_ALIVE_CAP`] (a fixed count above it is kept as asked).
    pub fn for_players(self, players: usize) -> Self {
        let pct = 100 + EXTRA_PLAYER_PCT * (players.max(1) as u32 - 1);
        Self {
            max_alive: (self.max_alive * pct / 100).min(MAX_ALIVE_CAP.max(self.max_alive)),
            spawn_rate: self.spawn_rate * pct / 100,
            ..self
        }
    }

    /// The trash cap at `frame`: `ramp_start_pct` of `max_alive` at 0,
    /// linear to `max_alive` at `ramp_ticks`, then held.
    pub fn cap_at(&self, frame: u32) -> u32 {
        let full = self.max_alive as u64;
        let start = full * self.ramp_start_pct.min(100) as u64 / 100;
        if self.ramp_ticks == 0 || frame >= self.ramp_ticks {
            return self.max_alive;
        }
        (start + (full - start) * frame as u64 / self.ramp_ticks as u64) as u32
    }

    /// Credit (1/`TICKS` of an enemy) a pack of `n` costs.
    pub fn pack_cost(n: u8) -> u32 {
        n as u32 * TICKS as u32
    }
}

/// The director's rolled-back state.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Director {
    /// Spawn credit in 1/`TICKS` of an enemy: `spawn_rate` is added every
    /// tick, a pack costs its size × `TICKS`. Never above one pack, so a
    /// full cap doesn't bank a flood for later.
    pub credit: u32,
    /// Size of the next pack (rolled when the previous one left).
    pub next_pack: u8,
    /// Packs released so far.
    pub pulses: u32,
}
