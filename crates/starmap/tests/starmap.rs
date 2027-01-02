//! TAKOAI-198 (star system plan G3): the battle sky of a system, built off
//! the main thread, and its sun. Small (64²) skies keep this fast; the
//! full-size timing is opt-in (`--ignored`).

use std::time::{Duration, Instant};

use bevy::light::Skybox;
use bevy::prelude::*;
use starmap::sun::{sun_for, SUN_ELEVATION_DEG};
use starmap::{atlas, build_sky, home, MissionSky, SkyCamera, StarmapPlugin, SunLight, SystemId};

/// A wall-clock budget (TAKOAI-209): fails only with `ONI_TIMING_ASSERTS=1`
/// (set by `ci/check.sh` on the laptop); elsewhere an overrun is a warning.
fn timing_budget(what: &str, ms: f64, limit_ms: f64) {
    if ms < limit_ms {
        return;
    }
    let msg = format!("{what} took {ms:.0} ms (budget {limit_ms:.0} ms)");
    if std::env::var("ONI_TIMING_ASSERTS").as_deref() == Ok("1") {
        panic!("{msg}");
    }
    // straight to stderr: the test harness captures `println!` of a passing
    // test, and the warning should show in the CI log
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "::warning::timing budget: {msg}");
}

#[test]
fn small_sky_packs_six_f16_faces() {
    let b = build_sky(home(), 64).expect("home sky");
    let size = b.image.texture_descriptor.size;
    assert_eq!(
        (size.width, size.height, size.depth_or_array_layers),
        (64, 64, 6)
    );
    assert_eq!(
        b.image.data.as_ref().map(|d| d.len()),
        Some(64 * 64 * 6 * 8)
    );
    assert!(b.info.contains("G00-019"), "{}", b.info);
    let not_a_system = SystemId {
        galaxy: galaxy::GalaxyId(999),
        ..home()
    };
    assert!(build_sky(not_a_system, 64).is_err());
}

#[test]
fn every_home_system_has_a_sun_above_the_plane() {
    let a = atlas();
    let [lo, hi] = SUN_ELEVATION_DEG;
    let mut dirs = Vec::new();
    for s in a.systems(galaxy::GalaxyId::HOME) {
        let id = SystemId {
            galaxy: galaxy::GalaxyId::HOME,
            star: s.id,
        };
        let sun = sun_for(id, s);
        assert_eq!(sun, sun_for(id, s), "same sun every time");
        assert!((sun.dir.length() - 1.0).abs() < 1e-5);
        let el = sun.dir.y.asin().to_degrees();
        assert!(el >= lo - 1e-3 && el <= hi + 1e-3, "elevation {el}");
        let c = sun.color;
        assert!((c.red.max(c.green).max(c.blue) - 1.0).abs() < 1e-5);
        assert!(sun.ang_radius > 0.0 && sun.ang_radius < 0.1);
        // the light shines from the star
        let fwd = Transform::from_rotation(sun.light_rotation()).forward();
        assert!(fwd.dot(-sun.dir) > 0.999);
        dirs.push(sun.dir);
    }
    dirs.dedup();
    assert!(dirs.len() > 30, "suns differ between systems");
}

/// A request builds on the task pool, then the camera gets the skybox and
/// the light turns to the sun; the app keeps updating meanwhile.
#[test]
fn requested_sky_attaches_to_the_camera() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin))
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .add_plugins(StarmapPlugin);
    app.world_mut().resource_mut::<MissionSky>().face_res = 64;
    let cam = app.world_mut().spawn((Camera3d::default(), SkyCamera)).id();
    let light = app
        .world_mut()
        .spawn((DirectionalLight::default(), Transform::default(), SunLight))
        .id();
    let sat = SystemId {
        galaxy: galaxy::GalaxyId(12),
        star: atlas().systems(galaxy::GalaxyId(12))[3].id,
    };
    app.world_mut().resource_mut::<MissionSky>().request(sat);
    let t = Instant::now();
    let mut frames = 0;
    while app.world().get::<Skybox>(cam).is_none() {
        app.update();
        frames += 1;
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "no sky after {frames} frames"
        );
    }
    let sky = app.world().resource::<MissionSky>();
    let ready = sky.ready().expect("ready");
    assert_eq!(ready.system, sat);
    assert!(sky.settled());
    assert_eq!(ready.designation, "G12-003");
    let dir = ready.sun.dir;
    let fwd = app.world().get::<Transform>(light).unwrap().forward();
    assert!(fwd.dot(-dir) > 0.999);
    // the same request again reuses the sky
    app.world_mut().resource_mut::<MissionSky>().request(sat);
    assert!(app.world().resource::<MissionSky>().ready().is_some());
}

/// Full-size (1024²) build times for three systems in different galaxy
/// types; opt-in: `cargo test -p oni-starmap --release -- --ignored --nocapture`.
#[test]
#[ignore]
fn full_size_build_timing() {
    for d in ["G00-019", "G04-000", "G12-000"] {
        let id = starmap::by_designation(d).unwrap();
        let t = Instant::now();
        let b = build_sky(id, starmap::SKY_FACE_RES).unwrap();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        println!("{} | total {ms:.0} ms", b.info);
        timing_budget(d, ms, 1000.0);
    }
}
