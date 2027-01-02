//! The wormhole network (TAKOAI-205, `design/STAR_SYSTEM_PLAN.md` § 4.1–4.3,
//! milestone G8): the rules for opening a tunnel, the route between two
//! systems and travel along it. Pure functions of the atlas and the
//! [`StarChart`], so every UI (the telescope, the star viewer, later a
//! carrier console) shows the same answer and the same refusal.
//!
//! * **The graph:** the starter links ([`crate::starter_links`], generated)
//!   plus the chart's tunnels, two-way ([`StarChart::all_links`]).
//! * **Opening a tunnel** ([`can_open`], [`open`]): the target observed to
//!   level 2 (and its galaxy to level 2 when it is in another galaxy), in
//!   reach of the engine tier ([`reach`]), not linked yet, and affordable
//!   ([`cost`]).
//! * **Routes** ([`route`]): Dijkstra by hops, ties by total distance, then
//!   by the `SystemId` sequence, so everyone gets the same route. Distances
//!   are summed as whole millparsecs (integers), so the order is exact.
//! * **Travel** ([`travel`]): every system on the route is arrived at in
//!   turn ([`StarChart::arrive`]): visited and surveyed; the last becomes
//!   `current`, and the next mission's sky and mood follow it.
//!
//! Not mission simulation (it runs between missions), but it is as
//! deterministic: `libm` for the one `log10`, integer costs, sorted maps.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use crate::atlas::{Atlas, SystemId};
use crate::chart::{Link, StarChart};
use crate::universe::dist;

/// Tier 1 reach: same galaxy, pc (plan § 4.2 said 2 kpc; raised to 5 kpc in
/// TAKOAI-207 because home's nearest non-starter system is 4.2 kpc away, so
/// at 2 kpc home could open no new tunnel at tier 1).
pub const TUNNEL_RANGE_1: f64 = 5_000.0;
/// Tier 2 reach: same galaxy, pc.
pub const TUNNEL_RANGE_2: f64 = 10_000.0;
/// Tier 3 reach: also other galaxies whose centre is this close to the
/// current galaxy's centre, pc.
pub const TUNNEL_RANGE_3: f64 = 1.0e6;
/// The tiers the engine has (tier 4 reaches anywhere).
pub const MIN_ENGINE_TIER: u8 = 1;
pub const MAX_ENGINE_TIER: u8 = 4;
/// Every player's tier until the engine is a module or an upgrade (§ 4.2).
pub const DEFAULT_ENGINE_TIER: u8 = 1;
/// Credits scale of a tunnel: `BASE × (1 + log10(1 + d / 100 pc))`.
pub const TUNNEL_COST_BASE: f64 = 100.0;
/// Distance unit of the cost formula, pc.
pub const TUNNEL_COST_SCALE_PC: f64 = 100.0;
/// Void crystal scale of a tunnel (placeholder), same factor as the credits.
pub const TUNNEL_CRYSTAL_BASE: f64 = 5.0;
/// Both costs are multiplied by this for a tunnel between galaxies
/// (placeholder: "more for tunnels between galaxies").
pub const INTERGALACTIC_COST_FACTOR: f64 = 4.0;
/// The resource a tunnel consumes (placeholder, § 4.2).
pub const TUNNEL_RESOURCE: &str = "core.resource.void_crystal";
/// The observation level a tunnel's target needs (and its galaxy, when it
/// is in another one).
pub const TUNNEL_LEVEL: u8 = 2;

/// What a tunnel costs, or what the player has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cost {
    pub credits: u32,
    /// Units of [`TUNNEL_RESOURCE`].
    pub void_crystal: u32,
}

impl Cost {
    /// Funds that pay for anything (the star viewer's scratch chart).
    pub const UNLIMITED: Cost = Cost {
        credits: u32::MAX,
        void_crystal: u32::MAX,
    };

    /// Whether `self` (the funds) covers `cost`.
    pub fn covers(&self, cost: &Cost) -> bool {
        self.credits >= cost.credits && self.void_crystal >= cost.void_crystal
    }

    /// `self - cost`, saturating at zero.
    pub fn minus(&self, cost: &Cost) -> Cost {
        Cost {
            credits: self.credits.saturating_sub(cost.credits),
            void_crystal: self.void_crystal.saturating_sub(cost.void_crystal),
        }
    }

    pub fn text(&self) -> String {
        format!("{} cr + {} void crystal", self.credits, self.void_crystal)
    }
}

/// Why a tunnel can't be opened. [`Refusal::text`] is the message every UI
/// shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    /// `a` and `b` are the same system, or one is not a system.
    NotATarget,
    /// The target is below level 2 (`galaxy`: its galaxy is, the target
    /// being in another galaxy).
    NotObserved {
        galaxy: bool,
    },
    /// Beyond the engine's reach: `dist` pc from here, `reach` pc allowed
    /// (`None`: no reach across galaxies at this tier).
    OutOfRange {
        dist: f64,
        reach: Option<f64>,
        tier: u8,
    },
    AlreadyLinked,
    CantAfford {
        cost: Cost,
    },
}

impl Refusal {
    pub fn text(&self) -> String {
        match self {
            Refusal::NotATarget => "not a tunnel target".into(),
            Refusal::NotObserved { galaxy: false } => {
                format!("not observed (needs level {TUNNEL_LEVEL})")
            }
            Refusal::NotObserved { galaxy: true } => {
                format!("its galaxy is not observed (needs level {TUNNEL_LEVEL})")
            }
            Refusal::OutOfRange {
                dist,
                reach: Some(r),
                tier,
            } => format!(
                "out of range ({} > {} at engine tier {tier})",
                fmt_pc(*dist),
                fmt_pc(*r)
            ),
            Refusal::OutOfRange {
                reach: None, tier, ..
            } => format!("another galaxy: out of range at engine tier {tier}"),
            Refusal::AlreadyLinked => "already linked".into(),
            Refusal::CantAfford { cost } => format!("can't afford {}", cost.text()),
        }
    }
}

/// A distance for messages: pc, kpc or Mpc.
pub fn fmt_pc(d: f64) -> String {
    if d >= 1.0e6 {
        format!("{:.2} Mpc", d / 1.0e6)
    } else if d >= 100_000.0 {
        format!("{:.0} kpc", d / 1000.0)
    } else if d >= 1000.0 {
        format!("{:.2} kpc", d / 1000.0)
    } else {
        format!("{d:.0} pc")
    }
}

/// `tier` clamped to the engine's tiers.
pub fn clamp_tier(tier: u8) -> u8 {
    tier.clamp(MIN_ENGINE_TIER, MAX_ENGINE_TIER)
}

/// How far a tier reaches (plan § 4.2): `(same galaxy, other galaxies)`, pc
/// (`None` = unlimited for the same galaxy; not at all for other galaxies).
/// Other galaxies are measured centre to centre from the current galaxy.
pub fn reach(tier: u8) -> (Option<f64>, Option<f64>) {
    match clamp_tier(tier) {
        1 => (Some(TUNNEL_RANGE_1), None),
        2 => (Some(TUNNEL_RANGE_2), None),
        3 => (None, Some(TUNNEL_RANGE_3)),
        _ => (None, Some(f64::INFINITY)),
    }
}

/// The cost of a tunnel `d` pc long (plan § 4.2), rounded up;
/// `intergalactic` multiplies it by [`INTERGALACTIC_COST_FACTOR`].
pub fn cost(d: f64, intergalactic: bool) -> Cost {
    let k = 1.0 + libm::log10(1.0 + d.max(0.0) / TUNNEL_COST_SCALE_PC);
    let k = if intergalactic {
        k * INTERGALACTIC_COST_FACTOR
    } else {
        k
    };
    let round = |v: f64| libm::ceil(v).min(u32::MAX as f64) as u32;
    Cost {
        credits: round(TUNNEL_COST_BASE * k),
        void_crystal: round(TUNNEL_CRYSTAL_BASE * k),
    }
}

/// Whether a tunnel from `a` (the current system) to `b` may be opened with
/// engine `tier` and `funds`: its cost, or the first rule it breaks, in the
/// order already linked (a starter link counts), not observed, out of
/// range, can't afford.
pub fn can_open(
    atlas: &Atlas,
    chart: &StarChart,
    a: SystemId,
    b: SystemId,
    tier: u8,
    funds: Cost,
) -> Result<Cost, Refusal> {
    let (Some(link), Some(d)) = (Link::new(a, b), atlas.distance(a, b)) else {
        return Err(Refusal::NotATarget);
    };
    if chart.all_links(atlas).contains(&link) {
        return Err(Refusal::AlreadyLinked);
    }
    let other_galaxy = a.galaxy != b.galaxy;
    if other_galaxy && chart.galaxy_level(b.galaxy) < TUNNEL_LEVEL {
        return Err(Refusal::NotObserved { galaxy: true });
    }
    if chart.level(b) < TUNNEL_LEVEL {
        return Err(Refusal::NotObserved { galaxy: false });
    }
    let tier = clamp_tier(tier);
    let (same, others) = reach(tier);
    if other_galaxy {
        let gd = dist(atlas.galaxy(a.galaxy).pos, atlas.galaxy(b.galaxy).pos);
        if others.is_none_or(|r| gd > r) {
            return Err(Refusal::OutOfRange {
                dist: gd,
                reach: others,
                tier,
            });
        }
    } else if let Some(r) = same.filter(|r| d > *r) {
        return Err(Refusal::OutOfRange {
            dist: d,
            reach: Some(r),
            tier,
        });
    }
    let c = cost(d, other_galaxy);
    if !funds.covers(&c) {
        return Err(Refusal::CantAfford { cost: c });
    }
    Ok(c)
}

/// [`can_open`], then stores the tunnel in the chart. Returns what it cost
/// (the caller takes it from the player's funds).
pub fn open(
    atlas: &Atlas,
    chart: &mut StarChart,
    a: SystemId,
    b: SystemId,
    tier: u8,
    funds: Cost,
) -> Result<Cost, Refusal> {
    let c = can_open(atlas, chart, a, b, tier, funds)?;
    chart.add_link(a, b);
    Ok(c)
}

/// A route: the systems from start to end (both included).
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub systems: Vec<SystemId>,
    /// Sum of the jumps' lengths, pc.
    pub distance_pc: f64,
}

impl Route {
    pub fn hops(&self) -> usize {
        self.systems.len().saturating_sub(1)
    }
    pub fn from(&self) -> SystemId {
        self.systems[0]
    }
    pub fn to(&self) -> SystemId {
        *self.systems.last().expect("a route has a start")
    }
    /// The route's jumps as links.
    pub fn links(&self) -> Vec<Link> {
        self.systems
            .windows(2)
            .filter_map(|w| Link::new(w[0], w[1]))
            .collect()
    }
}

/// A jump's length as whole millparsecs, so route costs add exactly.
fn milli(atlas: &Atlas, a: SystemId, b: SystemId) -> u64 {
    atlas
        .distance(a, b)
        .map(|d| libm::round(d * 1000.0) as u64)
        .unwrap_or(u64::MAX / 4)
}

/// The route from `from` to `to` over the chart's links (plan § 4.3):
/// fewest hops, then the shortest total distance, then the smallest
/// `SystemId` sequence. `None` when no links join them; a route of no hops
/// when `from == to`.
pub fn route(atlas: &Atlas, chart: &StarChart, from: SystemId, to: SystemId) -> Option<Route> {
    atlas.star(from)?;
    atlas.star(to)?;
    let mut adj: BTreeMap<SystemId, BTreeSet<SystemId>> = BTreeMap::new();
    for l in chart.all_links(atlas) {
        adj.entry(l.a).or_default().insert(l.b);
        adj.entry(l.b).or_default().insert(l.a);
    }
    // (hops, millparsecs, path): ordered exactly, so the first pop of `to`
    // is the route the tie-breaks pick.
    type Key = (usize, u64, Vec<SystemId>);
    let mut best: BTreeMap<SystemId, Key> = BTreeMap::new();
    let mut heap: BinaryHeap<Reverse<Key>> = BinaryHeap::new();
    let start: Key = (0, 0, vec![from]);
    best.insert(from, start.clone());
    heap.push(Reverse(start));
    let mut done: BTreeSet<SystemId> = BTreeSet::new();
    while let Some(Reverse((hops, mpc, path))) = heap.pop() {
        let at = *path.last().expect("non-empty");
        if !done.insert(at) {
            continue;
        }
        if at == to {
            let distance_pc = path
                .windows(2)
                .filter_map(|w| atlas.distance(w[0], w[1]))
                .sum();
            return Some(Route {
                systems: path,
                distance_pc,
            });
        }
        for &n in adj.get(&at).into_iter().flatten() {
            if done.contains(&n) {
                continue;
            }
            let mut p = path.clone();
            p.push(n);
            let k: Key = (hops + 1, mpc.saturating_add(milli(atlas, at, n)), p);
            if best.get(&n).is_none_or(|b| k < *b) {
                best.insert(n, k.clone());
                heap.push(Reverse(k));
            }
        }
    }
    None
}

/// Why a travel can't happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TravelError {
    /// Already there.
    AtDestination,
    /// No links join the current system to the destination.
    NoRoute,
}

impl TravelError {
    pub fn text(&self) -> &'static str {
        match self {
            TravelError::AtDestination => "already here",
            TravelError::NoRoute => "no tunnel route",
        }
    }
}

/// Travel from the chart's current system to `to` along [`route`] (free
/// along existing links, § 4.3 placeholder): each system on the way is
/// arrived at in turn, the last becomes `current`. Returns the route.
pub fn travel(atlas: &Atlas, chart: &mut StarChart, to: SystemId) -> Result<Route, TravelError> {
    if chart.current == to {
        return Err(TravelError::AtDestination);
    }
    let r = route(atlas, chart, chart.current, to).ok_or(TravelError::NoRoute)?;
    for &s in &r.systems[1..] {
        chart.arrive(s);
    }
    Ok(r)
}
