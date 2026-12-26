//! Ship modules (design/BATTLE.md § Ship modules, TAKOAI-122): the
//! component catalogue and what each one changes. A battleship has one
//! socket per [`Socket`]; an empty socket is the free stock part, which
//! plays exactly like a ship without modules. The fitted modules reach the
//! sim through [`crate::Loadout::modules`] (like Workshop upgrades), so every
//! peer starts identical; [`SkillParams`] turns them into the plain numbers
//! the sim and the Berth read.
//!
//! Not built yet, on purpose: the **side gun** socket and its items (Wei,
//! 2026-11-27: "we won't need to do side gun yet") and **Priority Lock**
//! (it re-targets an auto-aimed gun, and since B8 the gun is aimed by the
//! cursor). Rarity rolls, drops, salvage and craft are Step 7 (TAKOAI-123).

use serde::{Deserialize, Serialize};

use crate::entity::ShipKind;
use crate::tuning::*;

/// A component socket. Every battleship has one of each.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Socket {
    /// Changes skill 1 (Afterburn / Bastion), or a passive drive.
    Engine,
    /// Changes skill 2 (Scatter / Shockwave), or a passive rig.
    Extra,
    /// Changes the main gun's basic attack (either gun, B8).
    MainGun,
    /// Hull and speed trade-offs.
    Armor,
    /// Main-gun range and fire-rate trade-offs.
    Targeting,
}

impl Socket {
    /// Every socket, in the order the Berth lists them.
    pub const ALL: [Socket; 5] = [
        Self::Engine,
        Self::Extra,
        Self::MainGun,
        Self::Armor,
        Self::Targeting,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Engine => "Engine",
            Self::Extra => "Extra equipment",
            Self::MainGun => "Main gun mod",
            Self::Armor => "Armor",
            Self::Targeting => "Targeting",
        }
    }

    /// What the stock part in this socket does, for ship `kind`.
    pub const fn stock(self, kind: ShipKind) -> &'static str {
        match (self, kind) {
            (Self::Engine, ShipKind::Kite) => "Stock engine: Afterburn as standard.",
            (Self::Engine, ShipKind::Bulwark) => "Stock engine: Bastion as standard.",
            (Self::Extra, ShipKind::Kite) => "Stock equipment: Scatter as standard.",
            (Self::Extra, ShipKind::Bulwark) => "Stock equipment: Shockwave as standard.",
            (Self::MainGun, _) => "Stock: the gun fires plain shots.",
            (Self::Armor, _) => "Stock armor: the hull's own numbers.",
            (Self::Targeting, _) => "Stock targeting: the gun's own range and rate.",
        }
    }
}

/// A module design (an item template). The stable save ID is [`Module::id`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Module {
    // Engine, Kite (skill 1 Afterburn).
    IonWake,
    TwinBurn,
    LongBurn,
    FurnaceCore,
    // Engine, Bulwark (skill 1 Bastion).
    ReactivePlating,
    Overcharge,
    DeepBastion,
    // Engine, either hull.
    CruiseDrive,
    // Extra, Kite (skill 2 Scatter).
    Flechettes,
    FocusBarrel,
    WideSweep,
    // Extra, Bulwark (skill 2 Shockwave).
    Implosion,
    Echo,
    Repulsor,
    GravityHeart,
    // Extra, either hull.
    RecoveryRig,
    // Main gun.
    Chain,
    Incendiary,
    Splinter,
    Rail,
    StormRelay,
    // Armor.
    Reinforced,
    Lightweight,
    Ablative,
    EmergencyBulkhead,
    // Targeting.
    LongLens,
    CloseTracker,
}

impl Module {
    /// Every design, grouped by socket.
    pub const ALL: [Module; 27] = [
        Self::IonWake,
        Self::TwinBurn,
        Self::LongBurn,
        Self::FurnaceCore,
        Self::ReactivePlating,
        Self::Overcharge,
        Self::DeepBastion,
        Self::CruiseDrive,
        Self::Flechettes,
        Self::FocusBarrel,
        Self::WideSweep,
        Self::Implosion,
        Self::Echo,
        Self::Repulsor,
        Self::GravityHeart,
        Self::RecoveryRig,
        Self::Chain,
        Self::Incendiary,
        Self::Splinter,
        Self::Rail,
        Self::StormRelay,
        Self::Reinforced,
        Self::Lightweight,
        Self::Ablative,
        Self::EmergencyBulkhead,
        Self::LongLens,
        Self::CloseTracker,
    ];

    pub const fn socket(self) -> Socket {
        use Module::*;
        match self {
            IonWake | TwinBurn | LongBurn | FurnaceCore | ReactivePlating | Overcharge
            | DeepBastion | CruiseDrive => Socket::Engine,
            Flechettes | FocusBarrel | WideSweep | Implosion | Echo | Repulsor | GravityHeart
            | RecoveryRig => Socket::Extra,
            Chain | Incendiary | Splinter | Rail | StormRelay => Socket::MainGun,
            Reinforced | Lightweight | Ablative | EmergencyBulkhead => Socket::Armor,
            LongLens | CloseTracker => Socket::Targeting,
        }
    }

    /// The only hull it fits (`None`: either hull).
    pub const fn hull(self) -> Option<ShipKind> {
        use Module::*;
        match self {
            IonWake | TwinBurn | LongBurn | FurnaceCore | Flechettes | FocusBarrel | WideSweep => {
                Some(ShipKind::Kite)
            }
            ReactivePlating | Overcharge | DeepBastion | Implosion | Echo | Repulsor
            | GravityHeart => Some(ShipKind::Bulwark),
            _ => None,
        }
    }

    pub const fn fits(self, kind: ShipKind) -> bool {
        match self.hull() {
            Some(k) => k as u8 == kind as u8,
            None => true,
        }
    }

    /// A build-defining unique (BATTLE.md § Rarity and drops).
    pub const fn unique(self) -> bool {
        matches!(
            self,
            Self::FurnaceCore | Self::GravityHeart | Self::StormRelay | Self::EmergencyBulkhead
        )
    }

    /// Stable ID for the save file (never rename).
    pub const fn id(self) -> &'static str {
        use Module::*;
        match self {
            IonWake => "ion_wake",
            TwinBurn => "twin_burn",
            LongBurn => "long_burn",
            FurnaceCore => "furnace_core",
            ReactivePlating => "reactive_plating",
            Overcharge => "overcharge",
            DeepBastion => "deep_bastion",
            CruiseDrive => "cruise_drive",
            Flechettes => "flechettes",
            FocusBarrel => "focus_barrel",
            WideSweep => "wide_sweep",
            Implosion => "implosion",
            Echo => "echo",
            Repulsor => "repulsor",
            GravityHeart => "gravity_heart",
            RecoveryRig => "recovery_rig",
            Chain => "chain",
            Incendiary => "incendiary",
            Splinter => "splinter",
            Rail => "rail",
            StormRelay => "storm_relay",
            Reinforced => "reinforced",
            Lightweight => "lightweight",
            Ablative => "ablative",
            EmergencyBulkhead => "emergency_bulkhead",
            LongLens => "long_lens",
            CloseTracker => "close_tracker",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    pub const fn name(self) -> &'static str {
        use Module::*;
        match self {
            IonWake => "Ion Wake",
            TwinBurn => "Twin Burn",
            LongBurn => "Long Burn",
            FurnaceCore => "Furnace Core",
            ReactivePlating => "Reactive Plating",
            Overcharge => "Overcharge",
            DeepBastion => "Deep Bastion",
            CruiseDrive => "Cruise Drive",
            Flechettes => "Flechettes",
            FocusBarrel => "Focus Barrel",
            WideSweep => "Wide Sweep",
            Implosion => "Implosion",
            Echo => "Echo",
            Repulsor => "Repulsor",
            GravityHeart => "Gravity Heart",
            RecoveryRig => "Recovery Rig",
            Chain => "Chain",
            Incendiary => "Incendiary",
            Splinter => "Splinter",
            Rail => "Rail",
            StormRelay => "Storm Relay",
            Reinforced => "Reinforced",
            Lightweight => "Lightweight",
            Ablative => "Ablative",
            EmergencyBulkhead => "Emergency Bulkhead",
            LongLens => "Long Lens",
            CloseTracker => "Close Tracker",
        }
    }

    /// What it does and what it costs, in the player's words. D is the
    /// gun's damage per shot (per full charge for the heavy).
    pub const fn description(self) -> &'static str {
        use Module::*;
        match self {
            IonWake => "Afterburn leaves a burning trail for 2 s: 4 dmg/s to enemies in it. CD 5 s.",
            TwinBurn => "Afterburn has 2 charges, one back every 5 s. Each dash is 120 px.",
            LongBurn => "Afterburn dashes 240 px. CD 6 s.",
            FurnaceCore => "Unique. Ion Wake trail burns 8 dmg/s for 3 s. CD 6 s.",
            ReactivePlating => "Bastion shield 30. When damage breaks it, it bursts: 20 dmg within 100 px.",
            Overcharge => "Bastion shield 30. Each dmg it absorbs gives +1% gun damage (max 30%) for 4 s.",
            DeepBastion => "Bastion shield 60 for 6 s. CD 16 s.",
            CruiseDrive => "Stock skill 1. Move speed +10%, skill 1 CD +15%.",
            Flechettes => "Scatter bolts each pierce up to 3 enemies; 4 dmg per bolt.",
            FocusBarrel => "Scatter fires 3 bolts in a tight 12 deg cone, 12 dmg each. CD 7 s.",
            WideSweep => "Scatter fires 7 bolts over 70 deg, 5 dmg each. CD 7 s.",
            Implosion => "Shockwave pulls enemies 80 px in instead of pushing; 12 dmg.",
            Echo => "Shockwave 10 dmg, push 100 px; a second pulse 0.5 s later where you are: 8 dmg, no push.",
            Repulsor => "Shockwave reaches 200 px and pushes 140 px; 10 dmg. CD 11 s.",
            GravityHeart => "Unique. Implosion over 200 px: pulls 80 px in, 8 dmg. CD 12 s.",
            RecoveryRig => "Stock skill 2. After 6 s without hull damage, repair 1% hull/s (max 20% per mission).",
            Chain => "Hits jump to 2 more enemies within 100 px for 50% then 25% D. Fire rate -20%.",
            Incendiary => "Hits burn for 25% D per second for 3 s (re-hits refresh). Fire rate -20%.",
            Splinter => "Kills by the gun burst into 3 bolts of 50% D (range 100 px). Fire rate -20%.",
            Rail => "150% D and pierces up to 3 enemies. Fire rate -60%, range -15%.",
            StormRelay => "Unique. Chain jumps 4 times for 50% D each. Fire rate -50%.",
            Reinforced => "Max hull +25%, move speed -10%.",
            Lightweight => "Max hull -15%, move speed +15%.",
            Ablative => "The first hit every 8 s is halved. Max hull -10%.",
            EmergencyBulkhead => "Unique. Once per mission a fatal hit leaves 1 hull and 1 s of immunity. Max hull -25%.",
            LongLens => "Gun range +25%, fire rate -10%.",
            CloseTracker => "Gun fire rate +10%, range -20%.",
        }
    }
}

/// What is in each socket (`None`: the stock part). Plain `Copy` data so
/// it can ride in [`crate::Loadout`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub struct Modules {
    #[serde(default)]
    pub engine: Option<Module>,
    #[serde(default)]
    pub extra: Option<Module>,
    #[serde(default)]
    pub main_gun: Option<Module>,
    #[serde(default)]
    pub armor: Option<Module>,
    #[serde(default)]
    pub targeting: Option<Module>,
}

impl Modules {
    /// Every socket stock (the `Default`, usable in a `const`).
    pub const STOCK: Self = Self {
        engine: None,
        extra: None,
        main_gun: None,
        armor: None,
        targeting: None,
    };

    pub fn get(&self, socket: Socket) -> Option<Module> {
        match socket {
            Socket::Engine => self.engine,
            Socket::Extra => self.extra,
            Socket::MainGun => self.main_gun,
            Socket::Armor => self.armor,
            Socket::Targeting => self.targeting,
        }
    }

    pub fn slot_mut(&mut self, socket: Socket) -> &mut Option<Module> {
        match socket {
            Socket::Engine => &mut self.engine,
            Socket::Extra => &mut self.extra,
            Socket::MainGun => &mut self.main_gun,
            Socket::Armor => &mut self.armor,
            Socket::Targeting => &mut self.targeting,
        }
    }

    /// Whether `m` is fitted anywhere.
    pub fn has(&self, m: Module) -> bool {
        Socket::ALL.iter().any(|&s| self.get(s) == Some(m))
    }

    /// The same modules with anything that can't go on `kind` (wrong hull
    /// or wrong socket) back to stock, so a bad save or peer config can't
    /// put a Kite engine on a Bulwark.
    pub fn validated(self, kind: ShipKind) -> Self {
        let mut out = Self::default();
        for s in Socket::ALL {
            if let Some(m) = self.get(s).filter(|m| m.socket() == s && m.fits(kind)) {
                *out.slot_mut(s) = Some(m);
            }
        }
        out
    }
}

/// `v * pct / 100`, rounded to nearest (BATTLE.md: percentages multiply).
pub const fn pct(v: i32, pct: i32) -> i32 {
    (v * pct + 50) / 100
}

const fn pct_u(v: u32, p: u32) -> u32 {
    (v * p + 50) / 100
}

/// Everything the modules change, as plain numbers, before Workshop
/// upgrades and the Training Room. Stock modules give today's values.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct SkillParams {
    /// Percent multipliers for max hull, move speed, gun damage, gun
    /// interval (higher = slower) and gun range.
    pub hull_pct: i32,
    pub speed_pct: i32,
    pub gun_damage_pct: i32,
    pub gun_interval_pct: u32,
    pub gun_range_pct: i32,
    /// Main-gun shots pierce up to this many enemies (0: they don't, except
    /// a full heavy charge, which pierces everything).
    pub gun_pierce: u8,
    /// Chain: how many jumps, and each one's damage as % of D (for jump 1
    /// and for later jumps).
    pub chain_jumps: u8,
    pub chain_first_pct: i32,
    pub chain_later_pct: i32,
    /// Incendiary: burn per second as % of the hit's damage (0: none).
    pub burn_pct: i32,
    /// Splinter: bolts on a direct gun kill (0: none).
    pub splinters: u8,
    /// Skill 1 (before Training Room).
    pub skill1_cooldown: u32,
    pub skill1_charges: u8,
    /// Afterburn dash, px.
    pub dash_distance: i32,
    /// Ion Wake / Furnace Core trail: damage per second (0: no trail) and
    /// how long it lasts, ticks.
    pub wake_dps: i32,
    pub wake_ticks: u32,
    /// Bastion.
    pub shield: i32,
    pub shield_ticks: u32,
    pub reactive: bool,
    pub overcharge: bool,
    /// Skill 2 (before Training Room).
    pub skill2_cooldown: u32,
    /// Scatter: bolts, angle between bolts (`trig` units), damage per
    /// bolt, and how many enemies each bolt can hit (1: the first only).
    pub scatter_bolts: i32,
    pub scatter_step: i32,
    pub scatter_damage: i32,
    pub scatter_hits: u8,
    /// Shockwave: damage, radius, push (negative: a pull) and whether an
    /// Echo pulse follows.
    pub wave_damage: i32,
    pub wave_radius: i32,
    pub wave_push: i32,
    pub echo: bool,
    /// Recovery Rig, Ablative, Emergency Bulkhead.
    pub recovery: bool,
    pub ablative: bool,
    pub bulkhead: bool,
}

impl SkillParams {
    pub fn new(kind: ShipKind, m: Modules) -> Self {
        use Module::*;
        let (skill1_cooldown, skill2_cooldown) = match kind {
            ShipKind::Kite => (AFTERBURN_COOLDOWN, SCATTER_COOLDOWN),
            ShipKind::Bulwark => (BASTION_COOLDOWN, SHOCKWAVE_COOLDOWN),
        };
        let mut p = Self {
            hull_pct: 100,
            speed_pct: 100,
            gun_damage_pct: 100,
            gun_interval_pct: 100,
            gun_range_pct: 100,
            gun_pierce: 0,
            chain_jumps: 0,
            chain_first_pct: 0,
            chain_later_pct: 0,
            burn_pct: 0,
            splinters: 0,
            skill1_cooldown,
            skill1_charges: 1,
            dash_distance: AFTERBURN_DISTANCE,
            wake_dps: 0,
            wake_ticks: 0,
            shield: BASTION_SHIELD,
            shield_ticks: BASTION_DURATION,
            reactive: false,
            overcharge: false,
            skill2_cooldown,
            scatter_bolts: SCATTER_BOLTS,
            scatter_step: SCATTER_STEP,
            scatter_damage: SCATTER_DAMAGE,
            scatter_hits: 1,
            wave_damage: SHOCKWAVE_DAMAGE,
            wave_radius: SHOCKWAVE_RADIUS,
            wave_push: SHOCKWAVE_PUSH,
            echo: false,
            recovery: false,
            ablative: false,
            bulkhead: false,
        };
        let m = m.validated(kind);
        match m.engine {
            Some(IonWake) => {
                (p.wake_dps, p.wake_ticks) = (ION_WAKE_DPS, ION_WAKE_TICKS);
                p.skill1_cooldown = ticks(5, 1);
            }
            Some(FurnaceCore) => {
                (p.wake_dps, p.wake_ticks) = (FURNACE_WAKE_DPS, FURNACE_WAKE_TICKS);
                p.skill1_cooldown = ticks(6, 1);
            }
            Some(TwinBurn) => {
                p.skill1_charges = 2;
                p.skill1_cooldown = ticks(5, 1);
                p.dash_distance = 120;
            }
            Some(LongBurn) => {
                p.dash_distance = 240;
                p.skill1_cooldown = ticks(6, 1);
            }
            Some(ReactivePlating) => (p.shield, p.reactive) = (30, true),
            Some(Overcharge) => (p.shield, p.overcharge) = (30, true),
            Some(DeepBastion) => {
                (p.shield, p.shield_ticks) = (60, ticks(6, 1));
                p.skill1_cooldown = ticks(16, 1);
            }
            Some(CruiseDrive) => {
                p.speed_pct = pct(p.speed_pct, 110);
                p.skill1_cooldown = pct_u(p.skill1_cooldown, 115);
            }
            _ => {}
        }
        match m.extra {
            Some(Flechettes) => (p.scatter_hits, p.scatter_damage) = (3, 4),
            Some(FocusBarrel) => {
                (p.scatter_bolts, p.scatter_step, p.scatter_damage) = (3, 17, 12);
                p.skill2_cooldown = ticks(7, 1);
            }
            Some(WideSweep) => {
                (p.scatter_bolts, p.scatter_step, p.scatter_damage) = (7, 33, 5);
                p.skill2_cooldown = ticks(7, 1);
            }
            Some(Implosion) => (p.wave_push, p.wave_damage) = (-80, 12),
            Some(GravityHeart) => {
                (p.wave_push, p.wave_damage, p.wave_radius) = (-80, 8, 200);
                p.skill2_cooldown = ticks(12, 1);
            }
            Some(Echo) => (p.wave_damage, p.echo) = (10, true),
            Some(Repulsor) => {
                (p.wave_radius, p.wave_push, p.wave_damage) = (200, 140, 10);
                p.skill2_cooldown = ticks(11, 1);
            }
            Some(RecoveryRig) => p.recovery = true,
            _ => {}
        }
        match m.main_gun {
            Some(Chain) => {
                (p.chain_jumps, p.chain_first_pct, p.chain_later_pct) = (2, 50, 25);
                p.gun_interval_pct = 120;
            }
            Some(StormRelay) => {
                (p.chain_jumps, p.chain_first_pct, p.chain_later_pct) = (4, 50, 50);
                p.gun_interval_pct = 150;
            }
            Some(Incendiary) => (p.burn_pct, p.gun_interval_pct) = (25, 120),
            Some(Splinter) => (p.splinters, p.gun_interval_pct) = (3, 120),
            Some(Rail) => {
                (p.gun_damage_pct, p.gun_pierce) = (150, 3);
                (p.gun_interval_pct, p.gun_range_pct) = (160, 85);
            }
            _ => {}
        }
        match m.armor {
            Some(Reinforced) => {
                p.hull_pct = pct(p.hull_pct, 125);
                p.speed_pct = pct(p.speed_pct, 90);
            }
            Some(Lightweight) => {
                p.hull_pct = pct(p.hull_pct, 85);
                p.speed_pct = pct(p.speed_pct, 115);
            }
            Some(Ablative) => (p.hull_pct, p.ablative) = (pct(p.hull_pct, 90), true),
            Some(EmergencyBulkhead) => (p.hull_pct, p.bulkhead) = (pct(p.hull_pct, 75), true),
            _ => {}
        }
        match m.targeting {
            Some(LongLens) => {
                p.gun_range_pct = pct(p.gun_range_pct, 125);
                p.gun_interval_pct = pct_u(p.gun_interval_pct, 110);
            }
            Some(CloseTracker) => {
                p.gun_range_pct = pct(p.gun_range_pct, 80);
                p.gun_interval_pct = pct_u(p.gun_interval_pct, 90);
            }
            _ => {}
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_round_trip() {
        let mut ids: Vec<_> = Module::ALL.iter().map(|m| m.id()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), Module::ALL.len());
        for m in Module::ALL {
            assert_eq!(Module::from_id(m.id()), Some(m));
        }
        assert_eq!(Module::ALL.iter().filter(|m| m.unique()).count(), 4);
    }

    #[test]
    fn stock_modules_change_nothing() {
        for kind in [ShipKind::Kite, ShipKind::Bulwark] {
            let p = SkillParams::new(kind, Modules::default());
            assert_eq!(
                (p.hull_pct, p.speed_pct, p.gun_interval_pct),
                (100, 100, 100)
            );
            assert_eq!(p.skill1_charges, 1);
            assert_eq!(p.dash_distance, AFTERBURN_DISTANCE);
            assert_eq!(p.scatter_bolts, SCATTER_BOLTS);
            assert_eq!(p.wave_push, SHOCKWAVE_PUSH);
        }
    }

    #[test]
    fn wrong_hull_and_wrong_socket_fall_back_to_stock() {
        let m = Modules {
            engine: Some(Module::TwinBurn),
            extra: Some(Module::Chain),
            armor: Some(Module::Reinforced),
            ..Modules::default()
        };
        let v = m.validated(ShipKind::Bulwark);
        assert_eq!(v.engine, None, "a Kite engine doesn't fit a Bulwark");
        assert_eq!(v.extra, None, "a gun mod doesn't go in the extra socket");
        assert_eq!(v.armor, Some(Module::Reinforced), "armor fits either hull");
        assert_eq!(m.validated(ShipKind::Kite).engine, Some(Module::TwinBurn));
    }
}
