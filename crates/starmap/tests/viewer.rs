//! TAKOAI-202 (star system plan G6): the data side of `star_viewer`:
//! attributes per observation level, filters, the scratch chart, picking on
//! the maps. Small maps keep it fast; no window.

use galaxy::StarChart;
use galaxy::{GalaxyId, SystemId};
use starmap::atlas;
use starmap::viewer::{
    galaxy_lines, load_chart, save_chart, system_lines, visible, FilterKind, Filters, GalaxyMap,
    UniverseMap, DEV_LEVEL, MAX_LEVEL,
};

fn texts(lines: &[&starmap::viewer::Line]) -> String {
    lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn system_attributes_follow_the_observation_levels() {
    let a = atlas();
    let home = a.home();
    let lines = system_lines(a, home).expect("home is a system");
    let rec = a.system(home).unwrap();
    // level 0: the designation only (plus the "dot" note)
    let l0 = texts(&visible(&lines, 0, false));
    assert!(l0.contains(&rec.designation), "{l0}");
    for hidden in [
        "class",
        "distance",
        "mass",
        "planets",
        "threat",
        "resources",
    ] {
        assert!(!l0.contains(hidden), "level 0 leaks {hidden}: {l0}");
    }
    // level 1: class, distance, binary; nothing from level 2
    let l1 = texts(&visible(&lines, 1, false));
    assert!(l1.contains("class") && l1.contains("distance") && l1.contains("binary"));
    for hidden in ["mass", "planets", "faction", "threat", "name:"] {
        assert!(!l1.contains(hidden), "level 1 leaks {hidden}: {l1}");
    }
    // level 2: physics, counts, faction; nothing from level 3
    let l2 = texts(&visible(&lines, 2, false));
    assert!(l2.contains("mass") && l2.contains("planets") && l2.contains("faction"));
    for hidden in ["threat", "resources", "name:", " AU "] {
        assert!(!l2.contains(hidden), "level 2 leaks {hidden}: {l2}");
    }
    // levels only ever add lines; level 3 is everything but the dev lines
    let mut last = 0;
    for level in 0..=MAX_LEVEL {
        let n = visible(&lines, level, false).len();
        assert!(n > last, "level {level} adds nothing");
        last = n;
    }
    let dev = lines.iter().filter(|l| l.level == DEV_LEVEL).count();
    assert!(dev > 0);
    assert_eq!(last + dev, lines.len());
    assert_eq!(visible(&lines, 0, true).len(), lines.len());
    // every planet is listed at level 3
    let l3 = texts(&visible(&lines, 3, false));
    let planets = visible(&lines, 3, false)
        .iter()
        .filter(|l| l.text.contains(" AU ") && l.text.contains(". "))
        .count();
    assert_eq!(planets, rec.bodies.planets.len(), "{l3}");
}

#[test]
fn galaxy_attributes_follow_the_observation_levels() {
    let a = atlas();
    let lines = galaxy_lines(a, GalaxyId(3));
    let l0 = texts(&visible(&lines, 0, false));
    assert!(l0.starts_with("G03"), "{l0}");
    assert!(!l0.contains("type") && !l0.contains("mood"));
    let l1 = texts(&visible(&lines, 1, false));
    assert!(l1.contains("type") && l1.contains("mood") && l1.contains("radius"));
    assert!(!l1.contains("factions") && !l1.contains("threat"));
    let l3 = texts(&visible(&lines, 3, false));
    assert!(l3.contains("factions") && l3.contains("threat"));
}

#[test]
fn filters_cycle_and_match_the_records() {
    let a = atlas();
    let g = GalaxyId::HOME;
    let mut f = Filters::default();
    assert!(f.is_empty());
    assert_eq!(a.search(&f.to_filter(g)).len(), a.systems(g).len());
    for k in FilterKind::ALL {
        for _ in 0..k.options() {
            f.cycle(k);
        }
        assert_eq!(f.get(k), 0, "{k:?} wraps to any");
    }
    f.cycle(FilterKind::Planets); // yes
    f.cycle(FilterKind::Fissure); // >= 1
    let hits = a.search(&f.to_filter(g));
    let want: Vec<SystemId> = a
        .systems(g)
        .iter()
        .map(|s| SystemId {
            galaxy: g,
            star: s.id,
        })
        .filter(|&id| {
            let r = a.system(id).unwrap();
            !r.bodies.planets.is_empty() && r.traits.fissure_activity >= 1
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(hits, want);
    f.cycle(FilterKind::Faction); // unclaimed
    for id in a.search(&f.to_filter(g)) {
        assert!(a.system(id).unwrap().traits.faction.is_none());
    }
}

#[test]
fn scratch_chart_round_trips_and_refuses_other_universes() {
    let a = atlas();
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join("star_viewer_chart_test.json");
    let mut c = StarChart::at_home(a);
    assert_eq!(c.current, a.home());
    c.arrive(a.by_designation("G03-007").unwrap());
    save_chart(&c, &path).unwrap();
    assert_eq!(load_chart(&path, a).unwrap(), c);
    c.universe_seed += 1;
    save_chart(&c, &path).unwrap();
    assert!(load_chart(&path, a).is_err());
    let _ = std::fs::remove_file(path);
}

#[test]
fn map_picks_return_the_dot_under_the_cursor() {
    let a = atlas();
    let g = GalaxyId::HOME;
    let map = GalaxyMap::new(a, g, 96);
    let home = a.home();
    let (x, y) = map.px(a.star(home).unwrap().pos);
    let picked = map.pick(a, x, y).expect("a dot under the cursor");
    let (px, py) = map.px(a.star(picked).unwrap().pos);
    assert!((px - x).abs() < 1e-9 && (py - y).abs() < 1e-9);
    assert_eq!(map.pick(a, -100.0, -100.0), None);
    let img = map.draw(a, &[home], Some(home), Some(home));
    assert_eq!((img.w, img.h, img.rgba.len()), (96, 96, 96 * 96 * 4));

    let u = UniverseMap::new(a, 96);
    for g in [GalaxyId(0), GalaxyId(7)] {
        let (x, y) = u.proj.px(a.galaxy(g).pos, 0);
        let hit = u.pick(a, x, y).expect("a galaxy under the cursor");
        let (hx, hy) = u.proj.px(a.galaxy(hit).pos, 0);
        assert!((hx - x).abs() < 1e-9 && (hy - y).abs() < 1e-9);
    }
    assert_eq!(u.proj.width(), u.w);
}
