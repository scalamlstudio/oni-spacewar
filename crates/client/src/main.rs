//! Oni Spacewar client: rendering, UI, input and netcode around the Bevy-free
//! `sim` crate.
//!
//! Modes:
//!   synctest  GGRS SyncTestSession: every frame is re-simulated and checksummed.
//!   p2p       Up to 4 peers connected through a matchbox signaling server.
//!
//! With no mode, runs the single-player first-playable flow (`flow`). The
//! gameplay is the Elimination mission in `sim`; synctest / p2p runs give the
//! players alternating Kite / Bulwark loadouts so both ships are exercised.
//!
//! `--battle 3d` (or Settings › Battle › 3D battle) flies the 3D battle
//! (`sim::space`, design/BATTLE_3D_PLAN.md M2) instead: in the demo flow
//! (Command Console → Loading → 3D battle → Result → Carrier), or under
//! synctest / p2p. The 2D battle is frozen (bug fixes only) and stays the
//! default until cutover (M10).

mod art;
mod audio;
mod carrier;
mod codex;
mod console_board;
mod flow;
mod fx;
mod input;
mod layout;
mod loading;
mod mission;
mod models;
mod modules;
mod net;
mod pacing;
mod render;
mod rollback;
mod save;
mod settings;
mod sky;
mod space;
mod space_hud;
mod space_roles;
mod stats;
mod telescope;
mod tips;
mod workshop;
mod zoom;

use std::time::Duration;

use bevy::app::ScheduleRunnerPlugin;
use bevy::ecs::system::NonSendMarker;
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PresentMode, PrimaryWindow, WindowResolution};
use bevy::winit::{WinitSettings, WINIT_WINDOWS};
use bevy_ggrs::prelude::*;
use content::ContentManifest;
use ggrs::DesyncDetection;
use matchbox_socket::{RtcIceServerConfig, WebRtcSocket};
use sim::{Loadout, ShipKind, SimState, MAX_PLAYERS};

use input::{BotBrains, KeyboardPlayer};
use net::{EmulatedGgrsSocket, NetEmuConfig};
use rollback::{
    GameConfig, InjectDesync, RollbackPlugin, SimWorld, SpaceRollbackPlugin, SpaceWorld,
};
use stats::{RunLimit, Stats, StatsPlugin};

/// Default window size in px. The sim's `INITIAL_VIEW_HALF_*` is this at
/// `render::BATTLE_ZOOM` (checked by a test).
pub const DEFAULT_WINDOW: UVec2 = UVec2::new(1000, 580);

/// `--offscreen` frame size (720p: even sides for H.264, 16:9 for video).
pub const OFFSCREEN_SIZE: UVec2 = UVec2::new(1280, 720);

/// SyncTest stall watchdog (TAKOAI-177): updates in a row without a new sim
/// frame before the run fails. Every SyncTest update advances one frame
/// unless GGRS returned an error, which bevy_ggrs only logs.
pub const SYNCTEST_STALL_UPDATES: u32 = 600;

/// Bevy's asset server reads the same `assets/` directory as
/// [`art::ContentImages`] (the working directory's). The 3D models come
/// from the `models://` source instead (`oni_models`, registered in
/// `main`).
fn asset_plugin() -> AssetPlugin {
    let root = std::env::current_dir().unwrap_or_default().join("assets");
    AssetPlugin {
        file_path: root.to_string_lossy().into_owned(),
        ..default()
    }
}

const USAGE: &str = "\
usage:
  oni-spacewar [--autoplay [--ship kite|bulwark] [--missions N] [--continue] [--abandon]
                [--shots DIR [--clip]] [--mission elimination|guardian-hunt]]
                [--kill-target N] [--battle 3d [--passive-last] [--tier 1-5]]
                Eliminations end at 10 kills for now (KILL_TARGET_FIXED);
                --kill-target N (1-50) overrides it. --battle 3d flies the 3D
                battle; --passive-last: the autoplay's last 3D mission holds
                fire so it fails (failure capture)
  oni-spacewar synctest [--minutes M] [--check-distance D] [--headless] [--bot]
  oni-spacewar p2p [--room ws://127.0.0.1:3536/oni?next=2]
                   [--delay-ms 50] [--jitter-ms 0] [--loss 0.0] [--input-delay 2]
                   [--minutes M] [--headless] [--bot]
                   [--ice URL]...   STUN/TURN servers (default: public Google STUN;
                                    `--ice none` = host candidates only, LAN)
                   TURN auth from env: ONI_ICE_USERNAME, ONI_ICE_CREDENTIAL
  oni-spacewar synctest|p2p --battle 3d [--tier 1-5 | --enemies 300] [--no-goal] [--fleet]
                [--shots DIR [--offscreen] [--shots-from S] [--shots-every N] [--shots-secs S]]
                [--autopilot [--reckless]] [--chase M]
                [--hit-spheres] [--cam-yaw DEG] [--frame-all] [--clean] [--clip-tour] [--fps]
                the 3D mission under rollback at density tier N (default 4,
                scaled for --players) or a fixed count with no ramp;
                --no-goal: no priority targets, ends only when all ships are
                down; --shots saves 10 s of frames from sim second S (default
                5); --offscreen (SyncTest): render the frames into an
                1280x720 image, no window, no focus, works with the screen
                locked (ci/capture-3d.sh makes the MP4); --autopilot: local ships fly the autoplay pilot (implies
                --bot); --reckless: the first one presses in, never bursts and
                goes down (clip captures); --chase M: chase camera M metres
                back (default 28, view only; negative: in front, looking back
                at the ship); --hit-spheres: draw the ships' sim hit spheres
                (view-only capture knobs: --cam-yaw orbits the chase camera
                about the ship, 90 = its right side; --frame-all frames every
                ship; --clean hides enemies, shots, FX and the HUD;
                --clip-tour plays fly/dash/fire/hit/down at half speed from S;
                --fps shows an FPS / frame-time counter)
common: [--players 2] [--seed 42] [--no-vsync] [--frame-latency N] [--inject-desync]
        [--kill-target N] [--mission elimination|guardian-hunt]
        [--battle 2d|3d] [--tier N]      3D: density tier 1-5
        [--mech default|slab[,...]]      3D: each ship's mech (by handle; view only)
        [--system G00-019]               3D: the star system (sky and sun; default: the
                                         save's current system, else home; not saved)
        [--chart-current G04-000]        dev: move the saved star chart's current system
                                         there (stores the save; a new one if none)
        [--engine-tier N]                dev: wormhole engine tier 1-4 for the telescope's
                                         Open tunnel (default 1; not saved)
        [--enemies N]                    3D: fixed trash count instead (1-500)";

#[derive(Clone, Debug)]
struct Args {
    mode: String,
    headless: bool,
    bot: bool,
    /// `--autopilot` (3D SyncTest / p2p): local ships fly `space::autopilot`
    /// instead of the scripted pilot (captures that should last).
    autopilot: bool,
    /// `--reckless` (with `--autopilot`): the first local ship presses in
    /// and goes down (`space::reckless_autopilot`, clip captures).
    reckless: bool,
    /// `--shots-from`, `--chase`, `--hit-spheres`, `--cam-yaw`, `--frame-all`,
    /// `--clean`, `--clip-tour`, `--fps` (3D view only).
    view: space::ViewOptions,
    vsync: bool,
    /// Swapchain images the GPU may queue ahead (wgpu default 2).
    frame_latency: Option<u32>,
    minutes: f64,
    seed: u64,
    check_distance: usize,
    room: String,
    players: usize,
    input_delay: usize,
    max_prediction: usize,
    desync_interval: u32,
    inject_desync: bool,
    emu: NetEmuConfig,
    /// `--ice` URLs; empty = matchbox's default STUN servers.
    ice: Vec<String>,
    /// Demo QA: fly `missions` battles with a scripted pilot, then quit.
    autoplay: bool,
    ship: String,
    missions: u32,
    /// `--continue`: autoplay starts from the saved game instead of New Game.
    resume: bool,
    /// `--abandon`: autoplay quits its last mission (counts as Failed).
    abandon: bool,
    /// `--clip`: extra battle frames for a short clip (`flow::Autoplay::clip`).
    clip: bool,
    shots: Option<std::path::PathBuf>,
    /// `--offscreen` (3D SyncTest with `--shots`): no window; the camera
    /// renders into an image (`space::OffscreenTarget`).
    offscreen: bool,
    /// `--kill-target N`; `None` = 10 under `--autoplay`, else the seed's.
    kill_target: Option<u32>,
    /// `--mission`: the autoplay's pick at the Berth, or the synctest / p2p
    /// mission. Elimination by default.
    mission: sim::MissionKind,
    /// `--battle 3d`: the 3D battle (`sim::space`) instead of the 2D one.
    battle3d: bool,
    /// `--enemies N`: 3D: a fixed trash count with no ramp
    /// (`DensityProfile::fixed`) instead of a density tier.
    enemies: Option<u32>,
    /// `--tier N`: 3D density tier 1-5 (design/BATTLE_3D_PLAN.md § 4);
    /// overrides Settings › Battle › 3D density tier in the demo flow.
    tier: Option<u8>,
    /// `--mech default|slab[,...]` (TAKOAI-178): the mech each ship is
    /// drawn as, one for all or a list by player handle (every peer passes
    /// the same list, like `--players` and `--seed`). In the demo flow it
    /// overrides Settings › Battle › Mech (first entry). View only.
    mech: Option<models::ShipMechs>,
    /// `--system G00-019` (TAKOAI-198): the star system the 3D battle is in
    /// (its sky and sun; view only). Default: the home system.
    system: Option<starmap::SystemId>,
    /// `--chart-current G04-000` (TAKOAI-200, dev): moves the saved star
    /// chart's current system there before the run (the next missions fly
    /// there) and stores the save.
    chart_current: Option<starmap::SystemId>,
    /// `--engine-tier N` (TAKOAI-205, dev): the wormhole engine tier the
    /// telescope's Open tunnel uses (1-4; everyone is tier 1 until the
    /// engine is a module or an upgrade).
    engine_tier: Option<u8>,
    /// `--no-goal` (3D SyncTest / p2p): no priority targets, so the
    /// mission only ends when every ship is down (soaks and tier SyncTests
    /// that must not end early).
    no_goal: bool,
    /// `--fleet` (3D): also place the roster fleet at the start (one of
    /// each role, one elite per affix; `DensityProfile::fleet`), for
    /// captures. `--enemies N` always has it.
    fleet: bool,
    /// `--passive-last`: the autoplay's last 3D mission holds fire.
    passive_last: bool,
}

impl Args {
    /// Kills that win each Elimination in this run; `None` = each mission
    /// rolls its own from its seed.
    fn kill_target(&self) -> Option<u32> {
        self.kill_target
            .or(self.autoplay.then_some(sim::tuning::AUTOPLAY_KILL_TARGET))
    }
}

/// Notable systems per galaxy (for the `--system` error message).
fn galaxy_notables() -> usize {
    starmap::atlas().systems(starmap::home().galaxy).len()
}

/// A star system by designation, or the usage error for `flag`.
fn system_arg(flag: &str, v: String) -> starmap::SystemId {
    starmap::by_designation(&v).unwrap_or_else(|| {
        usage_exit(&format!(
            "{flag}: `{v}` is not a star system (G00-000 .. G{:02}-{:03})\n",
            starmap::atlas().galaxy_count() - 1,
            galaxy_notables() - 1,
        ))
    })
}

fn usage_exit(msg: &str) -> ! {
    eprintln!("{msg}{USAGE}");
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut it = std::env::args().skip(1).peekable();
    // No mode (or only flags) = the demo flow.
    let mode = match it.peek() {
        Some(m) if !m.starts_with("--") => it.next().unwrap(),
        _ => "demo".to_string(),
    };
    let mut a = Args {
        mode,
        headless: false,
        bot: false,
        autopilot: false,
        reckless: false,
        view: space::ViewOptions::default(),
        vsync: true,
        frame_latency: None,
        minutes: 0.0,
        seed: 42,
        check_distance: 7,
        room: String::new(),
        players: 2,
        input_delay: 2,
        max_prediction: 8,
        desync_interval: 10,
        inject_desync: false,
        emu: NetEmuConfig::default(),
        ice: Vec::new(),
        autoplay: false,
        ship: mission::KITE_ID.to_string(),
        missions: 1,
        resume: false,
        abandon: false,
        clip: false,
        shots: None,
        offscreen: false,
        kill_target: None,
        mission: sim::MissionKind::Elimination,
        battle3d: false,
        enemies: None,
        tier: None,
        mech: None,
        system: None,
        chart_current: None,
        engine_tier: None,
        no_goal: false,
        fleet: false,
        passive_last: false,
    };

    fn val<T: std::str::FromStr>(name: &str, it: &mut dyn Iterator<Item = String>) -> T {
        let raw = it
            .next()
            .unwrap_or_else(|| usage_exit(&format!("missing value for {name}\n")));
        raw.parse()
            .unwrap_or_else(|_| usage_exit(&format!("bad value for {name}: {raw}\n")))
    }
    while let Some(flag) = it.next() {
        let it = &mut it;
        match flag.as_str() {
            "--headless" => a.headless = true,
            "--bot" => a.bot = true,
            "--autopilot" => {
                a.bot = true;
                a.autopilot = true;
            }
            "--reckless" => {
                a.bot = true;
                a.autopilot = true;
                a.reckless = true;
            }
            "--shots-from" => a.view.shots_from = val(&flag, it),
            "--shots-every" => a.view.shots_every = val(&flag, it),
            "--shots-secs" => a.view.shots_secs = val(&flag, it),
            "--chase" => a.view.chase = val(&flag, it),
            "--hit-spheres" => a.view.hit_spheres = true,
            "--cam-yaw" => a.view.cam_yaw = val(&flag, it),
            "--frame-all" => a.view.frame_all = true,
            "--clean" => a.view.clean = true,
            "--clip-tour" => a.view.clip_tour = true,
            "--fps" => a.view.fps = true,
            "--no-vsync" => a.vsync = false,
            "--frame-latency" => a.frame_latency = Some(val(&flag, it)),
            "--inject-desync" => a.inject_desync = true,
            "--minutes" => a.minutes = val(&flag, it),
            "--seed" => a.seed = val(&flag, it),
            "--check-distance" => a.check_distance = val(&flag, it),
            "--room" => a.room = val(&flag, it),
            "--players" => a.players = val(&flag, it),
            "--enemies" => a.enemies = Some(val(&flag, it)),
            "--tier" => a.tier = Some(val(&flag, it)),
            "--mech" => {
                let v: String = val(&flag, it);
                a.mech = Some(models::ShipMechs::parse(&v).unwrap_or_else(|| {
                    usage_exit(&format!("--mech: `{v}` (default|slab[,...])\n"))
                }));
            }
            "--system" => a.system = Some(system_arg(&flag, val(&flag, it))),
            "--chart-current" => a.chart_current = Some(system_arg(&flag, val(&flag, it))),
            "--engine-tier" => {
                let t: u8 = val(&flag, it);
                if !(1..=starmap::wormhole::MAX_ENGINE_TIER).contains(&t) {
                    usage_exit("--engine-tier takes 1-4\n");
                }
                a.engine_tier = Some(t);
            }
            "--no-goal" => a.no_goal = true,
            "--fleet" => a.fleet = true,
            "--battle" => {
                a.battle3d = match val::<String>(&flag, it).as_str() {
                    "2d" => false,
                    "3d" => true,
                    other => usage_exit(&format!("bad value for --battle: {other}\n")),
                }
            }
            "--input-delay" => a.input_delay = val(&flag, it),
            "--max-prediction" => a.max_prediction = val(&flag, it),
            "--desync-interval" => a.desync_interval = val(&flag, it),
            "--delay-ms" => a.emu.delay = Duration::from_millis(val(&flag, it)),
            "--jitter-ms" => a.emu.jitter = Duration::from_millis(val(&flag, it)),
            "--loss" => a.emu.loss = val(&flag, it),
            "--ice" => a.ice.push(val(&flag, it)),
            "--autoplay" => a.autoplay = true,
            "--ship" => a.ship = val(&flag, it),
            "--missions" => a.missions = val(&flag, it),
            "--continue" => a.resume = true,
            "--abandon" => a.abandon = true,
            "--clip" => a.clip = true,
            "--passive-last" => a.passive_last = true,
            "--shots" => a.shots = Some(val(&flag, it)),
            "--offscreen" => a.offscreen = true,
            "--kill-target" => a.kill_target = Some(val(&flag, it)),
            "--mission" => {
                a.mission = match val::<String>(&flag, it).as_str() {
                    "elimination" => sim::MissionKind::Elimination,
                    "guardian-hunt" | "hunt" => sim::MissionKind::GuardianHunt,
                    other => usage_exit(&format!("bad value for --mission: {other}\n")),
                }
            }
            _ => usage_exit(&format!("unknown flag {flag}\n")),
        }
    }
    if !(1..=MAX_PLAYERS).contains(&a.players) {
        usage_exit(&format!("--players must be 1..={MAX_PLAYERS}\n"));
    }
    if a.kill_target
        .is_some_and(|n| !(1..=sim::tuning::KILL_TARGET_MAX).contains(&n))
    {
        usage_exit(&format!(
            "--kill-target must be 1..={}\n",
            sim::tuning::KILL_TARGET_MAX
        ));
    }
    if a.enemies.is_some_and(|n| !(1..=500).contains(&n)) {
        usage_exit("--enemies must be 1..=500\n");
    }
    if a.tier
        .is_some_and(|t| !(1..=sim::space::TIERS).contains(&t))
    {
        usage_exit(&format!("--tier must be 1..={}\n", sim::space::TIERS));
    }
    if a.tier.is_some() && a.enemies.is_some() {
        usage_exit("--tier and --enemies don't mix\n");
    }
    if a.offscreen && !(a.mode == "synctest" && a.battle3d && a.shots.is_some() && !a.headless) {
        usage_exit("--offscreen needs synctest --battle 3d --shots DIR (and no --headless)\n");
    }
    if a.room.is_empty() {
        a.room = format!("ws://127.0.0.1:3536/oni?next={}", a.players);
    }
    a
}

/// Short connection/status line for the HUD and logs.
#[derive(Resource, Default)]
pub struct NetStatus(pub String);

/// Human-readable proof that the client resolved a shipped asset by stable ID.
#[derive(Resource, Clone)]
pub struct ContentStatus(pub String);

/// The matchbox socket. Kept for the whole run: the GGRS session owns its
/// data channel, but the socket must stay alive for the connection to live.
#[derive(Resource)]
struct MatchboxSocket(WebRtcSocket);

#[derive(Resource, Clone)]
struct AppArgs(Args);

fn main() {
    // `--console-board OUT.png` (TAKOAI-207): the Console's offers at three
    // systems, offscreen, then quit.
    if let Some(out) = console_board::arg() {
        console_board::run(out);
        return;
    }
    let args = parse_args();
    if let Some(system) = args.chart_current {
        // Before the flow loads the save, so this run already flies there.
        let path = save::save_path();
        match save::set_chart_current(&path, system) {
            Ok(_) => eprintln!(
                "star chart: current system is now {} ({})",
                starmap::designation(system),
                path.display()
            ),
            Err(e) => {
                eprintln!("--chart-current: {e}");
                std::process::exit(1);
            }
        }
    }
    let mut app = App::new();
    // Before `AssetPlugin`: the battle models load from `models://`
    // (`crates/models/assets`, TAKOAI-191).
    oni_models::placeholder::register_asset_source(&mut app);
    let content_status = load_content_status();

    if args.headless {
        // No window, no renderer. Synctest runs as fast as the CPU allows (each
        // update is fed exactly one 60 Hz tick); p2p runs in real time.
        let wait = if args.mode == "synctest" {
            Duration::ZERO
        } else {
            Duration::from_secs_f64(1.0 / 240.0)
        };
        app.add_plugins((
            MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(wait)),
            LogPlugin::default(),
        ));
        if args.mode == "synctest" {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_nanos(
                16_666_667,
            )));
        }
    } else if args.offscreen {
        // `--offscreen` (TAKOAI-177): no winit, so no window, no app
        // activation and no focus change; works with the screen locked.
        // The primary `Window` entity still exists (unbacked, never shown)
        // so the HUD systems read their size from it; the battle camera
        // renders into `space::OffscreenTarget` instead. One update per
        // 60th of a second keeps the warm-up (pipeline compiles) in step
        // with sim time, and the clock is pinned to one tick per update.
        app.add_plugins(
            DefaultPlugins
                .set(asset_plugin())
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Oni Spacewar — offscreen".into(),
                        resolution: WindowResolution::new(OFFSCREEN_SIZE.x, OFFSCREEN_SIZE.y)
                            .with_scale_factor_override(1.0),
                        ..default()
                    }),
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    close_when_requested: false,
                    ..default()
                })
                // Silent: a capture must not play sound on Wei's laptop.
                .set(bevy::audio::AudioPlugin {
                    global_volume: bevy::audio::GlobalVolume::new(bevy::audio::Volume::SILENT),
                    ..default()
                })
                .disable::<bevy::winit::WinitPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_nanos(
            16_666_667,
        )))
        .add_plugins((
            space::SpaceViewPlugin {
                shots: args.shots.clone(),
                offscreen: Some(OFFSCREEN_SIZE),
                view: args.view,
            },
            pacing::PacingPlugin,
        ));
        if let Some(dir) = &args.shots {
            std::fs::create_dir_all(dir).expect("create --shots dir");
        }
    } else {
        app.add_plugins(DefaultPlugins.set(asset_plugin()).set(WindowPlugin {
            primary_window: Some(Window {
                title: format!("Oni Spacewar — {}", args.mode),
                resolution: WindowResolution::new(DEFAULT_WINDOW.x, DEFAULT_WINDOW.y),
                present_mode: if args.vsync {
                    PresentMode::AutoVsync
                } else {
                    PresentMode::AutoNoVsync
                },
                desired_maximum_frame_latency: args.frame_latency.and_then(std::num::NonZero::new),
                // Never always-on-top (Wei's rule, TAKOAI-177): it covered
                // Wei's work. Captures go through `--offscreen` instead.
                ..default()
            }),
            ..default()
        }))
        // Keep simulating when the window is in the background (two windows side by side).
        .insert_resource(WinitSettings::continuous());
        if args.mode == "demo" {
            // The 2D scenes and battle, plus the 3D battle's view, which
            // stays idle until a 3D mission inserts its world.
            app.add_plugins((
                render::RenderPlugin,
                fx::FxPlugin,
                audio::BattleAudioPlugin,
                space::SpaceViewPlugin {
                    shots: None,
                    offscreen: None,
                    view: default(),
                },
            ));
        } else if args.battle3d {
            app.add_plugins(space::SpaceViewPlugin {
                shots: args.shots.clone(),
                offscreen: None,
                view: args.view,
            });
            // `--fps`: raise the window once (not always-on-top), since
            // macOS doesn't vsync-pace a covered window.
            if args.view.fps && args.shots.is_none() {
                app.add_systems(Update, bring_window_to_front);
            }
            if let Some(dir) = &args.shots {
                std::fs::create_dir_all(dir).expect("create --shots dir");
                app.add_systems(Update, bring_window_to_front);
                // A screenshot costs more than a frame, so pin the clock in
                // SyncTest: each update is one 60 Hz tick, and the 10 s
                // capture is 10 sim- and clip-seconds however slow it runs.
                if args.mode == "synctest" {
                    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_nanos(
                        16_666_667,
                    )));
                }
            }
        } else {
            app.add_plugins((render::RenderPlugin, fx::FxPlugin, audio::BattleAudioPlugin));
        }
        // Pacing feeds the synctest/p2p run report and needs their RunLimit.
        if args.mode != "demo" {
            app.add_plugins(pacing::PacingPlugin);
        }
    }

    let frames = if args.minutes > 0.0 {
        (args.minutes * 60.0 * 60.0) as u32
    } else {
        0
    };
    if args.mode == "demo" {
        if args.headless {
            usage_exit("demo mode requires a window\n");
        }
        // The battle inserts its own SimWorld on entry; none exists outside it.
        app.insert_resource(NetStatus("demo flow".into()))
            .insert_resource(ContentStatus(content_status))
            .init_resource::<Stats>()
            .add_plugins((
                flow::FlowPlugin,
                loading::LoadingPlugin,
                carrier::CarrierPlugin,
                settings::SettingsPlugin,
                codex::CodexPlugin,
                telescope::ClientTelescopePlugin,
            ))
            .insert_resource(flow::KillTarget(args.kill_target()))
            .insert_resource(flow::Battle3d(args.battle3d))
            .insert_resource(flow::DensityTier(args.tier))
            .insert_resource(flow::MechFlag(args.mech.as_ref().map(|m| m.get(0))))
            .insert_resource(flow::SystemFlag(args.system))
            .insert_resource(telescope::EngineTier(
                args.engine_tier
                    .unwrap_or(starmap::wormhole::DEFAULT_ENGINE_TIER),
            ))
            .insert_resource(KeyboardPlayer(!args.autoplay));
        if args.autoplay {
            if let Some(dir) = &args.shots {
                std::fs::create_dir_all(dir).expect("create --shots dir");
            }
            app.add_systems(Update, bring_window_to_front);
            app.insert_resource(flow::Autoplay {
                ship: args.ship.clone(),
                mission: args.mission,
                shots: args.shots.clone(),
                missions: args.missions,
                resume: args.resume,
                abandon: args.abandon,
                clip: args.clip,
                passive_last: args.passive_last,
                ..Default::default()
            });
        }
        if app.run().is_error() {
            std::process::exit(1);
        }
        return;
    }

    app.add_plugins(GgrsPlugin::<GameConfig>::default())
        .insert_resource(RollbackFrameRate(60));
    if args.battle3d {
        let params = match args.enemies {
            Some(n) => sim::space::SpaceParams {
                density: sim::space::DensityProfile::fixed(n),
                ..sim::space::SpaceParams::mission(args.players, args.seed)
            },
            None => sim::space::SpaceParams::tier(
                args.players,
                args.seed,
                args.tier.unwrap_or(sim::space::DEFAULT_TIER),
            ),
        };
        let mut params = params;
        if args.no_goal {
            params.density.priority_targets = 0;
        }
        if args.fleet {
            params.density.fleet = true;
        }
        app.insert_resource(args.mech.clone().unwrap_or_default())
            .insert_resource(SpaceWorld(sim::space::SpaceState::new(params)))
            .init_resource::<space::LocalAim>()
            .insert_resource(space::Autopilot {
                on: args.autopilot,
                reckless: args.reckless,
            })
            .add_plugins(SpaceRollbackPlugin)
            .add_systems(ReadInputs, space::read_space_inputs);
        // The sky of the battle's system, built off-thread from the first
        // frame (no loading screen here); the view attaches it when ready.
        if app.world().contains_resource::<starmap::MissionSky>() {
            let system = mission::mission_system(args.system, None);
            app.add_systems(Startup, move |mut sky: ResMut<starmap::MissionSky>| {
                sky.request(system)
            });
        }
    } else {
        app.insert_resource(SimWorld({
            let s = SimState::with_loadouts(args.seed, &test_loadouts(args.players))
                .with_kind(args.mission);
            match args.kill_target() {
                Some(n) => s.with_kill_target(n),
                None => s,
            }
        }))
        .add_plugins(RollbackPlugin)
        .add_systems(ReadInputs, input::read_local_inputs);
    }
    app.insert_resource(RunLimit {
        frames,
        warmup_frames: 180,
        stall_updates: if args.mode == "synctest" {
            SYNCTEST_STALL_UPDATES
        } else {
            0
        },
    })
    .insert_resource(InjectDesync(args.inject_desync))
    .insert_resource(KeyboardPlayer(!args.bot && !args.headless))
    .init_resource::<NetStatus>()
    .insert_resource(ContentStatus(content_status))
    .init_resource::<BotBrains>()
    .insert_resource(AppArgs(args.clone()))
    .add_plugins(StatsPlugin);

    match args.mode.as_str() {
        "synctest" => {
            let mut builder = SessionBuilder::<GameConfig>::new()
                .with_num_players(args.players)
                .unwrap()
                .with_check_distance(args.check_distance)
                .with_input_delay(0);
            for handle in 0..args.players {
                builder = builder.add_player(PlayerType::Local, handle).unwrap();
            }
            let session = builder.start_synctest_session().expect("synctest session");
            app.insert_resource(Session::SyncTest(session));
            app.insert_resource(NetStatus(format!(
                "synctest (check distance {})",
                args.check_distance
            )));
        }
        "p2p" => {
            info!("connecting to matchbox signaling server at {}", args.room);
            let ice = ice_config(&args.ice);
            info!("ICE servers: {:?}", ice.urls);
            let (socket, message_loop) = WebRtcSocket::builder(args.room.clone())
                .ice_server(ice)
                .add_unreliable_channel()
                .build();
            // The message loop drives signaling + WebRTC; run it on its own thread.
            std::thread::spawn(move || {
                if let Err(e) = bevy::tasks::block_on(message_loop) {
                    eprintln!("matchbox message loop ended: {e:?}");
                }
            });
            app.insert_resource(MatchboxSocket(socket))
                .insert_resource(NetStatus("waiting for peers".into()))
                .add_systems(Update, wait_for_peers);
        }
        _ => usage_exit(""),
    }

    // The report is printed by StatsPlugin on any AppExit (limit reached,
    // window closed).
    if app.run().is_error() {
        std::process::exit(1);
    }
}

/// Synctest / p2p fleet: even handles fly Kite, odd handles Bulwark;
/// handles 1 and 2 carry the heavy gun and the rest the semi-auto (both
/// guns on both ships with 4 players); handles 2 and up have the Combat
/// Simulator (`Upgrades::training`), so the gate covers its cooldowns too.
/// Every handle also carries ship modules ([`test_modules`]).
fn test_loadouts(players: usize) -> Vec<Loadout> {
    (0..players)
        .map(|h| Loadout {
            ship: if h % 2 == 0 {
                ShipKind::Kite
            } else {
                ShipKind::Bulwark
            },
            gun: if h == 1 || h == 2 {
                sim::MainGun::Heavy
            } else {
                sim::MainGun::SemiAuto
            },
            upgrades: sim::Upgrades {
                training: u8::from(h >= 2),
                ..Default::default()
            },
            modules: test_modules(h),
        })
        .collect()
}

/// The SyncTest fleet's modules (TAKOAI-122): with 4 players every
/// gameplay module is fitted on some ship, so the determinism gate covers
/// trails, chains, burns, splinters, shields, pulses and repairs.
fn test_modules(handle: usize) -> sim::Modules {
    use sim::Module::*;
    let [engine, extra, main_gun, armor, targeting] = match handle {
        0 => [IonWake, Flechettes, Chain, Ablative, LongLens],
        1 => [ReactivePlating, Echo, Incendiary, Reinforced, CloseTracker],
        2 => [TwinBurn, WideSweep, Splinter, EmergencyBulkhead, LongLens],
        _ => [Overcharge, Implosion, Rail, Lightweight, CloseTracker],
    };
    sim::Modules {
        engine: Some(engine),
        extra: Some(extra),
        main_gun: Some(main_gun),
        armor: Some(armor),
        targeting: Some(targeting),
    }
}

fn load_content_status() -> String {
    let manifest = match ContentManifest::load("assets/manifest.json") {
        Ok(manifest) => manifest,
        Err(e) => return format!("content unavailable ({e})"),
    };
    match manifest.load_text("assets", "core.ui.hud_status") {
        Ok(text) => {
            let pack = manifest
                .pack("core")
                .map(|pack| pack.version.as_str())
                .unwrap_or("unknown");
            format!("{} | core pack {}", text.trim(), pack)
        }
        Err(e) => format!("content asset unavailable ({e})"),
    }
}

/// STUN/TURN servers for NAT traversal. matchbox takes one ICE server entry
/// with a URL list and a single username/credential, which TURN servers use
/// and STUN servers ignore. Credentials come from the environment so they
/// never end up in the repo, shell history or process list.
fn ice_config(urls: &[String]) -> RtcIceServerConfig {
    let mut ice = RtcIceServerConfig::default();
    if urls.iter().any(|u| u == "none") {
        ice.urls.clear();
    } else if !urls.is_empty() {
        ice.urls = urls.to_vec();
    }
    ice.username = std::env::var("ONI_ICE_USERNAME").ok();
    ice.credential = std::env::var("ONI_ICE_CREDENTIAL").ok();
    if ice.urls.iter().any(|u| u.starts_with("turn")) && ice.credential.is_none() {
        warn!("a turn: server is configured but ONI_ICE_CREDENTIAL is not set");
    }
    ice
}

fn wait_for_peers(
    mut commands: Commands,
    socket: Option<ResMut<MatchboxSocket>>,
    session: Option<Res<Session<GameConfig>>>,
    args: Res<AppArgs>,
    mut status: ResMut<NetStatus>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut socket) = socket else { return };
    if session.is_some() {
        return;
    }
    let args = &args.0;
    if socket.0.try_update_peers().is_err() {
        // matchbox gave up on the signaling server; without it no peer can
        // ever join, so fail instead of waiting forever.
        status.0 = "signaling connection failed".into();
        error!("{} ({})", status.0, args.room);
        exit.write(AppExit::error());
        return;
    }
    let connected = socket.0.connected_peers().count();
    if connected + 1 < args.players {
        status.0 = format!("waiting for peers ({}/{})", connected + 1, args.players);
        return;
    }
    let Some(players) = net::ggrs_players(&mut socket.0) else {
        return;
    };
    let mut builder = SessionBuilder::<GameConfig>::new()
        .with_num_players(args.players)
        .unwrap()
        .with_input_delay(args.input_delay)
        .with_max_prediction_window(args.max_prediction)
        .with_desync_detection_mode(DesyncDetection::On {
            interval: args.desync_interval,
        });
    let mut local = 0;
    for (handle, player) in players.into_iter().enumerate() {
        if matches!(player, PlayerType::Local) {
            local = handle;
        }
        builder = builder.add_player(player, handle).unwrap();
    }
    let channel = socket.0.take_channel(0).unwrap();
    let session = builder
        .start_p2p_session(EmulatedGgrsSocket::new(channel, args.emu))
        .expect("p2p session");
    status.0 = format!(
        "p2p P{} | +{}ms±{} one-way, {:.1}% loss, input delay {}",
        local + 1,
        args.emu.delay.as_millis(),
        args.emu.jitter.as_millis(),
        args.emu.loss * 100.0,
        args.input_delay
    );
    info!("session started: {}", status.0);
    commands.insert_resource(Session::P2P(session));
}

/// Activates the app and raises its window once, as soon as winit has
/// created it (autoplay: a covered window renders black screenshots).
fn bring_window_to_front(
    mut done: Local<bool>,
    window: Query<Entity, With<PrimaryWindow>>,
    _main_thread: NonSendMarker,
) {
    if *done {
        return;
    }
    let Ok(entity) = window.single() else {
        return;
    };
    WINIT_WINDOWS.with_borrow(|windows| {
        if let Some(w) = windows.get_window(entity) {
            w.focus_window();
            *done = true;
        }
    });
}
