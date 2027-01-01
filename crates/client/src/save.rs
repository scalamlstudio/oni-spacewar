//! Versioned client save data. This stays outside rollback; missions receive
//! only deterministic config derived from the loaded save.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::layout::{Carrier, ItemId};
use crate::workshop::Cost;

/// v2 (TAKOAI-42): adds `last_result` and `missions_won`. v3 (TAKOAI-56):
/// adds `carrier`, the 2.5D carrier layout. v4 (TAKOAI-60): the Dock is a
/// one-berth room and the carrier has two. v5 (TAKOAI-90): `carrier` is the
/// Revision 3 interior (rooms and items); a v1–v4 layout is refunded and
/// replaced by the starting one. v6 (TAKOAI-122): adds the ship-module
/// inventory (`module_items`, `next_module_id`) and each ship's fitted
/// modules (`Equipment::modules`); an older save keeps flying stock and
/// receives the starter set. v7 (TAKOAI-200): adds the player's
/// `star_chart` (design/STAR_SYSTEM_PLAN.md § 2.4); an older save gets a new
/// chart at the home system (with its generated starter links). Older saves
/// load through [`migrate`]; every added field defaults.
pub const SAVE_VERSION: u32 = 7;
/// The first version with a star chart.
const FIRST_CHART_VERSION: u32 = 7;
/// The first version with ship modules.
const FIRST_MODULES_VERSION: u32 = 6;
/// The last version whose `carrier` field is a Revision 1 layout.
const LAST_REV1_VERSION: u32 = 4;
const OLDEST_SUPPORTED_VERSION: u32 = 1;
const SAVE_FILE_NAME: &str = "save.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveGame {
    pub version: u32,
    pub credits: u32,
    pub resources: BTreeMap<String, u32>,
    pub purchased_upgrades: BTreeSet<String>,
    pub selected_battleship: String,
    /// The single main gun saves had before equipment was kept per ship
    /// (TAKOAI-134). Only read by [`migrate`], which gives it to every ship
    /// without its own entry in `equipment`; kept so older builds can still
    /// read the save. Older saves default to the semi-auto.
    #[serde(default)]
    pub main_gun: sim::MainGun,
    /// Each battleship's equipment by ship ID, changed at its Berth
    /// (TAKOAI-134). A ship without an entry flies the defaults.
    #[serde(default)]
    pub equipment: BTreeMap<String, Equipment>,
    /// The mission the next launch flies, picked at the Command Console
    /// (decision B5: Elimination or Guardian Hunt). Older saves default to
    /// Elimination.
    #[serde(default)]
    pub mission_kind: sim::MissionKind,
    /// Missions played (also seeds the next mission).
    pub mission_count: u32,
    /// Outcome of the most recent mission; drives the crew's reaction lines.
    #[serde(default)]
    pub last_result: LastResult,
    #[serde(default)]
    pub missions_won: u32,
    /// The carrier's rooms and items (design/READINESS.md § Carrier › Save
    /// (version 5)). Checked on load; see [`migrate`].
    #[serde(default)]
    pub carrier: Carrier,
    /// Every ship-module item the player owns, fitted or not (TAKOAI-122,
    /// `crate::modules`).
    #[serde(default)]
    pub module_items: Vec<crate::modules::ModuleItem>,
    /// The next module item ID to hand out (IDs start at 1).
    #[serde(default)]
    pub next_module_id: u32,
    /// Where the carrier is and what the player has observed, visited and
    /// linked (TAKOAI-200). `current` picks the mission's star system.
    #[serde(default = "starmap::home_chart")]
    pub star_chart: starmap::StarChart,
}

/// What one battleship carries, changed at its Berth's loadout screen and
/// launched through `sim::Loadout`, so every peer flies the same ship.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Equipment {
    /// The main gun (design/BATTLE.md B8).
    #[serde(default)]
    pub main_gun: sim::MainGun,
    /// The module item in each socket (TAKOAI-122); empty = stock.
    #[serde(default)]
    pub modules: crate::modules::Fitted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LastResult {
    #[default]
    None,
    Success,
    Failed,
}

/// What a new game starts with. Loading a save keeps that save's balances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartingResources {
    pub credits: u32,
    pub void_crystal: u32,
}

/// Demo Spec § Workshop upgrades: a new game starts with nothing.
#[cfg_attr(not(test), allow(dead_code))] // Unused while the test values are live.
pub const RELEASE_STARTING_RESOURCES: StartingResources = StartingResources {
    credits: 0,
    void_crystal: 0,
};

/// TEST VALUES (TAKOAI-97): lets Wei try the Workshop and carrier without
/// grinding missions. Lower these before a real release.
pub const TEST_BUILD_STARTING_RESOURCES: StartingResources = StartingResources {
    credits: 10_000,
    void_crystal: 1_000,
};

/// The balances [`SaveGame::default`] (every new game) starts with. To
/// restore the release values, point this at [`RELEASE_STARTING_RESOURCES`].
pub const STARTING_RESOURCES: StartingResources = TEST_BUILD_STARTING_RESOURCES;

impl Default for SaveGame {
    fn default() -> Self {
        let mut resources = BTreeMap::new();
        resources.insert(
            crate::mission::VOID_CRYSTAL_ID.to_string(),
            STARTING_RESOURCES.void_crystal,
        );
        let mut save = Self {
            version: SAVE_VERSION,
            credits: STARTING_RESOURCES.credits,
            resources,
            purchased_upgrades: BTreeSet::new(),
            selected_battleship: crate::mission::KITE_ID.to_string(),
            main_gun: sim::MainGun::SemiAuto,
            equipment: [crate::mission::KITE_ID, crate::mission::BULWARK_ID]
                .map(|id| (id.to_string(), Equipment::default()))
                .into(),
            mission_kind: sim::MissionKind::Elimination,
            mission_count: 0,
            last_result: LastResult::None,
            missions_won: 0,
            carrier: Carrier::starting(),
            module_items: Vec::new(),
            next_module_id: 1,
            star_chart: starmap::home_chart(),
        };
        crate::modules::grant_starter_set(&mut save);
        save
    }
}

/// Salvage Sorter: +25% of what a successful mission keeps (success bonus
/// included), rounded down.
pub const SALVAGE_BONUS_PCT: u32 = 25;

impl SaveGame {
    /// The equipment battleship `ship_id` launches with.
    pub fn equipment_of(&self, ship_id: &str) -> Equipment {
        self.equipment.get(ship_id).copied().unwrap_or_default()
    }

    /// Battleship `ship_id`'s equipment, to change at its Berth.
    pub fn equipment_mut(&mut self, ship_id: &str) -> &mut Equipment {
        self.equipment.entry(ship_id.to_string()).or_default()
    }

    /// A new game at [`RELEASE_STARTING_RESOURCES`], for tests whose
    /// arithmetic assumes the release start.
    #[cfg(test)]
    pub(crate) fn release_start() -> Self {
        let mut save = Self {
            credits: RELEASE_STARTING_RESOURCES.credits,
            ..Self::default()
        };
        save.resources.insert(
            crate::mission::VOID_CRYSTAL_ID.to_string(),
            RELEASE_STARTING_RESOURCES.void_crystal,
        );
        save
    }

    /// What the Salvage Sorter adds to a mission that kept `credits` and
    /// `resources`: nothing on failure or without a finished one.
    pub fn salvage_bonus(
        &self,
        success: bool,
        credits: u32,
        resources: &BTreeMap<String, u32>,
    ) -> (u32, BTreeMap<String, u32>) {
        if !success || !self.carrier.has_finished(ItemId::SalvageSorter) {
            return (0, BTreeMap::new());
        }
        let pct = |v: u32| v.saturating_mul(SALVAGE_BONUS_PCT) / 100;
        let extra = resources
            .iter()
            .map(|(id, v)| (id.clone(), pct(*v)))
            .filter(|(_, v)| *v > 0)
            .collect();
        (pct(credits), extra)
    }

    /// Books a finished mission: adds what the player keeps (plus the
    /// Salvage Sorter's share) and counts it.
    pub fn record_mission_return(
        &mut self,
        success: bool,
        credits: u32,
        resources: &BTreeMap<String, u32>,
    ) {
        let (bonus_credits, bonus) = self.salvage_bonus(success, credits, resources);
        self.credits = self
            .credits
            .saturating_add(credits)
            .saturating_add(bonus_credits);
        for (id, amount) in resources.iter().chain(&bonus) {
            let v = self.resources.entry(id.clone()).or_default();
            *v = v.saturating_add(*amount);
        }
        self.mission_count = self.mission_count.saturating_add(1);
        if success {
            self.missions_won = self.missions_won.saturating_add(1);
        }
        self.last_result = if success {
            LastResult::Success
        } else {
            LastResult::Failed
        };
    }
}

#[derive(Debug)]
pub enum SaveError {
    Io(io::Error),
    Json(serde_json::Error),
    VersionMismatch { found: u32, expected: u32 },
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::Io(e) => write!(f, "{e}"),
            SaveError::Json(e) => write!(f, "{e}"),
            SaveError::VersionMismatch { found, expected } => {
                write!(
                    f,
                    "save version {found} is not supported (expected {expected})"
                )
            }
        }
    }
}

impl std::error::Error for SaveError {}

impl From<io::Error> for SaveError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for SaveError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

pub fn save_path() -> PathBuf {
    if let Ok(dir) = std::env::var("ONI_SAVE_DIR") {
        return PathBuf::from(dir).join(SAVE_FILE_NAME);
    }
    data_dir().join("oni-spacewar").join(SAVE_FILE_NAME)
}

fn data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(dir) = std::env::var("APPDATA") {
            return PathBuf::from(dir);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support");
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(dir) = std::env::var("XDG_DATA_HOME") {
            return PathBuf::from(dir);
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".local").join("share");
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn load(path: &Path) -> Result<SaveGame, SaveError> {
    from_json(&fs::read(path)?)
}

/// Parses a save of any supported version and brings it up to
/// [`SAVE_VERSION`] ([`migrate`]). Up to v4 the `carrier` field holds a
/// Revision 1 layout; it is taken out and handed to the migration. Early
/// v5 builds still kept the Revision 1 layout their scene ran on in
/// `carrier_rev1`; it is taken out the same way and refunded.
pub fn from_json(bytes: &[u8]) -> Result<SaveGame, SaveError> {
    let mut value: serde_json::Value = serde_json::from_slice(bytes)?;
    let version = value.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
    let mut old_carrier = None;
    if let Some(obj) = value.as_object_mut() {
        let rev1 = obj.remove("carrier_rev1");
        old_carrier = if version <= LAST_REV1_VERSION as u64 {
            obj.remove("carrier")
        } else {
            rev1
        };
    }
    let save: SaveGame = serde_json::from_value(value)?;
    let old_carrier = match old_carrier {
        Some(v) => Some(serde_json::from_value(v)?),
        None => None,
    };
    migrate(save, old_carrier)
}

/// Brings an older save up to [`SAVE_VERSION`]. Every field added since v1
/// has a serde default, so upgrading is mostly stamping the new version;
/// the next store writes it back in the current format. Newer saves are
/// refused.
///
/// v1–v4 (§ Carrier › Save › Migration): `old_carrier` is the save's
/// Revision 1 layout, if it had one. The full cost of every room and
/// corridor the player built in it is refunded at Revision 1's prices
/// ([`rev1::refund`]) and the carrier becomes the starting layout.
/// Credits, Void Crystal, upgrades, stats and the last ship are kept. A v5
/// save's leftover `carrier_rev1` is refunded the same way (its `carrier`
/// is kept).
///
/// Then the layout is checked: a broken one resets to the starting layout
/// and refunds every non-starter room and item (unknown IDs refund
/// nothing), with a warning.
pub fn migrate(
    mut save: SaveGame,
    old_carrier: Option<rev1::Layout>,
) -> Result<SaveGame, SaveError> {
    if !(OLDEST_SUPPORTED_VERSION..=SAVE_VERSION).contains(&save.version) {
        return Err(SaveError::VersionMismatch {
            found: save.version,
            expected: SAVE_VERSION,
        });
    }
    let refund = old_carrier
        .map(|old| rev1::refund(&old, save.version))
        .unwrap_or_default();
    add_refund(&mut save, refund);
    if save.version <= LAST_REV1_VERSION {
        save.carrier = Carrier::starting();
    }
    // Saves from before per-ship equipment (TAKOAI-134) had one gun for
    // every ship: each ship keeps it.
    for id in [crate::mission::KITE_ID, crate::mission::BULWARK_ID] {
        save.equipment.entry(id.to_string()).or_insert(Equipment {
            main_gun: save.main_gun,
            ..Equipment::default()
        });
    }
    // Saves from before ship modules fly stock and get the starter set
    // (until drops exist, TAKOAI-123).
    if save.version < FIRST_MODULES_VERSION && save.module_items.is_empty() {
        crate::modules::grant_starter_set(&mut save);
    }
    crate::modules::normalize(&mut save);
    // Saves from before the star chart start at home; a chart this build
    // can't use (another universe or generator, unknown ids) does too.
    if save.version < FIRST_CHART_VERSION {
        save.star_chart = starmap::home_chart();
    }
    save.star_chart.normalize();
    if let Err(e) = save.star_chart.validate(starmap::atlas()) {
        eprintln!("warning: saved star chart is unusable ({e:?}); reset to the home system");
        save.star_chart = starmap::home_chart();
    }
    save.version = SAVE_VERSION;
    save.carrier.normalize();
    if let Err(e) = save.carrier.validate() {
        let refund = save.carrier.refund();
        eprintln!(
            "warning: saved carrier layout is invalid ({e:?}); reset to the starting layout, refunded {} cr + {} VC",
            refund.credits, refund.void_crystal
        );
        add_refund(&mut save, refund);
        save.carrier = Carrier::starting();
    }
    Ok(save)
}

/// What the save migration still reads of the retired Revision 1 carrier
/// (rooms and corridors on 12 × 8 cells, saves v3–v4 and early v5's
/// `carrier_rev1`): just enough to refund what the player built at
/// Revision 1's prices, which live only here (design/READINESS.md
/// § Carrier › Save › Migration).
pub mod rev1 {
    use serde::Deserialize;

    use crate::workshop::Cost;

    #[derive(Clone, Debug, Default, Deserialize)]
    pub struct Layout {
        #[serde(default)]
        pub rooms: Vec<Room>,
        #[serde(default)]
        pub corridors: Vec<(i32, i32)>,
    }

    #[derive(Clone, Debug, Deserialize)]
    pub struct Room {
        pub id: String,
        pub x: i32,
        pub y: i32,
    }

    const CORRIDOR: Cost = Cost {
        credits: 10,
        void_crystal: 0,
    };

    /// The v4 starting corridors; the starting rooms cost nothing.
    const STARTING_CORRIDORS: [(i32, i32); 10] = [
        (1, 3),
        (2, 3),
        (3, 3),
        (4, 3),
        (3, 4),
        (3, 5),
        (3, 6),
        (4, 7),
        (5, 7),
        (6, 7),
    ];

    fn room_cost(id: &str) -> Option<Cost> {
        match id {
            "salvage_bay" => Some(Cost {
                credits: 120,
                void_crystal: 3,
            }),
            "training_room" => Some(Cost {
                credits: 200,
                void_crystal: 6,
            }),
            _ => None,
        }
    }

    /// The full cost of every room and corridor the player built in `old`,
    /// a save of `version`. Unknown rooms refund nothing. Up to v3 a Dock
    /// had two berths and the three corridors on the row below it weren't
    /// part of the starting carrier yet (v4 added them), so there a player
    /// corridor on that row counts too.
    pub fn refund(old: &Layout, version: u32) -> Cost {
        let mut total = Cost::default();
        let mut add = |c: Cost| {
            total.credits = total.credits.saturating_add(c.credits);
            total.void_crystal = total.void_crystal.saturating_add(c.void_crystal);
        };
        for c in old.rooms.iter().filter_map(|r| room_cost(&r.id)) {
            add(c);
        }
        let v3_dock_row = |c: &(i32, i32)| {
            version <= 3
                && old
                    .rooms
                    .iter()
                    .any(|r| r.id == "dock" && c.1 == r.y + 3 && (r.x..r.x + 3).contains(&c.0))
        };
        let mut corridors = old.corridors.clone();
        corridors.sort_unstable();
        corridors.dedup();
        for c in &corridors {
            if !STARTING_CORRIDORS.contains(c) || v3_dock_row(c) {
                add(CORRIDOR);
            }
        }
        total
    }
}

fn add_refund(save: &mut SaveGame, refund: Cost) {
    save.credits = save.credits.saturating_add(refund.credits);
    let vc = save
        .resources
        .entry(crate::mission::VOID_CRYSTAL_ID.to_string())
        .or_default();
    *vc = vc.saturating_add(refund.void_crystal);
}

/// `--chart-current G04-000` (dev): moves the saved chart's carrier to
/// `system` (as arriving there would) and stores the save; with no save
/// yet, a new game is stored there. Returns the stored save.
pub fn set_chart_current(path: &Path, system: starmap::SystemId) -> Result<SaveGame, SaveError> {
    let mut save = match load(path) {
        Ok(s) => s,
        Err(SaveError::Io(e)) if e.kind() == io::ErrorKind::NotFound => SaveGame::default(),
        Err(e) => return Err(e),
    };
    save.star_chart.arrive(system);
    store(path, &save)?;
    Ok(save)
}

pub fn store(path: &Path, save: &SaveGame) -> Result<(), SaveError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(save)?;
    fs::write(path, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(name: &str) -> PathBuf {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("oni-spacewar-{name}-{id}.json"))
    }

    #[test]
    fn save_round_trip() {
        let path = temp_file("round-trip");
        let mut save = SaveGame {
            credits: 275,
            last_result: LastResult::Failed,
            ..Default::default()
        };
        save.resources.insert("alloy".to_string(), 4);
        save.purchased_upgrades.insert("demo-drive".to_string());
        store(&path, &save).unwrap();
        assert_eq!(load(&path).unwrap(), save);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn v1_save_loads_and_migrates() {
        // A save written by the TAKOAI-40/41 builds (v1, no `missions_won`;
        // the first v1 builds had no `last_result` either).
        let path = temp_file("v1");
        let v1 = r#"{"version":1,"credits":120,"resources":{"void_crystal":3},
            "purchased_upgrades":["weapon_tuning_1"],"selected_battleship":"bulwark",
            "tutorial_seen":[],"mission_count":2}"#;
        fs::write(&path, v1).unwrap();
        let save = load(&path).unwrap();
        assert_eq!(save.version, SAVE_VERSION);
        assert_eq!((save.credits, save.mission_count), (120, 2));
        assert_eq!(save.last_result, LastResult::None);
        assert_eq!(save.missions_won, 0);
        assert!(save.purchased_upgrades.contains("weapon_tuning_1"));
        let _ = fs::remove_file(path);
    }

    /// TAKOAI-134: a save from before per-ship equipment gives its one
    /// gun to every ship; changing one ship's gun leaves the other's.
    #[test]
    fn the_old_single_gun_migrates_to_every_ship() {
        let path = temp_file("single-gun");
        let old = r#"{"version":5,"credits":0,"resources":{},
            "purchased_upgrades":[],"selected_battleship":"kite",
            "main_gun":"Heavy","mission_count":0}"#;
        fs::write(&path, old).unwrap();
        let mut save = load(&path).unwrap();
        for id in [crate::mission::KITE_ID, crate::mission::BULWARK_ID] {
            assert_eq!(save.equipment_of(id).main_gun, sim::MainGun::Heavy, "{id}");
        }
        save.equipment_mut(crate::mission::KITE_ID).main_gun = sim::MainGun::SemiAuto;
        store(&path, &save).unwrap();
        let save = load(&path).unwrap();
        assert_eq!(
            save.equipment_of(crate::mission::KITE_ID).main_gun,
            sim::MainGun::SemiAuto
        );
        assert_eq!(
            save.equipment_of(crate::mission::BULWARK_ID).main_gun,
            sim::MainGun::Heavy
        );
        let _ = fs::remove_file(path);
    }

    /// TAKOAI-122: a v5 save keeps everything, flies stock and gets the
    /// starter set of modules once; fitted modules survive a round trip.
    #[test]
    fn v5_save_gets_the_starter_modules_and_fitted_modules_persist() {
        let mut v5 = serde_json::to_value(SaveGame::default()).unwrap();
        let obj = v5.as_object_mut().unwrap();
        obj.insert("version".into(), 5.into());
        obj.remove("module_items");
        obj.remove("next_module_id");
        obj.insert("credits".into(), 77.into());
        for e in obj["equipment"].as_object_mut().unwrap().values_mut() {
            e.as_object_mut().unwrap().remove("modules");
        }
        let mut save = from_json(&serde_json::to_vec(&v5).unwrap()).unwrap();
        assert_eq!(save.version, SAVE_VERSION);
        assert_eq!(save.credits, 77);
        let starter = crate::modules::starter_set().len();
        assert_eq!(save.module_items.len(), starter);
        for id in [crate::mission::KITE_ID, crate::mission::BULWARK_ID] {
            assert_eq!(
                crate::modules::sim_modules(&save, id),
                sim::Modules::default()
            );
        }
        let rail = save
            .module_items
            .iter()
            .find(|i| i.template == "rail")
            .unwrap()
            .id;
        crate::modules::fit(
            &mut save,
            crate::mission::BULWARK_ID,
            sim::Socket::MainGun,
            Some(rail),
        )
        .unwrap();
        let again = from_json(&serde_json::to_vec(&save).unwrap()).unwrap();
        assert_eq!(again, save, "a v6 save is not granted the set twice");
        assert_eq!(
            crate::modules::sim_modules(&again, crate::mission::BULWARK_ID).main_gun,
            Some(sim::Module::Rail)
        );
        // And the launch carries it into the sim.
        let mut again = again;
        again.selected_battleship = crate::mission::BULWARK_ID.to_string();
        let config = crate::mission::config_from_save(&again, None);
        assert_eq!(
            config.ship_loadouts[0].modules.main_gun,
            Some(sim::Module::Rail)
        );
        let sim = crate::mission::launch_sim(&config);
        assert_eq!(sim.ships[0].stats.skills.gun_pierce, 3);
    }

    fn vc(save: &SaveGame) -> u32 {
        save.resources["void_crystal"]
    }

    #[test]
    fn v2_save_migrates_to_the_starting_carrier() {
        let path = temp_file("v2");
        let v2 = r#"{"version":2,"credits":300,"resources":{"void_crystal":7},
            "purchased_upgrades":[],"selected_battleship":"kite",
            "tutorial_seen":["carrier_walk"],"mission_count":3,
            "last_result":"Success","missions_won":2}"#;
        fs::write(&path, v2).unwrap();
        let save = load(&path).unwrap();
        assert_eq!(save.version, SAVE_VERSION);
        assert_eq!(save.carrier, Carrier::starting());
        assert_eq!((save.credits, save.missions_won), (300, 2));
        // Written back in the current version with the new layout.
        store(&path, &save).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            text.contains(&format!(r#""version": {SAVE_VERSION}"#)),
            "{text}"
        );
        assert!(text.contains(r#""id": "command_console""#), "{text}");
        assert_eq!(load(&path).unwrap(), save);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn retired_hint_fields_load_and_are_dropped() {
        // TAKOAI-98 retired the in-scene tip box. Saves from earlier builds
        // still carry its `tutorial_seen` and `carrier_refit` fields: they
        // load, and the next write leaves them out.
        let mut v5 = serde_json::to_value(SaveGame {
            credits: 42,
            ..SaveGame::release_start()
        })
        .unwrap();
        v5["tutorial_seen"] = serde_json::json!(["carrier_walk", "battle_move"]);
        v5["carrier_refit"] = serde_json::json!(true);
        let save = from_json(&serde_json::to_vec(&v5).unwrap()).unwrap();
        assert_eq!(save.credits, 42);
        let text = serde_json::to_string(&save).unwrap();
        assert!(!text.contains("tutorial_seen"), "{text}");
        assert!(!text.contains("carrier_refit"), "{text}");
    }

    #[test]
    fn v3_save_refunds_every_player_piece_at_revision_1_prices() {
        // A v3 save with the spec's Salvage Bay off the old Dock's E door,
        // a player corridor (5,7) where v4's Dock link went and one more at
        // (8,6): Salvage Bay 120 cr + 3 VC and two corridors at 10 cr.
        let v3 = br#"{"version":3,"credits":5,"resources":{"void_crystal":1},
            "purchased_upgrades":["hull_plating_1"],"selected_battleship":"bulwark",
            "tutorial_seen":[],"mission_count":4,"last_result":"Success","missions_won":3,
            "carrier":{"rooms":[{"id":"bridge","x":0,"y":1},{"id":"crew_quarters","x":4,"y":1},
              {"id":"dock","x":4,"y":4},{"id":"salvage_bay","x":9,"y":5},
              {"id":"workshop","x":0,"y":4}],
              "corridors":[[1,3],[2,3],[3,3],[3,4],[3,5],[3,6],[4,3],[5,7],[8,6]]}}"#;
        let save = from_json(v3).unwrap();
        assert_eq!(save.version, SAVE_VERSION);
        assert_eq!(save.carrier, Carrier::starting());
        assert_eq!((save.credits, vc(&save)), (5 + 120 + 10 + 10, 1 + 3));
        assert_eq!(save.selected_battleship, "bulwark");
        assert!(save.purchased_upgrades.contains("hull_plating_1"));
    }

    #[test]
    fn v3_dock_that_cant_split_refunds_only_player_pieces() {
        // The old Dock moved off its starting spot (a broken v3 layout):
        // only the player's own corridor (8,3) is refunded.
        let v3 = br#"{"version":3,"credits":0,"resources":{"void_crystal":0},
            "purchased_upgrades":[],"selected_battleship":"kite",
            "tutorial_seen":[],"mission_count":0,
            "carrier":{"rooms":[{"id":"bridge","x":0,"y":1},{"id":"dock","x":8,"y":0}],
              "corridors":[[1,3],[2,3],[8,3]]}}"#;
        let save = from_json(v3).unwrap();
        assert_eq!(save.carrier, Carrier::starting());
        assert_eq!((save.credits, vc(&save)), (10, 0));
    }

    /// The v4 starting carrier plus the spec's old examples: a Salvage Bay
    /// on its corridor (8,6) and a Training Room on its corridor (6,1).
    const V4_BUILT: &str = r#"{"rooms":[{"id":"bridge","x":0,"y":1},
        {"id":"crew_quarters","x":4,"y":1},{"id":"dock","x":4,"y":4},{"id":"dock","x":6,"y":4},
        {"id":"salvage_bay","x":9,"y":5},{"id":"training_room","x":7,"y":0},
        {"id":"workshop","x":0,"y":4}],
        "corridors":[[1,3],[2,3],[3,3],[3,4],[3,5],[3,6],[4,3],[4,7],[5,7],[6,1],[6,7],[8,6]]}"#;

    #[test]
    fn v4_save_refunds_rooms_and_corridors() {
        let mut v4 = serde_json::to_value(SaveGame {
            version: 4,
            credits: 7,
            ..SaveGame::release_start()
        })
        .unwrap();
        let obj = v4.as_object_mut().unwrap();
        obj.insert("carrier".into(), serde_json::from_str(V4_BUILT).unwrap());
        let save = from_json(&serde_json::to_vec(&v4).unwrap()).unwrap();
        assert_eq!(save.carrier, Carrier::starting());
        assert_eq!((save.credits, vc(&save)), (7 + 120 + 200 + 20, 3 + 6));
        // The Revision 1 layout is gone from the file.
        let text = serde_json::to_string(&save).unwrap();
        assert!(!text.contains("corridors"), "{text}");
    }

    #[test]
    fn early_v5_carrier_rev1_is_refunded_and_dropped() {
        // An early v5 build kept the scene's Revision 1 layout next to the
        // new carrier: refund it and keep the carrier.
        let mut v5 = serde_json::to_value(SaveGame {
            credits: 3,
            carrier: built_carrier(),
            ..SaveGame::release_start()
        })
        .unwrap();
        v5["carrier_rev1"] = serde_json::from_str(V4_BUILT).unwrap();
        let save = from_json(&serde_json::to_vec(&v5).unwrap()).unwrap();
        assert_eq!(save.carrier, built_carrier());
        assert_eq!((save.credits, vc(&save)), (3 + 120 + 200 + 20, 3 + 6));
        // Only the starting Revision 1 pieces: nothing to refund.
        let start = r#"{"rooms":[{"id":"bridge","x":0,"y":1}],"corridors":[[1,3],[4,7]]}"#;
        v5["carrier_rev1"] = serde_json::from_str(start).unwrap();
        let save = from_json(&serde_json::to_vec(&v5).unwrap()).unwrap();
        assert_eq!((save.credits, vc(&save)), (3, 0));
    }

    #[test]
    fn broken_v4_layout_refunds_known_pieces_only() {
        // A Salvage Bay floating with no corridor (disconnected), an extra
        // corridor, and a room this build doesn't know.
        let v4 = br#"{"version":4,"credits":5,"resources":{"void_crystal":1},
            "purchased_upgrades":[],"selected_battleship":"kite",
            "tutorial_seen":[],"mission_count":1,"last_result":"None","missions_won":0,
            "carrier":{"rooms":[{"id":"bridge","x":0,"y":1},{"id":"crew_quarters","x":4,"y":1},
              {"id":"workshop","x":0,"y":4},{"id":"dock","x":4,"y":4},
              {"id":"salvage_bay","x":9,"y":0},{"id":"hangar_bay","x":9,"y":4}],
              "corridors":[[1,3],[2,3],[3,3],[4,3],[3,4],[3,5],[3,6],[8,6]]}}"#;
        let save = from_json(v4).unwrap();
        assert_eq!(save.carrier, Carrier::starting());
        assert_eq!((save.credits, vc(&save)), (5 + 120 + 10, 1 + 3));
    }

    /// The spec's example edits, finished, plus one site still building.
    fn built_carrier() -> Carrier {
        use crate::layout::{ItemId, RoomSize};
        let mut c = Carrier::starting();
        c.place_room(RoomSize::Small, 14, 10);
        c.tick(5000);
        c.place(ItemId::SalvageSorter, 19, 11, None);
        c.place(ItemId::CombatSimulator, 12, 9, None);
        c.tick(1000);
        c.place(ItemId::Stool, 16, 12, None);
        c
    }

    /// TAKOAI-126: a room built offset before door slots (one tile south
    /// of flush east of the Workshop) loads as it was.
    #[test]
    fn an_offset_room_from_an_old_save_still_loads() {
        use crate::layout::{Room, RoomSize};
        let path = temp_file("offset-room");
        let mut carrier = Carrier::starting();
        carrier.rooms.push(Room::new(RoomSize::Small, 21, 6));
        carrier.normalize();
        let save = SaveGame {
            carrier,
            ..Default::default()
        };
        store(&path, &save).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded, save);
        assert_eq!(loaded.carrier.validate(), Ok(()));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn built_v5_layout_survives_a_round_trip() {
        let path = temp_file("layout");
        let save = SaveGame {
            carrier: built_carrier(),
            ..Default::default()
        };
        assert_eq!(save.carrier.validate(), Ok(()));
        store(&path, &save).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""size": "small""#), "{text}");
        assert!(text.contains(r#""build_left_ms": 3000"#), "{text}");
        assert!(text.contains(r#""ship": "kite""#), "{text}");
        let loaded = load(&path).unwrap();
        assert_eq!(loaded, save);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn v5_layout_loads_in_canonical_order() {
        let mut shuffled = built_carrier();
        shuffled.rooms.reverse();
        shuffled.items.reverse();
        let save = SaveGame {
            carrier: shuffled,
            ..Default::default()
        };
        let a = from_json(&serde_json::to_vec(&save).unwrap()).unwrap();
        assert_eq!(a.carrier, built_carrier());
        let again = serde_json::to_vec(&a).unwrap();
        assert_eq!(
            serde_json::to_vec(&from_json(&again).unwrap()).unwrap(),
            again
        );
    }

    #[test]
    fn broken_v5_layout_resets_with_a_refund() {
        // A Salvage Sorter (120 cr + 3 VC) out on bare hull, a Small Room
        // site (60 cr + 1 VC) floating free and an item this build doesn't
        // know (refunds nothing).
        let mut save = SaveGame {
            credits: 5,
            ..SaveGame::release_start()
        };
        let mut v = serde_json::to_value(&save).unwrap();
        let carrier = v["carrier"].as_object_mut().unwrap();
        let items = carrier["items"].as_array_mut().unwrap();
        items.push(serde_json::json!({"id": "salvage_sorter", "x": 30, "y": 18}));
        items.push(serde_json::json!({"id": "jacuzzi", "x": 2, "y": 2}));
        let rooms = carrier["rooms"].as_array_mut().unwrap();
        rooms.push(serde_json::json!({"size": "small", "x": 26, "y": 14, "build_left_ms": 100}));
        save = from_json(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(save.carrier, Carrier::starting());
        assert_eq!((save.credits, vc(&save)), (5 + 120 + 60, 3 + 1));
    }

    #[test]
    fn salvage_sorter_adds_a_quarter_on_success_only() {
        let mut save = SaveGame::release_start();
        let res = BTreeMap::from([("void_crystal".to_string(), 6)]);
        save.record_mission_return(true, 180, &res);
        assert_eq!((save.credits, save.resources["void_crystal"]), (180, 6));
        // A Salvage Sorter still being built does nothing yet.
        save.carrier = built_carrier();
        assert!(!save.carrier.has_finished(ItemId::SalvageSorter));
        assert_eq!(save.salvage_bonus(true, 180, &res), (0, BTreeMap::new()));
        save.carrier.tick(3000);
        assert_eq!(
            save.salvage_bonus(true, 180, &res),
            (45, BTreeMap::from([("void_crystal".to_string(), 1)]))
        );
        save.record_mission_return(true, 180, &res);
        assert_eq!(
            (save.credits, save.resources["void_crystal"]),
            (180 + 225, 6 + 7)
        );
        save.record_mission_return(false, 0, &BTreeMap::new());
        assert_eq!(save.salvage_bonus(false, 100, &res), (0, BTreeMap::new()));
        assert_eq!(save.credits, 405);
    }

    #[test]
    fn new_game_starts_with_the_test_build_balances() {
        let save = SaveGame::default();
        assert_eq!(STARTING_RESOURCES, TEST_BUILD_STARTING_RESOURCES);
        assert_eq!((save.credits, vc(&save)), (10_000, 1_000));
        // Loading a save keeps its own balances.
        let mut v = serde_json::to_value(&save).unwrap();
        v["credits"] = 42.into();
        v["resources"]["void_crystal"] = 3.into();
        let loaded = from_json(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!((loaded.credits, vc(&loaded)), (42, 3));
    }

    #[test]
    fn mission_return_books_rewards_and_counts() {
        let mut save = SaveGame::release_start();
        let mut res = BTreeMap::new();
        res.insert("void_crystal".to_string(), 5);
        save.record_mission_return(true, 170, &res);
        save.record_mission_return(false, 0, &BTreeMap::new());
        assert_eq!((save.credits, save.resources["void_crystal"]), (170, 5));
        assert_eq!((save.mission_count, save.missions_won), (2, 1));
        assert_eq!(save.last_result, LastResult::Failed);
    }

    #[test]
    fn version_mismatch_is_rejected() {
        let path = temp_file("version");
        let save = SaveGame {
            version: SAVE_VERSION + 1,
            ..Default::default()
        };
        fs::write(&path, serde_json::to_vec(&save).unwrap()).unwrap();
        assert!(matches!(
            load(&path),
            Err(SaveError::VersionMismatch {
                found,
                expected: SAVE_VERSION
            }) if found == SAVE_VERSION + 1
        ));
        let _ = fs::remove_file(path);
    }

    /// A system of galaxy `g` by rank (the chart tests' targets).
    fn system(g: u16, rank: usize) -> starmap::SystemId {
        let id = galaxy_id(g);
        starmap::SystemId {
            galaxy: id,
            star: starmap::atlas().systems(id)[rank].id,
        }
    }

    fn galaxy_id(g: u16) -> starmap::GalaxyId {
        starmap::GalaxyId(g)
    }

    /// TAKOAI-200: a v6 save keeps everything and gets a new chart at home
    /// (the starter links are generated, so it has them too).
    #[test]
    fn v6_save_gets_a_chart_at_home() {
        let mut v6 = serde_json::to_value(SaveGame {
            credits: 321,
            mission_count: 4,
            ..SaveGame::default()
        })
        .unwrap();
        let obj = v6.as_object_mut().unwrap();
        obj.insert("version".into(), 6.into());
        obj.remove("star_chart");
        let save = from_json(&serde_json::to_vec(&v6).unwrap()).unwrap();
        assert_eq!(save.version, SAVE_VERSION);
        assert_eq!((save.credits, save.mission_count), (321, 4));
        assert_eq!(save.star_chart, starmap::home_chart());
        assert_eq!(save.star_chart.current, starmap::home());
        assert_eq!(
            save.star_chart.all_links(starmap::atlas()).len(),
            starmap::STARTER_LINKS
        );
        // A v6 save that somehow carried a chart field still starts at home.
        v6["star_chart"] = serde_json::to_value(chart_away()).unwrap();
        let save = from_json(&serde_json::to_vec(&v6).unwrap()).unwrap();
        assert_eq!(save.star_chart, starmap::home_chart());
    }

    /// A chart away from home with some of everything in it.
    fn chart_away() -> starmap::StarChart {
        let mut c = starmap::home_chart();
        c.observe(system(0, 12), 2);
        c.observe(system(3, 1), 1);
        c.observe_galaxy(galaxy_id(3), 2);
        c.add_link(starmap::home(), system(0, 12));
        c.arrive(system(0, 12));
        c
    }

    #[test]
    fn star_chart_round_trips_and_is_byte_stable() {
        let path = temp_file("chart");
        let save = SaveGame {
            star_chart: chart_away(),
            ..SaveGame::default()
        };
        store(&path, &save).unwrap();
        let bytes = fs::read(&path).unwrap();
        let back = load(&path).unwrap();
        assert_eq!(back, save);
        store(&path, &back).unwrap();
        assert_eq!(
            fs::read(&path).unwrap(),
            bytes,
            "load + store changes bytes"
        );
        // The same chart built in another order writes the same bytes.
        let mut other = starmap::home_chart();
        other.arrive(system(0, 12));
        other.add_link(system(0, 12), starmap::home());
        other.observe_galaxy(galaxy_id(3), 2);
        other.observe(system(3, 1), 1);
        other.observe(system(0, 12), 1);
        let other = SaveGame {
            star_chart: other,
            ..SaveGame::default()
        };
        assert_eq!(serde_json::to_vec_pretty(&other).unwrap(), bytes);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn an_unusable_chart_resets_to_home() {
        let mut save = SaveGame {
            star_chart: chart_away(),
            ..SaveGame::default()
        };
        save.star_chart.universe_seed = 99;
        let save = from_json(&serde_json::to_vec(&save).unwrap()).unwrap();
        assert_eq!(save.star_chart, starmap::home_chart());
    }

    /// The chart's current system is the mission's; `--system` overrides it
    /// for one run.
    #[test]
    fn chart_current_drives_the_mission_system() {
        let save = SaveGame {
            star_chart: chart_away(),
            ..SaveGame::default()
        };
        let config = crate::mission::config_from_save(&save, None);
        assert_eq!(config.system, system(0, 12));
        assert_eq!(
            crate::mission::mission_system(None, Some(&save)),
            system(0, 12)
        );
        assert_eq!(
            crate::mission::mission_system(Some(system(4, 0)), Some(&save)),
            system(4, 0)
        );
        assert_eq!(crate::mission::mission_system(None, None), starmap::home());
        let config = crate::mission::config_from_save(&SaveGame::default(), None);
        assert_eq!(config.system, starmap::home());
    }

    /// `--chart-current`: moves the saved chart (a new game when there is
    /// no save yet) and keeps everything else.
    #[test]
    fn chart_current_flag_changes_the_saved_chart() {
        let path = temp_file("chart-current");
        let saved = set_chart_current(&path, system(4, 0)).unwrap();
        assert_eq!(saved.star_chart.current, system(4, 0));
        assert!(saved.star_chart.is_visited(starmap::home()));
        let mut game = load(&path).unwrap();
        assert_eq!(game, saved);
        game.credits = 5;
        store(&path, &game).unwrap();
        let saved = set_chart_current(&path, system(0, 3)).unwrap();
        assert_eq!(saved.credits, 5);
        assert_eq!(load(&path).unwrap().star_chart.current, system(0, 3));
        let _ = fs::remove_file(path);
    }
}
