//! Galaxy tools (TAKOAI-150, TAKOAI-155).
//!
//!   galaxy_tool universe OUT.png [--seed S] [--size N]
//!       universe map (x–y and x–z panels, colour = type) and the galaxy table
//!   galaxy_tool map OUT.png [--galaxy G] [--size N] [--seed S]
//!       top-down map of galaxy G with its notable systems (and the reference positions)
//!   galaxy_tool sky OUT.png [--galaxy G] [--pos P] [--bg N] [--width W] [--seed S]
//!       sky panorama from position P of galaxy G (0–2 = scaled inner / sun-like /
//!       above, 3+ = notable system P-3), with N background stars
//!   galaxy_tool sky-at OUT.png X Y Z [--galaxy G] [--bg N] [--width W]
//!       the same at an explicit position (pc, galaxy frame)
//!   galaxy_tool systems OUT.csv [--galaxy G] [--seed S]
//!       every attribute of every system record (TAKOAI-197), one row per
//!       system in designation order; all 800 systems unless --galaxy is given
//!       (OUT.csv = `-` writes to stdout)
//!   galaxy_tool bench [--seed S]
//!       sky build time per background setting and galaxy type (release build!)

use galaxy::sky::BACKGROUND_PRESETS;
use galaxy::universe::{Environment, FaceOn};
use galaxy::{
    positions, GalaxyId, Scene, SkyParams, Star, Universe, UniverseParams, NOTABLE_COUNT,
};

fn arg<T: std::str::FromStr>(args: &[String], flag: &str, default: T) -> T {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn save(out: &str, w: usize, h: usize, img: &[u8]) {
    image::save_buffer(out, img, w as u32, h as u32, image::ColorType::Rgb8).expect("write png");
}

/// Observer position `pos` of galaxy `g`: 0–2 named (scaled), 3+ notable systems.
fn position(u: &Universe, g: GalaxyId, notables: &[Star], pos: usize) -> (String, [f64; 3]) {
    let named = positions::scaled(&u.record_of(g).params);
    if let Some((n, p)) = named.get(pos) {
        return ((*n).into(), *p);
    }
    let s = &notables[(pos - named.len()) % notables.len()];
    // just outside the system, so its own star is a bright neighbour, not the sky
    (
        format!("notable #{} ({:?})", pos - named.len(), s.spectral),
        [s.pos[0] + 0.5, s.pos[1], s.pos[2]],
    )
}

fn build(
    u: &Universe,
    gid: GalaxyId,
    notables: &[Star],
    obs: [f64; 3],
    p: &SkyParams,
) -> galaxy::SkyCube {
    let g = u.galaxy(gid);
    let distant = u.distant_from(gid, obs);
    let scene = Scene {
        notables,
        distant: &distant,
        face_on: u.face_on(),
        mood: u.record_of(gid).mood.mood(),
        neighbours: &[],
    };
    g.build_sky_scene(obs, p, &scene)
}

fn report(name: &str, sky: &galaxy::SkyCube, bg: usize) {
    let s = &sky.stats;
    println!(
        "{name}: bg {bg:>4}: total {:.0} ms (stars {:.0}, glow {:.0}, galaxies {:.0}, notables {:.0}, splat {:.0} ms); {} background stars (glow below m {:.2}), {} notable systems, {} galaxies ({} resolved)",
        s.total_ms, s.gather_ms, s.glow_ms, s.galaxies_ms, s.notables_ms, s.splat_ms,
        s.stars_drawn, s.glow_limit, s.notables_drawn, s.galaxies_drawn, s.galaxies_resolved
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seed: u64 = arg(&args, "--seed", 1);
    let u = Universe::new(seed, UniverseParams::default());
    let gid = GalaxyId(arg(&args, "--galaxy", 0u16));
    match args.get(1).map(String::as_str) {
        Some("universe") => {
            let size: usize = arg(&args, "--size", 1024);
            let t = std::time::Instant::now();
            let (w, h, img) = u.render_map(size);
            save(&args[2], w, h, &img);
            let fo = u.face_on();
            println!("universe seed {seed}: {} galaxies, {} nodes, {} filaments ({} ms incl. face-on looks)",
                u.galaxies.len(), u.nodes.len(), u.filaments.len(), t.elapsed().as_millis());
            for (t, n) in galaxy::GalaxyType::ALL.iter().zip(u.type_counts()) {
                println!("  {:>17}: {n}", t.name());
            }
            println!("  id  type               scale  radius kpc  M_V     mood         environment");
            for g in &u.galaxies {
                let env = match g.env {
                    Environment::Node { node, core } => format!("node {node}{}", if core { " core" } else { "" }),
                    Environment::Filament { from, to } => format!("filament {from}-{to}"),
                    Environment::Field => "field".into(),
                    Environment::Satellite { host } => format!("satellite of {}", host.0),
                };
                println!("  {:>3} {:<18} {:5.2}  {:7.1}    {:6.2}  {:<12} {env}",
                    g.id.0, g.kind.name(), g.scale, g.radius / 1000.0, fo[g.id.0 as usize].abs_mag(), g.mood.mood().name);
            }
        }
        Some("map") => {
            let size: usize = arg(&args, "--size", 1024);
            let rec = u.record_of(gid);
            let g = u.galaxy(gid);
            let t = std::time::Instant::now();
            let notables = g.notable_systems(NOTABLE_COUNT);
            let t_not = t.elapsed().as_millis();
            let dots: Vec<_> = notables
                .iter()
                .map(|s| (s.pos, galaxy::map::spectral_color(s.spectral)))
                .collect();
            let named = positions::scaled(&rec.params);
            let marks = [
                (named[0].1, [255, 80, 80]),
                (named[1].1, [255, 230, 60]),
                (named[2].1, [80, 255, 120]),
            ];
            let half = 0.75 * rec.params.extent[0];
            let img = g.render_map_with(size, half, &marks, &dots);
            save(&args[2], size, size, &img);
            let mix = galaxy::notable::kind_mix(&notables);
            let names = galaxy::notable::kind_names();
            println!(
                "galaxy {} ({}, scale {:.2}, mood {}): map ±{:.1} kpc; {} notable systems in {t_not} ms",
                gid.0, rec.kind.name(), rec.scale, rec.mood.mood().name, half / 1000.0, notables.len()
            );
            let mix_s: Vec<String> = names.iter().zip(mix).filter(|(_, m)| *m > 0.0).map(|(n, m)| format!("{n} {:.0}%", m * 100.0)).collect();
            println!("  notable mix: {}", mix_s.join(", "));
        }
        Some("sky") | Some("sky-at") => {
            let out = &args[2];
            let g = u.galaxy(gid);
            let notables = g.notable_systems(NOTABLE_COUNT);
            let (name, obs) = if args[1] == "sky-at" {
                ("custom".to_string(), [3, 4, 5].map(|i| args[i].parse::<f64>().expect("X Y Z")))
            } else {
                position(&u, gid, &notables, arg(&args, "--pos", 1usize))
            };
            let width: usize = arg(&args, "--width", 2048);
            let bg: usize = arg(&args, "--bg", galaxy::BACKGROUND_STARS);
            let p = SkyParams { background_stars: bg, ..SkyParams::default() };
            u.face_on();
            let sky = build(&u, gid, &notables, obs, &p);
            let rec = u.record_of(gid);
            report(&format!("galaxy {} {} ({}), {name} {obs:.0?}", gid.0, rec.kind.name(), rec.mood.mood().name), &sky, bg);
            let mut near: Vec<_> = u.distant_from(gid, obs);
            near.sort_by(|a, b| a.app_mag.total_cmp(&b.app_mag));
            for d in near.iter().take(4) {
                println!("    galaxy {:>3} {:<17} {:6.0} kpc  radius {:5.2}°  m {:5.2}", d.id.0, d.kind.name(), d.dist / 1000.0, d.ang_radius.to_degrees(), d.app_mag);
            }
            let (w, h, img) = sky.panorama(obs, &p.to_galaxy, width);
            save(out, w, h, &img);
        }
        Some("bench") => {
            u.face_on();
            let mut picks = vec![GalaxyId::HOME];
            for t in [galaxy::GalaxyType::Elliptical, galaxy::GalaxyType::Spiral, galaxy::GalaxyType::Irregular, galaxy::GalaxyType::DwarfElliptical] {
                if let Some(g) = u.galaxies.iter().find(|g| g.kind == t) {
                    picks.push(g.id);
                }
            }
            for gid in picks {
                let t = std::time::Instant::now();
                let notables = u.galaxy(gid).notable_systems(NOTABLE_COUNT);
                let rec = u.record_of(gid);
                println!("galaxy {} {} ({}): notable systems picked in {} ms", gid.0, rec.kind.name(), rec.mood.mood().name, t.elapsed().as_millis());
                for pos in 0..2 {
                    let (name, obs) = position(&u, gid, &notables, pos);
                    for bg in BACKGROUND_PRESETS {
                        let p = SkyParams { background_stars: bg, ..SkyParams::default() };
                        let sky = build(&u, gid, &notables, obs, &p);
                        report(&format!("  {name:>10}"), &sky, bg);
                    }
                }
            }
            let _ = FaceOn::RES;
        }
        Some("systems") => {
            let out = args.get(2).map(String::as_str).unwrap_or("-");
            let t = std::time::Instant::now();
            let atlas = galaxy::Atlas::from_universe(u);
            let galaxies: Vec<GalaxyId> = if args.iter().any(|a| a == "--galaxy") {
                vec![gid]
            } else {
                atlas.galaxy_ids().collect()
            };
            atlas.warm(&galaxies);
            let mut csv = String::from(SYSTEMS_HEADER);
            csv.push('\n');
            let mut n = 0;
            for g in galaxies {
                for s in atlas.systems(g) {
                    let id = galaxy::SystemId { galaxy: g, star: s.id };
                    let rec = atlas.system(id).expect("a system");
                    csv.push_str(&systems_row(&rec));
                    csv.push('\n');
                    n += 1;
                }
            }
            if out == "-" {
                print!("{csv}");
            } else {
                std::fs::write(out, csv).expect("write csv");
                eprintln!("{n} systems -> {out} ({} ms)", t.elapsed().as_millis());
            }
        }
        _ => eprintln!("usage: galaxy_tool universe OUT.png | map OUT.png [--galaxy G] | sky OUT.png [--galaxy G] [--pos P] [--bg N] | sky-at OUT.png X Y Z | systems OUT.csv [--galaxy G] | bench  [--seed S]"),
    }
}

const SYSTEMS_HEADER: &str = "designation,galaxy,grid,sector_x,sector_y,sector_z,index,name,kind,spectral,temperature_k,luminosity_v,luminosity_bol,mass_sun,radius_sun,age_myr,metallicity,companion_spectral,companion_mass_sun,companion_sep_au,hz_inner_au,hz_outer_au,snow_line_au,planets,planet_classes,planet_orbits_au,belts,belt_kinds,stations,station_roles,faction,threat,fissure_activity,resources,x_pc,y_pc,z_pc";

/// One CSV row (no commas inside fields: lists use `;`).
fn systems_row(r: &galaxy::System) -> String {
    let s = &r.star;
    let p = &r.physics;
    let b = &r.bodies;
    let t = &r.traits;
    let (cs, cm, ca) = match &p.companion {
        Some(c) => (
            format!("{:?}", c.spectral),
            format!("{:.3}", c.mass_sun),
            format!("{:.3}", c.separation_au),
        ),
        None => (String::new(), String::new(), String::new()),
    };
    let join = |v: Vec<String>| v.join(";");
    [
        r.designation.clone(),
        r.id.galaxy.0.to_string(),
        r.id.star.grid.to_string(),
        r.id.star.sector[0].to_string(),
        r.id.star.sector[1].to_string(),
        r.id.star.sector[2].to_string(),
        r.id.star.index.to_string(),
        r.name.clone().unwrap_or_default(),
        format!("{:?}", s.kind),
        format!("{:?}", s.spectral),
        format!("{:.0}", s.temperature),
        format!("{:.5}", s.luminosity),
        format!("{:.5}", p.luminosity_bol),
        format!("{:.3}", p.mass_sun),
        format!("{:.4}", p.radius_sun),
        format!("{:.1}", p.age_myr),
        format!("{:.2}", p.metallicity),
        cs,
        cm,
        ca,
        format!("{:.4}", p.habitable_au[0]),
        format!("{:.4}", p.habitable_au[1]),
        format!("{:.4}", p.snow_line_au),
        b.planets.len().to_string(),
        r.planet_codes(),
        join(
            b.planets
                .iter()
                .map(|x| format!("{:.3}", x.orbit_au))
                .collect(),
        ),
        b.belts.len().to_string(),
        join(b.belts.iter().map(|x| x.kind.name().to_string()).collect()),
        b.stations.len().to_string(),
        join(
            b.stations
                .iter()
                .map(|x| x.role.name().to_string())
                .collect(),
        ),
        t.faction.map(|f| f.0.to_string()).unwrap_or_default(),
        t.threat.to_string(),
        t.fissure_activity.to_string(),
        join(
            t.resources
                .iter()
                .map(|(id, n)| format!("{}:{n}", id.trim_start_matches("core.resource.")))
                .collect(),
        ),
        format!("{:.1}", s.pos[0]),
        format!("{:.1}", s.pos[1]),
        format!("{:.1}", s.pos[2]),
    ]
    .join(",")
}
