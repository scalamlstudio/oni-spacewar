//! TAKOAI-205 (star system plan G8): tunnel rules, routes and travel.

use super::shared_atlas;
use galaxy::universe::dist;
use galaxy::wormhole::{
    can_open, cost, open, reach, route, travel, Cost, Refusal, TravelError, TUNNEL_RANGE_1,
    TUNNEL_RANGE_2, TUNNEL_RANGE_3,
};
use galaxy::{starter_links, GalaxyId, Link, StarChart, SystemId, MAX_LEVEL};

const RICH: Cost = Cost::UNLIMITED;

/// The home galaxy's systems other than home, with their distance from it,
/// nearest first (ties by id).
fn by_distance() -> Vec<(SystemId, f64)> {
    let a = shared_atlas();
    let home = a.home();
    let mut v: Vec<(SystemId, f64)> = a
        .systems(home.galaxy)
        .iter()
        .map(|s| SystemId {
            galaxy: home.galaxy,
            star: s.id,
        })
        .filter(|s| *s != home)
        .map(|s| (s, a.distance(home, s).unwrap()))
        .collect();
    v.sort_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)));
    v
}

/// The nearest pair of home-galaxy systems `(a, b)` with `lo < d <= hi`
/// that is not a starter link (ties by ids). Notable systems are sparse
/// (home's nearest is 1.4 kpc away), so tier-1 tunnels start elsewhere.
fn pair_in(lo: f64, hi: f64) -> (SystemId, SystemId) {
    let a = shared_atlas();
    let starters = starter_links(a);
    let ids: Vec<SystemId> = a
        .systems(GalaxyId::HOME)
        .iter()
        .map(|s| SystemId {
            galaxy: GalaxyId::HOME,
            star: s.id,
        })
        .collect();
    let mut best: Option<(f64, SystemId, SystemId)> = None;
    for &x in &ids {
        for &y in &ids {
            let Some(l) = Link::new(x, y) else { continue };
            if x > y || starters.contains(&l) {
                continue;
            }
            let d = a.distance(x, y).unwrap();
            if d > lo && d <= hi && best.is_none_or(|b| (d, x, y) < b) {
                best = Some((d, x, y));
            }
        }
    }
    let (_, x, y) = best.unwrap_or_else(|| panic!("no home-galaxy pair in {lo}..{hi} pc"));
    (x, y)
}

/// The nearest home-galaxy system to home in `lo < d <= hi` that is not a
/// starter link's end.
fn home_system_in(lo: f64, hi: f64) -> SystemId {
    let a = shared_atlas();
    let starters = starter_links(a);
    by_distance()
        .into_iter()
        .find(|(s, d)| *d > lo && *d <= hi && !starters.iter().any(|l| l.touches(*s)))
        .unwrap_or_else(|| panic!("no home-galaxy system in {lo}..{hi} pc"))
        .0
}

fn galaxy_in(lo: f64, hi: f64) -> GalaxyId {
    let a = shared_atlas();
    let home = a.galaxy(GalaxyId::HOME).pos;
    a.galaxy_ids()
        .filter(|g| *g != GalaxyId::HOME)
        .find(|g| {
            let d = dist(a.galaxy(*g).pos, home);
            d > lo && d <= hi
        })
        .unwrap_or_else(|| panic!("no galaxy in {lo}..{hi} pc"))
}

fn first_system(g: GalaxyId) -> SystemId {
    SystemId {
        galaxy: g,
        star: shared_atlas().systems(g)[0].id,
    }
}

#[test]
fn every_refusal_reason() {
    let a = shared_atlas();
    let home = a.home();
    let mut c = StarChart::at_home(a);
    let (from, near) = pair_in(0.0, TUNNEL_RANGE_1);
    let far = home_system_in(TUNNEL_RANGE_1, f64::INFINITY);
    let starter = starter_links(a)[0];
    let starter_end = if starter.a == home {
        starter.b
    } else {
        starter.a
    };

    assert_eq!(
        can_open(a, &c, home, home, 1, RICH),
        Err(Refusal::NotATarget)
    );
    assert_eq!(
        can_open(a, &c, home, starter_end, 1, RICH),
        Err(Refusal::AlreadyLinked)
    );
    assert_eq!(
        can_open(a, &c, from, near, 1, RICH),
        Err(Refusal::NotObserved { galaxy: false })
    );
    c.observe(near, 1);
    assert_eq!(
        can_open(a, &c, from, near, 1, RICH),
        Err(Refusal::NotObserved { galaxy: false })
    );
    let other = first_system(galaxy_in(0.0, f64::INFINITY));
    c.observe(other, MAX_LEVEL);
    assert_eq!(
        can_open(a, &c, home, other, 4, RICH),
        Err(Refusal::NotObserved { galaxy: true })
    );
    c.observe(far, 2);
    assert!(matches!(
        can_open(a, &c, home, far, 1, RICH),
        Err(Refusal::OutOfRange { tier: 1, reach: Some(r), .. }) if r == TUNNEL_RANGE_1
    ));
    c.observe(near, 2);
    let want = cost(a.distance(from, near).unwrap(), false);
    assert_eq!(
        can_open(a, &c, from, near, 1, Cost::default()),
        Err(Refusal::CantAfford { cost: want })
    );
    let just = Cost {
        credits: want.credits,
        void_crystal: want.void_crystal - 1,
    };
    assert!(matches!(
        can_open(a, &c, from, near, 1, just),
        Err(Refusal::CantAfford { .. })
    ));
    assert_eq!(can_open(a, &c, from, near, 1, want), Ok(want));
    assert_eq!(open(a, &mut c, from, near, 1, want), Ok(want));
    assert!(c.links.contains(&Link::new(from, near).unwrap()));
    // a link and its reverse are the same tunnel
    assert_eq!(
        can_open(a, &c, near, from, 1, RICH),
        Err(Refusal::AlreadyLinked)
    );
    // every refusal has a message
    for r in [
        Refusal::NotATarget,
        Refusal::NotObserved { galaxy: false },
        Refusal::NotObserved { galaxy: true },
        Refusal::OutOfRange {
            dist: 5000.0,
            reach: Some(TUNNEL_RANGE_1),
            tier: 1,
        },
        Refusal::OutOfRange {
            dist: 5.0e5,
            reach: None,
            tier: 2,
        },
        Refusal::AlreadyLinked,
        Refusal::CantAfford { cost: want },
    ] {
        assert!(!r.text().is_empty());
    }
}

#[test]
fn costs_grow_with_distance_and_between_galaxies() {
    let c0 = cost(0.0, false);
    assert_eq!(c0.credits, 100);
    let c1 = cost(2000.0, false);
    assert!(c1.credits > c0.credits && c1.void_crystal > c0.void_crystal);
    assert!(cost(2000.0, true).credits > c1.credits);
    // the plan's formula: 100 × (1 + log10(1 + 2000 / 100)) = 232.2 → 233
    assert_eq!(c1.credits, 233);
}

#[test]
fn range_per_tier() {
    let a = shared_atlas();
    let home = a.home();
    let mut c = StarChart::at_home(a);
    let open_with = |c: &StarChart, b: SystemId, tier: u8| can_open(a, c, home, b, tier, RICH);
    let out = |r: Result<Cost, Refusal>| matches!(r, Err(Refusal::OutOfRange { .. }));

    assert_eq!(reach(0), reach(1));
    assert_eq!(reach(9), reach(4));

    let mid = home_system_in(TUNNEL_RANGE_1, TUNNEL_RANGE_2);
    let beyond = home_system_in(TUNNEL_RANGE_2, f64::INFINITY);
    let near_g = galaxy_in(0.0, TUNNEL_RANGE_3);
    let far_g = galaxy_in(TUNNEL_RANGE_3, f64::INFINITY);
    let (ns, fs) = (first_system(near_g), first_system(far_g));
    for s in [mid, beyond, ns, fs] {
        c.observe(s, 2);
    }
    c.observe_galaxy(near_g, 2);
    c.observe_galaxy(far_g, 2);

    // tier 1: 2 kpc, same galaxy
    assert!(out(open_with(&c, mid, 1)));
    // tier 2: 10 kpc, same galaxy
    assert!(open_with(&c, mid, 2).is_ok());
    assert!(out(open_with(&c, beyond, 2)));
    assert!(out(open_with(&c, ns, 2)));
    // tier 3: the whole galaxy and galaxies within 1 Mpc
    assert!(open_with(&c, beyond, 3).is_ok());
    assert!(open_with(&c, ns, 3).is_ok());
    assert!(out(open_with(&c, fs, 3)));
    // tier 4: anywhere
    assert!(open_with(&c, fs, 4).is_ok());
}

#[test]
fn routes_take_fewest_hops_then_shortest_and_are_deterministic() {
    let a = shared_atlas();
    let home = a.home();
    let sys = by_distance();
    let (x, y, z, t) = (sys[5].0, sys[6].0, sys[7].0, sys[8].0);
    let mut c = StarChart::at_home(a);
    assert_eq!(route(a, &c, home, t), None);
    assert_eq!(route(a, &c, home, home).unwrap().hops(), 0);

    // two 2-hop routes home→x→t and home→y→t, and a 3-hop home→z→y→t
    for (p, q) in [(home, x), (x, t), (home, y), (y, t), (home, z), (z, y)] {
        c.add_link(p, q);
    }
    let r = route(a, &c, home, t).unwrap();
    assert_eq!(r.hops(), 2);
    let len = |m: SystemId| a.distance(home, m).unwrap() + a.distance(m, t).unwrap();
    let want = if len(x) < len(y) || (len(x) == len(y) && x < y) {
        x
    } else {
        y
    };
    assert_eq!(r.systems, vec![home, want, t]);
    assert!((r.distance_pc - len(want)).abs() < 1e-6);
    assert_eq!(r.links().len(), 2);

    // the same route whatever order the tunnels were opened in
    let mut c2 = StarChart::at_home(a);
    for (p, q) in [(z, y), (y, t), (x, t), (home, z), (home, y), (home, x)] {
        c2.add_link(q, p);
    }
    for _ in 0..3 {
        assert_eq!(route(a, &c2, home, t), Some(r.clone()));
    }

    // a direct tunnel beats any 2-hop route, however long
    c.add_link(home, t);
    assert_eq!(route(a, &c, home, t).unwrap().systems, vec![home, t]);
}

#[test]
fn travel_arrives_along_the_route() {
    let a = shared_atlas();
    let home = a.home();
    let sys = by_distance();
    let (x, t) = (sys[5].0, sys[9].0);
    let mut c = StarChart::at_home(a);
    assert_eq!(travel(a, &mut c, home), Err(TravelError::AtDestination));
    assert_eq!(travel(a, &mut c, t), Err(TravelError::NoRoute));
    c.add_link(home, x);
    c.add_link(x, t);
    let r = travel(a, &mut c, t).unwrap();
    assert_eq!(r.systems, vec![home, x, t]);
    assert_eq!(c.current, t);
    for s in [home, x, t] {
        assert!(c.is_visited(s));
        assert_eq!(c.level(s), MAX_LEVEL);
    }
    assert_eq!(c.validate(a), Ok(()));
    // and back
    assert_eq!(travel(a, &mut c, home).unwrap().systems, vec![t, x, home]);
    assert_eq!(c.current, home);
}

/// TAKOAI-207: at 5 kpc, tier 1 reaches three systems from home (the two
/// starter links and one more), so home can open one new tunnel at tier 1.
#[test]
fn tier_1_reaches_a_new_tunnel_from_home() {
    let a = shared_atlas();
    let home = a.home();
    let mut chart = StarChart::at_home(a);
    let in_reach: Vec<SystemId> = by_distance()
        .into_iter()
        .filter(|(_, d)| *d <= TUNNEL_RANGE_1)
        .map(|(s, _)| s)
        .collect();
    assert_eq!(in_reach.len(), 3, "{in_reach:?}");
    let starters = starter_links(a);
    let new: Vec<SystemId> = in_reach
        .iter()
        .copied()
        .filter(|s| !starters.contains(&Link::new(home, *s).unwrap()))
        .collect();
    assert_eq!(new.len(), 1);
    chart.observe(new[0], MAX_LEVEL);
    assert!(can_open(a, &chart, home, new[0], 1, RICH).is_ok());
}
