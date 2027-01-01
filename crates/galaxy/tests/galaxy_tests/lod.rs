//! TAKOAI-198 (star system plan G3, § 5.2): far-galaxy level of detail and
//! a small sky build from a system.

use super::shared_atlas;
use galaxy::{
    galaxy_lod, galaxy_radius_px, lod_points, lod_stars, GalaxyId, GalaxyLod, SkyParams, SystemId,
    LOD_FULL_PC, LOD_MAX_STARS, LOD_POINT_PX, LOD_STARS_FULL_PX, LOD_STARS_MIN_PX,
};

#[test]
fn lod_star_count_ramps_with_apparent_size() {
    assert_eq!(lod_stars(0.0), 0);
    assert_eq!(lod_stars(LOD_STARS_MIN_PX), 0);
    assert_eq!(lod_stars(LOD_STARS_FULL_PX), LOD_MAX_STARS);
    assert_eq!(lod_stars(10_000.0), LOD_MAX_STARS);
    let mid = 0.5 * (LOD_STARS_MIN_PX + LOD_STARS_FULL_PX);
    assert_eq!(lod_stars(mid), LOD_MAX_STARS / 2);
    let mut last = 0;
    for i in 0..200 {
        let n = lod_stars(i as f64 * 0.5);
        assert!(n >= last, "never fewer points for a bigger galaxy");
        last = n;
    }
}

#[test]
fn lod_rule_picks_point_glow_or_full() {
    let far = 1.0e6;
    assert_eq!(galaxy_lod(1.0, far), GalaxyLod::Point);
    assert_eq!(galaxy_lod(LOD_POINT_PX, far), GalaxyLod::Glow { stars: 0 });
    assert_eq!(galaxy_lod(34.0, far), GalaxyLod::Glow { stars: 10 });
    assert_eq!(
        galaxy_lod(500.0, far),
        GalaxyLod::Glow {
            stars: LOD_MAX_STARS
        }
    );
    // near galaxies are full whatever their size
    assert_eq!(galaxy_lod(0.5, LOD_FULL_PC - 1.0), GalaxyLod::Full);
    assert_eq!(galaxy_lod(100.0, 30_000.0), GalaxyLod::Full);
    assert_eq!(galaxy_lod(1.0, LOD_FULL_PC), GalaxyLod::Point);
}

/// The stylised points are deterministic, land on their galaxy, and their
/// count follows the rule.
#[test]
fn lod_points_are_seeded_and_on_the_galaxy() {
    let a = shared_atlas();
    let home = a.home();
    let obs = a.star(home).unwrap().pos;
    let distant = a.universe().distant_from(home.galaxy, obs);
    let face_on = a.universe().face_on();
    let mut checked = 0;
    for d in &distant {
        let fo = &face_on[d.id.0 as usize];
        let pts = lod_points(d, fo, LOD_MAX_STARS);
        assert_eq!(
            pts,
            lod_points(d, fo, LOD_MAX_STARS),
            "same points every time"
        );
        assert_eq!(pts.len(), LOD_MAX_STARS);
        for p in &pts {
            let c = p[0] * d.dir[0] + p[1] * d.dir[1] + p[2] * d.dir[2];
            let ang = libm::acos(c.min(1.0));
            // inside the face-on image (half-width `fo.half`, corners √2)
            let max = fo.half * std::f64::consts::SQRT_2 / d.dist;
            assert!(
                ang <= max + 1e-9,
                "G{:02}: point {ang} rad off a galaxy image of {max} rad",
                d.id.0
            );
        }
        checked += 1;
    }
    assert_eq!(checked, a.galaxy_count() - 1);
    assert!(lod_points(&distant[0], &face_on[distant[0].id.0 as usize], 0).is_empty());
}

/// A satellite 32 kpc from G08 sees G08's real systems; the home system
/// has no galaxy that close.
#[test]
fn near_galaxies_get_their_notable_systems() {
    let a = shared_atlas();
    let home = a.home();
    let obs = a.star(home).unwrap().pos;
    let distant = a.universe().distant_from(home.galaxy, obs);
    assert!(a.neighbours(home.galaxy, &distant).is_empty());

    let sat = SystemId {
        galaxy: GalaxyId(12),
        star: a.systems(GalaxyId(12))[0].id,
    };
    let obs = a.star(sat).unwrap().pos;
    let distant = a.universe().distant_from(sat.galaxy, obs);
    let near = a.neighbours(sat.galaxy, &distant);
    assert_eq!(near.len(), 1);
    assert_eq!(near[0].galaxy, GalaxyId(8));
    assert_eq!(near[0].stars.len(), a.systems(GalaxyId(8)).len());
    let d8 = distant.iter().find(|d| d.id == GalaxyId(8)).unwrap();
    let r8 = a.galaxy(GalaxyId(8)).radius;
    for s in &near[0].stars {
        // host-frame position: within G08's size of G08's centre as seen
        let c = [0, 1, 2].map(|k| obs[k] + d8.dir[k] * d8.dist);
        let off = galaxy::universe::dist(s.pos, c);
        assert!(off < 2.0 * r8, "system {off} pc from G08's centre");
    }
}

/// A 64² sky from a system: the LOD counts add up, the satellite draws its
/// neighbour's systems, and the build stays fast.
#[test]
fn small_sky_from_a_system() {
    let a = shared_atlas();
    let p = SkyParams {
        face_res: 64,
        glow_res: 16,
        ..SkyParams::default()
    };
    let t = std::time::Instant::now();
    let home = a.sky(a.home(), &p).unwrap();
    let sat = SystemId {
        galaxy: GalaxyId(12),
        star: a.systems(GalaxyId(12))[0].id,
    };
    let near = a.sky(sat, &p).unwrap();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    for cube in [&home, &near] {
        assert_eq!(cube.res, 64);
        assert_eq!(cube.faces.len(), 6);
        assert_eq!(
            cube.stats.galaxies_lod.iter().sum::<usize>(),
            a.galaxy_count() - 1
        );
        assert!(cube
            .faces
            .iter()
            .flatten()
            .all(|px| px.iter().all(|c| c.is_finite() && *c >= 0.0)));
    }
    assert_eq!(home.stats.galaxies_lod[2], 0);
    assert_eq!(home.stats.neighbour_systems_drawn, 0);
    assert_eq!(near.stats.galaxies_lod[2], 1);
    assert_eq!(
        near.stats.neighbour_systems_drawn,
        a.systems(GalaxyId(8)).len()
    );
    // the radius rule is in cubemap pixels, so it follows the face size
    let obs = a.star(a.home()).unwrap().pos;
    let d = &a.universe().distant_from(GalaxyId::HOME, obs)[0];
    assert!((galaxy_radius_px(d, 1024) - 16.0 * galaxy_radius_px(d, 64)).abs() < 1e-9);
    assert!(ms < 300.0, "two 64² skies took {ms:.0} ms");
}
