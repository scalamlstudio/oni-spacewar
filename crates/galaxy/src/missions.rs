//! Missions at a system (TAKOAI-207, `design/STAR_SYSTEM_PLAN.md` § 4.4,
//! milestone G9): what the Command Console offers where the carrier is.
//!
//! [`missions_at`] is a pure function of the [`System`] record, the player's
//! [`StarChart`] and the mission count, with the plan's placeholder mapping:
//!
//! | System value | Offer |
//! |---|---|
//! | `threat` 0–5 | `tier` 1–5 (BATTLE_3D_PLAN's density tiers): `threat.clamp(1, 5)` |
//! | `fissure_activity` | `fissures`; a Guardian Hunt only at 2+ |
//! | `faction` | `offered_by` (no effect until factions exist) |
//! | `resources` | `salvage`: one of the system's resources, picked by richness |
//! | no fissures and no threat | nothing: a **quiet** system |
//!
//! The home system is quiet by that rule (threat 0, no fissures), so
//! [`offers`] gives it one tier-1 patrol ([`HOME_PATROL`]) so a new game can
//! fly (placeholder until design decides what home offers).
//!
//! Not mission simulation (it runs between missions), but as deterministic:
//! integer hashing, no floats but the RNG's unit draw.

use crate::atlas::{Atlas, SystemId};
use crate::chart::StarChart;
use crate::rng::{hash, Rng};
use crate::system::{FactionId, ResourceId, System};

/// The mission kinds a system can offer (the client maps them to the sim's
/// `MissionKind`; this crate has no sim dependency).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OfferKind {
    Elimination,
    GuardianHunt,
}

impl OfferKind {
    pub fn name(self) -> &'static str {
        match self {
            OfferKind::Elimination => "Elimination",
            OfferKind::GuardianHunt => "Guardian Hunt",
        }
    }
}

/// The lowest and highest density tier (BATTLE_3D_PLAN § 4; `sim::space::TIERS`).
pub const MIN_TIER: u8 = 1;
pub const MAX_TIER: u8 = 5;
/// The fissure activity from which a Guardian Hunt is offered (§ 4.4).
pub const GUARDIAN_HUNT_FISSURES: u8 = 2;
/// The home system's offer when it is quiet: a tier-1 Elimination.
pub const HOME_PATROL: (OfferKind, u8) = (OfferKind::Elimination, MIN_TIER);

/// One mission on offer at a system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionOffer {
    pub kind: OfferKind,
    /// The mission's density tier 1–5 (from the system's threat).
    pub tier: u8,
    /// Number of fissures (the system's fissure activity, 0–3).
    pub fissures: u8,
    /// Who offers it (placeholder faction; `None` in lawless space).
    pub offered_by: Option<FactionId>,
    /// The resource the salvage and loot tables lean towards, with its
    /// richness 1–3 (`None` when the system has none).
    pub salvage: Option<(ResourceId, u8)>,
    /// The offer's own seed (system, chart's universe, mission count).
    pub seed: u64,
}

/// The density tier of a system's missions: its threat, clamped to 1–5.
pub fn tier_for_threat(threat: u8) -> u8 {
    threat.clamp(MIN_TIER, MAX_TIER)
}

/// Whether `system` is quiet: no threat and no fissure activity, so no
/// combat missions.
pub fn is_quiet(system: &System) -> bool {
    system.traits.threat == 0 && system.traits.fissure_activity == 0
}

fn id_words(id: SystemId) -> [u64; 6] {
    let s = id.star;
    [
        id.galaxy.0 as u64,
        s.grid as u64,
        s.sector[0] as u32 as u64,
        s.sector[1] as u32 as u64,
        s.sector[2] as u32 as u64,
        s.index as u64,
    ]
}

/// Salt of the offer seed (so it never equals another stream of the system).
const OFFER_STREAM: u64 = 0x6d15_5109;

/// The missions on offer at `system` (plan § 4.4; see the module docs),
/// Elimination first. Empty for a quiet system.
pub fn missions_at(system: &System, chart: &StarChart, mission_count: u32) -> Vec<MissionOffer> {
    if is_quiet(system) {
        return Vec::new();
    }
    let t = &system.traits;
    let w = id_words(system.id);
    let seed = hash(&[
        chart.universe_seed,
        w[0],
        w[1],
        w[2],
        w[3],
        w[4],
        w[5],
        mission_count as u64,
        OFFER_STREAM,
    ]);
    let mut rng = Rng::new(seed);
    let mut kinds = vec![OfferKind::Elimination];
    if t.fissure_activity >= GUARDIAN_HUNT_FISSURES {
        kinds.push(OfferKind::GuardianHunt);
    }
    kinds
        .into_iter()
        .enumerate()
        .map(|(i, kind)| MissionOffer {
            kind,
            tier: tier_for_threat(t.threat),
            fissures: t.fissure_activity,
            offered_by: t.faction,
            salvage: pick_salvage(&mut rng, &t.resources),
            seed: hash(&[seed, i as u64]),
        })
        .collect()
}

/// One of `resources`, with a chance proportional to its richness.
fn pick_salvage(rng: &mut Rng, resources: &[(ResourceId, u8)]) -> Option<(ResourceId, u8)> {
    let total: u64 = resources.iter().map(|(_, r)| *r as u64).sum();
    if total == 0 {
        return None;
    }
    let mut roll = rng.next_u64() % total;
    for &(id, r) in resources {
        if roll < r as u64 {
            return Some((id, r));
        }
        roll -= r as u64;
    }
    None
}

/// The missions on offer at the chart's current system: [`missions_at`],
/// plus [`HOME_PATROL`] when the current system is the quiet home system.
/// Empty when the current system is not in `atlas`.
pub fn offers(atlas: &Atlas, chart: &StarChart, mission_count: u32) -> Vec<MissionOffer> {
    let Some(system) = atlas.system(chart.current) else {
        return Vec::new();
    };
    let mut out = missions_at(&system, chart, mission_count);
    if out.is_empty() && chart.current == atlas.home() {
        let w = id_words(system.id);
        out.push(MissionOffer {
            kind: HOME_PATROL.0,
            tier: HOME_PATROL.1,
            fissures: system.traits.fissure_activity,
            offered_by: system.traits.faction,
            salvage: pick_salvage(
                &mut Rng::new(hash(&[chart.universe_seed, w[5], mission_count as u64])),
                &system.traits.resources,
            ),
            seed: hash(&[
                chart.universe_seed,
                w[0],
                w[5],
                mission_count as u64,
                OFFER_STREAM,
            ]),
        });
    }
    out
}

/// The Console's one-line summary of an offer, e.g.
/// `Tier 3 | 2 fissures | salvage ore (rich) | faction 1` (the UI font has no `·`).
pub fn offer_line(o: &MissionOffer) -> String {
    let fissures = match o.fissures {
        0 => "no fissures".to_string(),
        1 => "1 fissure".to_string(),
        n => format!("{n} fissures"),
    };
    let salvage = match o.salvage {
        Some((id, r)) => {
            let name = id.rsplit('.').next().unwrap_or(id).replace('_', " ");
            let rich = ["", "poor", "fair", "rich"][r.min(3) as usize];
            format!("salvage {name} ({rich})")
        }
        None => "no salvage bias".to_string(),
    };
    let by = match o.offered_by {
        Some(f) => format!("faction {}", f.0),
        None => "no faction".to_string(),
    };
    format!("Tier {} | {fissures} | {salvage} | {by}", o.tier)
}

/// What the Console says at a quiet system.
pub const QUIET_TEXT: &str =
    "Quiet system: no threat and no fissure activity, so no combat missions here. \
     Travel to another system to find missions.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::Traits;

    fn atlas() -> &'static Atlas {
        use std::sync::OnceLock;
        static A: OnceLock<Atlas> = OnceLock::new();
        A.get_or_init(Atlas::shared)
    }

    fn with_traits(threat: u8, fissures: u8) -> System {
        let a = atlas();
        let mut s = a.system(a.home()).unwrap();
        s.traits = Traits {
            threat,
            fissure_activity: fissures,
            ..s.traits.clone()
        };
        s
    }

    #[test]
    fn missions_at_is_deterministic_and_seeded_by_system_and_count() {
        let chart = StarChart::at_home(atlas());
        let s = with_traits(3, 2);
        assert_eq!(missions_at(&s, &chart, 4), missions_at(&s, &chart, 4));
        let seeds = |n| missions_at(&s, &chart, n)[0].seed;
        assert_ne!(seeds(4), seeds(5));
        // Another system, same values: another seed.
        let mut other = s.clone();
        other.id.star.index ^= 1;
        assert_ne!(missions_at(&other, &chart, 4)[0].seed, seeds(4));
    }

    #[test]
    fn threat_sets_the_tier_and_fissures_the_guardian_hunt() {
        let chart = StarChart::at_home(atlas());
        for (threat, tier) in [(0, 1), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5)] {
            let o = missions_at(&with_traits(threat, 1), &chart, 0);
            assert_eq!(o.len(), 1, "threat {threat}");
            assert_eq!((o[0].kind, o[0].tier), (OfferKind::Elimination, tier));
            assert_eq!(o[0].fissures, 1);
        }
        for f in [2, 3] {
            let kinds: Vec<_> = missions_at(&with_traits(2, f), &chart, 0)
                .iter()
                .map(|o| o.kind)
                .collect();
            assert_eq!(kinds, [OfferKind::Elimination, OfferKind::GuardianHunt]);
        }
        let s = with_traits(2, 0);
        let o = &missions_at(&s, &chart, 0)[0];
        assert_eq!(o.offered_by, s.traits.faction);
        let salvage = o.salvage.expect("home has resources");
        assert!(s.traits.resources.contains(&salvage));
    }

    #[test]
    fn a_quiet_system_offers_no_combat_but_home_keeps_a_patrol() {
        let a = atlas();
        let chart = StarChart::at_home(a);
        assert!(missions_at(&with_traits(0, 0), &chart, 0).is_empty());
        // Home is quiet (threat 0, no fissures): one tier-1 patrol.
        let home = a.system(a.home()).unwrap();
        assert!(is_quiet(&home));
        let o = offers(a, &chart, 0);
        assert_eq!(o.len(), 1);
        assert_eq!((o[0].kind, o[0].tier), HOME_PATROL);
        // A quiet system that is not home offers nothing.
        let quiet = a
            .nearest(a.home(), 64, None, crate::atlas::Scope::Galaxy)
            .into_iter()
            .map(|(id, _)| id)
            .find(|id| is_quiet(&a.system(*id).unwrap()))
            .expect("a quiet system near home");
        let mut there = chart.clone();
        there.arrive(quiet);
        assert!(offers(a, &there, 0).is_empty());
    }

    #[test]
    fn offer_line_reads_the_offer() {
        let o = MissionOffer {
            kind: OfferKind::Elimination,
            tier: 3,
            fissures: 2,
            offered_by: Some(FactionId(1)),
            salvage: Some(("core.resource.stellar_plasma", 3)),
            seed: 0,
        };
        assert_eq!(
            offer_line(&o),
            "Tier 3 | 2 fissures | salvage stellar plasma (rich) | faction 1"
        );
    }
}
