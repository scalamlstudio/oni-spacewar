//! M5 (design/BATTLE_3D_PLAN.md § 7): the 2D roster's roles and elites in
//! 3D (design/BATTLE.md § Enemy roles, § Elite affixes).
//!
//! - **Lancer** stops, locks a direction (its charge line, `windup`), then
//!   dashes along it; each ship it runs through is hit once per dash.
//! - **Bloater** dies into a [`Blast`]: a sphere that swells for
//!   `BLOATER_FUSE`, then hurts ships and enemies inside (chains into packs).
//!   Touching a ship sets it off too.
//! - **Brood** hangs back between its fissure and the ship; its sac pulses
//!   (`windup`) before it releases Swarmers.
//! - **Warden** keeps away from the ship and shields every non-Warden ally
//!   inside its sphere (half damage, rounded up; `shield_by` = its ID, the
//!   client draws the tether).
//! - **Elites** ([`SpaceElite`]) lead a pack: `ELITE_HP_MULT`× HP,
//!   `ELITE_SIZE_PCT`% size, a name and 1–2 affixes from [`Affix`]: Swift,
//!   Volatile (blast on death), Warding (shield pulse on itself and allies),
//!   Blinking (a mark beside the ship, then a jump to it), Splitting (two
//!   copies on death), Scorching (burning [`ScorchPatch`] spheres behind it)
//!   and Chilling (its hits slow the ship).
//!
//! The numbers are the 2D design's starting points converted to metres
//! (~0.13 m per 2D px for sizes, the 3D Swarmer's pace for speeds) and to the
//! 3D hull (×10): engine defaults Wei tunes by name.

use super::*;
use crate::Affix;

// ---- tuning ----------------------------------------------------------------

/// Lancer (charger): 2 missiles.
pub const LANCER_HP: i32 = 60;
pub const LANCER_SPEED: i32 = mps(40);
pub const LANCER_TURN: i32 = fx3::rate256(16);
pub const LANCER_RADIUS: i32 = dm(16);
/// It starts its wind-up once the ship is this close.
pub const LANCER_CHARGE_RANGE: i32 = m(120);
/// The charge line shows this long before the dash (0.7 s); the direction
/// is locked when the wind-up starts.
pub const LANCER_WINDUP: u16 = 42;
/// The dash: `LANCER_DASH_DISTANCE` over `LANCER_DASH_TICKS` (0.4 s).
pub const LANCER_DASH_DISTANCE: i32 = m(160);
pub const LANCER_DASH_TICKS: u16 = 24;
pub const LANCER_DASH_SPEED: i32 = LANCER_DASH_DISTANCE / LANCER_DASH_TICKS as i32;
/// Damage to each ship it runs through (once per dash).
pub const LANCER_DASH_DAMAGE: i32 = 120;
/// After a dash, before it can wind up again (2.5 s).
pub const LANCER_RECOVER: u16 = 150;
/// A fresh Lancer's first charge waits this long.
pub const LANCER_FIRST_CHARGE: u16 = 60;

/// Bloater (death-bomber): slow, 2 missiles.
pub const BLOATER_HP: i32 = 60;
pub const BLOATER_SPEED: i32 = mps(25);
pub const BLOATER_TURN: i32 = fx3::rate256(10);
pub const BLOATER_RADIUS: i32 = dm(21);
/// The blast swells this long before it bursts (1 s).
pub const BLOATER_FUSE: u16 = 60;
pub const BLOATER_BLAST_RADIUS: i32 = m(12);
pub const BLOATER_BLAST_DAMAGE: i32 = 140;
/// Enough to kill any trash or role caught in it.
pub const BLOATER_BLAST_ENEMY_DAMAGE: i32 = 300;

/// Brood (summoner): hangs back, 4 missiles.
pub const BROOD_HP: i32 = 120;
pub const BROOD_SPEED: i32 = mps(15);
pub const BROOD_TURN: i32 = fx3::rate256(8);
pub const BROOD_RADIUS: i32 = dm(26);
/// It holds this far out from the nearest fissure, toward the ship.
pub const BROOD_HOLD: i32 = m(60);
pub const BROOD_SWARMERS: usize = 3;
/// Between releases (6 s), its sac pulse (1 s) and the first release (3 s).
pub const BROOD_INTERVAL: u16 = 360;
pub const BROOD_WINDUP: u16 = 60;
pub const BROOD_FIRST_RELEASE: u16 = 180;
/// Released Swarmers appear this far from its centre.
pub const BROOD_RELEASE_RING: i32 = m(4);

/// Warden (buffer): keeps away from the ship, 3 missiles.
pub const WARDEN_HP: i32 = 90;
pub const WARDEN_SPEED: i32 = mps(35);
pub const WARDEN_TURN: i32 = fx3::rate256(14);
pub const WARDEN_RADIUS: i32 = dm(20);
/// Every non-Warden ally inside this sphere takes half damage.
pub const WARDEN_SHIELD_RANGE: i32 = m(16);
/// It backs off (and orbits) when a ship is closer than this.
pub const WARDEN_KEEP_AWAY: i32 = m(90);

/// Elites: HP × `ELITE_HP_MULT` (trash kinds from `ELITE_TRASH_HP`, the
/// prototype's 6 HP elite), size `ELITE_SIZE_PCT`%.
pub const ELITE_HP_MULT: i32 = 4;
pub const ELITE_TRASH_HP: i32 = 15;
pub const ELITE_SIZE_PCT: i32 = 140;
/// Swift: +40% speed.
pub const SWIFT_SPEED_PCT: i32 = 40;
/// Warding: every `WARDING_INTERVAL` it shields itself and allies within
/// `WARDING_RANGE` for `WARDING_DURATION` (half damage).
pub const WARDING_FIRST: u16 = 120;
pub const WARDING_INTERVAL: u16 = 300;
pub const WARDING_DURATION: u16 = 120;
pub const WARDING_RANGE: i32 = m(20);
/// Blinking: with a ship within `BLINK_RANGE` it marks a spot `BLINK_GAP`
/// off the ship's surface (on its own side) and lands there `BLINK_MARK`
/// later; then waits `BLINK_INTERVAL`.
pub const BLINK_FIRST: u16 = 120;
pub const BLINK_INTERVAL: u16 = 300;
pub const BLINK_MARK: u16 = 30;
pub const BLINK_RANGE: i32 = m(90);
pub const BLINK_GAP: i32 = m(3);
/// Splitting: `SPLIT_COPIES` normal copies, `SPLIT_OFFSET` from where it died.
pub const SPLIT_COPIES: usize = 2;
pub const SPLIT_OFFSET: i32 = dm(26);
/// Scorching: a burning sphere every `SCORCH_DROP_INTERVAL` that burns for
/// `SCORCH_LIFETIME`; a ship inside any takes `SCORCH_DAMAGE` every
/// `SCORCH_TICK`.
pub const SCORCH_DROP_INTERVAL: u16 = 30;
pub const SCORCH_LIFETIME: u16 = 180;
pub const SCORCH_RADIUS: i32 = dm(34);
pub const SCORCH_DAMAGE: i32 = 20;
pub const SCORCH_TICK: u32 = 30;
/// Chilling: a hit slows the ship to `CHILL_SPEED_PCT`% for `CHILL_DURATION`.
pub const CHILL_DURATION: u16 = 90;
pub const CHILL_SPEED_PCT: i32 = 60;

/// Role bits for [`DensityProfile::roles`].
pub const ROLE_LANCER: u8 = 1;
pub const ROLE_BLOATER: u8 = 2;
pub const ROLE_WARDEN: u8 = 4;
pub const ROLE_BROOD: u8 = 8;
pub const ALL_ROLES: u8 = ROLE_LANCER | ROLE_BLOATER | ROLE_WARDEN | ROLE_BROOD;
/// The pack roles in unlock order (2D: Lancer, Bloater, Warden, Brood).
pub const PACK_ROLES: [(u8, SpaceEnemyKind); 4] = [
    (ROLE_LANCER, SpaceEnemyKind::Lancer),
    (ROLE_BLOATER, SpaceEnemyKind::Bloater),
    (ROLE_WARDEN, SpaceEnemyKind::Warden),
    (ROLE_BROOD, SpaceEnemyKind::Brood),
];

/// The roster fleet ([`DensityProfile::fleet`]): one of each pack role, then
/// one elite per affix on a kind that can roll it, placed in a line this
/// far ahead of the ships at the start, so a short run (the SyncTest gate,
/// a capture) exercises every role and affix.
pub const FLEET_AHEAD: i32 = m(150);
pub const FLEET_GAP: i32 = m(14);
pub const FLEET_ELITES: [(Affix, SpaceEnemyKind); 7] = [
    (Affix::Swift, SpaceEnemyKind::Lancer),
    (Affix::Volatile, SpaceEnemyKind::Swarmer),
    (Affix::Warding, SpaceEnemyKind::Warden),
    (Affix::Blinking, SpaceEnemyKind::Spitter),
    (Affix::Splitting, SpaceEnemyKind::Bloater),
    (Affix::Scorching, SpaceEnemyKind::Brood),
    (Affix::Chilling, SpaceEnemyKind::Spitter),
];

/// Can a `kind` elite roll `a`? A Bloater already bursts (no Volatile); a
/// Brood or Warden hangs back by design (no Blinking); goal targets are
/// never elites (the 2D `Affix::fits` rule).
pub fn affix_fits(a: Affix, kind: SpaceEnemyKind) -> bool {
    !kind.goal_target()
        && !matches!(
            (a, kind),
            (Affix::Volatile, SpaceEnemyKind::Bloater)
                | (
                    Affix::Blinking,
                    SpaceEnemyKind::Brood | SpaceEnemyKind::Warden
                )
        )
}

// ---- state -----------------------------------------------------------------

/// An elite's affixes, name and affix timers (ticks).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SpaceElite {
    /// Bit per [`Affix`] (`Affix::bit`).
    pub affixes: u8,
    /// Seed of its generated name ([`crate::elite_name`]), from the sim RNG.
    pub name: u32,
    /// Warding: until the next pulse, and ticks left on the current one.
    pub ward_cd: u16,
    pub ward_left: u16,
    /// Blinking: until it can mark again, and ticks left on the mark (it
    /// lands on `mark` when this reaches 0).
    pub blink_cd: u16,
    pub blink: u16,
    pub mark: FxVec3,
    /// Scorching: until the next burning sphere.
    pub scorch_cd: u16,
}

impl SpaceElite {
    pub fn has(&self, a: Affix) -> bool {
        self.affixes & a.bit() != 0
    }
    /// Its affixes in declaration order.
    pub fn affix_list(&self) -> impl Iterator<Item = Affix> {
        Affix::in_mask(self.affixes)
    }
    /// Display name, e.g. "Hexfang the Hollow" (same on every peer).
    pub fn display_name(&self) -> String {
        crate::elite_name(self.name)
    }
}

/// A Bloater's (or Volatile elite's) burst: swells for its fuse, then hurts
/// every ship and enemy inside.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Blast {
    /// Unique (from the enemy ID counter), ascending in `SpaceState::blasts`.
    pub id: u32,
    /// The enemy that burst.
    pub from: u32,
    pub pos: FxVec3,
    pub radius: i32,
    /// Ticks until it bursts.
    pub fuse: u16,
    /// Who killed the Bloater (kills from the blast are theirs).
    pub by: Option<u8>,
}

impl Blast {
    /// 0 when it was set, 1 when it bursts (the client's swelling sphere).
    pub fn progress_256(&self) -> i32 {
        (BLOATER_FUSE.saturating_sub(self.fuse) as i32 * 256) / BLOATER_FUSE as i32
    }
}

/// A Scorching elite's burning sphere.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ScorchPatch {
    /// Unique (from the enemy ID counter), ascending in `SpaceState::patches`.
    pub id: u32,
    pub pos: FxVec3,
    pub ttl: u16,
}

/// An enemy added at the end of the step (Brood releases, Splitting
/// copies), so enemy indices stay valid while a phase runs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Birth {
    pub kind: SpaceEnemyKind,
    pub pos: FxVec3,
    pub vel: FxVec3,
}

// ---- behaviour -------------------------------------------------------------

impl SpaceState {
    /// A fresh elite for a `kind` leader: `count` affixes it can roll,
    /// without replacement, and a name.
    pub(super) fn roll_elite(&mut self, kind: SpaceEnemyKind, count: u8) -> SpaceElite {
        let mut pool: Vec<Affix> = Affix::ALL
            .into_iter()
            .filter(|&a| affix_fits(a, kind))
            .collect();
        let mut affixes = 0u8;
        for _ in 0..count.max(1) {
            if pool.is_empty() {
                break;
            }
            let k = self.rng.range(0, pool.len() as i32 - 1) as usize;
            affixes |= pool.remove(k).bit();
        }
        SpaceElite::with_affixes(affixes, self.rng.next_u32())
    }

    /// Lancer: wind-up (charge line) → dash → recover. Returns `true` while
    /// it is dashing (its motion is the dash, not the role steering).
    pub(super) fn lancer_step(&mut self, i: usize, to_ship: FxVec3, dist: i32) -> bool {
        let e = &mut self.enemies[i];
        if e.dash > 0 {
            let from = e.pos;
            e.vel = along(e.aim, LANCER_DASH_SPEED);
            e.pos += e.vel;
            e.dash -= 1;
            let (to, id, reach) = (e.pos, e.id, (e.radius + SHIP_RADIUS) as i64);
            if e.dash == 0 {
                e.role_cd = LANCER_RECOVER;
                e.vel = e.vel.mul_div(1, 8);
            }
            for h in 0..self.ships.len() {
                let ship = self.ships[h];
                let bit = 1u8 << h;
                if ship.down() || self.enemies[i].dash_hits & bit != 0 {
                    continue;
                }
                if fx3::seg_dist_squared(from, to, ship.pos) < reach * reach {
                    self.enemies[i].dash_hits |= bit;
                    self.hit_ship(h, LANCER_DASH_DAMAGE, id, i);
                }
            }
            return true;
        }
        if e.windup > 0 {
            e.windup -= 1;
            if e.windup == 0 {
                e.dash = LANCER_DASH_TICKS;
                e.dash_hits = 0;
            }
            return false;
        }
        e.role_cd = e.role_cd.saturating_sub(1);
        if e.role_cd == 0 && dist < LANCER_CHARGE_RANGE {
            e.windup = LANCER_WINDUP;
            e.aim = to_ship.scale_to(1 << 16);
        }
        false
    }

    /// Brood: counts down, pulses its sac, then releases Swarmers toward
    /// `ship` (as many as the trash cap has room for).
    pub(super) fn brood_step(&mut self, i: usize, ship: FxVec3) {
        let e = &mut self.enemies[i];
        if e.windup > 0 {
            e.windup -= 1;
            if e.windup > 0 {
                return;
            }
            e.role_cd = BROOD_INTERVAL;
            let (id, pos) = (e.id, e.pos);
            let alive = self.trash_alive() + self.births.len();
            let room = (self.params.density.cap_at(self.frame) as usize).saturating_sub(alive);
            let n = room.min(BROOD_SWARMERS);
            for _ in 0..n {
                let p =
                    pos + random_offset(&mut self.rng, (BROOD_RELEASE_RING, BROOD_RELEASE_RING));
                self.births.push(Birth {
                    kind: SpaceEnemyKind::Swarmer,
                    pos: p,
                    vel: (ship - p).scale_to(mps(20)),
                });
            }
            self.events.push(SpaceEvent::BroodReleased {
                id,
                pos,
                count: n as u8,
            });
        } else if e.role_cd > 0 {
            e.role_cd -= 1;
        } else {
            e.windup = BROOD_WINDUP;
        }
    }

    /// An elite's per-tick affixes (Warding pulse, Blinking mark and jump,
    /// Scorching drops), with the nearest living ship at `ship`, `dist` away.
    pub(super) fn affix_step(&mut self, i: usize, ship: FxVec3, dist: i32) {
        let Some(mut el) = self.enemies[i].elite else {
            return;
        };
        let (id, pos, radius) = (
            self.enemies[i].id,
            self.enemies[i].pos,
            self.enemies[i].radius,
        );
        if el.has(Affix::Warding) {
            el.ward_left = el.ward_left.saturating_sub(1);
            if el.ward_cd > 0 {
                el.ward_cd -= 1;
            } else {
                el.ward_cd = WARDING_INTERVAL;
                el.ward_left = WARDING_DURATION;
                self.events.push(SpaceEvent::WardPulse { id, pos });
            }
        }
        if el.has(Affix::Blinking) {
            if el.blink > 0 {
                el.blink -= 1;
                if el.blink == 0 {
                    let e = &mut self.enemies[i];
                    e.pos = el.mark;
                    e.vel = FxVec3::ZERO;
                    self.events.push(SpaceEvent::Blinked { id, pos: el.mark });
                }
            } else if el.blink_cd > 0 {
                el.blink_cd -= 1;
            } else if dist < BLINK_RANGE {
                let side = (pos - ship).scale_to(SHIP_RADIUS + radius + BLINK_GAP);
                el.mark = ship + side;
                el.blink = BLINK_MARK;
                el.blink_cd = BLINK_INTERVAL;
            }
        }
        if el.has(Affix::Scorching) {
            if el.scorch_cd > 0 {
                el.scorch_cd -= 1;
            } else {
                el.scorch_cd = SCORCH_DROP_INTERVAL;
                let pid = self.next_enemy_id;
                self.next_enemy_id += 1;
                self.patches.push(ScorchPatch {
                    id: pid,
                    pos: self.enemies[i].pos,
                    ttl: SCORCH_LIFETIME,
                });
            }
        }
        self.enemies[i].elite = Some(el);
    }

    /// Hull damage to ship `h` from enemy `i` (contact, dash or its shot's
    /// `source`): a Chilling elite's hit also slows the ship.
    pub(super) fn hit_ship(&mut self, h: usize, damage: i32, source: u32, i: usize) {
        let chill = self.enemies[i]
            .elite
            .is_some_and(|el| el.has(Affix::Chilling));
        if self.damage_ship(h, damage, source) && chill {
            self.ships[h].chill = CHILL_DURATION;
        }
    }

    /// Wardens and pulsing Warding elites shield the allies around them for
    /// this tick (`shield_by`, lowest shielder ID first). Needs the grid.
    pub(super) fn shield_phase(&mut self, scratch: &mut Scratch) {
        for e in &mut self.enemies {
            e.shield_by = 0;
        }
        for i in 0..self.enemies.len() {
            let e = self.enemies[i];
            if e.hp <= 0 {
                continue;
            }
            let warden = e.kind == SpaceEnemyKind::Warden;
            let range = if warden {
                WARDEN_SHIELD_RANGE
            } else if e.elite.is_some_and(|el| el.ward_left > 0) {
                WARDING_RANGE
            } else {
                continue;
            };
            self.sphere_query(scratch, e.pos, range);
            for q in 0..scratch.query.len() {
                let j = scratch.query[q] as usize;
                let a = self.enemies[j];
                if a.hp <= 0 || a.shield_by != 0 {
                    continue;
                }
                // A Warden shields others, never itself or another Warden;
                // Warding shields itself too.
                if warden && a.kind == SpaceEnemyKind::Warden {
                    continue;
                }
                let reach = (range + a.radius) as i64;
                if a.pos.dist_squared(e.pos) < reach * reach {
                    self.enemies[j].shield_by = e.id;
                }
            }
        }
    }

    /// What enemy `i` leaves when it dies: a blast (Bloater, Volatile) and
    /// copies (Splitting).
    pub(super) fn on_death(&mut self, i: usize, by: Option<u8>) {
        let e = self.enemies[i];
        let volatile = e.elite.is_some_and(|el| el.has(Affix::Volatile));
        if e.kind == SpaceEnemyKind::Bloater || volatile {
            let id = self.next_enemy_id;
            self.next_enemy_id += 1;
            self.blasts.push(Blast {
                id,
                from: e.id,
                pos: e.pos,
                radius: BLOATER_BLAST_RADIUS,
                fuse: BLOATER_FUSE,
                by,
            });
        }
        if e.elite.is_some_and(|el| el.has(Affix::Splitting)) {
            for _ in 0..SPLIT_COPIES {
                let pos = e.pos + random_offset(&mut self.rng, (SPLIT_OFFSET, SPLIT_OFFSET));
                self.births.push(Birth {
                    kind: e.kind,
                    pos,
                    vel: e.vel,
                });
            }
        }
    }

    /// Blasts burn their fuse and burst; burning spheres age and scorch the
    /// ships inside every `SCORCH_TICK`. Runs after the missiles, on this
    /// tick's grid.
    pub(super) fn hazards_phase(&mut self, scratch: &mut Scratch) {
        let n = self.blasts.len();
        for k in 0..n {
            self.blasts[k].fuse -= 1;
            let b = self.blasts[k];
            if b.fuse > 0 {
                continue;
            }
            self.events.push(SpaceEvent::BlastBurst {
                id: b.id,
                pos: b.pos,
                radius: b.radius,
            });
            for h in 0..self.ships.len() {
                let reach = (b.radius + SHIP_RADIUS) as i64;
                if self.ships[h].pos.dist_squared(b.pos) < reach * reach {
                    self.damage_ship(h, BLOATER_BLAST_DAMAGE, b.id);
                }
            }
            self.sphere_query(scratch, b.pos, b.radius);
            for q in 0..scratch.query.len() {
                let j = scratch.query[q] as usize;
                let e = self.enemies[j];
                let reach = (b.radius + e.radius) as i64;
                if e.hp > 0 && e.pos.dist_squared(b.pos) < reach * reach {
                    self.hurt(j, BLOATER_BLAST_ENEMY_DAMAGE, b.by);
                }
            }
        }
        // Blasts set by this tick's chain keep their full fuse.
        self.blasts.retain(|b| b.fuse > 0);

        for p in &mut self.patches {
            p.ttl -= 1;
        }
        if self.frame.is_multiple_of(SCORCH_TICK) && !self.patches.is_empty() {
            let reach = (SCORCH_RADIUS + SHIP_RADIUS) as i64;
            for h in 0..self.ships.len() {
                let at = self.ships[h].pos;
                if let Some(p) = self
                    .patches
                    .iter()
                    .find(|p| p.ttl > 0 && p.pos.dist_squared(at) < reach * reach)
                {
                    let id = p.id;
                    self.damage_ship(h, SCORCH_DAMAGE, id);
                }
            }
        }
        self.patches.retain(|p| p.ttl > 0);
    }

    /// Add the step's births (in the order they were made), non-elite.
    pub(super) fn births_phase(&mut self) {
        for b in core::mem::take(&mut self.births) {
            self.spawn(b.kind, b.pos, b.vel, None);
        }
    }

    /// The roster fleet ([`DensityProfile::fleet`]): one of each pack role,
    /// then one elite per affix, in a line ahead of the ships.
    pub(super) fn place_fleet(&mut self) {
        let roles = PACK_ROLES.iter().map(|&(_, k)| (k, None));
        let elites = FLEET_ELITES.iter().map(|&(a, k)| (k, Some(a.bit())));
        let all: Vec<_> = roles.chain(elites).collect();
        let n = all.len() as i32;
        for (k, (kind, affixes)) in all.into_iter().enumerate() {
            let x = FLEET_GAP * k as i32 - FLEET_GAP * (n - 1) / 2;
            let pos = FxVec3::new(x, m(10) * (k as i32 % 2), -FLEET_AHEAD);
            let elite = affixes.map(|a| SpaceElite::with_affixes(a, self.rng.next_u32()));
            self.spawn(kind, pos, FxVec3::ZERO, elite);
        }
    }

    /// Non-goal enemies alive (what the density cap counts).
    pub fn trash_alive(&self) -> usize {
        self.enemies
            .iter()
            .filter(|e| !e.kind.goal_target())
            .count()
    }
}

impl SpaceElite {
    /// An elite with these affixes and name seed, timers at their first wait.
    pub fn with_affixes(affixes: u8, name: u32) -> Self {
        Self {
            affixes,
            name,
            ward_cd: WARDING_FIRST,
            blink_cd: BLINK_FIRST,
            ..Default::default()
        }
    }
}
