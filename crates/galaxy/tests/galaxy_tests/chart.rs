//! TAKOAI-200 (star system plan G4): the player's star chart.

use super::shared_atlas;
use galaxy::{
    starter_links, ChartError, GalaxyId, Link, Scope, StarChart, SystemId, GENERATOR_VERSION,
    MAX_LEVEL, STARTER_LINKS,
};

fn system(g: u16, rank: usize) -> SystemId {
    let a = shared_atlas();
    SystemId {
        galaxy: GalaxyId(g),
        star: a.systems(GalaxyId(g))[rank].id,
    }
}

#[test]
fn a_new_chart_is_at_home_visited_and_surveyed() {
    let a = shared_atlas();
    let c = StarChart::at_home(a);
    assert_eq!(c.current, a.home());
    assert_eq!(c.universe_seed, 1);
    assert_eq!(c.generator, GENERATOR_VERSION);
    assert!(c.is_visited(a.home()));
    assert_eq!(c.level(a.home()), MAX_LEVEL);
    assert!(c.links.is_empty());
    assert_eq!(c.validate(a), Ok(()));
}

#[test]
fn starter_links_join_home_to_its_nearest_systems() {
    let a = shared_atlas();
    let home = a.home();
    let links = starter_links(a);
    assert_eq!(links.len(), STARTER_LINKS);
    let nearest: Vec<SystemId> = a
        .nearest(home, STARTER_LINKS, None, Scope::Galaxy)
        .into_iter()
        .map(|(s, _)| s)
        .collect();
    for s in nearest {
        assert!(links.contains(&Link::new(home, s).unwrap()));
    }
    assert!(links.windows(2).all(|w| w[0] < w[1]));
    // Not stored, but part of every chart's network.
    let c = StarChart::at_home(a);
    assert_eq!(c.all_links(a).into_iter().collect::<Vec<_>>(), links);
}

#[test]
fn links_are_sorted_pairs() {
    let (x, y) = (system(0, 3), system(0, 7));
    assert_eq!(Link::new(x, y), Link::new(y, x));
    assert_eq!(Link::new(x, x), None);
    let mut c = StarChart::at_home(shared_atlas());
    assert!(c.add_link(y, x));
    assert!(!c.add_link(x, y));
    assert!(!c.add_link(x, x));
    assert_eq!(c.links.len(), 1);
}

#[test]
fn levels_only_rise_and_cap_at_three() {
    let s = system(1, 2);
    let mut c = StarChart::at_home(shared_atlas());
    assert_eq!(c.level(s), 0);
    c.observe(s, 2);
    c.observe(s, 1);
    assert_eq!(c.level(s), 2);
    c.observe(s, 9);
    assert_eq!(c.level(s), MAX_LEVEL);
    c.observe(system(1, 4), 0);
    assert_eq!(c.observed.get(&system(1, 4)), None, "level 0 is not stored");
    c.observe_galaxy(GalaxyId(1), 1);
    assert_eq!(c.galaxy_level(GalaxyId(1)), 1);
    assert_eq!(c.galaxy_level(GalaxyId(2)), 0);
}

#[test]
fn arriving_moves_current_and_surveys() {
    let a = shared_atlas();
    let s = system(4, 0);
    let mut c = StarChart::at_home(a);
    c.arrive(s);
    assert_eq!(c.current, s);
    assert!(c.is_visited(s) && c.is_visited(a.home()));
    assert_eq!(c.level(s), MAX_LEVEL);
    assert_eq!(c.validate(a), Ok(()));
}

#[test]
fn json_round_trip_is_byte_stable() {
    let a = shared_atlas();
    // The same chart, built in two different orders.
    let build = |order: &[(u16, usize)]| {
        let mut c = StarChart::at_home(a);
        for &(g, r) in order {
            c.observe(system(g, r), 1 + (r % 3) as u8);
            c.observe_galaxy(GalaxyId(g), 2);
            c.add_link(a.home(), system(g, r));
        }
        c.arrive(system(order[0].0, order[0].1));
        c.arrive(a.home());
        c
    };
    let c1 = build(&[(2, 5), (0, 9), (7, 1), (0, 2)]);
    let mut c2 = build(&[(2, 5), (0, 2), (7, 1), (0, 9)]);
    c2.visited = c1.visited.clone(); // the arrivals differ only in which came first
    let j1 = serde_json::to_string_pretty(&c1).unwrap();
    let j2 = serde_json::to_string_pretty(&c2).unwrap();
    assert_eq!(j1, j2);
    let back: StarChart = serde_json::from_str(&j1).unwrap();
    assert_eq!(back, c1);
    assert_eq!(serde_json::to_string_pretty(&back).unwrap(), j1);
    assert_eq!(back.validate(a), Ok(()));
}

#[test]
fn validate_refuses_foreign_charts() {
    let a = shared_atlas();
    let mut c = StarChart::at_home(a);
    c.universe_seed = 2;
    assert!(matches!(
        c.validate(a),
        Err(ChartError::UniverseSeed { .. })
    ));
    let mut c = StarChart::at_home(a);
    c.generator = GENERATOR_VERSION + 1;
    assert!(matches!(c.validate(a), Err(ChartError::Generator { .. })));
    let mut c = StarChart::at_home(a);
    let mut bogus = a.home();
    bogus.star.index = u32::MAX;
    c.current = bogus;
    assert_eq!(c.validate(a), Err(ChartError::UnknownSystem(bogus)));
    let mut c = StarChart::at_home(a);
    c.observe_galaxy(GalaxyId(500), 1);
    assert_eq!(c.validate(a), Err(ChartError::UnknownGalaxy(GalaxyId(500))));
}

#[test]
fn normalize_drops_zero_and_caps_levels() {
    let a = shared_atlas();
    let mut c = StarChart::at_home(a);
    c.observed.insert(system(0, 5), 0);
    c.observed.insert(system(0, 6), 7);
    c.galaxies_observed.insert(GalaxyId(3), 0);
    c.current = system(0, 8);
    c.normalize();
    assert_eq!(c.level(system(0, 6)), MAX_LEVEL);
    assert!(!c.observed.contains_key(&system(0, 5)));
    assert!(c.galaxies_observed.is_empty());
    assert!(c.is_visited(system(0, 8)));
    let once = c.clone();
    c.normalize();
    assert_eq!(c, once);
}
