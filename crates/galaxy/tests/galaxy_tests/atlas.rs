//! TAKOAI-196 (star system plan G1): the atlas and stable system ids.

use super::shared_atlas;
use galaxy::atlas::galaxy_designation;
use galaxy::rng::hash;
use galaxy::universe::dist;
use galaxy::{
    Atlas, Filter, GalaxyId, Scope, SkyParams, Spectral, StarId, SystemId, GENERATOR_VERSION,
    NOTABLE_COUNT,
};

/// Golden values for `GENERATOR_VERSION` 1 (universe seed 1). If this test
/// fails, the generator changed which systems exist or their ids, and saved
/// `SystemId`s would point at nothing. If that is on purpose: bump
/// `GENERATOR_VERSION`, add a save migration (plan § 2.4) and update these.
const GOLDEN_VERSION: u32 = 1;
const GOLDEN_GALAXIES: usize = 20;
const GOLDEN_RECORDS: u64 = 0xa365_50f0_6b1a_a2c4;
const GOLDEN_SYSTEMS: u64 = 0x99e3_00f9_4e7a_77d9;
const GOLDEN_HOME: StarId = StarId {
    grid: 6,
    sector: [807, -219, -9],
    index: 76,
};

fn records_hash(a: &Atlas) -> u64 {
    let mut h = 0u64;
    for g in &a.universe().galaxies {
        let words = [
            g.id.0 as u64,
            g.kind as u64,
            g.pos[0].to_bits(),
            g.pos[1].to_bits(),
            g.pos[2].to_bits(),
            g.seed,
            g.mood.0 as u64,
            g.radius.to_bits(),
            g.stars.to_bits(),
        ];
        for w in words {
            h = hash(&[h, w]);
        }
    }
    h
}

fn systems_hash(a: &Atlas) -> u64 {
    // in designation order, so a reordering fails too
    let mut h = 0u64;
    for g in a.galaxy_ids() {
        for s in a.systems(g) {
            let id = s.id;
            h = hash(&[
                h,
                g.0 as u64,
                id.grid as u64,
                id.sector[0] as u64,
                id.sector[1] as u64,
                id.sector[2] as u64,
                id.index as u64,
            ]);
        }
    }
    h
}

#[test]
fn golden_system_ids_are_stable() {
    let a = shared_atlas();
    let (records, systems, home) = (records_hash(a), systems_hash(a), a.home());
    println!(
        "generator v{GENERATOR_VERSION}: {} galaxies, records {records:#018x}, systems {systems:#018x}, home {home:?}",
        a.galaxy_count()
    );
    let hint = "the generator changed saved system ids: bump GENERATOR_VERSION, add a save migration and update the golden values (tests/galaxy_tests/atlas.rs)";
    assert_eq!(GENERATOR_VERSION, GOLDEN_VERSION, "{hint}");
    assert_eq!(a.galaxy_count(), GOLDEN_GALAXIES, "{hint}");
    assert_eq!(records, GOLDEN_RECORDS, "galaxy records: {hint}");
    assert_eq!(systems, GOLDEN_SYSTEMS, "notable systems: {hint}");
    assert_eq!(home.galaxy, GalaxyId::HOME);
    assert_eq!(home.star, GOLDEN_HOME, "home system: {hint}");
}

#[test]
fn system_ids_designations_and_lookups_agree() {
    let a = shared_atlas();
    let all = a.all_systems();
    assert_eq!(all.len(), a.galaxy_count() * NOTABLE_COUNT);
    assert!(all.windows(2).all(|w| w[0] < w[1]), "sorted and unique");
    for g in a.galaxy_ids() {
        for (rank, s) in a.systems(g).iter().enumerate() {
            let id = SystemId {
                galaxy: g,
                star: s.id,
            };
            let d = a.designation(id).expect("a system");
            assert_eq!(d, format!("{}-{rank:03}", galaxy_designation(g)));
            assert_eq!(a.by_designation(&d), Some(id));
            assert_eq!(a.by_designation(&d.to_lowercase()), Some(id));
            assert_eq!(a.star(id), Some(s));
        }
    }
    assert_eq!(
        a.designation(a.home()).as_deref().map(|d| &d[..4]),
        Some("G00-")
    );
    // ids that are not systems
    let not = SystemId {
        galaxy: GalaxyId(999),
        star: a.home().star,
    };
    assert!(a.star(not).is_none() && a.designation(not).is_none());
    assert!(a.by_designation("G00-999").is_none() && a.by_designation("nonsense").is_none());
    // serde round trip (saves store SystemId)
    let json = serde_json::to_string(&a.home()).expect("serialise");
    assert_eq!(
        serde_json::from_str::<SystemId>(&json).expect("parse"),
        a.home()
    );
}

#[test]
fn search_filters_and_sorts() {
    let a = shared_atlas();
    let all = a.search(&Filter::default());
    assert_eq!(all, a.all_systems());
    let g3 = a.search(&Filter {
        galaxies: Some(vec![GalaxyId(3), GalaxyId(3)]),
        ..Filter::default()
    });
    assert_eq!(g3.len(), NOTABLE_COUNT);
    assert!(g3.iter().all(|s| s.galaxy == GalaxyId(3)));
    assert_eq!(
        a.search(&Filter {
            designation: Some("g03-".into()),
            ..Filter::default()
        }),
        g3
    );
    let hot = a.search(&Filter {
        spectral: Some(vec![Spectral::O, Spectral::B, Spectral::A]),
        binary: Some(true),
        ..Filter::default()
    });
    assert!(!hot.is_empty() && hot.len() < all.len());
    for id in &hot {
        let s = a.star(*id).expect("system");
        assert!(matches!(s.spectral, Spectral::O | Spectral::B | Spectral::A) && s.binary);
    }
    let n_hot = all
        .iter()
        .filter(|id| {
            let s = a.star(**id).expect("system");
            matches!(s.spectral, Spectral::O | Spectral::B | Spectral::A) && s.binary
        })
        .count();
    assert_eq!(hot.len(), n_hot, "search finds every match");
}

#[test]
fn distances_and_nearest_are_consistent() {
    let a = shared_atlas();
    let home = a.home();
    let hs = a.star(home).expect("home").pos;
    // the home system is the one nearest the Sun-like position
    for s in a.systems(GalaxyId::HOME) {
        assert!(dist(s.pos, galaxy::positions::SUN_LIKE) >= dist(hs, galaxy::positions::SUN_LIKE));
    }
    let near = a.nearest(home, 5, None, Scope::Galaxy);
    assert_eq!(near.len(), 5);
    assert!(near.windows(2).all(|w| w[0].1 <= w[1].1));
    for (id, d) in &near {
        assert_ne!(*id, home);
        assert_eq!(id.galaxy, home.galaxy);
        assert_eq!(a.distance(home, *id), Some(*d));
        assert_eq!(a.distance(*id, home), Some(*d), "symmetric");
    }
    let capped = a.nearest(home, 1000, Some(near[2].1), Scope::Galaxy);
    assert_eq!(capped, near[..3].to_vec());
    let everything = a.nearest(home, usize::MAX, None, Scope::Universe);
    assert_eq!(everything.len(), a.all_systems().len() - 1);
    // a galaxy's own systems come first: galaxies are far apart
    let own = NOTABLE_COUNT - 1;
    assert!(everything[..own]
        .iter()
        .all(|(id, _)| id.galaxy == home.galaxy));
    assert!(everything[own..]
        .iter()
        .all(|(id, _)| id.galaxy != home.galaxy));
    // between galaxies: universe frame, close to the centre distance
    let (far, d) = everything[own];
    let c = dist(a.galaxy(far.galaxy).pos, a.galaxy(home.galaxy).pos);
    assert!((d - c).abs() < a.galaxy(far.galaxy).radius + 30_000.0);
    let gn = a.galaxies_near(GalaxyId::HOME, 3);
    assert_eq!(gn.len(), 3);
    assert!(gn.windows(2).all(|w| w[0].1 <= w[1].1));
    assert!(gn.iter().all(|(g, _)| *g != GalaxyId::HOME));
    assert_eq!(
        a.galaxies_near(GalaxyId::HOME, 99).len(),
        a.galaxy_count() - 1
    );
}

#[test]
fn visible_from_matches_the_sky() {
    let a = shared_atlas();
    let home = a.home();
    let v = a.visible_from(home).expect("a system");
    assert_eq!(v.systems.len(), NOTABLE_COUNT - 1, "all but itself");
    assert!(v.systems.windows(2).all(|w| w[0].id < w[1].id));
    assert!(v
        .systems
        .iter()
        .all(|t| t.id.galaxy == home.galaxy && t.id != home));
    assert_eq!(v.galaxies.len(), a.galaxy_count() - 1);
    let p = SkyParams {
        face_res: 32,
        glow_res: 8,
        background_stars: 50,
        ..SkyParams::default()
    };
    let sky = a.sky(home, &p).expect("a system");
    assert_eq!(sky.stats.notables_drawn, v.systems.len());
    assert_eq!(sky.stats.galaxies_drawn, v.galaxies.len());
    for (t, n) in v.systems.iter().zip({
        let mut n = sky.notables.clone();
        n.sort_by_key(|x| x.star.id);
        n
    }) {
        assert_eq!(t.id.star, n.star.id);
        assert_eq!(
            t.seen.app_mag.to_bits(),
            n.app_mag.to_bits(),
            "same magnitudes as drawn"
        );
    }
    let again = a.sky(home, &p).expect("a system");
    assert_eq!(sky.faces, again.faces, "deterministic");
}
