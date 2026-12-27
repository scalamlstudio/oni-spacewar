//! Galaxy tools (TAKOAI-150).
//!
//!   galaxy_tool map OUT.png [--size N] [--seed S]
//!       top-down map with the three reference positions marked
//!   galaxy_tool sky OUT.png X Y Z [--seed S] [--width W]
//!       build the skybox at (X, Y, Z) pc and write a panorama; prints timings
//!   galaxy_tool bench [--seed S]
//!       sky build time at the three reference positions (release build!)

use galaxy::{positions, Galaxy, GalaxyParams, SkyParams};

fn arg<T: std::str::FromStr>(args: &[String], flag: &str, default: T) -> T {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn report(name: &str, g: &Galaxy, pos: [f64; 3], p: &SkyParams) -> galaxy::SkyCube {
    let sky = g.build_sky(pos, p);
    let s = &sky.stats;
    println!(
        "{name:>11} {:?}: total {:.0} ms (stars {:.0} ms, glow {:.0} ms, splat {:.0} ms), {} stars brighter than {} -> drew {} (faintest {:.2}), field density here {:.3}/pc³",
        pos, s.total_ms, s.gather_ms, s.glow_ms, s.splat_ms, s.stars_gathered, p.mag_limit, s.stars_drawn, s.faintest_drawn,
        g.model.total_density(pos)
    );
    for v in sky.brightest.iter().take(5) {
        println!(
            "             m {:5.2}  {:?} {:?}  d {:7.1} pc  A_V {:.2}  M {:.2}",
            v.app_mag, v.star.kind, v.star.spectral, v.dist, v.av, v.star.abs_mag
        );
    }
    sky
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seed: u64 = arg(&args, "--seed", 1);
    let g = Galaxy::new(seed, GalaxyParams::default());
    match args.get(1).map(String::as_str) {
        Some("map") => {
            let out = &args[2];
            let size: usize = arg(&args, "--size", 1024);
            let marks = [
                (positions::INNER_DISK, [255, 80, 80]),
                (positions::SUN_LIKE, [255, 230, 60]),
                (positions::ABOVE_DISK, [80, 255, 120]),
            ];
            let t = std::time::Instant::now();
            let img = g.render_map(size, 16000.0, &marks);
            image::save_buffer(out, &img, size as u32, size as u32, image::ColorType::Rgb8)
                .expect("write map");
            println!(
                "map {out} ({} ms); stars: thin {:.3e} thick {:.3e} bulge {:.3e}",
                t.elapsed().as_millis(),
                g.model.n_thin,
                g.model.n_thick,
                g.model.n_bulge
            );
        }
        Some("sky") => {
            let out = &args[2];
            let pos = [3, 4, 5].map(|i| args[i].parse::<f64>().expect("X Y Z"));
            let width: usize = arg(&args, "--width", 2048);
            let p = SkyParams::default();
            let sky = report("sky", &g, pos, &p);
            let (w, h, img) = sky.panorama(pos, &p.to_galaxy, width);
            image::save_buffer(out, &img, w as u32, h as u32, image::ColorType::Rgb8)
                .expect("write sky");
        }
        Some("bench") => {
            let p = SkyParams::default();
            for (name, pos) in positions::ALL {
                report(name, &g, pos, &p);
            }
        }
        _ => eprintln!("usage: galaxy_tool map OUT.png | sky OUT.png X Y Z | bench  [--seed S]"),
    }
}
