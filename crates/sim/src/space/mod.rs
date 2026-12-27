//! The 3D space battle's deterministic simulation (design/BATTLE_3D_PLAN.md,
//! milestones M1 and M2). Lives beside the 2D [`crate::SimState`] until
//! cutover (M10).
//!
//! Same rules as the rest of the crate: fixed 60 Hz ticks driven only by
//! [`NetInput`]s, integer maths ([`fx3`], [`trig3`]), all state in plain
//! `Vec`s inside [`SpaceState`], stable order (ships by handle, enemies by
//! ascending ID, missiles by launch order), no `HashMap`, no float, no
//! wall clock. Derived per-step data (the broad-phase [`grid`], inbound
//! missile counts) lives in [`Scratch`], which is rebuilt every step and is
//! neither cloned, hashed nor compared.
//!
//! Units: positions in sub-units ([`SUB_M`] per metre), velocities in
//! sub-units per tick, timers in ticks, hit points in tenths of the
//! prototype's HP.
//!
//! Step phases, in order: ships (aim, flight, dash, boundary) → enemies
//! (steer toward the nearest living ship by role, contact, recycle, fire)
//! → enemy shots (move, swept hit on ships) → grid → weapons per ship in
//! handle order (burst, then missile batch) → missiles (home, swept hit,
//! then impacts + splash applied in (impact order, enemy index) order) →
//! remove the dead → spawner → mission end. Once the mission has ended
//! (goal met, or every ship down) the world is frozen and only `frame`
//! advances, like the 2D sim.

pub mod density;
pub mod fx3;
pub mod grid;
pub mod roles;
pub mod trig3;

use core::hash::{Hash, Hasher};

use crate::input::{
    NetInput, INPUT_ASCEND, INPUT_BURST, INPUT_DASH, INPUT_DESCEND, INPUT_DOWN, INPUT_FIRE,
    INPUT_LEFT, INPUT_RIGHT, INPUT_UP,
};
use crate::rng::SimRng;
use crate::state::Fnv1a;
pub use density::{DensityProfile, Director, DEFAULT_TIER, TIERS};
pub use fx3::{dm, m, mps, FxVec3, SUB_M, TICKS};
use grid::Grid;
pub use roles::{affix_fits, Birth, Blast, ScorchPatch, SpaceElite};

/// Most ships in one mission.
pub const MAX_PLAYERS: usize = crate::state::MAX_PLAYERS;

// ---- tuning: the prototype's numbers (crates/proto_flight, TAKOAI-147/148),
// in sim units. Names match the prototype's so Wei can ask for them.

/// Missiles launched together in one batch while fire is held.
pub const MISSILES_PER_BATCH: usize = 24;
/// Ticks between batches while held (2 batches/s).
pub const BATCH_INTERVAL: u16 = (TICKS / 2) as u16;
/// cos²(20°) in Q16: the lock cone's half-angle is 20°.
pub const LOCK_CONE_COS2_Q16: i64 = 57_869;
/// Max distance of a missile target from the virtual eye.
pub const LOCK_RANGE: i32 = m(420);
/// Direct missile hit damage (prototype 3.0 HP). Trash dies from any hit.
pub const MISSILE_DAMAGE: i32 = 30;
/// Explosion radius at each impact; trash inside dies.
pub const SPLASH_RADIUS: i32 = m(7);
/// Splash damage to tougher enemies (prototype 1.0 HP).
pub const SPLASH_DAMAGE: i32 = 10;
pub const MISSILE_LAUNCH_SPEED: i32 = mps(70);
pub const MISSILE_SPEED: i32 = mps(190);
/// Homing blend per tick, /256 (prototype `lerp(.., 5 * dt)`).
pub const MISSILE_TURN: i32 = fx3::rate256(50);
pub const MISSILE_LIFE: u16 = (4 * TICKS) as u16;
/// Added to the target's radius for a hit (prototype 1.5 m).
pub const MISSILE_HIT_PAD: i32 = dm(15);
/// Radial burst (right mouse).
pub const BURST_RADIUS: i32 = m(50);
pub const BURST_COOLDOWN: u16 = (4 * TICKS) as u16;
pub const BURST_PUSH: i32 = mps(50);
/// Burst damage to tougher enemies (prototype: elite 10 HP); trash dies.
pub const BURST_DAMAGE: i32 = 100;
/// Virtual eye the lock cone is measured from: the client's chase camera
/// offset (behind / above the ship along its aim), so targeting feels like
/// the prototype's camera-based cone without reading the camera.
pub const CAM_BACK: i32 = m(28);
pub const CAM_UP: i32 = m(7);
pub const SHIP_SPEED: i32 = mps(42);
/// Velocity blend toward the WASD wish per tick, /256 (prototype 3.5/s).
pub const SHIP_ACCEL: i32 = fx3::rate256(35);
pub const SHIP_MAX_SPEED: i32 = mps(170);
pub const SHIP_RADIUS: i32 = dm(15);
/// Hull in tenths of the prototype's 100 HP.
pub const SHIP_HULL: i32 = 1000;
pub const DASH_SPEED: i32 = mps(120);
pub const DASH_COOLDOWN: u16 = TICKS as u16;
pub const DASH_IFRAMES: u16 = 18;
/// Pitch clamp (±83°, the prototype's ±1.45 rad), in aim steps.
pub const PITCH_LIMIT: i16 = trig3::deg(83) as i16;
/// Soft mission boundary: a sphere around the origin. Past it a ship is
/// pulled back by `BOUNDARY_PULL` per tick; `BOUNDARY_HARD` is never passed.
pub const BOUNDARY_RADIUS: i32 = m(3000);
pub const BOUNDARY_HARD: i32 = m(3500);
pub const BOUNDARY_PULL: i32 = mps(2);
/// An enemy farther than this from every living ship goes back to a fissure.
pub const RECYCLE_RANGE: i32 = m(1400);
/// Default share of packs (percent) out of a fissure; the rest flank a
/// ship. Each [`DensityProfile`] carries its own (`front_share`).
pub const FRONT_SHARE: i32 = 85;
pub const FISSURE_SPREAD: (i32, i32) = (m(10), m(90));
/// Default distance of a flank pack from its ship (`flank_range`).
pub const FLANK_RANGE: (i32, i32) = (m(250), m(350));
/// Most enemies the spawner adds in one tick.
pub const SPAWN_BUDGET: usize = 30;
/// Default fissure (the prototype's): 450 m ahead of the start.
pub const FISSURE: FxVec3 = FxVec3::from_m(0, 0, -450);
/// Swarmer (the prototype's trash): one-hit rusher.
pub const SWARMER_SPEED: i32 = mps(55);
pub const SWARMER_TURN: i32 = fx3::rate256(16);
pub const SWARMER_RADIUS: i32 = dm(13);
pub const SWARMER_HP: i32 = 10;
/// Beyond this distance a Swarmer heads for its own offset point around the
/// ship (so a swarm surrounds instead of queueing); inside it, the ship.
pub const SWARMER_SPREAD_RANGE: i32 = m(35);
pub const SWARMER_OFFSET: (i32, i32) = (m(5), m(30));
/// Hull lost when a Swarmer or Spitter rams a ship (prototype 4 HP); it
/// dies doing it.
pub const CONTACT_DAMAGE: i32 = 40;
/// Hull lost per tick while touching a priority target (prototype 10 HP/s,
/// here 12/s).
pub const TOUCH_DAMAGE: i32 = 2;
/// Spitter (the prototype's shooter): one-hit, holds `SPITTER_HOLD` and
/// orbits, fires slow single shots.
pub const SPITTER_SPEED: i32 = mps(38);
pub const SPITTER_TURN: i32 = fx3::rate256(14);
pub const SPITTER_HOLD: i32 = m(75);
pub const SPITTER_RANGE: i32 = m(170);
pub const SPITTER_SHOT_SPEED: i32 = mps(45);
pub const SPITTER_SHOT_DAMAGE: i32 = 20;
/// Ticks between Spitter shots, rolled per shot (prototype 3–5 s).
pub const SPITTER_COOLDOWN: (i32, i32) = (3 * TICKS, 5 * TICKS);
/// Hunter (the prototype's priority target, a goal role since M5): fast,
/// holds 60 m and orbits, fires bursts of leading shots.
pub const HUNTER_SPEED: i32 = mps(75);
pub const HUNTER_TURN: i32 = fx3::rate256(25);
pub const HUNTER_HOLD: i32 = m(60);
pub const HUNTER_RADIUS: i32 = dm(35);
pub const HUNTER_HP: i32 = 800;
pub const HUNTER_RANGE: i32 = m(250);
pub const HUNTER_SHOT_SPEED: i32 = mps(110);
pub const HUNTER_SHOT_DAMAGE: i32 = 60;
pub const HUNTER_BURST: u8 = 4;
pub const HUNTER_BURST_GAP: u16 = 7;
pub const HUNTER_COOLDOWN: u16 = 132;
/// Gold-ring Warden (the prototype's gold ring, a goal role since M5; the
/// shield Warden is [`SpaceEnemyKind::Warden`]): slow, holds the line
/// between the fissure and the ship, fires a shotgun spread.
pub const GOLD_WARDEN_SPEED: i32 = mps(20);
pub const GOLD_WARDEN_TURN: i32 = fx3::rate256(10);
pub const GOLD_WARDEN_RADIUS: i32 = m(8);
pub const GOLD_WARDEN_HP: i32 = 4500;
/// How far in front of the ship (toward the fissure) it holds.
pub const GOLD_WARDEN_LINE: i32 = m(130);
pub const GOLD_WARDEN_RANGE: i32 = m(300);
pub const GOLD_WARDEN_SHOT_SPEED: i32 = mps(55);
pub const GOLD_WARDEN_SHOT_DAMAGE: i32 = 50;
pub const GOLD_WARDEN_PELLETS: usize = 24;
/// Pellet scatter: a random offset of this length (/1024) added to the aim.
pub const GOLD_WARDEN_SPREAD: i32 = 358;
pub const GOLD_WARDEN_COOLDOWN: u16 = 192;
/// Enemy shots live this long and hit a ship within this distance.
pub const SHOT_LIFE: u16 = (6 * TICKS) as u16;
pub const SHOT_HIT_RADIUS: i32 = dm(16);
/// First shot of a new shooter, rolled (prototype 1–4 s).
pub const FIRST_SHOT: (i32, i32) = (TICKS, 4 * TICKS);

/// Match setup, identical on every peer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SpaceParams {
    pub num_players: usize,
    pub seed: u64,
    /// How crowded the mission gets, already scaled for `num_players`
    /// (plan § 4, [`density`]): trash cap and ramp, pulses, mix, goal.
    pub density: DensityProfile,
}

impl SpaceParams {
    /// A mission at density tier `tier` (1..=5) for `num_players` ships:
    /// the tier's profile scaled for the players, goal "destroy the
    /// priority targets (the tier's 1–2)".
    pub fn tier(num_players: usize, seed: u64, tier: u8) -> Self {
        Self {
            num_players,
            seed,
            density: DensityProfile::tier(tier).for_players(num_players),
        }
    }

    /// The default mission: [`DEFAULT_TIER`].
    pub fn mission(num_players: usize, seed: u64) -> Self {
        Self::tier(num_players, seed, DEFAULT_TIER)
    }
}

/// What wins the mission (plan § 2 "Mission types", § 8 Q4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SpaceGoal {
    /// No win condition (tests, sandbox runs).
    None,
    /// "Destroy the priority targets (N)".
    DestroyPriority { total: u8 },
}

impl SpaceGoal {
    /// The HUD / Result line, e.g. "Destroy the priority targets 1/2".
    pub fn describe(self, done: u8) -> Option<String> {
        match self {
            Self::None => None,
            Self::DestroyPriority { total } => {
                Some(format!("Destroy the priority targets {done}/{total}"))
            }
        }
    }
}

/// The 3D mission's progress, rolled back with the rest of the state.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SpaceMission {
    pub goal: SpaceGoal,
    /// Priority targets destroyed so far.
    pub destroyed: u8,
    pub status: crate::MissionStatus,
    /// Frame the mission ended (meaningful once `status` isn't `InProgress`).
    pub end_frame: u32,
}

impl SpaceMission {
    pub fn ended(&self) -> bool {
        self.status != crate::MissionStatus::InProgress
    }
    /// The goal line for the HUD and Result.
    pub fn goal_line(&self) -> Option<String> {
        self.goal.describe(self.destroyed)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SpaceShip {
    pub handle: u8,
    pub pos: FxVec3,
    pub vel: FxVec3,
    /// The aim the sim last read from this ship's input.
    pub yaw: u16,
    pub pitch: i16,
    pub hull: i32,
    pub dash_cd: u16,
    pub iframes: u16,
    pub batch_cd: u16,
    pub burst_cd: u16,
    pub prev_buttons: u16,
    pub kills: u32,
    pub missiles_fired: u32,
    /// Ticks left slowed by a Chilling elite's hit.
    pub chill: u16,
}

impl SpaceShip {
    /// (forward, right, up) of this ship's aim, Q16 unit vectors.
    pub fn basis(&self) -> (FxVec3, FxVec3, FxVec3) {
        basis(self.yaw, self.pitch)
    }

    /// Out of the fight for the rest of the mission (the 2D rule, plan
    /// § 8 Q8): hull 0. A down ship stops, doesn't fire and isn't a target;
    /// the mission fails when every ship is down. Every "living ship" query
    /// goes through this.
    pub fn down(&self) -> bool {
        self.hull <= 0
    }

    /// Where the lock cone is measured from.
    pub fn eye(&self) -> FxVec3 {
        let (fwd, _, up) = self.basis();
        self.pos + along(up, CAM_UP) - along(fwd, CAM_BACK)
    }
}

/// Forward / right / up for an aim (yaw about +Y, then pitch about the
/// right axis; forward is -Z at yaw 0, pitch 0), Q16. Same convention as
/// the client's `Quat::from_euler(YXZ, yaw, pitch, 0)`.
pub fn basis(yaw: u16, pitch: i16) -> (FxVec3, FxVec3, FxVec3) {
    let (sy, cy) = (trig3::sin(yaw as i32), trig3::cos(yaw as i32));
    let (sp, cp) = (trig3::sin(pitch as i32), trig3::cos(pitch as i32));
    let q = |a: i32, b: i32| ((a as i64 * b as i64) >> 16) as i32;
    let fwd = FxVec3::new(-q(sy, cp), sp, -q(cy, cp));
    let right = FxVec3::new(cy, 0, -sy);
    let up = FxVec3::new(q(sy, sp), cp, q(cy, sp));
    (fwd, right, up)
}

/// A Q16 direction scaled to `len` sub-units.
fn along(dir_q16: FxVec3, len: i32) -> FxVec3 {
    dir_q16.mul_div(len, 1 << 16)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SpaceEnemyKind {
    /// Prototype trash: rushes the nearest ship, rams it, one-hit kill.
    Swarmer,
    /// Prototype shooter: holds its range and orbits, fires single shots;
    /// one-hit kill, rams like trash when it gets that close.
    Spitter,
    /// Charger ([`roles`]): stops, shows its charge line, dashes along it.
    Lancer,
    /// Death-bomber: dies (or touches a ship) into a swelling blast sphere.
    Bloater,
    /// Summoner: hangs back by the fissure, its sac pulses, releases Swarmers.
    Brood,
    /// Buffer (the 2D Warden): keeps away, shields allies in its sphere.
    Warden,
    /// Goal role (the prototype's Hunter): fast, orbits close, bursts of
    /// leading shots.
    Hunter,
    /// Goal role (the prototype's gold-ring Warden): holds the line toward
    /// the fissure, shotgun spread.
    GoldWarden,
}

impl SpaceEnemyKind {
    pub const ALL: [Self; 8] = [
        Self::Swarmer,
        Self::Spitter,
        Self::Lancer,
        Self::Bloater,
        Self::Brood,
        Self::Warden,
        Self::Hunter,
        Self::GoldWarden,
    ];

    /// Hit radius of a normal (non-elite) one.
    pub fn radius(self) -> i32 {
        match self {
            Self::Swarmer | Self::Spitter => SWARMER_RADIUS,
            Self::Lancer => roles::LANCER_RADIUS,
            Self::Bloater => roles::BLOATER_RADIUS,
            Self::Brood => roles::BROOD_RADIUS,
            Self::Warden => roles::WARDEN_RADIUS,
            Self::Hunter => HUNTER_RADIUS,
            Self::GoldWarden => GOLD_WARDEN_RADIUS,
        }
    }
    pub fn max_hp(self) -> i32 {
        match self {
            Self::Swarmer | Self::Spitter => SWARMER_HP,
            Self::Lancer => roles::LANCER_HP,
            Self::Bloater => roles::BLOATER_HP,
            Self::Brood => roles::BROOD_HP,
            Self::Warden => roles::WARDEN_HP,
            Self::Hunter => HUNTER_HP,
            Self::GoldWarden => GOLD_WARDEN_HP,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Swarmer => "Swarmer",
            Self::Spitter => "Spitter",
            Self::Lancer => "Lancer",
            Self::Bloater => "Bloater",
            Self::Brood => "Brood",
            Self::Warden => "Warden",
            Self::Hunter => "Hunter",
            Self::GoldWarden => "Gold-ring Warden",
        }
    }
    /// Trash: dies from any missile hit, splash or burst (unless it is an
    /// elite or shielded, see [`SpaceEnemy::one_hit`]).
    pub fn one_hit(self) -> bool {
        matches!(self, Self::Swarmer | Self::Spitter)
    }
    /// A goal target: counts toward "Destroy the priority targets", isn't
    /// counted against the trash cap, never an elite.
    pub fn goal_target(self) -> bool {
        matches!(self, Self::Hunter | Self::GoldWarden)
    }
    /// (speed, hold distance (0 = chase), turn rate /256 per tick).
    fn motion(self) -> (i32, i32, i32) {
        match self {
            Self::Swarmer => (SWARMER_SPEED, 0, SWARMER_TURN),
            Self::Spitter => (SPITTER_SPEED, SPITTER_HOLD, SPITTER_TURN),
            Self::Lancer => (roles::LANCER_SPEED, 0, roles::LANCER_TURN),
            Self::Bloater => (roles::BLOATER_SPEED, 0, roles::BLOATER_TURN),
            Self::Brood => (roles::BROOD_SPEED, 0, roles::BROOD_TURN),
            Self::Warden => (
                roles::WARDEN_SPEED,
                roles::WARDEN_KEEP_AWAY,
                roles::WARDEN_TURN,
            ),
            Self::Hunter => (HUNTER_SPEED, HUNTER_HOLD, HUNTER_TURN),
            Self::GoldWarden => (GOLD_WARDEN_SPEED, 0, GOLD_WARDEN_TURN),
        }
    }
    /// Burst damage (prototype: Hunter 20 HP, gold-ring Warden 30); trash
    /// and the roles but the Brood die.
    fn burst_damage(self) -> i32 {
        match self {
            Self::Hunter => 200,
            Self::GoldWarden => 300,
            _ => BURST_DAMAGE,
        }
    }
}

/// Largest radius of an enemy kept in the broad-phase grid. Bigger ones
/// (the priority targets, a handful at most) are checked one by one, so
/// splash and burst queries stay small.
const GRID_RADIUS: i32 = SWARMER_RADIUS;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SpaceEnemy {
    /// Unique, ascending in `SpaceState::enemies`.
    pub id: u32,
    pub kind: SpaceEnemyKind,
    pub pos: FxVec3,
    pub vel: FxVec3,
    /// Personal offset around its target ship (swarm spread); its sign on
    /// x picks the orbit direction of a holding enemy.
    pub offset: FxVec3,
    pub hp: i32,
    pub max_hp: i32,
    /// Ticks until the next shot (shooters).
    pub shot_cd: u16,
    /// Shots left in the current burst (Hunter).
    pub burst_left: u8,
    /// Hit radius (bigger for an elite).
    pub radius: i32,
    /// Role timer: Lancer until it can charge, Brood until its next pulse.
    pub role_cd: u16,
    /// Telegraph ticks left (Lancer charge line, Brood sac pulse); 0 = none.
    pub windup: u16,
    /// Lancer: dash ticks left.
    pub dash: u16,
    /// Lancer: the charge direction locked at the wind-up (Q16 unit).
    pub aim: FxVec3,
    /// Lancer: ships (bit per handle) already hit by this dash.
    pub dash_hits: u8,
    /// ID of the Warden / Warding elite shielding it this tick (0 = none).
    pub shield_by: u32,
    pub elite: Option<SpaceElite>,
}

impl SpaceEnemy {
    /// A normal (`elite: None`) or elite enemy of `kind`, at rest at `pos`.
    pub fn new(id: u32, kind: SpaceEnemyKind, pos: FxVec3, elite: Option<SpaceElite>) -> Self {
        let (hp, radius) = match elite {
            None => (kind.max_hp(), kind.radius()),
            Some(_) => {
                let base = if kind.one_hit() {
                    roles::ELITE_TRASH_HP
                } else {
                    kind.max_hp()
                };
                (
                    base * roles::ELITE_HP_MULT,
                    kind.radius() * roles::ELITE_SIZE_PCT / 100,
                )
            }
        };
        let role_cd = match kind {
            SpaceEnemyKind::Lancer => roles::LANCER_FIRST_CHARGE,
            SpaceEnemyKind::Brood => roles::BROOD_FIRST_RELEASE,
            _ => 0,
        };
        Self {
            id,
            kind,
            pos,
            vel: FxVec3::ZERO,
            offset: FxVec3::ZERO,
            hp,
            max_hp: hp,
            shot_cd: 0,
            burst_left: 0,
            radius,
            role_cd,
            windup: 0,
            dash: 0,
            aim: FxVec3::ZERO,
            dash_hits: 0,
            shield_by: 0,
            elite,
        }
    }

    /// Marked as a priority target (plan § 3: goal targets and elites):
    /// markers, pointers, HP bars, first pick among equals for a batch.
    pub fn priority(&self) -> bool {
        self.kind.goal_target() || self.elite.is_some()
    }

    /// Dies from any hit: plain trash that no Warden is shielding.
    pub fn one_hit(&self) -> bool {
        self.kind.one_hit() && self.elite.is_none() && self.shield_by == 0
    }

    pub fn has(&self, a: crate::Affix) -> bool {
        self.elite.is_some_and(|el| el.has(a))
    }
}

/// An enemy shot, flying straight.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EnemyShot {
    /// Unique, ascending in `SpaceState::shots`.
    pub id: u32,
    /// The enemy that fired it.
    pub from: u32,
    pub pos: FxVec3,
    pub vel: FxVec3,
    pub damage: i32,
    pub life: u16,
    /// Fired by a Chilling elite: a hit slows the ship.
    pub chill: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Missile {
    pub owner: u8,
    /// Target enemy ID (binary-searched; a dead target means fly straight).
    pub target: u32,
    pub pos: FxVec3,
    pub vel: FxVec3,
    pub life: u16,
}

/// What happened in the last step, for client FX / audio. Part of the state
/// (deterministic), rebuilt every step. The client dedupes re-simulated
/// frames by `(frame, key())` (`fx::EventLog`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SpaceEvent {
    BatchLaunched {
        ship: u8,
        missiles: u8,
    },
    /// A missile from `owner` hit enemy `target` at `pos` (the splash centre).
    Impact {
        pos: FxVec3,
        target: u32,
        owner: u8,
    },
    Killed {
        id: u32,
        pos: FxVec3,
        by: Option<u8>,
    },
    BurstFired {
        ship: u8,
        pos: FxVec3,
    },
    Dashed {
        ship: u8,
    },
    /// `source` is the enemy (contact) or the enemy shot that hit.
    ShipHit {
        ship: u8,
        damage: i32,
        source: u32,
    },
    /// The ship's hull reached 0: down for the rest of the mission.
    ShipDown {
        ship: u8,
        pos: FxVec3,
    },
    /// Enemy `enemy` fired `shots` shots (one, or a Warden's spread).
    ShotFired {
        enemy: u32,
        pos: FxVec3,
        shots: u8,
    },
    /// An enemy left every ship's range and went back to a fissure.
    Recalled {
        id: u32,
    },
    MissionEnded {
        success: bool,
    },
    /// Blast `id` (a Bloater's or Volatile elite's) burst at `pos`.
    BlastBurst {
        id: u32,
        pos: FxVec3,
        radius: i32,
    },
    /// Brood `id` released `count` Swarmers.
    BroodReleased {
        id: u32,
        pos: FxVec3,
        count: u8,
    },
    /// Blinking elite `id` landed on its mark.
    Blinked {
        id: u32,
        pos: FxVec3,
    },
    /// Warding elite `id` pulsed its shield.
    WardPulse {
        id: u32,
        pos: FxVec3,
    },
}

impl SpaceEvent {
    /// Identifies the event within its frame, so a re-simulated frame's
    /// copy can be dropped (the 2D `SimEvent::key` rule).
    pub fn key(&self) -> (u8, u32, u32) {
        match *self {
            Self::BatchLaunched { ship, .. } => (0, ship as u32, 0),
            Self::Impact { target, owner, .. } => (1, target, owner as u32),
            Self::Killed { id, .. } => (2, id, 0),
            Self::BurstFired { ship, .. } => (3, ship as u32, 0),
            Self::Dashed { ship } => (4, ship as u32, 0),
            Self::ShipHit { ship, source, .. } => (5, ship as u32, source),
            Self::ShipDown { ship, .. } => (6, ship as u32, 0),
            Self::ShotFired { enemy, .. } => (7, enemy, 0),
            Self::Recalled { id } => (8, id, 0),
            Self::MissionEnded { .. } => (9, 0, 0),
            Self::BlastBurst { id, .. } => (10, id, 0),
            Self::BroodReleased { id, .. } => (11, id, 0),
            Self::Blinked { id, .. } => (12, id, 0),
            Self::WardPulse { id, .. } => (13, id, 0),
        }
    }
}

/// Per-step derived data. Not part of the state: cloning gives an empty one,
/// hashing and comparing ignore it.
#[derive(Default, Debug)]
pub struct Scratch {
    grid: Grid,
    inbound: Vec<u16>,
    query: Vec<u32>,
    impacts: Vec<(FxVec3, u32, u8)>,
    /// Indices of enemies too big for the grid (`GRID_RADIUS`).
    big: Vec<u32>,
}

impl Clone for Scratch {
    fn clone(&self) -> Self {
        Self::default()
    }
}
impl PartialEq for Scratch {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for Scratch {}
impl Hash for Scratch {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

/// The whole rolled-back 3D world.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SpaceState {
    pub params: SpaceParams,
    pub frame: u32,
    pub rng: SimRng,
    /// One per player handle (stable order). Never assume there is one.
    pub ships: Vec<SpaceShip>,
    /// Ascending by `id`.
    pub enemies: Vec<SpaceEnemy>,
    pub missiles: Vec<Missile>,
    /// Ascending by `id`.
    pub shots: Vec<EnemyShot>,
    pub fissures: Vec<FxVec3>,
    /// Bloater / Volatile blasts on their fuse, ascending by `id`.
    pub blasts: Vec<Blast>,
    /// Scorching elites' burning spheres, ascending by `id`.
    pub patches: Vec<ScorchPatch>,
    /// Enemies to add at the end of this step; always empty between steps.
    pub births: Vec<Birth>,
    /// Enemies, blasts and burning spheres share this ID counter.
    pub next_enemy_id: u32,
    pub next_shot_id: u32,
    pub kills: u32,
    pub mission: SpaceMission,
    /// The density director (ramp + pulses).
    pub director: Director,
    pub events: Vec<SpaceEvent>,
    pub scratch: Scratch,
}

impl SpaceState {
    pub fn new(params: SpaceParams) -> Self {
        assert!((1..=MAX_PLAYERS).contains(&params.num_players));
        let n = params.num_players as i32;
        let ships = (0..n)
            .map(|h| SpaceShip {
                handle: h as u8,
                pos: FxVec3::new(m(12) * h - m(6) * (n - 1), 0, 0),
                vel: FxVec3::ZERO,
                yaw: 0,
                pitch: 0,
                hull: SHIP_HULL,
                dash_cd: 0,
                iframes: 0,
                batch_cd: 0,
                burst_cd: 0,
                prev_buttons: 0,
                kills: 0,
                missiles_fired: 0,
                chill: 0,
            })
            .collect();
        let goal = match params.density.priority_targets {
            0 => SpaceGoal::None,
            total => SpaceGoal::DestroyPriority { total },
        };
        let mut s = Self {
            params,
            frame: 0,
            rng: SimRng::new(params.seed),
            ships,
            enemies: Vec::new(),
            missiles: Vec::new(),
            shots: Vec::new(),
            fissures: vec![FISSURE],
            blasts: Vec::new(),
            patches: Vec::new(),
            births: Vec::new(),
            next_enemy_id: 1,
            next_shot_id: 1,
            kills: 0,
            mission: SpaceMission {
                goal,
                destroyed: 0,
                status: crate::MissionStatus::InProgress,
                end_frame: 0,
            },
            director: Director::default(),
            events: Vec::new(),
            scratch: Scratch::default(),
        };
        // The goal's priority targets wait at the fissure from the start:
        // Hunter, gold-ring Warden, Hunter, ... (the prototype's pair).
        for k in 0..params.density.priority_targets {
            let f = s.fissures[k as usize % s.fissures.len()];
            let (kind, pos) = if k % 2 == 0 {
                (
                    SpaceEnemyKind::Hunter,
                    f + random_offset(&mut s.rng, (m(30), m(50))),
                )
            } else {
                (SpaceEnemyKind::GoldWarden, f + FxVec3::from_m(0, 0, 60))
            };
            s.spawn(kind, pos, FxVec3::ZERO, None);
        }
        if params.density.fleet {
            s.place_fleet();
        }
        // The first pack is ready on the first tick.
        s.director.next_pack = s.roll_pack();
        s.director.credit = DensityProfile::pack_cost(s.director.next_pack);
        s
    }

    /// Platform-independent checksum (FNV-1a over `Hash`), for tests/logs.
    pub fn checksum(&self) -> u64 {
        let mut h = Fnv1a::default();
        self.hash(&mut h);
        h.finish()
    }

    /// Bytes of rolled-back data (what a GGRS save clones), for the benchmark.
    pub fn state_bytes(&self) -> usize {
        use core::mem::size_of;
        size_of::<Self>()
            + self.ships.len() * size_of::<SpaceShip>()
            + self.enemies.len() * size_of::<SpaceEnemy>()
            + self.missiles.len() * size_of::<Missile>()
            + self.shots.len() * size_of::<EnemyShot>()
            + self.fissures.len() * size_of::<FxVec3>()
            + self.blasts.len() * size_of::<Blast>()
            + self.patches.len() * size_of::<ScorchPatch>()
            + self.events.len() * size_of::<SpaceEvent>()
    }

    /// Index of the enemy with this ID.
    pub fn enemy_index(&self, id: u32) -> Option<usize> {
        self.enemies.binary_search_by_key(&id, |e| e.id).ok()
    }

    /// Priority targets (goal targets and elites) still alive.
    pub fn priority_left(&self) -> impl Iterator<Item = &SpaceEnemy> {
        self.enemies.iter().filter(|e| e.priority() && e.hp > 0)
    }

    /// Advance one tick. `inputs[h]` is player `h`'s input (missing = idle).
    /// Once the mission has ended the world is frozen and only `frame`
    /// advances.
    pub fn step(&mut self, inputs: &[NetInput]) {
        self.frame += 1;
        self.events.clear();
        if self.mission.ended() {
            return;
        }
        let mut scratch = core::mem::take(&mut self.scratch);
        self.ships_phase(inputs);
        self.enemies_phase();
        self.shots_phase();
        scratch.grid.rebuild(self.enemies.iter().map(|e| e.pos));
        scratch.big.clear();
        scratch.big.extend(
            (0..self.enemies.len() as u32)
                .filter(|&i| self.enemies[i as usize].radius > GRID_RADIUS),
        );
        self.shield_phase(&mut scratch);
        self.weapons_phase(inputs, &mut scratch);
        self.missiles_phase(&mut scratch);
        self.hazards_phase(&mut scratch);
        self.enemies.retain(|e| e.hp > 0);
        self.missiles.retain(|m| m.life > 0);
        self.shots.retain(|s| s.life > 0);
        self.births_phase();
        self.spawn_phase();
        for (ship, input) in self.ships.iter_mut().zip(inputs) {
            ship.prev_buttons = input.buttons;
        }
        self.check_end();
        self.scratch = scratch;
    }

    fn ships_phase(&mut self, inputs: &[NetInput]) {
        for ship in &mut self.ships {
            if ship.down() {
                // Drifts to a stop where it went down.
                ship.vel = ship.vel.approach(FxVec3::ZERO, SHIP_ACCEL);
                ship.pos += ship.vel;
                continue;
            }
            let input = inputs
                .get(ship.handle as usize)
                .copied()
                .unwrap_or_default();
            let pressed = input.buttons & !ship.prev_buttons;
            ship.yaw = input.aim_yaw;
            ship.pitch = input.aim_pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
            let (fwd, right, up) = ship.basis();
            let axis = |p: u16, n: u16| input.pressed(p) as i32 - input.pressed(n) as i32;
            let (sx, sy, sz) = (
                axis(INPUT_RIGHT, INPUT_LEFT),
                axis(INPUT_ASCEND, INPUT_DESCEND),
                axis(INPUT_UP, INPUT_DOWN),
            );
            let mix = |c: fn(FxVec3) -> i32| c(right) * sx + c(up) * sy + c(fwd) * sz;
            let wish_dir = FxVec3::new(mix(|v| v.x), mix(|v| v.y), mix(|v| v.z));
            // A Chilling elite's hit slows flight (not the dash).
            let slow = |v: i32| {
                if ship.chill > 0 {
                    v * roles::CHILL_SPEED_PCT / 100
                } else {
                    v
                }
            };
            let wish = wish_dir.scale_to(slow(SHIP_SPEED));
            ship.chill = ship.chill.saturating_sub(1);
            ship.vel = ship.vel.approach(wish, SHIP_ACCEL);
            ship.dash_cd = ship.dash_cd.saturating_sub(1);
            ship.iframes = ship.iframes.saturating_sub(1);
            if pressed & INPUT_DASH != 0 && ship.dash_cd == 0 {
                let dir = if wish == FxVec3::ZERO { fwd } else { wish_dir };
                ship.vel += dir.scale_to(DASH_SPEED);
                ship.dash_cd = DASH_COOLDOWN;
                ship.iframes = DASH_IFRAMES;
                self.events.push(SpaceEvent::Dashed { ship: ship.handle });
            }
            ship.vel = ship.vel.clamp_length(SHIP_MAX_SPEED);
            ship.pos += ship.vel;
            // Soft wall: pulled back past the boundary, never past the hard one.
            let r2 = ship.pos.length_squared();
            if r2 > (BOUNDARY_RADIUS as i64).pow(2) {
                // Cancel the outward part of the velocity, then pull inward.
                let n = ship.pos.scale_to(1 << 16);
                let outward = (ship.vel.dot(n) >> 16) as i32;
                if outward > 0 {
                    ship.vel = ship.vel - along(n, outward);
                }
                ship.vel += along(-n, BOUNDARY_PULL);
                if r2 > (BOUNDARY_HARD as i64).pow(2) {
                    ship.pos = ship.pos.scale_to(BOUNDARY_HARD);
                }
            }
        }
    }

    /// Hull damage to ship `h` from `source` (an enemy or shot ID). Dash
    /// i-frames ignore it. Returns whether it landed.
    fn damage_ship(&mut self, h: usize, damage: i32, source: u32) -> bool {
        let ship = &mut self.ships[h];
        if ship.down() || ship.iframes > 0 {
            return false;
        }
        ship.hull = (ship.hull - damage).max(0);
        self.events.push(SpaceEvent::ShipHit {
            ship: ship.handle,
            damage,
            source,
        });
        if ship.down() {
            self.events.push(SpaceEvent::ShipDown {
                ship: ship.handle,
                pos: ship.pos,
            });
        }
        true
    }

    fn enemies_phase(&mut self) {
        let living: Vec<(u8, FxVec3, FxVec3)> = self
            .ships
            .iter()
            .filter(|s| !s.down())
            .map(|s| (s.handle, s.pos, s.vel))
            .collect();
        if living.is_empty() {
            return;
        }
        let recycle2 = (RECYCLE_RANGE as i64).pow(2);
        for i in 0..self.enemies.len() {
            let e = self.enemies[i];
            if e.hp <= 0 {
                continue;
            }
            // Nearest living ship; ties go to the lower handle.
            let (handle, ship_pos, ship_vel, d2) = living
                .iter()
                .map(|&(h, p, v)| (h, p, v, p.dist_squared(e.pos)))
                .min_by_key(|&(h, _, _, d2)| (d2, h))
                .unwrap();
            if d2 > recycle2 {
                let pos = self.fissure_point();
                let en = &mut self.enemies[i];
                en.pos = pos;
                en.vel = FxVec3::ZERO;
                self.events.push(SpaceEvent::Recalled { id: en.id });
                continue;
            }
            let to = ship_pos - e.pos;
            let dist = d2.isqrt() as i32;
            let dashing = e.kind == SpaceEnemyKind::Lancer && self.lancer_step(i, to, dist);
            if !dashing {
                self.steer(i, ship_pos, to, dist, d2);
            }
            if e.kind == SpaceEnemyKind::Brood {
                self.brood_step(i, ship_pos);
            }
            self.affix_step(i, ship_pos, dist);
            // Contact with the ship it chases (a dash hits in `lancer_step`).
            let en = self.enemies[i];
            let reach = (en.radius + SHIP_RADIUS) as i64;
            if !dashing && en.pos.dist_squared(ship_pos) < reach * reach {
                let (id, pos) = (en.id, en.pos);
                if en.kind == SpaceEnemyKind::Bloater {
                    // Sets itself off: the blast swells where it touched.
                    self.enemies[i].hp = 0;
                    self.events.push(SpaceEvent::Killed { id, pos, by: None });
                    self.on_death(i, None);
                    continue;
                } else if en.kind.one_hit() && en.elite.is_none() {
                    // Trash rams the ship and dies doing it.
                    self.enemies[i].hp = 0;
                    self.damage_ship(handle as usize, CONTACT_DAMAGE, id);
                    self.events.push(SpaceEvent::Killed { id, pos, by: None });
                    continue;
                } else {
                    self.hit_ship(handle as usize, TOUCH_DAMAGE, id, i);
                }
            }
            self.enemy_fire(i, ship_pos, ship_vel, dist);
        }
    }

    /// Role steering toward the ship at `ship_pos` (`to` = ship − enemy,
    /// `dist` / `d2` its length): hold-and-orbit, chase with a swarm offset,
    /// or a role's own hold point (gold-ring Warden, Brood).
    fn steer(&mut self, i: usize, ship_pos: FxVec3, to: FxVec3, dist: i32, d2: i64) {
        let e = self.enemies[i];
        let (speed, hold, turn) = e.kind.motion();
        let speed = if e.has(crate::Affix::Swift) {
            speed * (100 + roles::SWIFT_SPEED_PCT) / 100
        } else {
            speed
        };
        let seek = |goal: FxVec3| {
            let d = goal - e.pos;
            if d.length() > m(1) as i64 {
                d.scale_to(speed)
            } else {
                d.mul_div(speed, m(1))
            }
        };
        let desired = if e.windup > 0 && e.kind == SpaceEnemyKind::Lancer {
            // Brakes while it shows its charge line.
            FxVec3::ZERO
        } else if e.kind == SpaceEnemyKind::GoldWarden {
            // Holds the line between the ship and the nearest fissure.
            let fissure = self.nearest_fissure(ship_pos);
            seek(ship_pos + (fissure - ship_pos).scale_to(GOLD_WARDEN_LINE) + e.offset)
        } else if e.kind == SpaceEnemyKind::Brood {
            // Hangs back by the nearest fissure, on the ship's side.
            let fissure = self.nearest_fissure(e.pos);
            seek(fissure + (ship_pos - fissure).scale_to(roles::BROOD_HOLD) + e.offset)
        } else if hold > 0 && dist < hold {
            // Orbit (around +Y through the ship), backing off to `hold`.
            let orbit = FxVec3::new(-to.z, 0, to.x).scale_to(speed * 6 / 10);
            let orbit = if e.offset.x >= 0 { orbit } else { -orbit };
            let back = (hold - dist).min(m(10)) / TICKS;
            orbit - to.scale_to(back)
        } else {
            let spread = SWARMER_SPREAD_RANGE as i64;
            let goal = if d2 > spread * spread {
                ship_pos + e.offset
            } else {
                ship_pos
            };
            (goal - e.pos).scale_to(speed)
        };
        let turn = if e.windup > 0 && e.kind == SpaceEnemyKind::Lancer {
            fx3::rate256(60)
        } else {
            turn
        };
        let en = &mut self.enemies[i];
        en.vel = en.vel.approach(desired, turn);
        en.pos += en.vel;
    }

    /// Enemy `i`'s gun, aimed at a ship at `target` (moving at `target_vel`)
    /// `dist` away.
    fn enemy_fire(&mut self, i: usize, target: FxVec3, target_vel: FxVec3, dist: i32) {
        let e = self.enemies[i];
        let range = match e.kind {
            SpaceEnemyKind::Spitter => SPITTER_RANGE,
            SpaceEnemyKind::Hunter => HUNTER_RANGE,
            SpaceEnemyKind::GoldWarden => GOLD_WARDEN_RANGE,
            _ => return,
        };
        if e.shot_cd > 0 {
            self.enemies[i].shot_cd -= 1;
            return;
        }
        if dist >= range {
            return;
        }
        let aim = target - e.pos;
        let (cd, burst_left, shots) = match e.kind {
            SpaceEnemyKind::Spitter => {
                self.shoot(
                    e.id,
                    e.pos,
                    aim.scale_to(SPITTER_SHOT_SPEED),
                    SPITTER_SHOT_DAMAGE,
                );
                let (lo, hi) = SPITTER_COOLDOWN;
                (self.rng.range(lo, hi) as u16, 0, 1)
            }
            SpaceEnemyKind::Hunter => {
                // Leads the ship by half its flight time (the prototype's).
                let lead = aim.scale_to(HUNTER_SHOT_SPEED) + target_vel.mul_div(1, 2);
                self.shoot(
                    e.id,
                    e.pos,
                    lead.scale_to(HUNTER_SHOT_SPEED),
                    HUNTER_SHOT_DAMAGE,
                );
                let left = if e.burst_left == 0 {
                    HUNTER_BURST - 1
                } else {
                    e.burst_left - 1
                };
                let cd = if left > 0 {
                    HUNTER_BURST_GAP
                } else {
                    HUNTER_COOLDOWN
                };
                (cd, left, 1)
            }
            SpaceEnemyKind::GoldWarden => {
                let dir = aim.scale_to(1024);
                for _ in 0..GOLD_WARDEN_PELLETS {
                    let d = dir
                        + random_offset(&mut self.rng, (GOLD_WARDEN_SPREAD, GOLD_WARDEN_SPREAD));
                    self.shoot(
                        e.id,
                        e.pos,
                        d.scale_to(GOLD_WARDEN_SHOT_SPEED),
                        GOLD_WARDEN_SHOT_DAMAGE,
                    );
                }
                (GOLD_WARDEN_COOLDOWN, 0, GOLD_WARDEN_PELLETS as u8)
            }
            _ => unreachable!(),
        };
        let en = &mut self.enemies[i];
        en.shot_cd = cd;
        en.burst_left = burst_left;
        self.events.push(SpaceEvent::ShotFired {
            enemy: e.id,
            pos: e.pos,
            shots,
        });
    }

    fn shoot(&mut self, from: u32, pos: FxVec3, vel: FxVec3, damage: i32) {
        let id = self.next_shot_id;
        self.next_shot_id += 1;
        self.shots.push(EnemyShot {
            id,
            from,
            pos,
            vel,
            damage,
            life: SHOT_LIFE,
            chill: self
                .enemy_index(from)
                .is_some_and(|i| self.enemies[i].has(crate::Affix::Chilling)),
        });
    }

    /// Enemy shots fly straight; a swept test against every living ship
    /// (few ships: brute force), in (shot ID, handle) order.
    fn shots_phase(&mut self) {
        let reach = SHOT_HIT_RADIUS as i64 * SHOT_HIT_RADIUS as i64;
        for k in 0..self.shots.len() {
            let shot = self.shots[k];
            let next = shot.pos + shot.vel;
            let mut life = shot.life - 1;
            for h in 0..self.ships.len() {
                let ship = self.ships[h];
                if ship.down() {
                    continue;
                }
                if fx3::seg_dist_squared(shot.pos, next, ship.pos) < reach {
                    if self.damage_ship(h, shot.damage, shot.id) && shot.chill {
                        self.ships[h].chill = roles::CHILL_DURATION;
                    }
                    life = 0;
                    break;
                }
            }
            let s = &mut self.shots[k];
            s.pos = next;
            s.life = life;
        }
    }

    fn weapons_phase(&mut self, inputs: &[NetInput], scratch: &mut Scratch) {
        // Inbound missiles per enemy index, over every player's missiles, so
        // two ships don't both overkill the same trash.
        scratch.inbound.clear();
        scratch.inbound.resize(self.enemies.len(), 0);
        for mis in &self.missiles {
            if let Some(i) = self.enemy_index(mis.target) {
                scratch.inbound[i] = scratch.inbound[i].saturating_add(1);
            }
        }
        for s in 0..self.ships.len() {
            let ship = self.ships[s];
            let input = inputs
                .get(ship.handle as usize)
                .copied()
                .unwrap_or_default();
            let pressed = input.buttons & !ship.prev_buttons;
            if ship.down() {
                continue;
            }
            // Radial burst: edge-triggered, cooldown in ticks.
            self.ships[s].burst_cd = ship.burst_cd.saturating_sub(1);
            if pressed & INPUT_BURST != 0 && self.ships[s].burst_cd == 0 {
                self.ships[s].burst_cd = BURST_COOLDOWN;
                self.events.push(SpaceEvent::BurstFired {
                    ship: ship.handle,
                    pos: ship.pos,
                });
                self.sphere_query(scratch, ship.pos, BURST_RADIUS);
                for q in 0..scratch.query.len() {
                    let i = scratch.query[q] as usize;
                    let e = self.enemies[i];
                    let d = e.pos - ship.pos;
                    let reach = (BURST_RADIUS + e.radius) as i64;
                    if e.hp > 0 && d.length_squared() < reach * reach {
                        self.enemies[i].vel += d.scale_to(BURST_PUSH);
                        self.hurt(i, e.kind.burst_damage(), Some(ship.handle));
                    }
                }
            }
            // Missile batches while fire is held.
            let batch_cd = ship.batch_cd.saturating_sub(1);
            self.ships[s].batch_cd = batch_cd;
            if input.pressed(INPUT_FIRE) && batch_cd == 0 {
                let cands = self.lock_candidates(&ship);
                let targets = pick_batch(&cands, &mut scratch.inbound, MISSILES_PER_BATCH);
                if !targets.is_empty() {
                    // Cooldown starts only once something launched.
                    self.ships[s].batch_cd = BATCH_INTERVAL;
                    self.launch(s, &targets);
                }
            }
        }
    }

    /// Candidate enemy indices for a sphere test at `at` of `radius`:
    /// grid-sized enemies from the grid (ascending), then the big ones
    /// (ascending). Each index appears once; callers do the exact test.
    fn sphere_query(&self, scratch: &mut Scratch, at: FxVec3, radius: i32) {
        scratch
            .grid
            .query(at, radius + GRID_RADIUS, &mut scratch.query);
        let enemies = &self.enemies;
        scratch
            .query
            .retain(|&i| enemies[i as usize].radius <= GRID_RADIUS);
        scratch.query.extend_from_slice(&scratch.big);
    }

    /// Living enemies inside the ship's lock cone and range, in index order.
    fn lock_candidates(&self, ship: &SpaceShip) -> Vec<Candidate> {
        let eye = ship.eye();
        let (fwd, _, _) = ship.basis();
        let range2 = (LOCK_RANGE as i64).pow(2);
        self.enemies
            .iter()
            .enumerate()
            .filter(|(_, e)| e.hp > 0)
            .filter_map(|(i, e)| {
                let d = e.pos - eye;
                let d2 = d.length_squared();
                let dot = d.dot(fwd); // |d| cos θ, Q16
                if d2 >= range2 || dot <= 0 {
                    return None;
                }
                let lhs = dot as i128 * dot as i128;
                let rhs = LOCK_CONE_COS2_Q16 as i128 * d2 as i128 * (1i128 << 16);
                (lhs >= rhs).then(|| Candidate {
                    index: i as u32,
                    cos_key: (dot << 14) / d.length().max(1),
                    priority: e.priority(),
                    one_hit: e.one_hit(),
                    hp: e.hp,
                })
            })
            .collect()
    }

    fn launch(&mut self, s: usize, targets: &[u32]) {
        let ship = self.ships[s];
        let (fwd, right, up) = ship.basis();
        let origin = ship.pos + along(up, dm(1) + dm(1) / 2) + along(fwd, m(1));
        let n = targets.len() as i32;
        for (i, &t) in targets.iter().enumerate() {
            // Fan: a ring around the nose, alternating wide / narrow.
            let a = i as i32 * trig3::TURN / n + self.rng.range(-1043, 1043);
            let side = right.mul_q16(trig3::cos(a)) + up.mul_q16(trig3::sin(a));
            let side = side.mul_q16(if i % 2 == 0 { 72_090 } else { 39_322 });
            let dir = fwd.mul_q16(52_429) + side;
            self.missiles.push(Missile {
                owner: ship.handle,
                target: self.enemies[t as usize].id,
                pos: origin,
                vel: dir.scale_to(MISSILE_LAUNCH_SPEED),
                life: MISSILE_LIFE,
            });
        }
        let sh = &mut self.ships[s];
        sh.missiles_fired += targets.len() as u32;
        self.events.push(SpaceEvent::BatchLaunched {
            ship: ship.handle,
            missiles: targets.len() as u8,
        });
    }

    fn missiles_phase(&mut self, scratch: &mut Scratch) {
        scratch.impacts.clear();
        for k in 0..self.missiles.len() {
            let mis = self.missiles[k];
            let target = self
                .enemy_index(mis.target)
                .filter(|&i| self.enemies[i].hp > 0);
            let mut vel = mis.vel;
            if let Some(i) = target {
                let to = self.enemies[i].pos - mis.pos;
                vel = vel.approach(to.scale_to(MISSILE_SPEED), MISSILE_TURN);
            }
            let next = mis.pos + vel;
            let mut life = mis.life - 1;
            if let Some(i) = target {
                let e = self.enemies[i];
                let reach = (e.radius + MISSILE_HIT_PAD) as i64;
                if fx3::seg_dist_squared(mis.pos, next, e.pos) < reach * reach {
                    scratch.impacts.push((e.pos, i as u32, mis.owner));
                    life = 0;
                }
            }
            let m = &mut self.missiles[k];
            m.vel = vel;
            m.pos = next;
            m.life = life;
        }
        // Impacts in missile order; each: the direct hit, then the splash in
        // enemy index order (grid-sized first, then the big ones).
        for n in 0..scratch.impacts.len() {
            let (at, target, owner) = scratch.impacts[n];
            self.events.push(SpaceEvent::Impact {
                pos: at,
                target: self.enemies[target as usize].id,
                owner,
            });
            self.hurt(target as usize, MISSILE_DAMAGE, Some(owner));
            self.sphere_query(scratch, at, SPLASH_RADIUS);
            for q in 0..scratch.query.len() {
                let i = scratch.query[q] as usize;
                let e = self.enemies[i];
                let reach = (SPLASH_RADIUS + e.radius) as i64;
                if i as u32 != target && e.hp > 0 && e.pos.dist_squared(at) < reach * reach {
                    self.hurt(i, SPLASH_DAMAGE, Some(owner));
                }
            }
        }
    }

    /// Damage enemy `i`; returns whether this killed it.
    fn hurt(&mut self, i: usize, damage: i32, by: Option<u8>) -> bool {
        let e = &mut self.enemies[i];
        if e.hp <= 0 {
            return false;
        }
        // A Warden's / Warding shield halves the damage (rounded up) and
        // keeps trash from dying to any hit.
        e.hp -= if e.one_hit() {
            e.hp
        } else if e.shield_by != 0 {
            (damage + 1) / 2
        } else {
            damage
        };
        if e.hp > 0 {
            return false;
        }
        let (id, pos, goal) = (e.id, e.pos, e.kind.goal_target());
        self.kills += 1;
        if goal {
            self.mission.destroyed = self.mission.destroyed.saturating_add(1);
        }
        if let Some(h) = by {
            self.ships[h as usize].kills += 1;
        }
        self.events.push(SpaceEvent::Killed { id, pos, by });
        self.on_death(i, by);
        true
    }

    fn fissure_point(&mut self) -> FxVec3 {
        let f = self.fissures[self.rng.range(0, self.fissures.len() as i32 - 1) as usize];
        f + random_offset(&mut self.rng, FISSURE_SPREAD)
    }

    /// The fissure nearest `p` (ties: the lower index).
    fn nearest_fissure(&self, p: FxVec3) -> FxVec3 {
        *self
            .fissures
            .iter()
            .min_by_key(|f| f.dist_squared(p))
            .unwrap()
    }

    /// Add an enemy of `kind` at `pos`, heading `vel`, with the next ID
    /// (an elite when `elite` is set).
    fn spawn(&mut self, kind: SpaceEnemyKind, pos: FxVec3, vel: FxVec3, elite: Option<SpaceElite>) {
        let offset = if kind == SpaceEnemyKind::GoldWarden {
            FxVec3::ZERO
        } else {
            random_offset(&mut self.rng, SWARMER_OFFSET)
        };
        let (lo, hi) = FIRST_SHOT;
        let shot_cd = self.rng.range(lo, hi) as u16;
        let id = self.next_enemy_id;
        self.next_enemy_id += 1;
        self.enemies.push(SpaceEnemy {
            vel,
            offset,
            shot_cd,
            ..SpaceEnemy::new(id, kind, pos, elite)
        });
    }

    /// The next pack's size, rolled in the profile's `pack_size`.
    fn roll_pack(&mut self) -> u8 {
        let (lo, hi) = self.params.density.pack_size;
        let (lo, hi) = (lo.min(hi), hi.max(lo));
        self.rng.range(lo as i32, hi as i32) as u8
    }

    /// The density director (plan § 4): credit builds at `spawn_rate`;
    /// once it covers the next pack, the pack comes out of one place (a
    /// fissure, or a flank point near one ship) as far as the ramped cap
    /// allows. Far trash is recycled in the enemy phase, not here.
    fn spawn_phase(&mut self) {
        let living: Vec<FxVec3> = self
            .ships
            .iter()
            .filter(|s| !s.down())
            .map(|s| s.pos)
            .collect();
        if living.is_empty() {
            return;
        }
        let d = self.params.density;
        let cost = DensityProfile::pack_cost(self.director.next_pack);
        self.director.credit = (self.director.credit + d.spawn_rate).min(cost);
        if self.director.credit < cost {
            return;
        }
        // Goal targets don't count against the trash cap.
        let alive = self.trash_alive();
        let room = (d.cap_at(self.frame) as usize).saturating_sub(alive);
        if room == 0 {
            // Full: the pack waits (credit stays at one pack) for room.
            return;
        }
        let n = room.min(self.director.next_pack as usize).min(SPAWN_BUDGET);
        self.director.credit = 0;
        self.director.pulses += 1;
        self.director.next_pack = self.roll_pack();
        // A flank pack shares one centre near one ship.
        let flank = if self.rng.range(0, 99) < d.front_share as i32 {
            None
        } else {
            let ship = living[self.rng.range(0, living.len() as i32 - 1) as usize];
            Some(ship + random_offset(&mut self.rng, d.flank_range))
        };
        let kinds = self.roll_pack_kinds(n);
        // The pack's leader (its role, else its first Spitter, else its
        // first enemy) is an elite `elite_pct`% of the time.
        let leader = (d.elite_pct > 0 && self.rng.range(0, 99) < d.elite_pct as i32).then(|| {
            kinds
                .iter()
                .position(|k| !k.one_hit())
                .or_else(|| kinds.iter().position(|&k| k == SpaceEnemyKind::Spitter))
                .unwrap_or(0)
        });
        for (k, kind) in kinds.into_iter().enumerate() {
            let pos = match flank {
                None => self.fissure_point(),
                Some(c) => c + random_offset(&mut self.rng, density::FLANK_PACK_SPREAD),
            };
            let toward = living
                .iter()
                .copied()
                .min_by_key(|p| p.dist_squared(pos))
                .unwrap();
            let elite = (leader == Some(k)).then(|| self.roll_elite(kind, d.elite_affixes));
            self.spawn(kind, pos, (toward - pos).scale_to(mps(20)), elite);
        }
    }

    /// A pack of `n`: one role enemy first `role_pct`% of the time (picked
    /// evenly among the profile's `roles`), the rest Spitters
    /// (`shooter_pct`%) and Swarmers.
    fn roll_pack_kinds(&mut self, n: usize) -> Vec<SpaceEnemyKind> {
        let d = self.params.density;
        let mut kinds = Vec::with_capacity(n);
        let unlocked: Vec<SpaceEnemyKind> = roles::PACK_ROLES
            .iter()
            .filter(|&&(bit, _)| d.roles & bit != 0)
            .map(|&(_, k)| k)
            .collect();
        if n > 0
            && d.role_pct > 0
            && !unlocked.is_empty()
            && self.rng.range(0, 99) < d.role_pct as i32
        {
            kinds.push(unlocked[self.rng.range(0, unlocked.len() as i32 - 1) as usize]);
        }
        while kinds.len() < n {
            kinds.push(if self.rng.range(0, 99) < d.shooter_pct as i32 {
                SpaceEnemyKind::Spitter
            } else {
                SpaceEnemyKind::Swarmer
            });
        }
        kinds
    }

    /// Success once the goal is met; failure once every ship is down
    /// (success wins a tie). Either freezes the world from the next step.
    fn check_end(&mut self) {
        let won = match self.mission.goal {
            SpaceGoal::None => false,
            SpaceGoal::DestroyPriority { total } => self.mission.destroyed >= total,
        };
        let status = if won {
            crate::MissionStatus::Success
        } else if self.ships.iter().all(|s| s.down()) {
            crate::MissionStatus::Failed
        } else {
            return;
        };
        self.mission.status = status;
        self.mission.end_frame = self.frame;
        self.events.push(SpaceEvent::MissionEnded { success: won });
    }
}

/// A random direction (rejection-sampled integer point in a cube) scaled to
/// a random length in `range`.
pub fn random_offset(rng: &mut SimRng, range: (i32, i32)) -> FxVec3 {
    loop {
        let v = FxVec3::new(
            rng.range(-1024, 1024),
            rng.range(-1024, 1024),
            rng.range(-1024, 1024),
        );
        let l2 = v.length_squared();
        if l2 > 10_486 && l2 <= 1 << 20 {
            return v.scale_to(rng.range(range.0, range.1));
        }
    }
}

/// One enemy inside a ship's lock cone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// Enemy index in `SpaceState::enemies`.
    pub index: u32,
    /// cos(angle to the crosshair), scaled: bigger = nearer the crosshair.
    pub cos_key: i64,
    pub priority: bool,
    pub one_hit: bool,
    pub hp: i32,
}

/// The next batch missile's target (the prototype's `pick_target`): the
/// candidate with the fewest missiles already inbound, priority targets
/// first among equals, then nearest the crosshair, then lowest index.
/// Candidates whose inbound missiles already kill them are skipped.
pub fn pick_target(cands: &[Candidate], inbound: &[u16]) -> Option<u32> {
    cands
        .iter()
        .filter(|c| {
            let n = inbound[c.index as usize] as i32;
            if c.one_hit {
                n == 0
            } else {
                n * MISSILE_DAMAGE < c.hp
            }
        })
        .min_by_key(|c| {
            (
                inbound[c.index as usize],
                !c.priority,
                core::cmp::Reverse(c.cos_key),
                c.index,
            )
        })
        .map(|c| c.index)
}

/// Targets for one batch of up to `n` missiles: repeated [`pick_target`],
/// so a batch spreads over as many enemies as the cone holds before any gets
/// a second missile. Missiles nobody needs are not launched.
pub fn pick_batch(cands: &[Candidate], inbound: &mut [u16], n: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let Some(t) = pick_target(cands, inbound) else {
            break;
        };
        inbound[t as usize] += 1;
        out.push(t);
    }
    out
}

/// Scripted pilots for the benchmark, tests and headless runs: each ship
/// faces the fissure (-Z) with a sweeping aim, cycles through thrust keys,
/// holds fire most of the time and bursts / dashes now and then. A pure
/// function of `(frame, handle)`.
pub fn scripted_inputs(frame: u32, players: usize) -> Vec<NetInput> {
    (0..players as u32)
        .map(|h| {
            let t = frame + h * 97;
            let yaw = ((t * 37) % 12_000) as i32 - 6_000;
            let pitch = ((t * 23) % 4_000) as i32 - 2_000;
            let keys = [INPUT_UP, INPUT_LEFT, INPUT_RIGHT, INPUT_ASCEND, INPUT_DOWN];
            let mut buttons = keys[(t / 70) as usize % keys.len()];
            if t % 150 < 115 {
                buttons |= INPUT_FIRE;
            }
            if t.is_multiple_of(200) {
                buttons |= INPUT_BURST;
            }
            if t % 190 == 5 {
                buttons |= INPUT_DASH;
            }
            NetInput {
                buttons,
                aim_yaw: yaw as u16,
                aim_pitch: pitch as i16,
                ..Default::default()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
