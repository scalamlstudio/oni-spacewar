//! Mission bookkeeping (Elimination or Guardian Hunt): spawn director timer,
//! kill count, loot totals and the win/lose result. Part of [`SimState`](crate::SimState), so it is
//! rolled back and checksummed like everything else.

use serde::{Deserialize, Serialize};

use crate::entity::Loot;
use crate::rng::SimRng;
use crate::tuning::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum MissionStatus {
    #[default]
    InProgress,
    /// Elimination: the kill target is reached. Guardian Hunt: the Fissure
    /// Guardian is dead (and its outro has run).
    Success,
    /// Every battleship in the mission was destroyed.
    Failed,
}

/// Which mission the player picked (decision B5, Wei 2026-12-05):
/// Elimination and Guardian Hunt are separate missions.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum MissionKind {
    /// Packs pour out of the fissures; won as soon as the kill target is
    /// reached. No Guardian.
    #[default]
    Elimination,
    /// The Fissure Guardian comes out `GUARDIAN_HUNT_EMERGE` after the start
    /// and the mission is won when it dies. No packs, no kill target.
    GuardianHunt,
}

impl MissionKind {
    pub const ALL: [MissionKind; 2] = [MissionKind::Elimination, MissionKind::GuardianHunt];

    /// Player-facing name.
    pub fn name(self) -> &'static str {
        match self {
            MissionKind::Elimination => "Elimination",
            MissionKind::GuardianHunt => "Guardian Hunt",
        }
    }

    /// The other mission (the Berth's mission switch).
    pub fn next(self) -> MissionKind {
        match self {
            MissionKind::Elimination => MissionKind::GuardianHunt,
            MissionKind::GuardianHunt => MissionKind::Elimination,
        }
    }
}

/// Where a mission is. An Elimination stays in `Kills` until it ends; a
/// Guardian Hunt goes `Kills` (waiting for the Guardian) -> `Guardian` ->
/// `Outro`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum MissionStage {
    /// Elimination: packs pour out of the fissures until the kill target.
    /// Guardian Hunt: the quiet seconds before the Guardian comes out.
    #[default]
    Kills,
    /// The fissures are quiet; the Guardian is out.
    Guardian,
    /// The Guardian is dead: the field is cleared and the loot pulled in;
    /// the mission succeeds when `Mission::outro` runs out.
    Outro,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Mission {
    /// Elimination or Guardian Hunt; set at launch.
    pub kind: MissionKind,
    /// Ticks until the spawn director's next spawn (it waits at 0 while
    /// `MAX_LIVE_ENEMIES` are alive).
    pub spawn_timer: u32,
    /// Kills that win an Elimination (unused by a Guardian Hunt). Part of the start state, so identical on
    /// every peer; rolled from the seed unless the launch sets another value.
    pub kill_target: u32,
    pub kills: u32,
    pub spawned: u32,
    /// Role packs already introduced (bit per `ROLES` index in `state`):
    /// the first pack after a role unlocks always brings it.
    pub introduced: u8,
    /// Elite leaders spawned so far (the first after `ELITE_UNLOCK_PCT` is
    /// guaranteed).
    pub elites: u32,
    /// Loot picked up so far (shared by every ship in the mission).
    pub collected: Loot,
    pub status: MissionStatus,
    pub stage: MissionStage,
    /// Frame the Guardian came out (meaningful from `MissionStage::Guardian`).
    pub guardian_frame: u32,
    /// The Guardian's entity ID (0 before it comes out).
    pub guardian: u32,
    /// `MissionStage::Outro`: ticks left before success.
    pub outro: u32,
    /// Frame on which the mission ended (meaningful once `status` isn't
    /// `InProgress`).
    pub end_frame: u32,
}

impl Default for Mission {
    fn default() -> Self {
        Self {
            kind: MissionKind::Elimination,
            spawn_timer: SPAWN_FIRST,
            kill_target: KILL_TARGET_MAX,
            kills: 0,
            spawned: 0,
            introduced: 0,
            elites: 0,
            collected: Loot::default(),
            status: MissionStatus::InProgress,
            stage: MissionStage::Kills,
            guardian_frame: 0,
            guardian: 0,
            outro: 0,
            end_frame: 0,
        }
    }
}

/// The kill target of a mission with this seed: `KILL_TARGET_FIXED` while
/// it is set (Wei, 2026-12-05: every Elimination is 10 kills for now),
/// else [`rolled_kill_target`].
pub fn kill_target_for(seed: u64) -> u32 {
    match KILL_TARGET_FIXED {
        Some(n) => n.clamp(1, KILL_TARGET_MAX),
        None => rolled_kill_target(seed),
    }
}

/// The kill target a mission with this seed rolls, in
/// `KILL_TARGET_MIN..=KILL_TARGET_MAX`. Its own RNG stream (seed mixed with a
/// constant), so the mission's `SimRng` sequence is untouched.
pub fn rolled_kill_target(seed: u64) -> u32 {
    let mut rng = SimRng::new(seed ^ 0x6B11_7A26_E700_0128);
    rng.range(KILL_TARGET_MIN as i32, KILL_TARGET_MAX as i32) as u32
}

impl Mission {
    /// The finished mission's result, or `None` while it is still running.
    pub fn outcome(&self) -> Option<MissionOutcome> {
        let success = match self.status {
            MissionStatus::InProgress => return None,
            MissionStatus::Success => true,
            MissionStatus::Failed => false,
        };
        Some(MissionOutcome {
            success,
            kills: self.kills,
            collected: self.collected,
            bonus: if success {
                Loot {
                    credits: SUCCESS_BONUS_CREDITS,
                    void_crystal: SUCCESS_BONUS_CRYSTAL,
                }
            } else {
                Loot::default()
            },
        })
    }
}

/// What the sim reports when a mission ends. Which loot the player keeps
/// (the "survives failure" flags) is decided by the client.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct MissionOutcome {
    pub success: bool,
    pub kills: u32,
    /// Loot collected during the mission.
    pub collected: Loot,
    /// Mission success bonus (zero on failure).
    pub bonus: Loot,
}
