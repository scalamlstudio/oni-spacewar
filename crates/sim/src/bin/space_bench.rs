//! Headless 3D sim benchmark (design/BATTLE_3D_PLAN.md § 1.8, M1 gate).
//!
//! Steps a scripted mission (`space::scripted_inputs`: every ship holds fire
//! into the fissure front, bursts and dashes) at density tiers 1 / 3 / 5
//! (design/BATTLE_3D_PLAN.md § 4, M4) × 1 / 4 players, each tier's profile
//! scaled for the players, with its Spitters and priority targets shooting
//! (ships and priority targets made unkillable so it never ends), and
//! prints p50 / p99 / max step time, plus the cost of the clone a GGRS save
//! makes and of the checksum hash. The ramp is skipped (`ramp_ticks` 0): it
//! measures the held phase, the worst part of a mission.
//!
//!   cargo run --release -p oni-sim --bin space_bench [-- --ticks N] [--gate]
//!
//! A `tier 0` row is a fixed 500 refilled at the spawner's full rate: the
//! scripted pilots kill faster than tier 5's pulses refill, so it is the
//! true 500-alive worst case.
//!
//! `--gate` exits 1 if the 4-player step p99 of tier 5 or of the fixed 500
//! is over 1 ms (the plan's merge gate). Wall-clock timing lives here, outside the sim.

use std::hash::{Hash, Hasher};
use std::time::Instant;

use sim::space::density::MAX_ALIVE_CAP;
use sim::space::{scripted_inputs, DensityProfile, SpaceParams, SpaceState, TIERS};

const WARMUP: u32 = 600;
const GATE_US: f64 = 1000.0;

struct Row {
    tier: u8,
    alive: u32,
    players: usize,
    step: [f64; 3],
    clone: [f64; 3],
    hash: [f64; 3],
    missiles_avg: f64,
    missiles_max: usize,
    shots_avg: f64,
    enemies_avg: f64,
    bytes_max: usize,
    kills_per_s: f64,
}

fn pct(v: &mut [f64]) -> [f64; 3] {
    v.sort_by(|a, b| a.total_cmp(b));
    let at = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
    [at(0.5), at(0.99), *v.last().unwrap()]
}

/// Tier 0 = a fixed 500 refilled at the spawner's full rate
/// (`DensityProfile::fixed`, tier 4/5's mix): the scripted pilots kill
/// faster than a tier's pulses refill, so this keeps 500 alive.
fn run(tier: u8, players: usize, ticks: u32) -> Row {
    let mut params = SpaceParams::tier(players, 42, tier);
    if tier == 0 {
        params.density = DensityProfile::fixed(MAX_ALIVE_CAP);
    }
    params.density.ramp_ticks = 0;
    let alive = params.density.max_alive;
    let mut s = SpaceState::new(params);
    // Worst case for the whole run: nobody goes down and the priority
    // targets (and their shots) never die, so the mission never ends.
    for ship in &mut s.ships {
        ship.hull = i32::MAX / 2;
    }
    for e in &mut s.enemies {
        e.hp = i32::MAX / 2;
        e.max_hp = e.hp;
    }
    for f in 0..WARMUP {
        s.step(&scripted_inputs(f, players));
    }
    let kills0 = s.kills;
    let (mut step, mut clone, mut hash) = (Vec::new(), Vec::new(), Vec::new());
    let (mut missiles, mut missiles_max, mut enemies, mut bytes_max) = (0usize, 0, 0usize, 0);
    let mut shots = 0usize;
    for f in WARMUP..WARMUP + ticks {
        let inputs = scripted_inputs(f, players);
        let t = Instant::now();
        s.step(&inputs);
        step.push(t.elapsed().as_secs_f64() * 1e6);
        // Sample the save/checksum cost every 10th tick (GGRS does one save per
        // advanced frame and checksums at its desync interval).
        if f % 10 == 0 {
            let t = Instant::now();
            let c = std::hint::black_box(s.clone());
            clone.push(t.elapsed().as_secs_f64() * 1e6);
            drop(c);
            let t = Instant::now();
            let mut h = std::collections::hash_map::DefaultHasher::new();
            s.hash(&mut h);
            std::hint::black_box(h.finish());
            hash.push(t.elapsed().as_secs_f64() * 1e6);
        }
        missiles += s.missiles.len();
        missiles_max = missiles_max.max(s.missiles.len());
        shots += s.shots.len();
        enemies += s.enemies.len();
        bytes_max = bytes_max.max(s.state_bytes());
    }
    Row {
        tier,
        alive,
        players,
        step: pct(&mut step),
        clone: pct(&mut clone),
        hash: pct(&mut hash),
        missiles_avg: missiles as f64 / ticks as f64,
        missiles_max,
        shots_avg: shots as f64 / ticks as f64,
        enemies_avg: enemies as f64 / ticks as f64,
        bytes_max,
        kills_per_s: (s.kills - kills0) as f64 / (ticks as f64 / 60.0),
    }
}

fn main() {
    let mut ticks = 600;
    let mut gate = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--ticks" => ticks = args.next().and_then(|v| v.parse().ok()).expect("--ticks N"),
            "--gate" => gate = true,
            _ => {
                eprintln!("usage: space_bench [--ticks N] [--gate]");
                std::process::exit(2);
            }
        }
    }
    if cfg!(debug_assertions) {
        eprintln!("warning: debug build; run with --release for real numbers");
    }
    println!("3D sim benchmark: {ticks} ticks per row after {WARMUP} warm-up ticks, times in µs");
    println!(
        "{:>4} {:>7} {:>7} | {:>7} {:>7} {:>7} | {:>6} {:>6} | {:>6} {:>6} | {:>8} {:>8} {:>8} {:>6} {:>8} {:>7}",
        "tier", "max", "players", "p50", "p99", "max", "save50", "save99", "hash50", "hash99",
        "alive", "missiles", "msl max", "shots", "KB max", "kills/s"
    );
    let mut worst_p99 = 0.0f64;
    for players in [1, 4] {
        for tier in [1, 3, TIERS, 0] {
            let r = run(tier, players, ticks);
            if players == 4 && (tier == TIERS || tier == 0) {
                worst_p99 = worst_p99.max(r.step[1]);
            }
            println!(
                "{:>4} {:>7} {:>7} | {:>7.1} {:>7.1} {:>7.1} | {:>6.1} {:>6.1} | {:>6.1} {:>6.1} | {:>8.1} {:>8.1} {:>8} {:>6.1} {:>8.1} {:>7.1}",
                r.tier,
                r.alive,
                r.players,
                r.step[0],
                r.step[1],
                r.step[2],
                r.clone[0],
                r.clone[1],
                r.hash[0],
                r.hash[1],
                r.enemies_avg,
                r.missiles_avg,
                r.missiles_max,
                r.shots_avg,
                r.bytes_max as f64 / 1024.0,
                r.kills_per_s,
            );
            let _ = r.clone[2] + r.hash[2];
        }
    }
    let ok = worst_p99 <= GATE_US;
    println!(
        "gate (tier 5 and fixed 500, x 4 players, step p99 <= {GATE_US} µs): {} ({worst_p99:.1} µs)",
        if ok { "PASS" } else { "FAIL" }
    );
    if gate && !ok {
        std::process::exit(1);
    }
}
