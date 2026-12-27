//! TAKOAI-150 acceptance tests for the galaxy generator. Run with
//! `cargo test -p oni-galaxy --release -- --nocapture` to see the histograms.

use galaxy::model::{Kind, MS_TARGET};
use galaxy::{positions, Galaxy, GalaxyParams, Star};

fn galaxy(seed: u64) -> Galaxy {
    Galaxy::new(seed, GalaxyParams::default())
}

/// Field stars of `kinds` inside `[lo, hi)` (no cluster members).
fn field(g: &Galaxy, kinds: &[Kind], lo: [f64; 3], hi: [f64; 3]) -> Vec<Star> {
    let mut out = Vec::new();
    for &k in kinds {
        let a = Galaxy::sector_of(k, lo);
        let b = Galaxy::sector_of(k, hi);
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    out.extend(
                        g.field_sector(k, [x, y, z])
                            .into_iter()
                            .filter(|s| (0..3).all(|i| s.pos[i] >= lo[i] && s.pos[i] < hi[i])),
                    );
                }
            }
        }
    }
    out
}

fn around(c: [f64; 3], half: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    (
        [c[0] - half[0], c[1] - half[1], c[2] - half[2]],
        [c[0] + half[0], c[1] + half[1], c[2] + half[2]],
    )
}

fn bar(frac: f64, width: usize) -> String {
    "#".repeat(((frac * width as f64).round() as usize).min(width))
}

#[test]
fn same_seed_gives_the_same_stars() {
    let (lo, hi) = around(positions::SUN_LIKE, [40.0, 40.0, 40.0]);
    let a = galaxy(42).stars_in_box(lo, hi);
    let b = galaxy(42).stars_in_box(lo, hi);
    let c = galaxy(43).stars_in_box(lo, hi);
    assert!(a.len() > 10_000, "{} stars", a.len());
    assert_eq!(a, b, "same seed must give identical stars");
    assert_ne!(a, c, "a different seed must give a different sky");
    // any star regenerates from its id alone
    let g = galaxy(42);
    for s in a.iter().step_by(997) {
        assert_eq!(g.star(s.id).as_ref(), Some(s));
    }
    // the threaded sky query is deterministic too
    let v1 = g.visible_stars(positions::SUN_LIKE, 5.0, 0.2);
    let v2 = g.visible_stars(positions::SUN_LIKE, 5.0, 0.2);
    assert!(v1.len() > 500);
    assert!(v1
        .iter()
        .zip(&v2)
        .all(|(x, y)| x.star == y.star && x.app_mag == y.app_mag));
    for v in v1.iter().take(50) {
        assert_eq!(g.star(v.star.id).as_ref(), Some(&v.star));
    }
    println!(
        "seed 42: {} stars in an 80 pc cube; {} brighter than m=5",
        a.len(),
        v1.len()
    );
}

#[test]
fn sector_boundaries_are_seamless() {
    let g = galaxy(7);
    // a box crossing several sector boundaries of every small grid
    let lo = [8185.0, -35.0, -15.0];
    let hi = [8245.0, 25.0, 45.0];
    let whole = g.stars_in_box(lo, hi);
    // split it at x = 8213.7 (inside sectors of every grid)
    let mut parts = g.stars_in_box(lo, [8213.7, hi[1], hi[2]]);
    parts.extend(g.stars_in_box([8213.7, lo[1], lo[2]], hi));
    parts.sort_by_key(|s| s.id);
    assert_eq!(
        whole, parts,
        "splitting a query must not lose or duplicate stars"
    );
    let mut ids: Vec<_> = whole.iter().map(|s| s.id).collect();
    ids.dedup();
    assert_eq!(ids.len(), whole.len(), "duplicate ids");
    // every field star lies inside its own sector
    for s in whole.iter().filter(|s| s.cluster.is_none()) {
        assert_eq!(Galaxy::sector_of(s.kind, s.pos), s.id.sector);
    }
    // positions folded onto the sector grid are flat: no pile-up or gap at edges
    for (kind, size) in [(Kind::M, 10.0), (Kind::K, 20.0)] {
        let (lo, hi) = around(positions::SUN_LIKE, [100.0, 100.0, 20.0]);
        let stars = field(&g, &[kind], lo, hi);
        let bins = 10;
        let mut h = vec![0usize; bins];
        for s in &stars {
            let f = (s.pos[0] / size).rem_euclid(1.0);
            h[((f * bins as f64) as usize).min(bins - 1)] += 1;
        }
        let mean = stars.len() as f64 / bins as f64;
        println!(
            "{:?} stars by x position inside a {size} pc sector ({} stars):",
            kind,
            stars.len()
        );
        for (i, &c) in h.iter().enumerate() {
            println!(
                "  {:4.1}-{:4.1} pc {:6} {}",
                i as f64 * size / 10.0,
                (i + 1) as f64 * size / 10.0,
                c,
                bar(c as f64 / mean / 2.0, 40)
            );
            let sigma = mean.sqrt();
            assert!(
                (c as f64 - mean).abs() < 5.0 * sigma,
                "bin {i}: {c} vs mean {mean:.0}"
            );
        }
    }
}

#[test]
fn spectral_mix_matches_the_targets() {
    let g = galaxy(11);
    let (lo, hi) = around(positions::SUN_LIKE, [150.0, 150.0, 25.0]);
    let stars = field(&g, &Kind::ALL, lo, hi);
    let mut n = [0usize; 10];
    for s in &stars {
        n[s.kind.idx()] += 1;
    }
    let ms: usize = Kind::MAIN_SEQUENCE.iter().map(|k| n[k.idx()]).sum();
    let vol = 300.0 * 300.0 * 50.0;
    println!(
        "local field stars: {} in {vol:.0} pc³ = {:.4}/pc³ (target 0.1)",
        stars.len(),
        stars.len() as f64 / vol
    );
    println!("kind          count   share of MS   target   ");
    // tolerance: relative, looser for rare kinds (young kinds sit lower in the disk)
    let tol = [f64::INFINITY, 0.35, 0.2, 0.1, 0.08, 0.08, 0.05];
    for (i, k) in Kind::MAIN_SEQUENCE.iter().enumerate() {
        let f = n[k.idx()] as f64 / ms as f64;
        println!(
            "  {:<10} {:7}   {:9.5}%   {:8.5}%  {}",
            k.info().name,
            n[k.idx()],
            100.0 * f,
            100.0 * MS_TARGET[i],
            bar(f / 0.76, 40)
        );
        if tol[i].is_finite() {
            let rel = (f - MS_TARGET[i]).abs() / MS_TARGET[i];
            assert!(
                rel < tol[i],
                "{}: {:.5} vs {:.5}",
                k.info().name,
                f,
                MS_TARGET[i]
            );
        }
    }
    for k in [Kind::Giant, Kind::Supergiant, Kind::WhiteDwarf] {
        println!(
            "  {:<10} {:7}   {:9.5}% of all",
            k.info().name,
            n[k.idx()],
            100.0 * n[k.idx()] as f64 / stars.len() as f64
        );
    }
    let binaries = stars.iter().filter(|s| s.binary).count() as f64 / stars.len() as f64;
    println!("  binaries   {:.3} of all (target 0.5)", binaries);
    let local = stars.len() as f64 / vol;
    assert!((local - 0.1).abs() < 0.01, "local density {local}");
    assert!((binaries - 0.5).abs() < 0.01);
    assert!(n[Kind::WhiteDwarf.idx()] > 0 && n[Kind::Giant.idx()] > 0);
}

#[test]
fn vertical_profile_is_exponential_with_300pc_scale_height() {
    let g = galaxy(5);
    let [sx, sy, _] = positions::SUN_LIKE;
    let bins: Vec<f64> = (0..10).map(|i| i as f64 * 100.0).collect();
    let mut counts: Vec<f64> = Vec::new();
    println!("M dwarfs per 100 pc slab above the Sun-like position (60 x 60 pc column):");
    for &z in &bins {
        let lo = [sx - 30.0, sy - 30.0, z];
        let hi = [sx + 30.0, sy + 30.0, z + 100.0];
        let n = field(&g, &[Kind::M], lo, hi).len();
        let expect = galaxy::catalog::expected_count(&g.model, Kind::M, lo, hi, 8);
        println!(
            "  z {:4.0}-{:4.0} pc  {:6} (model {:7.0}) {}",
            z,
            z + 100.0,
            n,
            expect,
            bar(n as f64 / counts.first().copied().unwrap_or(n as f64), 40)
        );
        assert!(
            (n as f64 - expect).abs() < 5.0 * expect.sqrt() + 2.0,
            "slab {z}: {n} vs {expect:.0}"
        );
        counts.push(n as f64);
    }
    // least-squares slope of ln(count) over the thin-disk part (z < 600 pc)
    let pts: Vec<(f64, f64)> = bins
        .iter()
        .zip(&counts)
        .take(6)
        .map(|(z, c)| (z + 50.0, c.ln()))
        .collect();
    let h = -1.0 / slope(&pts);
    println!("  fitted scale height (z < 600 pc): {h:.0} pc (thin 300 pc + 10 % thick 900 pc)");
    assert!(h > 270.0 && h < 380.0, "scale height {h}");
}

#[test]
fn radial_profile_is_exponential_with_2_6kpc_scale_length() {
    let g = galaxy(9);
    let radii = [6000.0, 7000.0, 8000.0, 9000.0, 10000.0, 11000.0, 12000.0];
    let mut pts = Vec::new();
    println!("M dwarfs in the plane, eight 40 pc cubes around each radius:");
    let mut first = None;
    for &r in &radii {
        let mut n = 0usize;
        let mut expect = 0.0;
        for a in 0..8 {
            let t = a as f64 * core::f64::consts::TAU / 8.0 + 0.3;
            let c = [r * t.cos(), r * t.sin(), 0.0];
            let (lo, hi) = around(c, [20.0, 20.0, 20.0]);
            n += field(&g, &[Kind::M], lo, hi).len();
            expect += galaxy::catalog::expected_count(&g.model, Kind::M, lo, hi, 6);
        }
        let f0 = *first.get_or_insert(n as f64);
        println!(
            "  R {:5.1} kpc {:6} (model {:7.0}) {}",
            r / 1000.0,
            n,
            expect,
            bar(n as f64 / f0, 40)
        );
        assert!(
            (n as f64 - expect).abs() < 5.0 * expect.sqrt() + 2.0,
            "R {r}: {n} vs {expect:.0}"
        );
        pts.push((r, (n as f64).ln()));
    }
    let l = -1.0 / slope(&pts);
    println!("  fitted scale length: {l:.0} pc (target 2600)");
    assert!(l > 2200.0 && l < 3100.0, "scale length {l}");
}

#[test]
fn the_band_is_brightest_along_the_plane() {
    // From a disk position the diffuse light peaks at galactic latitude 0.
    let g = galaxy(1);
    let p = galaxy::SkyParams::default();
    let rgb = galaxy::sky::kind_colors();
    let obs = positions::SUN_LIKE;
    let lum = |lat_deg: f64, lon_deg: f64| {
        let (b, l) = (lat_deg.to_radians(), lon_deg.to_radians());
        let d = [b.cos() * l.cos(), b.cos() * l.sin(), b.sin()];
        let c = g.glow_ray(obs, d, &p, &rgb);
        c[0] + c[1] + c[2]
    };
    println!("diffuse light vs galactic latitude (Sun-like position, anticentre l=90):");
    let mut prev = f64::INFINITY;
    for lat in [3.0, 10.0, 30.0, 60.0, 90.0] {
        let v = lum(lat, 90.0);
        println!("  b {lat:4.0}°  {v:.4}");
        assert!(v < prev, "light must fall off away from the plane");
        prev = v;
    }
}

fn slope(pts: &[(f64, f64)]) -> f64 {
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
    let num: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let den: f64 = pts.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum();
    num / den
}
