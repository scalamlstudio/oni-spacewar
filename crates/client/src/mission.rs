//! Typed client-side mission handoff. The demo is single-player, but the
//! mission config is already a list of ship loadouts so later multiplayer
//! launch code does not need a shape change.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sim::space::{SpaceParams, SpaceState};
use sim::{Loadout, Loot, MainGun, MissionStatus, ShipKind, SimState, Upgrades};

use crate::layout::ItemId;
use crate::save::SaveGame;

/// Stable battleship IDs (save file, Dock selection, content IDs).
pub const KITE_ID: &str = "kite";
pub const BULWARK_ID: &str = "bulwark";

/// Stable resource ID for Void Crystal in the save file.
pub const VOID_CRYSTAL_ID: &str = "void_crystal";

/// Elimination or Guardian Hunt (decision B5): the sim's own mission kind.
pub use sim::MissionKind as MissionType;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShipLoadout {
    pub player_handle: usize,
    pub battleship_id: String,
    pub upgrade_ids: Vec<String>,
    /// The main gun chosen at the Berth (design/BATTLE.md B8).
    #[serde(default)]
    pub gun: MainGun,
    /// The modules fitted at the Berth (TAKOAI-122).
    #[serde(default)]
    pub modules: sim::Modules,
    /// The mech this ship is drawn as (Settings › Battle › Mech,
    /// `--mech`; TAKOAI-178). Cosmetic: the view reads it, the sim never.
    #[serde(default)]
    pub mech: crate::models::Mech,
}

/// Each ship's mech by player handle, for the 3D view.
pub fn ship_mechs(config: &MissionConfig) -> crate::models::ShipMechs {
    let mut loadouts: Vec<&ShipLoadout> = config.ship_loadouts.iter().collect();
    loadouts.sort_by_key(|l| l.player_handle);
    crate::models::ShipMechs(loadouts.iter().map(|l| l.mech).collect())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionConfig {
    pub mission_type: MissionType,
    pub ship_loadouts: Vec<ShipLoadout>,
    pub seed: u64,
    /// Kills that win an Elimination (unused by a Guardian Hunt):
    /// `mission::kill_target_for(seed)` in normal play (10 while
    /// `KILL_TARGET_FIXED` is set), `AUTOPLAY_KILL_TARGET` under
    /// `--autoplay`, or `--kill-target N`; never above `KILL_TARGET_MAX`.
    pub kill_target: u32,
    /// The 3D battle's density tier 1-5 (design/BATTLE_3D_PLAN.md § 4):
    /// `--tier N`, else Settings › Battle › 3D density tier, set at launch.
    #[serde(default = "default_tier")]
    pub density_tier: u8,
    /// The star system the mission flies in (design/STAR_SYSTEM_PLAN.md
    /// § 5.1, TAKOAI-198): its sky and sun. View only, never a sim input.
    /// The save's star chart's current system (TAKOAI-200), or `--system`.
    #[serde(default = "starmap::home")]
    pub system: starmap::SystemId,
}

fn default_tier() -> u8 {
    sim::space::DEFAULT_TIER
}

/// The next mission's star system: `--system`, else the save's star chart
/// (`current`, TAKOAI-200), else (no save) the home system.
pub fn mission_system(
    flag: Option<starmap::SystemId>,
    save: Option<&SaveGame>,
) -> starmap::SystemId {
    flag.or(save.map(|s| s.star_chart.current))
        .unwrap_or_else(starmap::home)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissionOutcome {
    Victory,
    Defeat,
    /// Quit Mission from the pause menu: counts as Failed.
    Abandoned,
}

impl MissionOutcome {
    pub fn success(self) -> bool {
        matches!(self, Self::Victory)
    }
}

/// A reward type and whether a failed mission keeps it (Demo Spec § Loot:
/// every flag is off in the demo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RewardRule {
    pub id: &'static str,
    pub survives_failure: bool,
}

pub const CREDITS_REWARD: RewardRule = RewardRule {
    id: "credits",
    survives_failure: false,
};
pub const VOID_CRYSTAL_REWARD: RewardRule = RewardRule {
    id: VOID_CRYSTAL_ID,
    survives_failure: false,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionResult {
    /// Elimination or Guardian Hunt.
    #[serde(default)]
    pub mission_type: MissionType,
    pub outcome: MissionOutcome,
    pub kills: u32,
    /// The mission's kill target (shown as `kills/kill_target`).
    pub kill_target: u32,
    /// Mission length in sim ticks (60 per second), to the end or the quit.
    pub ticks: u32,
    /// Loot picked up during the mission.
    pub collected: Loot,
    /// Success bonus (zero unless Victory).
    pub bonus: Loot,
    /// What the player keeps: credits and resources by ID.
    pub credits: u32,
    pub resources: BTreeMap<String, u32>,
    /// Collected loot the player does not keep (its reward doesn't survive
    /// failure).
    pub lost: Loot,
    /// The 3D battle's goal line at the end, e.g. "Destroy the priority
    /// targets 2/2" (`None` for the 2D battle).
    #[serde(default)]
    pub goal: Option<String>,
}

pub fn ship_kind(battleship_id: &str) -> ShipKind {
    match battleship_id {
        BULWARK_ID => ShipKind::Bulwark,
        _ => ShipKind::Kite,
    }
}

/// Upgrade ID prefix a finished Combat Simulator adds to the mission
/// (`combat_simulator_1`, design/READINESS.md § Carrier › Retired with
/// Revision 1). The sim still sees it as `Upgrades::training`.
const COMBAT_SIMULATOR_PREFIX: &str = "combat_simulator";

/// Upgrade levels from purchased upgrade IDs `<upgrade>_<level>`, e.g.
/// `hull_plating_2`, plus `combat_simulator_1` for a finished Combat
/// Simulator. The highest level wins.
pub fn upgrade_levels<'a>(ids: impl IntoIterator<Item = &'a String>) -> Upgrades {
    let mut up = Upgrades::default();
    for id in ids {
        let Some((name, level)) = id.rsplit_once('_') else {
            continue;
        };
        let Ok(level) = level.parse::<u8>() else {
            continue;
        };
        let (slot, max) = match name {
            "hull_plating" => (&mut up.hull, sim::tuning::MAX_UPGRADE_LEVEL),
            "weapon_tuning" => (&mut up.weapon, sim::tuning::MAX_UPGRADE_LEVEL),
            "thruster_tuning" => (&mut up.thruster, sim::tuning::MAX_UPGRADE_LEVEL),
            COMBAT_SIMULATOR_PREFIX => (&mut up.training, sim::tuning::MAX_TRAINING_LEVEL),
            _ => continue,
        };
        *slot = (*slot).max(level.min(max));
    }
    up
}

/// Sent by the Carrier's Dock console on Launch. The flow stores the pick in
/// the save and enters Battle; `config_from_save` turns it into a config.
#[derive(bevy::prelude::Message, Clone, Debug, PartialEq, Eq)]
pub struct MissionRequest {
    pub battleship_id: String,
}

/// Everything in the save that changes a battleship: Workshop purchases
/// plus `combat_simulator_1` once a Combat Simulator is finished (one under
/// construction has no effect yet). The battle, the Dock card and the
/// Workshop preview all read this list.
pub fn upgrade_ids(save: &SaveGame) -> Vec<String> {
    let mut ids: Vec<String> = save.purchased_upgrades.iter().cloned().collect();
    if save.carrier.has_finished(ItemId::CombatSimulator) {
        ids.push(format!("{COMBAT_SIMULATOR_PREFIX}_1"));
    }
    ids
}

/// The next mission's config: the mission and ship picked at the Command
/// Console with that ship's Berth equipment, and
/// `kill_target` overriding the seed's (`--autoplay`, `--kill-target N`);
/// either way it is capped at `KILL_TARGET_MAX`.
pub fn config_from_save(save: &SaveGame, kill_target: Option<u32>) -> MissionConfig {
    let seed = 10_000 + save.mission_count as u64;
    let kill_target = kill_target
        .map(|n| n.min(sim::tuning::KILL_TARGET_MAX))
        .unwrap_or_else(|| sim::mission::kill_target_for(seed));
    MissionConfig {
        mission_type: save.mission_kind,
        ship_loadouts: vec![ShipLoadout {
            player_handle: 0,
            battleship_id: save.selected_battleship.clone(),
            upgrade_ids: upgrade_ids(save),
            gun: save.equipment_of(&save.selected_battleship).main_gun,
            modules: crate::modules::sim_modules(save, &save.selected_battleship),
            mech: Default::default(),
        }],
        seed,
        kill_target,
        density_tier: chosen_offer(save)
            .map(|o| o.tier)
            .unwrap_or(sim::space::DEFAULT_TIER),
        system: save.star_chart.current,
    }
}

/// The sim's mission kind of a system's offer.
pub fn offer_kind(kind: starmap::OfferKind) -> MissionType {
    match kind {
        starmap::OfferKind::Elimination => MissionType::Elimination,
        starmap::OfferKind::GuardianHunt => MissionType::GuardianHunt,
    }
}

/// The missions on offer where the save's carrier is (star system plan
/// § 4.4, TAKOAI-207): `starmap::missions::offers` at the chart's current system for
/// the next mission. Empty at a quiet system.
pub fn offers(save: &SaveGame) -> Vec<starmap::MissionOffer> {
    starmap::missions::offers(starmap::atlas(), &save.star_chart, save.mission_count)
}

/// The offer the next launch flies: the one of the saved mission kind,
/// else the first on offer; `None` at a quiet system.
pub fn chosen_offer(save: &SaveGame) -> Option<starmap::MissionOffer> {
    let all = offers(save);
    all.iter()
        .find(|o| offer_kind(o.kind) == save.mission_kind)
        .or(all.first())
        .cloned()
}

pub fn sim_loadouts(config: &MissionConfig) -> Vec<Loadout> {
    let mut loadouts = config.ship_loadouts.clone();
    loadouts.sort_by_key(|l| l.player_handle);
    loadouts
        .iter()
        .map(|l| Loadout {
            ship: ship_kind(&l.battleship_id),
            upgrades: upgrade_levels(&l.upgrade_ids),
            gun: l.gun,
            modules: l.modules,
        })
        .collect()
}

pub fn launch_sim(config: &MissionConfig) -> SimState {
    SimState::with_loadouts(config.seed, &sim_loadouts(config))
        .with_kill_target(config.kill_target)
        .with_kind(config.mission_type)
}

/// The mission's result. `outcome` comes from the sim when it ended there
/// (Victory/Defeat) or from the client for Quit Mission (Abandoned).
pub fn result_from_sim(sim: &SimState, outcome: MissionOutcome) -> MissionResult {
    let m = &sim.mission;
    let success = outcome.success();
    let bonus = sim
        .outcome()
        .map(|o| o.bonus)
        .filter(|_| success)
        .unwrap_or_default();
    let keep = |rule: RewardRule, amount: u32| {
        if success || rule.survives_failure {
            amount
        } else {
            0
        }
    };
    let credits = keep(CREDITS_REWARD, m.collected.credits + bonus.credits);
    let crystal = keep(
        VOID_CRYSTAL_REWARD,
        m.collected.void_crystal + bonus.void_crystal,
    );
    let mut resources = BTreeMap::new();
    if crystal > 0 {
        resources.insert(VOID_CRYSTAL_ID.to_string(), crystal);
    }
    let ticks = if m.status == sim::MissionStatus::InProgress {
        sim.frame
    } else {
        m.end_frame
    };
    MissionResult {
        mission_type: m.kind,
        outcome,
        kills: m.kills,
        kill_target: m.kill_target,
        ticks,
        collected: m.collected,
        bonus,
        credits,
        resources,
        lost: Loot {
            credits: (m.collected.credits + bonus.credits).saturating_sub(credits),
            void_crystal: (m.collected.void_crystal + bonus.void_crystal).saturating_sub(crystal),
        },
        goal: None,
    }
}

/// The 3D battle ("Elimination 3D", design/BATTLE_3D_PLAN.md M2) from the
/// same config: one ship per loadout, the seed, the config's density tier
/// (`SpaceParams::tier`, scaled for the ships; goal "destroy the priority
/// targets"). Loadouts
/// don't change the 3D ships yet (shared prototype kit until M7, plan § 8
/// Q1); the kill target is unused.
pub fn launch_space(config: &MissionConfig) -> SpaceState {
    SpaceState::new(SpaceParams::tier(
        config.ship_loadouts.len().clamp(1, sim::MAX_PLAYERS),
        config.seed,
        config.density_tier,
    ))
}

/// The 3D battle's own outcome, once its mission has ended.
pub fn space_outcome(world: &SpaceState) -> Option<MissionOutcome> {
    match world.mission.status {
        MissionStatus::InProgress => None,
        MissionStatus::Success => Some(MissionOutcome::Victory),
        MissionStatus::Failed => Some(MissionOutcome::Defeat),
    }
}

/// The 3D mission's result. No loot is collected in 3D until M7 (trash
/// credits as a tally, plan § 8 Q9), so a success keeps only the success
/// bonus and a failure keeps nothing.
pub fn result_from_space(world: &SpaceState, outcome: MissionOutcome) -> MissionResult {
    let success = outcome.success();
    let bonus = if success {
        Loot {
            credits: sim::tuning::SUCCESS_BONUS_CREDITS,
            void_crystal: sim::tuning::SUCCESS_BONUS_CRYSTAL,
        }
    } else {
        Loot::default()
    };
    let mut resources = BTreeMap::new();
    if bonus.void_crystal > 0 {
        resources.insert(VOID_CRYSTAL_ID.to_string(), bonus.void_crystal);
    }
    let m = &world.mission;
    MissionResult {
        mission_type: MissionType::Elimination,
        outcome,
        kills: world.kills,
        kill_target: 0,
        ticks: if m.ended() { m.end_frame } else { world.frame },
        collected: Loot::default(),
        bonus,
        credits: bonus.credits,
        resources,
        lost: Loot::default(),
        goal: m.goal_line(),
    }
}

/// The sim's own outcome, once its mission has ended.
pub fn sim_outcome(sim: &SimState) -> Option<MissionOutcome> {
    sim.outcome().map(|o| {
        if o.success {
            MissionOutcome::Victory
        } else {
            MissionOutcome::Defeat
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A save whose carrier is at `designation`.
    fn save_at(designation: &str) -> SaveGame {
        let mut save = SaveGame::default();
        save.star_chart
            .arrive(starmap::by_designation(designation).unwrap());
        save
    }

    /// TAKOAI-207: a mission launched from an offer flies the system's tier
    /// (its threat); `--tier` still wins; home's patrol is tier 1.
    #[test]
    fn a_mission_launched_from_an_offer_uses_the_systems_tier() {
        let save = save_at("G00-026");
        let threat = starmap::atlas()
            .system(save.star_chart.current)
            .unwrap()
            .traits
            .threat;
        assert_eq!(threat, 3);
        let offer = chosen_offer(&save).unwrap();
        assert_eq!(offer.tier, 3);
        let config = config_from_save(&save, None);
        assert_eq!(config.density_tier, 3);
        assert_eq!(launch_space(&config).params.density.tier, 3);
        let tier = |flag: Option<u8>| {
            crate::flow::launch_tier(
                Some(&crate::flow::DensityTier(flag)),
                Some(offer.tier),
                None,
            )
        };
        assert_eq!((tier(None), tier(Some(5))), (3, 5));
        assert_eq!(
            crate::flow::launch_tier(None, None, None),
            sim::space::DEFAULT_TIER
        );
        assert_eq!(config_from_save(&SaveGame::default(), None).density_tier, 1);
    }

    /// A quiet system (no threat, no fissures) offers no combat; the
    /// Console lists nothing to launch there.
    #[test]
    fn a_quiet_system_offers_nothing_to_launch() {
        let save = save_at("G00-036");
        assert!(offers(&save).is_empty());
        assert!(crate::carrier::offered_kinds(Some(&save)).is_empty());
        assert_eq!(
            crate::carrier::offered_kinds(Some(&SaveGame::default())),
            [MissionType::Elimination]
        );
    }

    #[test]
    fn the_3d_battle_is_built_from_the_config_and_reports_its_goal() {
        let save = SaveGame::default();
        let mut config = config_from_save(&save, None);
        // Home's patrol is tier 1 (one priority target); two targets here.
        config.density_tier = sim::space::DEFAULT_TIER;
        let mut world = launch_space(&config);
        assert_eq!(world.ships.len(), 1);
        assert_eq!(world.params.seed, config.seed);
        assert_eq!(space_outcome(&world), None);
        world.mission.destroyed = 2;
        world.mission.status = MissionStatus::Success;
        world.mission.end_frame = 600;
        let r = result_from_space(&world, space_outcome(&world).unwrap());
        assert_eq!(r.outcome, MissionOutcome::Victory);
        assert_eq!(r.credits, sim::tuning::SUCCESS_BONUS_CREDITS);
        assert_eq!(r.goal.as_deref(), Some("Destroy the priority targets 2/2"));
        let text = crate::flow::result_text(&r, (0, 0), (0, 0));
        assert!(
            text.starts_with("Elimination 3D    Kills 0    Time 0:10"),
            "{text}"
        );
        assert!(text.contains("Goal          Destroy the priority targets 2/2"));
        world.mission.status = MissionStatus::Failed;
        let r = result_from_space(&world, space_outcome(&world).unwrap());
        assert_eq!((r.outcome, r.credits), (MissionOutcome::Defeat, 0));
        assert!(r.resources.is_empty());
    }

    fn config(ship: &str, upgrades: &[&str]) -> MissionConfig {
        MissionConfig {
            mission_type: MissionType::Elimination,
            ship_loadouts: vec![ShipLoadout {
                player_handle: 0,
                battleship_id: ship.to_string(),
                upgrade_ids: upgrades.iter().map(|s| s.to_string()).collect(),
                gun: MainGun::SemiAuto,
                modules: sim::Modules::default(),
                mech: Default::default(),
            }],
            seed: 1,
            density_tier: sim::space::DEFAULT_TIER,
            system: starmap::home(),
            kill_target: sim::tuning::KILL_TARGET_MAX,
        }
    }

    #[test]
    fn loadouts_map_ship_and_upgrades() {
        let l = sim_loadouts(&config(
            BULWARK_ID,
            &[
                "hull_plating_1",
                "hull_plating_2",
                "weapon_tuning_1",
                "junk",
            ],
        ));
        assert_eq!(l[0].ship, ShipKind::Bulwark);
        assert_eq!(
            l[0].upgrades,
            Upgrades {
                hull: 2,
                weapon: 1,
                thruster: 0,
                training: 0,
            }
        );
        assert_eq!(
            sim_loadouts(&config("starter-frigate", &[]))[0].ship,
            ShipKind::Kite
        );
        let sim = launch_sim(&config(BULWARK_ID, &["hull_plating_1"]));
        assert_eq!(sim.ships[0].hull, 175);
    }

    #[test]
    fn combat_simulator_reaches_the_sim_through_the_upgrade_ids() {
        let mut save = SaveGame::default();
        assert!(upgrade_ids(&save).is_empty());
        // The spec's example spot, in the Hangar. No effect while building.
        save.carrier.place(ItemId::CombatSimulator, 12, 9, None);
        assert!(upgrade_ids(&save).is_empty());
        save.carrier.tick(4000);
        let config = config_from_save(&save, None);
        assert_eq!(config.ship_loadouts[0].upgrade_ids, ["combat_simulator_1"]);
        assert_eq!(sim_loadouts(&config)[0].upgrades.training, 1);
        let sim = launch_sim(&config);
        assert_eq!(sim.ships[0].skill1_cooldown_max(), 204);
        // Clamped to the one level the room has.
        assert_eq!(
            upgrade_levels(&["combat_simulator_3".to_string()]).training,
            1
        );
    }

    #[test]
    fn normal_play_takes_each_missions_kill_target_from_its_seed() {
        let mut save = SaveGame::default();
        for count in 0..200 {
            save.mission_count = count;
            let config = config_from_save(&save, None);
            let n = config.kill_target;
            // Fixed at 10 for now (KILL_TARGET_FIXED).
            assert_eq!(n, 10);
            assert_eq!(n, sim::mission::kill_target_for(config.seed));
            assert_eq!(launch_sim(&config).mission.kill_target, n);
        }
        // An override is capped too.
        assert_eq!(config_from_save(&save, Some(500)).kill_target, 50);
    }

    #[test]
    fn the_mission_picked_at_the_berth_reaches_the_sim_and_result() {
        let mut save = SaveGame::default();
        assert_eq!(
            config_from_save(&save, None).mission_type,
            MissionType::Elimination
        );
        save.mission_kind = MissionType::GuardianHunt;
        let config = config_from_save(&save, None);
        assert_eq!(config.mission_type, MissionType::GuardianHunt);
        let mut sim = launch_sim(&config);
        assert_eq!(sim.mission.kind, MissionType::GuardianHunt);
        sim.mission.status = MissionStatus::Success;
        let r = result_from_sim(&sim, sim_outcome(&sim).unwrap());
        assert_eq!(r.mission_type, MissionType::GuardianHunt);
        assert!(crate::flow::result_text(&r, (0, 0), (0, 0)).starts_with("Guardian Hunt"));
    }

    #[test]
    fn kill_target_goes_from_config_to_sim_and_result() {
        let save = SaveGame::default();
        let config = config_from_save(&save, Some(sim::tuning::AUTOPLAY_KILL_TARGET));
        let mut sim = launch_sim(&config);
        assert_eq!(sim.mission.kill_target, 10);
        sim.mission.kills = 10;
        sim.mission.status = MissionStatus::Success;
        let r = result_from_sim(&sim, sim_outcome(&sim).unwrap());
        assert_eq!((r.kills, r.kill_target), (10, 10));
        assert!(
            crate::flow::result_text(&r, (0, 0), (0, 0)).starts_with("Elimination    Kills 10/10")
        );
    }

    #[test]
    fn victory_keeps_loot_plus_bonus() {
        let mut sim = launch_sim(&config(KITE_ID, &[]));
        sim.mission.collected = Loot {
            credits: 120,
            void_crystal: 3,
        };
        sim.mission.kills = 20;
        sim.mission.status = MissionStatus::Success;
        let outcome = sim_outcome(&sim).unwrap();
        assert_eq!(outcome, MissionOutcome::Victory);
        let r = result_from_sim(&sim, outcome);
        assert_eq!(r.credits, 120 + sim::tuning::SUCCESS_BONUS_CREDITS);
        assert_eq!(
            r.resources.get(VOID_CRYSTAL_ID),
            Some(&(3 + sim::tuning::SUCCESS_BONUS_CRYSTAL))
        );
        assert_eq!(r.kills, 20);
        assert_eq!(r.lost, Loot::default());
    }

    #[test]
    fn failure_and_quitting_lose_the_loot() {
        let mut sim = launch_sim(&config(KITE_ID, &[]));
        sim.mission.collected = Loot {
            credits: 60,
            void_crystal: 2,
        };
        let r = result_from_sim(&sim, MissionOutcome::Abandoned);
        assert_eq!((r.credits, r.resources.len()), (0, 0));
        assert_eq!(r.collected.credits, 60);
        assert_eq!(
            r.lost,
            Loot {
                credits: 60,
                void_crystal: 2
            }
        );
        sim.mission.status = MissionStatus::Failed;
        let r = result_from_sim(&sim, sim_outcome(&sim).unwrap());
        assert_eq!(r.outcome, MissionOutcome::Defeat);
        assert_eq!((r.credits, r.bonus), (0, Loot::default()));
    }
}
