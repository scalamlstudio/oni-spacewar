//! TAKOAI-197 (star system plan G2): the generated system records.

use super::shared_atlas;
use galaxy::rng::hash;
use galaxy::system::{allows_temperate, resource};
use galaxy::{
    Atlas, Filter, GalaxyId, Kind, PlanetClass, Spectral, System, SystemId, NOTABLE_COUNT,
    SYSTEM_RULES_VERSION,
};

/// Golden hash of every record for `SYSTEM_RULES_VERSION` 1 (universe seed 1).
/// If this fails, a record rule changed (or `libm` / the notable systems
/// moved). On purpose: bump `SYSTEM_RULES_VERSION` and update these. Saves
/// are not affected (they store `SystemId`s only).
const GOLDEN_RULES_VERSION: u32 = 1;
const GOLDEN_RECORDS: u64 = 0x9d62_b7e9_0811_c6dc;

/// Every system's record, in `SystemId` order, computed once.
fn records() -> &'static [System] {
    static R: std::sync::OnceLock<Vec<System>> = std::sync::OnceLock::new();
    R.get_or_init(|| {
        let a = shared_atlas();
        a.all_systems()
            .into_iter()
            .map(|id| a.system(id).expect("a system"))
            .collect()
    })
}

fn digest(r: &System) -> u64 {
    let p = &r.physics;
    let mut w: Vec<u64> = vec![
        p.mass_sun.to_bits(),
        p.radius_sun.to_bits(),
        p.luminosity_bol.to_bits(),
        p.age_myr.to_bits(),
        p.metallicity.to_bits(),
        p.habitable_au[0].to_bits(),
        p.habitable_au[1].to_bits(),
        p.snow_line_au.to_bits(),
    ];
    if let Some(c) = &p.companion {
        w.extend([
            c.spectral as u64,
            c.mass_sun.to_bits(),
            c.separation_au.to_bits(),
        ]);
    }
    for pl in &r.bodies.planets {
        w.extend([
            pl.orbit_au.to_bits(),
            pl.class as u64,
            pl.radius_earth.to_bits(),
            pl.rings as u64,
            pl.moons as u64,
            pl.phase.to_bits(),
        ]);
    }
    for b in &r.bodies.belts {
        w.extend([b.inner_au.to_bits(), b.outer_au.to_bits(), b.kind as u64]);
    }
    for s in &r.bodies.stations {
        w.extend([s.orbit_au.to_bits(), s.role as u64, s.faction.0 as u64]);
    }
    let t = &r.traits;
    w.extend([
        t.faction.map_or(u64::MAX, |f| f.0 as u64),
        t.threat as u64,
        t.fissure_activity as u64,
    ]);
    for (id, n) in &t.resources {
        w.extend(id.bytes().map(u64::from));
        w.push(*n as u64);
    }
    if let Some(n) = &r.name {
        w.extend(n.bytes().map(u64::from));
    }
    w.iter().fold(0, |h, &x| hash(&[h, x]))
}

#[test]
fn records_are_deterministic_and_golden() {
    let a = shared_atlas();
    let recs = records();
    assert_eq!(recs.len(), a.galaxy_count() * NOTABLE_COUNT);
    // the same id gives the same record, also from a fresh atlas
    let home = a.home();
    let fresh = Atlas::new(1);
    for id in a.search(&Filter {
        galaxies: Some(vec![home.galaxy]),
        ..Filter::default()
    }) {
        let r = a.system(id).expect("a system");
        assert_eq!(Some(&r), a.system(id).as_ref());
        assert_eq!(Some(r), fresh.system(id), "fresh atlas");
    }
    let h = recs.iter().fold(0u64, |h, r| hash(&[h, digest(r)]));
    println!("system rules v{SYSTEM_RULES_VERSION}: records {h:#018x}");
    let hint = "a system record rule changed: bump SYSTEM_RULES_VERSION and update the golden values (tests/galaxy_tests/system.rs)";
    assert_eq!(SYSTEM_RULES_VERSION, GOLDEN_RULES_VERSION, "{hint}");
    assert_eq!(h, GOLDEN_RECORDS, "{hint}");
    // not a system
    assert!(a
        .system(SystemId {
            galaxy: GalaxyId(999),
            star: home.star
        })
        .is_none());
}

#[test]
fn every_record_is_valid() {
    let a = shared_atlas();
    for r in records() {
        assert_eq!(a.designation(r.id).as_deref(), Some(r.designation.as_str()));
        assert_eq!(a.star(r.id), Some(&r.star));
        if let Err(e) = r.validate() {
            panic!(
                "{} ({:?} {:?}): {e}",
                r.designation, r.star.kind, r.star.spectral
            );
        }
    }
}

#[test]
fn planets_fit_the_spectral_type() {
    let recs = records();
    let mean = |f: &dyn Fn(&System) -> bool| {
        let v: Vec<usize> = recs
            .iter()
            .filter(|r| f(r))
            .map(|r| r.bodies.planets.len())
            .collect();
        (
            v.iter().sum::<usize>() as f64 / v.len().max(1) as f64,
            v.len(),
        )
    };
    let (fgk, n_fgk) = mean(&|r| matches!(r.star.kind, Kind::F | Kind::G | Kind::K));
    let (m, n_m) = mean(&|r| r.star.kind == Kind::M);
    let (hot, n_hot) = mean(&|r| matches!(r.star.kind, Kind::O | Kind::B | Kind::A));
    let (evolved, n_ev) = mean(&|r| {
        matches!(
            r.star.kind,
            Kind::Giant | Kind::Supergiant | Kind::WhiteDwarf
        )
    });
    println!(
        "mean planets: FGK {fgk:.2} ({n_fgk}), M {m:.2} ({n_m}), OBA {hot:.2} ({n_hot}), evolved {evolved:.2} ({n_ev})"
    );
    assert!(n_fgk > 50 && n_m > 50 && n_hot > 0 && n_ev > 0);
    assert!((4.0..6.0).contains(&fgk), "F/G/K: 4–6 planets");
    assert!((2.5..3.5).contains(&m), "M: about 3");
    assert!(hot < m && evolved < m, "hot and evolved stars have fewer");
    let mut classes = [0usize; 6];
    for r in recs {
        for p in &r.bodies.planets {
            classes[PlanetClass::ALL
                .iter()
                .position(|c| *c == p.class)
                .expect("class")] += 1;
        }
        // no temperate worlds around O or B stars (too hot and too young)
        if matches!(r.star.spectral, Spectral::O | Spectral::B) {
            assert!(!allows_temperate(&r.star, &r.physics));
            assert!(
                r.bodies
                    .planets
                    .iter()
                    .all(|p| p.class != PlanetClass::Temperate),
                "{}: temperate planet around an {:?} star",
                r.designation,
                r.star.spectral
            );
        }
        // the habitable zone moves out with luminosity
        let sl = libm::sqrt(r.physics.luminosity_bol);
        assert!(r.physics.habitable_au[0] < sl && sl < r.physics.habitable_au[1]);
    }
    println!(
        "planet classes: {}",
        PlanetClass::ALL
            .iter()
            .zip(classes)
            .map(|(c, n)| format!("{} {n}", c.name()))
            .collect::<Vec<_>>()
            .join(", ")
    );
    assert!(classes.iter().all(|&n| n > 0), "every class occurs");
}

#[test]
fn traits_follow_the_placeholder_rules() {
    let a = shared_atlas();
    let recs = records();
    let home = a.system(a.home()).expect("home");
    let mean_threat = |f: &dyn Fn(&System) -> bool| {
        let v: Vec<f64> = recs
            .iter()
            .filter(|r| f(r))
            .map(|r| r.traits.threat as f64)
            .collect();
        v.iter().sum::<f64>() / v.len() as f64
    };
    let home_g = mean_threat(&|r| r.id.galaxy == GalaxyId::HOME);
    let foreign = mean_threat(&|r| r.id.galaxy != GalaxyId::HOME);
    println!(
        "home system threat {}, mean threat home galaxy {home_g:.2}, other galaxies {foreign:.2}",
        home.traits.threat
    );
    assert!(home.traits.threat <= 1, "home is quiet");
    assert!(foreign > home_g, "threat grows away from home");
    for r in recs {
        let t = &r.traits;
        if t.faction.is_none() {
            assert!(r.bodies.stations.is_empty());
        }
        let has = |id| t.resources.iter().any(|x| x.0 == id);
        assert_eq!(
            has(resource::GAS),
            r.bodies
                .planets
                .iter()
                .any(|p| p.class == PlanetClass::GasGiant),
            "gas from gas giants"
        );
        assert_eq!(has(resource::VOID_CRYSTAL), t.fissure_activity >= 2);
    }
    let named = recs.iter().filter(|r| r.name.is_some()).count();
    assert!((120..280).contains(&named), "about 1 in 4 named: {named}");
    assert!(recs.iter().any(|r| r.traits.faction.is_some()));
    assert!(recs.iter().any(|r| !r.bodies.stations.is_empty()));
    assert!(recs.iter().any(|r| r.traits.fissure_activity == 3));
}

#[test]
fn search_filters_on_records() {
    let a = shared_atlas();
    let recs = records();
    let f = Filter {
        threat: Some((0, 2)),
        has_stations: Some(true),
        resource: Some(resource::ORE),
        ..Filter::default()
    };
    let got = a.search(&f);
    let want: Vec<SystemId> = recs
        .iter()
        .filter(|r| {
            r.traits.threat <= 2
                && !r.bodies.stations.is_empty()
                && r.traits.resources.iter().any(|x| x.0 == resource::ORE)
        })
        .map(|r| r.id)
        .collect();
    assert!(!want.is_empty());
    assert_eq!(got, want);
    let unclaimed = a.search(&Filter {
        faction: Some(None),
        min_fissure_activity: Some(1),
        ..Filter::default()
    });
    assert_eq!(
        unclaimed,
        recs.iter()
            .filter(|r| r.traits.faction.is_none() && r.traits.fissure_activity >= 1)
            .map(|r| r.id)
            .collect::<Vec<_>>()
    );
}
