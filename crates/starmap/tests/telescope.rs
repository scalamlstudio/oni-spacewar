//! TAKOAI-203 (star system plan G7): the telescope's rules with no window:
//! picking at a fixed camera, label declutter, observation levels and range
//! caps. All together well under 0.3 s.

use bevy::math::{Vec2, Vec3};
use galaxy::{GalaxyId, Spectral, SystemId};
use starmap::telescope::{
    can_observe, filtered, label_text, labels, observe, pick, range_cap, sky_objects, Refusal,
    Shape, SkyObject, Target, View, LABEL_H_PX, OBSERVE_FULL_PC, OBSERVE_NEIGHBOUR_PC,
    PICK_RADIUS_PX, TELESCOPE_MAX_FOV_DEG, TELESCOPE_MIN_FOV_DEG,
};
use starmap::viewer::{FilterKind, Filters};
use starmap::{atlas, home_chart};

const SIZE: Vec2 = Vec2::new(1100.0, 860.0);

fn star(rank: usize, dir: Vec3, app_mag: f64) -> SkyObject {
    let a = atlas();
    let g = a.home().galaxy;
    SkyObject {
        target: Target::System(SystemId {
            galaxy: g,
            star: a.systems(g)[rank].id,
        }),
        dir: dir.normalize(),
        app_mag,
        dist_pc: 100.0,
        shape: Shape::Star {
            spectral: Spectral::G,
        },
    }
}

#[test]
fn projection_matches_its_inverse_and_the_fov_limits_hold() {
    let v = View::looking(Vec3::new(0.3, 0.2, -1.0), 35.0, SIZE);
    for px in [Vec2::new(10.0, 20.0), SIZE * 0.5, Vec2::new(1000.0, 800.0)] {
        let back = v.project(v.ray(px)).expect("in front");
        assert!(back.distance(px) < 0.05, "{px} -> {back}");
    }
    // the look direction lands in the centre; the opposite one is behind
    let dir = Vec3::new(0.3, 0.2, -1.0).normalize();
    assert!(v.project(dir).unwrap().distance(SIZE * 0.5) < 0.05);
    assert!(v.project(-dir).is_none());
    assert_eq!(View::looking(dir, 0.1, SIZE).fov_deg, TELESCOPE_MIN_FOV_DEG);
    assert_eq!(
        View::looking(dir, 170.0, SIZE).fov_deg,
        TELESCOPE_MAX_FOV_DEG
    );
}

#[test]
fn pick_at_a_fixed_camera() {
    let a = atlas();
    let chart = home_chart();
    let objs = sky_objects(a, &chart, a.home());
    let sys = objs
        .iter()
        .find(|o| matches!(o.shape, Shape::Star { .. }))
        .unwrap();
    let v = View::looking(sys.dir, 30.0, SIZE);
    let c = v.project(sys.dir).unwrap();
    let all = |_: Target| true;
    // on the dot and inside the radius: the system
    assert_eq!(pick(&objs, &v, c, all), Some(sys.target));
    assert_eq!(
        pick(&objs, &v, c + Vec2::new(PICK_RADIUS_PX - 1.0, 0.0), all),
        Some(sys.target)
    );
    // filtered out: not pickable
    assert_ne!(pick(&objs, &v, c, |t| t != sys.target), Some(sys.target));

    // a galaxy: the cursor inside its apparent ellipse picks it
    let gal = objs
        .iter()
        .filter(|o| matches!(o.shape, Shape::Galaxy { .. }))
        .min_by(|a, b| a.app_mag.total_cmp(&b.app_mag))
        .unwrap();
    let v = View::looking(gal.dir, 20.0, SIZE);
    let c = v.project(gal.dir).unwrap();
    let no_systems = |t: Target| matches!(t, Target::Galaxy(_));
    assert_eq!(pick(&objs, &v, c, no_systems), Some(gal.target));
    // far from every ellipse: nothing
    let Shape::Galaxy { ang_maj, .. } = gal.shape else {
        unreachable!()
    };
    let (e, _, _) = starmap::telescope::galaxy_ellipse(&v, gal).unwrap();
    assert_eq!(e, c);
    let away = v.project(
        (gal.dir + Vec3::Y.cross(gal.dir).normalize() * (ang_maj * 3.0 + 0.05)).normalize(),
    );
    if let Some(p) = away {
        assert_ne!(pick(&objs, &v, p, no_systems), Some(gal.target));
    }
}

#[test]
fn labels_declutter_brightest_first() {
    let fwd = Vec3::NEG_Z;
    let v = View::looking(fwd, 40.0, SIZE);
    // two stars a pixel apart: only the brighter one gets a label
    let off = v.ray(SIZE * 0.5 + Vec2::new(0.0, 3.0));
    let objs = vec![
        star(0, fwd, 20.0),
        star(1, off, 15.0),
        star(2, v.ray(Vec2::new(200.0, 200.0)), 18.0),
    ];
    let text = |_: Target| "G00-001".to_string();
    let all = |_: Target| true;
    let l = labels(&objs, &v, text, all, &[], false);
    let got: Vec<Target> = l.iter().map(|l| l.target).collect();
    assert_eq!(got, vec![objs[1].target, objs[2].target]);
    // pinned (the selection) goes first and wins the spot
    let l = labels(&objs, &v, text, all, &[objs[0].target], false);
    assert_eq!(l[0].target, objs[0].target);
    assert!(!l.iter().any(|x| x.target == objs[1].target));
    // never two overlapping boxes, on the real sky either
    let a = atlas();
    let chart = home_chart();
    let sky = sky_objects(a, &chart, a.home());
    for fov in [TELESCOPE_MAX_FOV_DEG, 20.0, TELESCOPE_MIN_FOV_DEG] {
        for o in sky.iter().step_by(7) {
            let v = View::looking(o.dir, fov, SIZE);
            let l = labels(&sky, &v, |t| label_text(a, &chart, t), all, &[], true);
            for (i, x) in l.iter().enumerate() {
                assert!(x.size.y == LABEL_H_PX);
                for y in &l[i + 1..] {
                    let apart = x.pos.x + x.size.x <= y.pos.x
                        || y.pos.x + y.size.x <= x.pos.x
                        || x.pos.y + x.size.y <= y.pos.y
                        || y.pos.y + y.size.y <= x.pos.y;
                    assert!(apart, "{x:?} overlaps {y:?}");
                }
            }
        }
    }
}

#[test]
fn the_label_limit_drops_as_you_zoom_in() {
    let fwd = Vec3::NEG_Z;
    let wide = View::looking(fwd, TELESCOPE_MAX_FOV_DEG, SIZE);
    let narrow = View::looking(fwd, TELESCOPE_MIN_FOV_DEG, SIZE);
    let faint = star(0, fwd, wide.label_limit(&star(0, fwd, 0.0)) + 1.0);
    let text = |_: Target| "G00-001".to_string();
    assert!(labels(
        std::slice::from_ref(&faint),
        &wide,
        text,
        |_| true,
        &[],
        false
    )
    .is_empty());
    assert_eq!(
        labels(&[faint], &narrow, text, |_| true, &[], false).len(),
        1
    );
    assert!(narrow.label_gain() > 8.0 && wide.label_gain() == 0.0);
}

#[test]
fn levels_follow_the_range_caps_and_only_go_up() {
    let a = atlas();
    let home = a.home();
    let mut chart = home_chart();
    // visiting surveys: home is level 3
    assert_eq!(chart.level(home), 3);
    assert_eq!(
        can_observe(a, &chart, home, Target::System(home)),
        Err(Refusal::Surveyed)
    );
    let sky = sky_objects(a, &chart, home);
    let near = sky
        .iter()
        .filter(|o| o.target.system().is_some())
        .min_by(|a, b| a.dist_pc.total_cmp(&b.dist_pc))
        .unwrap();
    let far = sky
        .iter()
        .filter(|o| o.target.system().is_some())
        .max_by(|a, b| a.dist_pc.total_cmp(&b.dist_pc))
        .unwrap();
    assert!(near.dist_pc <= OBSERVE_FULL_PC && far.dist_pc > OBSERVE_FULL_PC);
    assert_eq!(range_cap(a, home, near.target), 3);
    assert_eq!(range_cap(a, home, far.target), 2);
    // one Observe = one level, up to the cap
    for want in 1..=2 {
        assert_eq!(observe(a, &mut chart, home, far.target), Ok(want));
    }
    assert_eq!(
        observe(a, &mut chart, home, far.target),
        Err(Refusal::RangeCap(2))
    );
    for want in 1..=3 {
        assert_eq!(observe(a, &mut chart, home, near.target), Ok(want));
    }
    // levels never go down
    let s = far.target.system().unwrap();
    chart.observe(s, 1);
    assert_eq!(chart.level(s), 2);
    // visiting raises a system straight to 3
    chart.arrive(s);
    assert_eq!(chart.level(s), 3);

    // galaxies: 2 within OBSERVE_NEIGHBOUR_PC, 1 beyond; not the host
    let gal = |f: &dyn Fn(f64) -> bool| {
        sky.iter()
            .filter(|o| matches!(o.target, Target::Galaxy(_)) && f(o.dist_pc))
            .map(|o| o.target)
            .next()
            .unwrap()
    };
    let near_g = gal(&|d| d <= OBSERVE_NEIGHBOUR_PC);
    let far_g = gal(&|d| d > OBSERVE_NEIGHBOUR_PC);
    assert_eq!(range_cap(a, home, near_g), 2);
    assert_eq!(range_cap(a, home, far_g), 1);
    assert_eq!(range_cap(a, home, Target::Galaxy(home.galaxy)), 0);

    // a neighbour galaxy's systems become targets at galaxy level 2
    let Target::Galaxy(g) = near_g else {
        unreachable!()
    };
    let theirs = |objs: &[SkyObject]| {
        objs.iter()
            .filter(|o| o.target.system().is_some_and(|s| s.galaxy == g))
            .count()
    };
    let other = SystemId {
        galaxy: g,
        star: a.systems(g)[0].id,
    };
    assert_eq!(
        can_observe(a, &chart, home, Target::System(other)),
        Err(Refusal::NotResolved)
    );
    assert_eq!(theirs(&sky_objects(a, &chart, home)), 0);
    assert_eq!(observe(a, &mut chart, home, near_g), Ok(1));
    assert_eq!(theirs(&sky_objects(a, &chart, home)), 0);
    assert_eq!(observe(a, &mut chart, home, near_g), Ok(2));
    assert_eq!(theirs(&sky_objects(a, &chart, home)), a.systems(g).len());
    assert_eq!(
        observe(a, &mut chart, home, near_g),
        Err(Refusal::RangeCap(2))
    );
    assert_eq!(range_cap(a, home, Target::System(other)), 2);
    assert_eq!(can_observe(a, &chart, home, Target::System(other)), Ok(1));
}

#[test]
fn labels_and_filters_show_only_what_the_level_allows() {
    let a = atlas();
    let home = a.home();
    let mut chart = home_chart();
    let sky = sky_objects(a, &chart, home);
    let t = sky
        .iter()
        .find(|o| o.target.system().is_some())
        .unwrap()
        .target;
    let s = t.system().unwrap();
    let d = starmap::designation(s);
    assert_eq!(label_text(a, &chart, t), d);
    chart.observe(s, 1);
    let spectral = format!("{:?}", a.star(s).unwrap().spectral);
    assert_eq!(label_text(a, &chart, t), format!("{d} {spectral}"));
    assert_eq!(label_text(a, &chart, Target::Galaxy(GalaxyId(1))), "G01");

    // a faction filter (revealed at level 2) matches no level-0/1 system
    let mut f = Filters::default();
    f.cycle(FilterKind::Faction); // "unclaimed"
    assert_eq!(f.reveal_level(), 2);
    let fresh = home_chart();
    let shown = filtered(a, &fresh, &f, &sky).unwrap();
    assert!(shown.iter().all(|s| fresh.level(*s) >= 2), "{shown:?}");
    let mut seen = fresh.clone();
    for o in &sky {
        if let Some(s) = o.target.system() {
            seen.observe(s, 2);
        }
    }
    let all = filtered(a, &seen, &f, &sky).unwrap();
    assert!(all.len() >= shown.len());
    assert!(filtered(a, &fresh, &Filters::default(), &sky).is_none());
}

#[test]
fn wormhole_buttons_follow_the_rules_from_the_carrier() {
    use starmap::telescope::{route_button, tunnel_button};
    use starmap::wormhole::Cost;
    let a = atlas();
    let home = a.home();
    let mut chart = home_chart();
    let l = starmap::starter_links(a)[0];
    let hop = if l.a == home { l.b } else { l.a };
    // a route along the starter link; none to home itself
    assert_eq!(
        route_button(a, &chart, home, Target::System(hop))
            .unwrap()
            .systems,
        vec![home, hop]
    );
    assert!(route_button(a, &chart, home, Target::System(home)).is_err());
    assert!(route_button(a, &chart, home, Target::Galaxy(GalaxyId(1))).is_err());
    // the starter link is already there
    assert_eq!(
        tunnel_button(a, &chart, home, Target::System(hop), 1, Cost::UNLIMITED),
        Err("already linked".into())
    );
    // from a system the carrier is not at, nothing changes the network
    assert!(
        tunnel_button(a, &chart, hop, Target::System(home), 1, Cost::UNLIMITED)
            .unwrap_err()
            .starts_with("the carrier is at")
    );
    // a system beyond tier 1's reach (5 kpc, TAKOAI-207): tier 1 refuses,
    // tier 2 allows
    let t = a
        .nearest(home, 40, None, starmap::Scope::Galaxy)
        .into_iter()
        .filter(|(_, d)| *d > starmap::wormhole::TUNNEL_RANGE_1)
        .map(|(s, _)| s)
        .find(|s| !l.touches(*s) && !starmap::starter_links(a).iter().any(|x| x.touches(*s)))
        .unwrap();
    chart.observe(t, 2);
    let refused = tunnel_button(a, &chart, home, Target::System(t), 1, Cost::UNLIMITED);
    assert!(refused.unwrap_err().starts_with("out of range"));
    assert!(tunnel_button(a, &chart, home, Target::System(t), 2, Cost::UNLIMITED).is_ok());
}
