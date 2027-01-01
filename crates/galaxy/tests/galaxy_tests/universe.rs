//! TAKOAI-155 acceptance tests: the universe layer, galaxy types, notable
//! systems and the sky scene.

use super::shared_atlas;
use galaxy::model::Model;
use galaxy::notable::{kind_mix, kind_names};
use galaxy::rng::Rng;
use galaxy::universe::{dist, mean_nn, Environment};
use galaxy::Atlas;
use galaxy::{
    GalaxyId, GalaxyType, Kind, Scene, SkyParams, Universe, UniverseParams, NOTABLE_COUNT,
};

fn universe(seed: u64) -> Universe {
    Universe::new(seed, UniverseParams::default())
}

/// Everything that identifies a galaxy record, for equality checks.
fn fingerprint(u: &Universe) -> Vec<(u16, GalaxyType, [u64; 3], u64, u8, u64)> {
    u.galaxies
        .iter()
        .map(|g| {
            (
                g.id.0,
                g.kind,
                g.pos.map(f64::to_bits),
                g.seed,
                g.mood.0,
                g.radius.to_bits(),
            )
        })
        .collect()
}

#[test]
fn the_universe_is_deterministic() {
    let a = universe(1);
    let b = universe(1);
    let c = universe(2);
    assert_eq!(a.galaxies.len(), 20);
    assert_eq!(fingerprint(&a), fingerprint(&b), "same seed, same universe");
    assert_ne!(
        fingerprint(&a),
        fingerprint(&c),
        "another seed, another universe"
    );
    // ids are stable indices; the home galaxy is the TAKOAI-150 preset with the universe seed
    for (i, g) in a.galaxies.iter().enumerate() {
        assert_eq!(g.id, GalaxyId(i as u16));
    }
    let home = a.record_of(GalaxyId::HOME);
    assert_eq!(home.kind, GalaxyType::BarredSpiral);
    assert_eq!(home.seed, 1);
    assert_eq!(home.params.arms, galaxy::GalaxyParams::default().arms);
    assert!(home.params.total_stars.is_none());
    // galaxy seeds are distinct
    let mut seeds: Vec<u64> = a.galaxies.iter().map(|g| g.seed).collect();
    seeds.sort();
    seeds.dedup();
    assert_eq!(seeds.len(), a.galaxies.len());
    // face-on looks and outside views are deterministic too
    let fa = a.face_on();
    let fb = b.face_on();
    for (x, y) in fa.iter().zip(fb) {
        assert_eq!(x.light.to_bits(), y.light.to_bits());
        assert_eq!(x.rad, y.rad);
    }
    let da = a.distant_from(GalaxyId::HOME, [8200.0, 0.0, 20.0]);
    let db = b.distant_from(GalaxyId::HOME, [8200.0, 0.0, 20.0]);
    assert_eq!(da.len(), 19);
    for (x, y) in da.iter().zip(&db) {
        assert_eq!(x.dir.map(f64::to_bits), y.dir.map(f64::to_bits));
        assert_eq!(x.app_mag.to_bits(), y.app_mag.to_bits());
    }
}

#[test]
fn galaxy_types_follow_a_realistic_mix() {
    let mut total = [0usize; 7];
    let mut core_e = (0usize, 0usize);
    let mut outer_e = (0usize, 0usize);
    for seed in 1..=5 {
        let u = universe(seed);
        let n = u.type_counts();
        for i in 0..7 {
            total[i] += n[i];
        }
        for g in u.galaxies.iter().filter(|g| !g.kind.is_dwarf()) {
            let early = matches!(g.kind, GalaxyType::Elliptical | GalaxyType::Lenticular);
            let slot = match g.env {
                Environment::Node { core: true, .. } => &mut core_e,
                Environment::Filament { .. } | Environment::Field => &mut outer_e,
                _ => continue,
            };
            slot.1 += 1;
            if early {
                slot.0 += 1;
            }
        }
        // every type shows up in every universe, dwarfs are satellites
        for (t, c) in GalaxyType::ALL.iter().zip(n) {
            assert!(c > 0, "seed {seed}: no {}", t.name());
        }
        for g in &u.galaxies {
            assert_eq!(
                g.kind.is_dwarf(),
                matches!(g.env, Environment::Satellite { .. })
            );
        }
    }
    let sum: usize = total.iter().sum();
    println!("galaxy type mix over 5 universes ({sum} galaxies):");
    for (t, c) in GalaxyType::ALL.iter().zip(total) {
        println!(
            "  {:>17}: {:5.1} %",
            t.name(),
            100.0 * c as f64 / sum as f64
        );
    }
    let fe = |s: (usize, usize)| s.0 as f64 / s.1.max(1) as f64;
    println!(
        "  early types (E + S0) among big galaxies: rich node cores {:.0} % ({} galaxies), filaments + field {:.0} % ({})",
        100.0 * fe(core_e),
        core_e.1,
        100.0 * fe(outer_e),
        outer_e.1
    );
    // morphology–density relation
    assert!(fe(core_e) > 0.5 && fe(outer_e) < 0.3);
    // spirals outnumber ellipticals among the big galaxies; dwarfs ~45 % of all
    let spirals = total[0] + total[1];
    assert!(spirals > 2 * total[3]);
    let dwarfs = (total[5] + total[6]) as f64 / sum as f64;
    assert!((dwarfs - 0.45).abs() < 0.02);
    // sizes and brightness vary within and across types
    let u = universe(1);
    let fo = u.face_on();
    let mags: Vec<f64> = fo.iter().map(|f| f.abs_mag()).collect();
    let (lo, hi) = mags
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |a, &m| {
            (a.0.min(m), a.1.max(m))
        });
    println!("  absolute magnitudes (seed 1): {lo:.1} .. {hi:.1}");
    assert!(hi - lo > 6.0);
    let mw = fo[0].abs_mag();
    assert!(mw > -22.0 && mw < -20.0, "home galaxy M_V {mw}");
}

#[test]
fn the_universe_is_clustered_not_uniform() {
    // Clark–Evans ratio: mean nearest-neighbour distance over that of the same
    // number of uniform points in the same bounding box (1 = Poisson,
    // < 1 = clustered), plus a two-point correlation estimate DD/RR - 1.
    println!("seed  NN real (kpc)  NN uniform (kpc)  Clark-Evans R   xi(<0.5 Mpc)  xi(0.5-2 Mpc)  xi(2-5 Mpc)");
    for seed in 1..=5 {
        let u = universe(seed);
        let p: Vec<[f64; 3]> = u.galaxies.iter().map(|g| g.pos).collect();
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for q in &p {
            for c in 0..3 {
                lo[c] = lo[c].min(q[c]);
                hi[c] = hi[c].max(q[c]);
            }
        }
        let mut r = Rng::new(seed * 7919);
        let trials = 20;
        let mut uni_nn = 0.0;
        let mut rr = [0.0f64; 3];
        let bins = [0.0, 0.5e6, 2.0e6, 5.0e6];
        let count = |pts: &[[f64; 3]], out: &mut [f64; 3], w: f64| {
            for i in 0..pts.len() {
                for j in i + 1..pts.len() {
                    let d = dist(pts[i], pts[j]);
                    for b in 0..3 {
                        if d >= bins[b] && d < bins[b + 1] {
                            out[b] += w;
                        }
                    }
                }
            }
        };
        for _ in 0..trials {
            let q: Vec<[f64; 3]> = (0..p.len())
                .map(|_| [0, 1, 2].map(|c| r.range(lo[c], hi[c])))
                .collect();
            uni_nn += mean_nn(&q) / trials as f64;
            count(&q, &mut rr, 1.0 / trials as f64);
        }
        let mut dd = [0.0f64; 3];
        count(&p, &mut dd, 1.0);
        let xi = [0, 1, 2].map(|b| dd[b] / rr[b].max(1e-9) - 1.0);
        let nn = mean_nn(&p);
        let ce = nn / uni_nn;
        println!(
            "{seed:>4}  {:>13.0}  {:>16.0}  {ce:>13.2}  {:>12.1}  {:>13.2}  {:>11.2}",
            nn / 1000.0,
            uni_nn / 1000.0,
            xi[0],
            xi[1],
            xi[2]
        );
        assert!(ce < 0.5, "seed {seed}: Clark-Evans {ce} — not clustered");
        assert!(
            xi[0] > 5.0,
            "seed {seed}: small-scale correlation {}",
            xi[0]
        );
    }
}

#[test]
fn every_galaxy_has_exactly_n_notable_systems_that_follow_its_density() {
    // every galaxy of the universe, on all cores (TAKOAI-196: the universe is
    // small enough to check all of them in the default run)
    let atlas = shared_atlas();
    let u = atlas.universe();
    let names = kind_names();
    let mut shown = std::collections::BTreeSet::new();
    for gid in atlas.galaxy_ids() {
        let rec = u.record_of(gid);
        let g = u.galaxy(gid);
        let a = atlas.systems(gid);
        assert_eq!(
            a.len(),
            NOTABLE_COUNT,
            "galaxy {} ({})",
            gid.0,
            rec.kind.name()
        );
        // unique, and every one is a real generated star
        let mut ids: Vec<_> = a.iter().map(|s| s.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), a.len(), "duplicate notable systems");
        for s in a.iter().step_by(7) {
            assert_eq!(g.star(s.id).as_ref(), Some(s));
        }
        for s in a {
            assert!(s.lore.name.is_none(), "lore slots start empty");
        }
        let mix = kind_mix(a);
        if shown.insert(rec.kind) {
            let mix_s: Vec<String> = names
                .iter()
                .zip(mix)
                .filter(|(_, m)| *m > 0.0)
                .map(|(n, m)| format!("{n} {:.0}%", m * 100.0))
                .collect();
            println!(
                "galaxy {:>2} {:<17} {}",
                gid.0,
                rec.kind.name(),
                mix_s.join(", ")
            );
        }
        // realistic mix with a bias: dwarfs (G/K/M) still the majority
        let gkm = mix[Kind::G.idx()] + mix[Kind::K.idx()] + mix[Kind::M.idx()];
        assert!(gkm > 0.5, "galaxy {}: G/K/M share {gkm}", gid.0);
        // no young stars in a galaxy without star formation
        if matches!(
            rec.kind,
            GalaxyType::Elliptical | GalaxyType::DwarfElliptical
        ) {
            assert_eq!(mix[Kind::O.idx()] + mix[Kind::B.idx()], 0.0);
        }
    }
    // independent of threads and order: a fresh, lazily filled atlas gives
    // the same list for a dwarf irregular (clusters and all; the golden test
    // pins every galaxy's list)
    let fresh = Atlas::new(1);
    let dwarf = atlas
        .galaxy_ids()
        .find(|&g| atlas.galaxy(g).kind == GalaxyType::DwarfIrregular)
        .expect("a dwarf irregular");
    assert_eq!(
        fresh.systems(dwarf),
        atlas.systems(dwarf),
        "galaxy {}",
        dwarf.0
    );

    // Density: in the home galaxy, the radial distribution of a large sample
    // matches the sampling weight integrated over the model.
    let g = atlas.universe().galaxy(GalaxyId::HOME);
    let n = 1000;
    let pts = g.sample_light(n, 99);
    let edges = [0.0, 2000.0, 5000.0, 9000.0, 25000.0];
    let mut got = [0.0; 4];
    for p in &pts {
        let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
        for b in 0..4 {
            if r >= edges[b] && r < edges[b + 1] {
                got[b] += 1.0 / n as f64;
            }
        }
    }
    // expected: midpoint integration of the light-weighted density on a polar grid
    let mut want = [0.0; 4];
    let (nr, nt, nz) = (120, 24, 40);
    let zs: Vec<f64> = (0..nz)
        .map(|k| {
            let u = (k as f64 + 0.5) / nz as f64 * 2.0 - 1.0;
            u * u * u * 8000.0
        })
        .collect();
    for i in 0..nr {
        let r = (i as f64 + 0.5) / nr as f64 * 22000.0;
        let dr = 22000.0 / nr as f64;
        for j in 0..nt {
            let th = (j as f64 + 0.5) / nt as f64 * std::f64::consts::TAU;
            for (k, &z) in zs.iter().enumerate() {
                let u0 = k as f64 / nz as f64 * 2.0 - 1.0;
                let u1 = (k + 1) as f64 / nz as f64 * 2.0 - 1.0;
                let dz = (u1 * u1 * u1 - u0 * u0 * u0) * 8000.0;
                let p = [r * th.cos(), r * th.sin(), z];
                let w = g.light_density(p) * r * dr * dz;
                for b in 0..4 {
                    if r >= edges[b] && r < edges[b + 1] {
                        want[b] += w;
                    }
                }
            }
        }
    }
    let s: f64 = want.iter().sum();
    want.iter_mut().for_each(|v| *v /= s);
    println!("notable sampling vs model, home galaxy (R bins 0-2, 2-5, 5-9, 9+ kpc):");
    for b in 0..4 {
        println!(
            "  {:>5.0}-{:<5.0} pc  sampled {:5.3}  model {:5.3}",
            edges[b],
            edges[b + 1],
            got[b],
            want[b]
        );
        let sigma = (want[b] * (1.0 - want[b]) / n as f64).sqrt();
        assert!(
            (got[b] - want[b]).abs() < 4.0 * sigma + 0.01,
            "bin {b}: sampled {} vs model {}",
            got[b],
            want[b]
        );
    }
    // more in the arms: the arm profile at sampled disk positions is above its mean of 1
    let mut arm = 0.0;
    let mut k = 0.0;
    for p in &pts {
        let geo = galaxy::model::Geo::new(*p);
        let (a, fade) = g.model.arm(&geo);
        if fade > 0.99 {
            arm += a;
            k += 1.0;
        }
    }
    println!(
        "  mean arm profile at disk positions: {:.2} (1 = no preference)",
        arm / k
    );
    assert!(arm / k > 1.3);
}

#[test]
fn types_change_the_model_as_intended() {
    let u = universe(3);
    for g in &u.galaxies {
        let m = Model::new(g.params.clone());
        let n = m.n_thin + m.n_thick + m.n_bulge;
        // total_stars normalisation holds
        if let Some(t) = g.params.total_stars {
            assert!((n / t - 1.0).abs() < 1e-9, "galaxy {}: {n} vs {t}", g.id.0);
        }
        let young: f64 = [Kind::O, Kind::B].iter().map(|k| m.thin_c[k.idx()]).sum();
        match g.kind {
            GalaxyType::Elliptical | GalaxyType::DwarfElliptical => {
                assert_eq!(young, 0.0);
                assert!(m.n_bulge > 10.0 * (m.n_thin + m.n_thick));
            }
            GalaxyType::Irregular | GalaxyType::DwarfIrregular => {
                assert!(!g.params.clumps.is_empty());
                assert_eq!(g.params.arms, 1);
            }
            GalaxyType::Lenticular => assert_eq!(g.params.arms, 0),
            _ => assert!(g.params.arms >= 2),
        }
    }
}

#[test]
fn the_sky_scene_is_deterministic_and_shows_the_extras() {
    let u = shared_atlas().universe();
    let gid = GalaxyId::HOME;
    let g = u.galaxy(gid);
    let notables = shared_atlas().systems(gid);
    let obs = [8200.0, 0.0, 20.0];
    let distant = u.distant_from(gid, obs);
    let build = |bg: usize, with_scene: bool| {
        let p = SkyParams {
            face_res: 128,
            glow_res: 16,
            background_stars: bg,
            ..SkyParams::default()
        };
        let mood = u.record_of(gid).mood.mood();
        let scene = Scene {
            notables,
            distant: &distant,
            face_on: u.face_on(),
            mood,
            neighbours: &[],
        };
        let bare = Scene {
            notables: &[],
            distant: &[],
            face_on: &[],
            mood,
            neighbours: &[],
        };
        g.build_sky_scene(obs, &p, if with_scene { &scene } else { &bare })
    };
    let a = build(500, true);
    let b = build(500, true);
    assert_eq!(a.faces, b.faces, "same inputs, same sky");
    assert_eq!(a.stats.notables_drawn, NOTABLE_COUNT);
    assert_eq!(a.stats.galaxies_drawn, 19);
    assert!(a.stats.galaxies_resolved > 0);
    assert_eq!(a.stats.stars_drawn, 500);
    let total = |c: &galaxy::SkyCube| -> f64 {
        c.faces
            .iter()
            .flatten()
            .map(|p| (p[0] + p[1] + p[2]) as f64)
            .sum()
    };
    let plain = build(500, false);
    assert!(total(&a) > total(&plain), "notables and galaxies add light");
    assert_eq!(plain.stats.notables_drawn, 0);
    // the plain build (no scene) still works: TAKOAI-150 behaviour, raw mood
    let raw = g.build_sky(
        obs,
        &SkyParams {
            face_res: 64,
            glow_res: 8,
            ..SkyParams::default()
        },
    );
    assert_eq!(raw.stats.galaxies_drawn, 0);
    // the background count is a tuning constant (the glow holds the rest, never brighter than glow_floor_mag)
    for bg in galaxy::BACKGROUND_PRESETS {
        // the default setting was built above
        let s = if bg == a.stats.stars_drawn {
            &a
        } else {
            &build(bg, true)
        };
        println!(
            "background {bg:>4}: drew {:>4} stars, glow below m {:.2}, {:.0} ms",
            s.stats.stars_drawn, s.stats.glow_limit, s.stats.total_ms
        );
        assert_eq!(s.stats.stars_drawn, bg);
    }
}
