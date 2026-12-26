//! Plain-data entities. Each kind lives in its own `Vec` inside
//! [`SimState`](crate::SimState), so creation order is iteration order and is
//! part of the rolled-back, checksummed state. Positions are sub-pixels.

use serde::{Deserialize, Serialize};

use crate::event::Attack;
use crate::fixed::FxVec2;
use crate::module::{pct, Modules, SkillParams};
use crate::tuning::*;

/// Which battleship a player flies (Demo Spec § Battleships).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum ShipKind {
    /// Fast, fragile, short cooldowns. 1 Afterburn, 2 Scatter.
    #[default]
    Kite,
    /// Slow, tanky. 1 Bastion, 2 Shockwave.
    Bulwark,
}

/// The battleship's main gun (design/BATTLE.md B8). Either ship can carry
/// either gun: the ship decides only its skills. Fires only when the
/// player shoots, toward the cursor.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum MainGun {
    /// Hold to fire at the gun's fire rate; release to stop.
    #[default]
    SemiAuto,
    /// Press to charge, release to fire: damage and shot size 30%..100%
    /// over 1 s, a full charge pierces and can be held; the ship moves at
    /// 60% speed while charging.
    Heavy,
}

/// Workshop upgrade levels (0..=`MAX_UPGRADE_LEVEL`), applied to every ship.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub struct Upgrades {
    pub hull: u8,
    pub weapon: u8,
    pub thruster: u8,
    /// Training Room (0 or 1): shorter skill 1 / 2 cooldowns. A carrier room, not
    /// a Workshop purchase, but it reaches the sim the same way.
    #[serde(default)]
    pub training: u8,
}

/// What one player brings into a mission. Must be identical on every peer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub struct Loadout {
    pub ship: ShipKind,
    pub upgrades: Upgrades,
    /// Chosen at the Berth and saved with the loadout.
    pub gun: MainGun,
    /// The fitted ship modules (TAKOAI-122); stock when empty. Anything
    /// that doesn't fit the hull is treated as stock.
    #[serde(default)]
    pub modules: Modules,
}

/// A ship's numbers after upgrades in human units (px, px/s, ticks), the
/// single source for both [`ShipStats`] and UIs such as the Dock's stat
/// preview, so what the player reads is what the battle uses.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct ShipSheet {
    pub hull: i32,
    /// px/s.
    pub speed: i32,
    pub radius: i32,
    /// The main gun and its numbers (after Weapon Tuning): per shot for
    /// the semi-auto, per full charge for the heavy.
    pub gun: MainGun,
    pub basic_damage: i32,
    /// Ticks between semi-auto shots; the heavy's recovery after a shot.
    pub basic_interval: u32,
    /// How far a shot flies, px.
    pub basic_range: i32,
    /// Skill 2 damage after Weapon Tuning: Kite Scatter per bolt, Bulwark
    /// Shockwave. (Neither skill 1 deals damage.)
    pub skill2_damage: i32,
    pub skill1_cooldown: u32,
    pub skill2_cooldown: u32,
    /// What the fitted modules change (stock values without modules).
    pub skills: SkillParams,
}

impl ShipSheet {
    pub fn new(loadout: Loadout) -> Self {
        let up = loadout.upgrades;
        let p = SkillParams::new(loadout.ship, loadout.modules);
        let weapon = |base| upgraded(base, WEAPON_PCT_PER_LEVEL, up.weapon);
        let (hull, speed, radius, skill2_dmg) = match loadout.ship {
            ShipKind::Kite => (KITE_HULL, KITE_SPEED, KITE_RADIUS, p.scatter_damage),
            ShipKind::Bulwark => (BULWARK_HULL, BULWARK_SPEED, BULWARK_RADIUS, p.wave_damage),
        };
        let (dmg, interval, range) = match loadout.gun {
            MainGun::SemiAuto => (SEMI_DAMAGE, SEMI_INTERVAL, SEMI_RANGE),
            MainGun::Heavy => (HEAVY_DAMAGE, HEAVY_RECOVERY, HEAVY_RANGE),
        };
        Self {
            hull: pct(upgraded(hull, HULL_PCT_PER_LEVEL, up.hull), p.hull_pct),
            speed: pct(
                upgraded(speed, THRUSTER_PCT_PER_LEVEL, up.thruster),
                p.speed_pct,
            ),
            radius,
            gun: loadout.gun,
            basic_damage: pct(weapon(dmg), p.gun_damage_pct),
            basic_interval: (interval * p.gun_interval_pct + 50) / 100,
            basic_range: pct(range, p.gun_range_pct),
            skill2_damage: weapon(skill2_dmg),
            skill1_cooldown: trained(p.skill1_cooldown, up.training),
            skill2_cooldown: trained(p.skill2_cooldown, up.training),
            skills: p,
        }
    }
}

/// A ship's numbers after upgrades, in sim units.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct ShipStats {
    pub max_hull: i32,
    /// Sub-pixels per tick.
    pub speed: i32,
    /// Pixels.
    pub radius: i32,
    pub gun: MainGun,
    pub basic_damage: i32,
    pub basic_interval: u32,
    /// Pixels.
    pub basic_range: i32,
    /// Weapon Tuning level, applied to skill damage.
    pub weapon_level: u8,
    /// Skill 1 / 2 cooldowns in ticks (Training Room applied).
    pub skill1_cooldown: u32,
    pub skill2_cooldown: u32,
    /// What the fitted modules change.
    pub skills: SkillParams,
}

impl ShipStats {
    pub fn new(loadout: Loadout) -> Self {
        let sheet = ShipSheet::new(loadout);
        Self {
            max_hull: sheet.hull,
            speed: px_per_tick(sheet.speed),
            radius: sheet.radius,
            gun: sheet.gun,
            basic_damage: sheet.basic_damage,
            basic_interval: sheet.basic_interval,
            basic_range: sheet.basic_range,
            weapon_level: loadout.upgrades.weapon,
            skill1_cooldown: sheet.skill1_cooldown,
            skill2_cooldown: sheet.skill2_cooldown,
            skills: sheet.skills,
        }
    }

    /// Skill damage with Weapon Tuning applied.
    pub fn skill_damage(&self, base: i32) -> i32 {
        upgraded(base, WEAPON_PCT_PER_LEVEL, self.weapon_level)
    }
}

/// One player's battleship. `handle` is the GGRS player handle and equals the
/// ship's index in `SimState::ships`. Destroyed ships stay in the `Vec` (so
/// indices keep matching handles) with `hull <= 0`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Ship {
    pub handle: usize,
    pub kind: ShipKind,
    pub stats: ShipStats,
    pub pos: FxVec2,
    /// WASD thrust this tick, each axis -1..=1 (0, 0 = coasting to a stop:
    /// the ship stops at once, it has no inertia).
    pub thrust: (i8, i8),
    /// Where the player is aiming (the cursor), sub-pixels.
    pub aim: FxVec2,
    pub hull: i32,
    /// Ticks until the main gun can fire (semi-auto) or charge (heavy) again.
    pub basic_cooldown: u32,
    /// Heavy gun: ticks charged so far, up to `HEAVY_CHARGE_TICKS`; 0 = not
    /// charging.
    pub charge: u32,
    /// Ticks until skill 1 / 2 can be used again.
    pub skill1_cooldown: u32,
    pub skill2_cooldown: u32,
    /// Bastion: damage the shield still absorbs, and ticks it has left.
    pub shield: i32,
    pub shield_ticks: u32,
    /// Afterburn: per-tick dash velocity and ticks left.
    pub dash_vel: FxVec2,
    pub dash_ticks: u32,
    /// Ticks left slowed by a Chilling elite's hit (0 = not chilled).
    pub chill: u32,
    /// `NetInput::buttons` from the previous tick. Skills fire on the tick
    /// their button goes down (edge), not while it is held.
    pub prev_buttons: u16,
    /// Module state (TAKOAI-122); all zero / false without modules.
    pub mods: ShipModState,
}

/// What a ship's modules keep track of during a mission.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub struct ShipModState {
    /// Skill 1 charges ready (Twin Burn has 2; everything else 1). While
    /// below the maximum, `Ship::skill1_cooldown` counts down to the next.
    pub charges: u8,
    /// Overcharge: bonus gun damage %, and ticks left on it.
    pub overcharge_pct: i32,
    pub overcharge_ticks: u32,
    /// Echo: ticks until the second pulse (0: none pending).
    pub echo_ticks: u32,
    /// Reactive Plating: damage broke the shield this tick (burst pending).
    pub reactive_burst: bool,
    /// Recovery Rig: ticks since the hull last took damage, the repair
    /// accumulator (hundredths of a hull point x 60) and hull repaired so far.
    pub calm_ticks: u32,
    pub repair_acc: i32,
    pub repaired: i32,
    /// Ablative: ticks until the next hit is halved again (0: ready).
    pub ablative_ticks: u32,
    /// Emergency Bulkhead: spent this mission, and immunity ticks left.
    pub bulkhead_used: bool,
    pub immune_ticks: u32,
}

impl Ship {
    pub fn new(handle: usize, loadout: Loadout, pos: FxVec2) -> Self {
        let stats = ShipStats::new(loadout);
        Self {
            handle,
            kind: loadout.ship,
            stats,
            pos,
            thrust: (0, 0),
            aim: pos,
            hull: stats.max_hull,
            basic_cooldown: 0,
            charge: 0,
            skill1_cooldown: 0,
            skill2_cooldown: 0,
            shield: 0,
            shield_ticks: 0,
            dash_vel: FxVec2::ZERO,
            dash_ticks: 0,
            chill: 0,
            prev_buttons: 0,
            mods: ShipModState {
                charges: stats.skills.skill1_charges,
                ..ShipModState::default()
            },
        }
    }

    pub fn alive(&self) -> bool {
        self.hull > 0
    }

    /// Use one skill 1 charge; the recharge starts if it wasn't running.
    pub fn spend_skill1(&mut self) {
        self.mods.charges = self.mods.charges.saturating_sub(1);
        if self.skill1_cooldown == 0 {
            self.skill1_cooldown = self.stats.skill1_cooldown;
        }
    }

    /// Whether the heavy gun is charging (the ship is slowed).
    pub fn charging(&self) -> bool {
        self.charge > 0
    }

    /// The heavy gun's charge as a percentage of full damage and size,
    /// `HEAVY_MIN_PCT..=100` (rounded down); 0 when not charging.
    pub fn charge_pct(&self) -> i32 {
        if self.charge == 0 {
            return 0;
        }
        let c = self.charge.min(HEAVY_CHARGE_TICKS) as i32;
        HEAVY_MIN_PCT + (100 - HEAVY_MIN_PCT) * c / HEAVY_CHARGE_TICKS as i32
    }

    /// The heavy gun is fully charged: the shot will pierce.
    pub fn fully_charged(&self) -> bool {
        self.charge >= HEAVY_CHARGE_TICKS
    }

    /// Full cooldown of skill 1 / 2 in ticks (for HUDs).
    pub fn skill1_cooldown_max(&self) -> u32 {
        self.stats.skill1_cooldown
    }

    pub fn skill2_cooldown_max(&self) -> u32 {
        self.stats.skill2_cooldown
    }

    /// Apply incoming damage: modules first (Bulkhead immunity, Ablative
    /// halving), then the shield absorbs, then the hull. Overcharge banks
    /// what the shield absorbed, Reactive Plating flags a burst when damage
    /// breaks the shield, the Emergency Bulkhead turns the first fatal hit
    /// into 1 hull. Returns the hull lost.
    pub fn take_damage(&mut self, amount: i32) -> i32 {
        let sk = self.stats.skills;
        if self.mods.immune_ticks > 0 || amount <= 0 {
            return 0;
        }
        let mut amount = amount;
        if sk.ablative && self.mods.ablative_ticks == 0 {
            amount -= amount / 2;
            self.mods.ablative_ticks = ABLATIVE_TICKS;
        }
        let had_shield = self.shield > 0;
        let absorbed = amount.min(self.shield);
        self.shield -= absorbed;
        if sk.overcharge && absorbed > 0 {
            self.mods.overcharge_pct =
                (self.mods.overcharge_pct + absorbed).min(OVERCHARGE_MAX_PCT);
            self.mods.overcharge_ticks = OVERCHARGE_TICKS;
        }
        if sk.reactive && had_shield && self.shield == 0 {
            self.mods.reactive_burst = true;
            self.shield_ticks = 0;
        }
        let mut lost = amount - absorbed;
        if sk.bulkhead && !self.mods.bulkhead_used && lost >= self.hull && self.hull > 0 {
            self.mods.bulkhead_used = true;
            self.mods.immune_ticks = BULKHEAD_IMMUNE_TICKS;
            lost = self.hull - 1;
        }
        self.hull -= lost;
        if lost > 0 {
            self.mods.calm_ticks = 0;
        }
        lost
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum EnemyKind {
    /// Rushes the nearest battleship, contact damage.
    Swarmer,
    /// Keeps its distance and fires slow projectiles.
    Spitter,
    /// Charger: stops, shows a charge line for 0.7 s, then dashes along it.
    Lancer,
    /// Death-bomber: bursts 1 s after it dies or touches a ship.
    Bloater,
    /// Summoner: hangs back by its fissure and releases Swarmers.
    Brood,
    /// Buffer: allies near it take half damage.
    Warden,
    /// Boss: the Fissure Guardian, after the kill target (TAKOAI-118).
    /// Never comes out of a pack; its state is `Enemy::boss`.
    Guardian,
}

impl EnemyKind {
    /// Every kind, in declaration order.
    pub const ALL: [EnemyKind; 7] = [
        Self::Swarmer,
        Self::Spitter,
        Self::Lancer,
        Self::Bloater,
        Self::Brood,
        Self::Warden,
        Self::Guardian,
    ];

    pub const fn hp(self) -> i32 {
        match self {
            Self::Swarmer => SWARMER_HP,
            Self::Spitter => SPITTER_HP,
            Self::Lancer => LANCER_HP,
            Self::Bloater => BLOATER_HP,
            Self::Brood => BROOD_HP,
            Self::Warden => WARDEN_HP,
            Self::Guardian => GUARDIAN_HP,
        }
    }

    /// Pixels.
    pub const fn radius(self) -> i32 {
        match self {
            Self::Swarmer => SWARMER_RADIUS,
            Self::Spitter => SPITTER_RADIUS,
            Self::Lancer => LANCER_RADIUS,
            Self::Bloater => BLOATER_RADIUS,
            Self::Brood => BROOD_RADIUS,
            Self::Warden => WARDEN_RADIUS,
            Self::Guardian => GUARDIAN_RADIUS,
        }
    }

    /// px/s (codex, HUDs).
    pub const fn speed_px(self) -> i32 {
        match self {
            Self::Swarmer => SWARMER_SPEED,
            Self::Spitter => SPITTER_SPEED,
            Self::Lancer => LANCER_SPEED,
            Self::Bloater => BLOATER_SPEED,
            Self::Brood => BROOD_SPEED,
            Self::Warden => WARDEN_SPEED,
            Self::Guardian => GUARDIAN_SPEED,
        }
    }

    /// Sub-pixels per tick.
    pub const fn speed(self) -> i32 {
        px_per_tick(self.speed_px())
    }

    /// Credits dropped on death, and the Void Crystal chance (percent).
    /// The Guardian drops its own loot burst instead (`GUARDIAN_LOOT_*`).
    pub const fn loot(self) -> (u32, i32) {
        match self {
            Self::Swarmer => (SWARMER_CREDITS, SWARMER_CRYSTAL_PCT),
            Self::Spitter => (SPITTER_CREDITS, SPITTER_CRYSTAL_PCT),
            Self::Lancer => (LANCER_CREDITS, LANCER_CRYSTAL_PCT),
            Self::Bloater => (BLOATER_CREDITS, BLOATER_CRYSTAL_PCT),
            Self::Brood => (BROOD_CREDITS, BROOD_CRYSTAL_PCT),
            Self::Warden => (WARDEN_CREDITS, WARDEN_CRYSTAL_PCT),
            Self::Guardian => (0, 0),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Enemy {
    /// Stable entity ID (unique within the mission; 0 = not yet assigned).
    pub id: u32,
    pub kind: EnemyKind,
    pub pos: FxVec2,
    pub hp: i32,
    /// Ticks until it can attack again (contact, a Spitter's or Lancer's
    /// next wind-up, a Brood's next release).
    pub cooldown: u32,
    /// Spitter strafing direction around its target: 1 counter-clockwise,
    /// -1 clockwise. Picked at spawn.
    pub orbit: i32,
    /// Telegraph: ticks left before the attack lands (0 = none). Spitter
    /// shot, Lancer dash, Brood release, Bloater burst (its fuse, once it
    /// touched a ship). It holds still meanwhile; the client draws the
    /// warning from it.
    pub windup: u32,
    /// Spitter: the shot's velocity; Lancer: the dash's velocity (both
    /// sub-px/tick, locked when the wind-up starts).
    pub aim: FxVec2,
    /// Lancer: dash ticks left.
    pub dash: u32,
    /// Lancer: ships already hit by this dash (bit per handle).
    pub struck: u8,
    /// Brood: the fissure it hangs back by.
    pub home: FxVec2,
    /// Ticks left of a Warding elite's shield on it (0 = none): it takes
    /// half damage meanwhile, like next to a Warden (they don't stack).
    pub ward: u32,
    /// Set on a pack's elite leader (design/BATTLE.md § Elite affixes).
    pub elite: Option<Elite>,
    /// Set on the Fissure Guardian.
    pub boss: Option<Boss>,
    /// Placed at the start (TAKOAI-130): it waits where it stands until a
    /// ship comes near or a fight breaks out beside it
    /// (`SimState::wake_dormant`).
    pub dormant: bool,
    /// Incendiary burns on it, at most one per ship (a re-hit refreshes).
    pub burns: Vec<Burn>,
}

/// An Incendiary burn: `dps` damage once a second for `ticks` more ticks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Burn {
    /// The ship whose gun lit it.
    pub owner: usize,
    pub dps: i32,
    pub ticks: u32,
}

impl Enemy {
    pub fn new(kind: EnemyKind, pos: FxVec2) -> Self {
        Self {
            id: 0,
            kind,
            pos,
            hp: kind.hp(),
            cooldown: match kind {
                EnemyKind::Spitter => SPITTER_FIRST_SHOT,
                EnemyKind::Lancer => LANCER_FIRST_CHARGE,
                EnemyKind::Brood => BROOD_FIRST_RELEASE,
                _ => 0,
            },
            orbit: 1,
            windup: 0,
            aim: FxVec2::ZERO,
            dash: 0,
            struck: 0,
            home: pos,
            ward: 0,
            elite: None,
            boss: None,
            dormant: false,
            burns: Vec::new(),
        }
    }

    /// The Fissure Guardian for a mission of `ships` ships, at `pos`.
    pub fn guardian(pos: FxVec2, ships: usize) -> Self {
        let mut e = Self::new(EnemyKind::Guardian, pos);
        e.hp = GUARDIAN_HP * (100 + GUARDIAN_HP_PER_SHIP_PCT * (ships as i32 - 1).max(0)) / 100;
        e.cooldown = GUARDIAN_FIRST_ATTACK;
        e.boss = Some(Boss {
            max_hp: e.hp,
            phase: 1,
            step: 0,
            attack: BossAttack::Ring,
            gap: 0,
            phase_frame: 0,
        });
        e
    }

    /// Promote to an elite leader: `ELITE_HP_MULT`× HP, bigger, with
    /// `affixes` (bit per [`Affix`]) and a generated name (`elite_name`).
    pub fn make_elite(&mut self, affixes: u8, name: u32) {
        self.hp = self.kind.hp() * ELITE_HP_MULT;
        self.elite = Some(Elite {
            affixes,
            name,
            ward_cd: WARDING_FIRST,
            blink_cd: BLINK_FIRST,
            blink: 0,
            mark: FxVec2::ZERO,
            scorch_cd: SCORCH_DROP_INTERVAL,
        });
    }

    pub fn is_elite(&self) -> bool {
        self.elite.is_some()
    }

    /// Does this elite have `affix`? (Always false for a normal enemy.)
    pub fn has(&self, affix: Affix) -> bool {
        self.elite.is_some_and(|e| e.affixes & affix.bit() != 0)
    }

    /// HP it spawned with (elites: `ELITE_HP_MULT`× the kind's; the
    /// Guardian: scaled to the ship count), for bars.
    pub fn max_hp(&self) -> i32 {
        if let Some(b) = self.boss {
            b.max_hp
        } else if self.is_elite() {
            self.kind.hp() * ELITE_HP_MULT
        } else {
            self.kind.hp()
        }
    }

    /// Pixels; an elite is `ELITE_SIZE_PCT`% of its kind.
    pub fn radius(&self) -> i32 {
        if self.is_elite() {
            self.kind.radius() * ELITE_SIZE_PCT / 100
        } else {
            self.kind.radius()
        }
    }

    /// Sub-pixels per tick; Swift adds `SWIFT_SPEED_PCT`.
    pub fn speed(&self) -> i32 {
        if self.has(Affix::Swift) {
            self.kind.speed() * (100 + SWIFT_SPEED_PCT) / 100
        } else {
            self.kind.speed()
        }
    }
}

/// What the Fissure Guardian is winding up (or last did).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum BossAttack {
    /// A ring of shots with two gaps.
    Ring,
    /// Swarmers (phase 1) or Bloaters (phase 2) appear round it.
    Summon,
    /// Phase 2: a Lancer-style charge along `Enemy::aim`.
    Charge,
}

/// The Guardian's attack cycle per phase: phase 1 Ring, Ring, Summon;
/// phase 2 Ring, Charge, Ring, Summon.
pub const BOSS_CYCLE_P1: [BossAttack; 3] = [BossAttack::Ring, BossAttack::Ring, BossAttack::Summon];
pub const BOSS_CYCLE_P2: [BossAttack; 4] = [
    BossAttack::Ring,
    BossAttack::Charge,
    BossAttack::Ring,
    BossAttack::Summon,
];

/// The Fissure Guardian's state. Timers live on the `Enemy`: `cooldown`
/// until the next wind-up, `windup` ticks left of it, `aim` / `dash` /
/// `struck` for the charge.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Boss {
    pub max_hp: i32,
    /// 1, then 2 once it falls to half HP.
    pub phase: u8,
    /// Next index in the phase's cycle.
    pub step: u8,
    /// The attack being wound up while `Enemy::windup > 0`.
    pub attack: BossAttack,
    /// Ring: angle (`trig::ANGLE_STEPS`) of the first gap's centre, locked
    /// when the wind-up starts; the second gap is opposite.
    pub gap: i32,
    /// Frame it entered phase 2 (0 while in phase 1), for the client's banner.
    pub phase_frame: u32,
}

impl Boss {
    /// Ring shot count and speed (px/s) and wind-up for the current phase.
    pub const fn ring(&self) -> (i32, i32, u32) {
        if self.phase >= 2 {
            (
                GUARDIAN_RING_SHOTS_P2,
                GUARDIAN_RING_SPEED_P2,
                GUARDIAN_RING_WINDUP_P2,
            )
        } else {
            (
                GUARDIAN_RING_SHOTS_P1,
                GUARDIAN_RING_SPEED_P1,
                GUARDIAN_RING_WINDUP_P1,
            )
        }
    }

    /// Does ring slot `k` of `n` fall in a gap? Slots are `ANGLE_STEPS / n`
    /// apart, starting at `gap`; each gap is `GUARDIAN_RING_GAP` slots
    /// centred on `gap` and on its opposite.
    pub const fn in_gap(k: i32, n: i32) -> bool {
        let half = GUARDIAN_RING_GAP / 2;
        let a = k % n;
        let b = (k + n / 2) % n;
        a <= half || a >= n - half || b <= half || b >= n - half
    }
}

/// An elite affix (design/BATTLE.md § Elite affixes). Elites roll
/// `ELITE_AFFIXES` of them; `Elite::affixes` is a bitmask so Threat levels
/// can add a second.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Affix {
    /// Moves faster.
    Swift,
    /// Bursts on death like a Bloater.
    Volatile,
    /// Every few seconds shields itself and nearby allies (half damage).
    Warding,
    /// Teleports next to the ship after a visible mark.
    Blinking,
    /// Splits into two normal copies on death.
    Splitting,
    /// Leaves short-lived burning patches behind it.
    Scorching,
    /// Its hits slow the ship briefly.
    Chilling,
}

impl Affix {
    pub const ALL: [Affix; 7] = [
        Self::Swift,
        Self::Volatile,
        Self::Warding,
        Self::Blinking,
        Self::Splitting,
        Self::Scorching,
        Self::Chilling,
    ];

    pub const fn bit(self) -> u8 {
        1 << self as u8
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Swift => "Swift",
            Self::Volatile => "Volatile",
            Self::Warding => "Warding",
            Self::Blinking => "Blinking",
            Self::Splitting => "Splitting",
            Self::Scorching => "Scorching",
            Self::Chilling => "Chilling",
        }
    }

    /// Can a `kind` elite roll this? A Bloater already bursts (no
    /// Volatile); a Brood or Warden hangs back by design (no Blinking).
    pub const fn fits(self, kind: EnemyKind) -> bool {
        !matches!(
            (self, kind),
            (Self::Volatile, EnemyKind::Bloater)
                | (Self::Blinking, EnemyKind::Brood | EnemyKind::Warden)
        )
    }

    /// The affixes in a bitmask, in declaration order.
    pub fn in_mask(mask: u8) -> impl Iterator<Item = Affix> {
        Self::ALL.into_iter().filter(move |a| mask & a.bit() != 0)
    }
}

/// An elite's affixes, name and affix timers (ticks).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Elite {
    /// Bit per [`Affix`].
    pub affixes: u8,
    /// Seed of its generated name ([`elite_name`]), drawn from the sim RNG.
    pub name: u32,
    /// Warding: until the next shield pulse.
    pub ward_cd: u32,
    /// Blinking: until it can mark again.
    pub blink_cd: u32,
    /// Blinking: ticks left on the mark (0 = not marking); it lands on
    /// `mark` when this reaches 0.
    pub blink: u32,
    pub mark: FxVec2,
    /// Scorching: until it drops the next burning patch.
    pub scorch_cd: u32,
}

const NAME_HEADS: [&str; 12] = [
    "Gloom", "Rift", "Hex", "Null", "Shard", "Umbra", "Vex", "Murk", "Wisp", "Ash", "Grim", "Nyx",
];
const NAME_TAILS: [&str; 10] = [
    "whisker", "fang", "maw", "purr", "claw", "tail", "eye", "howl", "paw", "mane",
];
const NAME_TITLES: [&str; 8] = [
    "the Hollow",
    "the Starving",
    "the Unbound",
    "the Pale",
    "the Restless",
    "the Cracked",
    "the Hungry",
    "the Old",
];

/// An elite's display name from its seed, e.g. "Hexfang the Hollow".
/// Cosmetic, but derived only from sim state, so every peer shows the same.
pub fn elite_name(seed: u32) -> String {
    let head = NAME_HEADS[(seed % 12) as usize];
    let tail = NAME_TAILS[(seed / 12 % 10) as usize];
    let title = NAME_TITLES[(seed / 120 % 8) as usize];
    format!("{head}{tail} {title}")
}

/// One point of an Ion Wake trail (module, TAKOAI-122): dropped on every
/// tick of an Afterburn dash, so the points overlap into a 24 px wide
/// line. Enemies in any trail take damage once a second (trails don't stack).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Trail {
    /// Stable entity ID (unique within the mission).
    pub id: u32,
    pub owner: usize,
    pub pos: FxVec2,
    /// Damage per second to an enemy in it.
    pub dps: i32,
    /// Ticks left.
    pub ttl: u32,
}

/// A Scorching elite's burning patch: hurts ships standing in it.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Patch {
    /// Stable entity ID (unique within the mission).
    pub id: u32,
    pub pos: FxVec2,
    /// Ticks left.
    pub ttl: u32,
}

/// A Bloater's burst waiting to go off: left behind when a Bloater dies, so
/// killing it doesn't cancel the burst. Hurts ships and enemies within
/// `BLOATER_BLAST_RADIUS` when `fuse` runs out.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Blast {
    /// Stable entity ID (unique within the mission).
    pub id: u32,
    pub pos: FxVec2,
    /// Ticks left; it bursts on the tick this reaches 0.
    pub fuse: u32,
}

/// A void fissure: enemies come out of it. Fixed for the whole mission and
/// can't be hit or destroyed.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Fissure {
    pub pos: FxVec2,
}

/// A shot. Ship shots live in `SimState::projectiles` and hit enemies;
/// enemy shots live in `SimState::enemy_projectiles` and hit ships.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Projectile {
    /// Stable entity ID (unique within the mission).
    pub id: u32,
    /// Handle of the ship that fired it (enemy shots: 0, unused).
    pub owner: usize,
    pub pos: FxVec2,
    /// Sub-pixels per tick.
    pub vel: FxVec2,
    /// Ticks left before it expires.
    pub ttl: u32,
    pub damage: i32,
    /// Pixels.
    pub radius: i32,
    /// What kind of attack it is (ship shots; enemy shots: `Bolt`, unused).
    pub attack: Attack,
    /// A fully charged heavy shot: it goes through enemies, hitting each
    /// once (`pierced` holds the IDs it has hit), until its range runs out.
    pub pierce: bool,
    pub pierced: Vec<u32>,
    /// With `pierce`: the most enemies it can hit (0: no limit). Rail and
    /// Flechettes pierce a few; a full heavy charge has no limit.
    #[serde(default)]
    pub pierce_limit: u8,
    /// A main-gun shot (not a skill bolt or a splinter): Chain, Incendiary
    /// and Splinter trigger on its hits only.
    #[serde(default)]
    pub primary: bool,
    /// Enemy shots: fired by a Chilling elite, so a hit slows the ship.
    pub chill: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum LootKind {
    Credits,
    VoidCrystal,
}

/// A loot drop on the field, collected by flying over it.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Pickup {
    /// Stable entity ID (unique within the mission).
    pub id: u32,
    pub kind: LootKind,
    pub amount: u32,
    pub pos: FxVec2,
    /// Ticks left before it disappears.
    pub ttl: u32,
    /// Dropped by an elite: the client marks it with a light beam.
    pub elite: bool,
}

/// Loot totals.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub struct Loot {
    pub credits: u32,
    pub void_crystal: u32,
}

impl Loot {
    pub fn add(&mut self, kind: LootKind, amount: u32) {
        match kind {
            LootKind::Credits => self.credits += amount,
            LootKind::VoidCrystal => self.void_crystal += amount,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(ship: ShipKind, hull: u8, weapon: u8, thruster: u8) -> ShipSheet {
        ShipSheet::new(Loadout {
            ship,
            upgrades: Upgrades {
                hull,
                weapon,
                thruster,
                training: 0,
            },
            gun: MainGun::SemiAuto,
            modules: crate::module::Modules::STOCK,
        })
    }

    #[test]
    fn sheet_follows_the_upgrade_table() {
        // Demo Spec § Workshop upgrades, both levels of every upgrade.
        let hull: Vec<_> = (0..=2)
            .map(|l| sheet(ShipKind::Kite, l, 0, 0).hull)
            .collect();
        assert_eq!(hull, [60, 75, 90]);
        let hull: Vec<_> = (0..=2)
            .map(|l| sheet(ShipKind::Bulwark, l, 0, 0).hull)
            .collect();
        assert_eq!(hull, [140, 175, 210]);
        let dmg: Vec<_> = (0..=2)
            .map(|l| sheet(ShipKind::Kite, 0, l, 0).basic_damage)
            .collect();
        assert_eq!(dmg, [6, 7, 9]);
        // The gun, not the ship, sets the main-gun numbers (B8).
        let dmg: Vec<_> = (0..=2)
            .map(|l| sheet(ShipKind::Bulwark, 0, l, 0).basic_damage)
            .collect();
        assert_eq!(dmg, [6, 7, 9]);
        let heavy: Vec<_> = (0..=2)
            .map(|l| {
                ShipSheet::new(Loadout {
                    gun: MainGun::Heavy,
                    ..Loadout {
                        ship: ShipKind::Kite,
                        upgrades: Upgrades {
                            weapon: l,
                            ..Default::default()
                        },
                        gun: MainGun::SemiAuto,
                        modules: crate::module::Modules::STOCK,
                    }
                })
                .basic_damage
            })
            .collect();
        assert_eq!(heavy, [40, 50, 60]);
        let speed: Vec<_> = (0..=2)
            .map(|l| sheet(ShipKind::Kite, 0, 0, l).speed)
            .collect();
        assert_eq!(speed, [220, 253, 286]);
        let speed: Vec<_> = (0..=2)
            .map(|l| sheet(ShipKind::Bulwark, 0, 0, l).speed)
            .collect();
        assert_eq!(speed, [140, 161, 182]);
    }

    #[test]
    fn stats_are_the_sheet_in_sim_units() {
        let loadout = Loadout {
            ship: ShipKind::Bulwark,
            upgrades: Upgrades {
                hull: 1,
                weapon: 2,
                thruster: 1,
                training: 0,
            },
            gun: MainGun::Heavy,
            modules: crate::module::Modules::STOCK,
        };
        let (sheet, stats) = (ShipSheet::new(loadout), ShipStats::new(loadout));
        assert_eq!(stats.max_hull, sheet.hull);
        assert_eq!(stats.speed, px_per_tick(sheet.speed));
        assert_eq!(stats.basic_damage, sheet.basic_damage);
        assert_eq!(stats.skill_damage(SHOCKWAVE_DAMAGE), sheet.skill2_damage);
        assert_eq!(
            (stats.skill1_cooldown, stats.skill2_cooldown),
            (sheet.skill1_cooldown, sheet.skill2_cooldown)
        );
    }

    #[test]
    fn training_room_cuts_skill_cooldowns_by_15_percent() {
        let trained = |ship| {
            let s = ShipSheet::new(Loadout {
                ship,
                upgrades: Upgrades {
                    training: 1,
                    ..Default::default()
                },
                ..Default::default()
            });
            (s.skill1_cooldown, s.skill2_cooldown)
        };
        // Kite 1: 4 -> 3.4 s, 2: 6 -> 5.1 s; Bulwark 1: 12 -> 10.2 s, 2: 9 -> 7.65 s.
        assert_eq!(trained(ShipKind::Kite), (204, 306));
        assert_eq!(trained(ShipKind::Bulwark), (612, 459));
        let base = sheet(ShipKind::Kite, 0, 0, 0);
        assert_eq!((base.skill1_cooldown, base.skill2_cooldown), (240, 360));
    }
}
