//! The star viewer (TAKOAI-202, `design/STAR_SYSTEM_PLAN.md` § 6, milestone
//! G6): browse the whole universe without playing. No game, no sim.
//!
//!     cargo run -p oni-starmap --bin star_viewer [-- options]
//!
//! Left: the galaxies (designation, type, mood, distance from home), then the
//! selected galaxy's systems with the search filters (click a filter to cycle
//! it). Centre: **Universe** (the universe map; click a galaxy), **Galaxy**
//! (the face-on map with the systems as dots; click one) and **Zoom** (the
//! zoom-in image of the system, or of the galaxy when no system is
//! selected). **Sky** opens the telescope (G7, `starmap::TelescopePlugin`)
//! at the selected system over the whole window, on the scratch chart:
//! drag or WASD to look, wheel to zoom, click to pick, Observe, Zoom-in;
//! Esc returns to the viewer. Observations land in the scratch chart
//! (S saves it). Right: every attribute of the selection at the chosen
//! observation level (0–3), or all of them with reveal-all (hidden ones
//! muted and tagged with the level that reveals them). Bottom: a scratch
//! `StarChart` (G4; set the current system, load and save a JSON file;
//! "Chart's" sets the level to the chart's observation of the selection).
//!
//! **Network** (G8, TAKOAI-205): the Galaxy map draws the scratch chart's
//! wormhole links (starter links dim, tunnels blue, a pink ring where a
//! tunnel leaves the galaxy) and the plotted route (green). The bottom bar
//! edits the network: Open tunnel from the current system to the selection
//! (the `galaxy::wormhole` rules at the chosen engine tier, with unlimited
//! funds; the refusal shows in the status), Remove tunnel, Route from (pick
//! the planner's start; default the current system), Plot route to the
//! selection, Travel there (moves the current system along the route), and
//! Tier to cycle the engine tier. The telescope uses the same tier.
//!
//! Keys: 1–4 mode, Up/Down system, PageUp/PageDown galaxy, Esc galaxy only,
//! [ / ] level, A reveal-all, V the chart's level for the selection,
//! C set current, S save chart, L load chart, O open tunnel, R plot route,
//! T travel.
//!
//! Options: `--galaxy G` (`3` or `G03`), `--system G00-017`,
//! `--mode universe|galaxy|sky|zoom`, `--level 0-3`, `--reveal-all`,
//! `--chart FILE`, `--offscreen OUT.png [--frames N]`: render one still into
//! a 1440×900 image with no window and quit. `--telescope-board OUT.png`:
//! four offscreen telescope stills (labels, a selected target with its
//! panel, mid-observe, the zoom-in) on a new chart, stitched 2×2 into one
//! 1440×900 board. `--network-board OUT.png`: six offscreen stills (the
//! Galaxy map's network with a plotted route; the telescope with Open
//! tunnel allowed, then refused; the sky with the route before Travel, the
//! jump's fade, the sky after) on a scripted chart at engine tier 2,
//! stitched 2×3 into one 1440×1350 board. `--engine-tier N` (1–4, default 1).

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use bevy::app::ScheduleRunnerPlugin;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Hdr, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{save_to_disk, Screenshot, ScreenshotCaptured};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::RelativeCursorPosition;
use bevy::window::{PrimaryWindow, WindowResolution};
use std::sync::{Arc, Mutex};

use galaxy::atlas::galaxy_designation;
use galaxy::wormhole::{self, Cost, Route, DEFAULT_ENGINE_TIER, MAX_ENGINE_TIER};
use galaxy::{GalaxyId, Link, StarChart, SystemId, ZoomCache, ZoomKey, ZOOM_RES};
use starmap::telescope::{route_text, Target, OBSERVE_SECONDS};
use starmap::viewer::{
    fmt_pc, galaxy_distance, galaxy_lines, load_chart, save_chart, system_lines, visible, Canvas,
    FilterKind, Filters, GalaxyMap, Line, UniverseMap, DEV_LEVEL, MAX_LEVEL,
};
use starmap::{
    atlas, OpenTelescope, Telescope, TelescopeChart, TelescopeCommand, TelescopeObserved,
    TelescopePlugin, TelescopeTarget, TelescopeTraveled, TelescopeTunnelOpened, TelescopeWallet,
};

const SIZE: UVec2 = UVec2::new(1440, 900);
const SIDEBAR_W: f32 = 320.0;
const INFO_W: f32 = 360.0;
const TOP_H: f32 = 40.0;
const BOTTOM_H: f32 = 80.0;
/// Galaxy map render size, px (built once per galaxy).
const GALAXY_MAP_PX: usize = 720;
/// Universe map panel size, px (two panels side by side).
const UNIVERSE_PANEL_PX: usize = 372;
/// UI layer (nothing in the 3D scene is on it).
const UI_LAYER: usize = 31;

const TEXT: Color = Color::srgb(0.9, 0.92, 0.95);
const MUTED: Color = Color::srgb(0.5, 0.54, 0.62);
const HEAD: Color = Color::srgb(0.7, 0.82, 1.0);
const PANEL: Color = Color::srgb(0.06, 0.07, 0.09);
const BUTTON: Color = Color::srgb(0.16, 0.18, 0.22);
const ACTIVE: Color = Color::srgb(0.24, 0.44, 0.74);
const CURRENT: Color = Color::srgb(0.2, 0.55, 0.32);
const CENTRE_BG: Color = Color::srgb(0.02, 0.02, 0.035);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Mode {
    Universe,
    Galaxy,
    Sky,
    Zoom,
}

impl Mode {
    const ALL: [Mode; 4] = [Mode::Universe, Mode::Galaxy, Mode::Sky, Mode::Zoom];
    fn name(self) -> &'static str {
        match self {
            Mode::Universe => "Universe",
            Mode::Galaxy => "Galaxy",
            Mode::Sky => "Sky",
            Mode::Zoom => "Zoom",
        }
    }
    fn parse(s: &str) -> Option<Mode> {
        Mode::ALL
            .into_iter()
            .find(|m| m.name().eq_ignore_ascii_case(s))
    }
}

#[derive(Clone, Debug, Default)]
struct Args {
    galaxy: Option<String>,
    system: Option<String>,
    mode: Option<String>,
    level: Option<u8>,
    reveal_all: bool,
    chart: Option<PathBuf>,
    offscreen: Option<PathBuf>,
    board: Option<PathBuf>,
    network_board: Option<PathBuf>,
    engine_tier: Option<u8>,
    frames: u32,
}

fn usage(msg: &str) -> ! {
    eprintln!(
        "{msg}\nusage: star_viewer [--galaxy G] [--system G00-017] [--mode universe|galaxy|sky|zoom] \
         [--level 0-3] [--reveal-all] [--chart FILE] [--offscreen OUT.png [--frames N]] \
         [--telescope-board OUT.png] [--network-board OUT.png] [--engine-tier 1-4]"
    );
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut a = Args {
        frames: 20,
        ..Args::default()
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .unwrap_or_else(|| usage(&format!("{arg} needs a value")))
        };
        match arg.as_str() {
            "--galaxy" => a.galaxy = Some(value()),
            "--system" => a.system = Some(value()),
            "--mode" => a.mode = Some(value()),
            "--level" => {
                a.level = Some(
                    value()
                        .parse()
                        .ok()
                        .filter(|l| *l <= MAX_LEVEL)
                        .unwrap_or_else(|| usage("--level takes 0-3")),
                )
            }
            "--reveal-all" => a.reveal_all = true,
            "--chart" => a.chart = Some(value().into()),
            "--offscreen" => a.offscreen = Some(value().into()),
            "--telescope-board" => a.board = Some(value().into()),
            "--network-board" => a.network_board = Some(value().into()),
            "--engine-tier" => {
                a.engine_tier = Some(
                    value()
                        .parse()
                        .ok()
                        .filter(|t| (1..=MAX_ENGINE_TIER).contains(t))
                        .unwrap_or_else(|| usage("--engine-tier takes 1-4")),
                )
            }
            "--frames" => {
                a.frames = value()
                    .parse()
                    .unwrap_or_else(|_| usage("--frames takes a number"))
            }
            "-h" | "--help" => usage(""),
            _ => usage(&format!("unknown option {arg}")),
        }
    }
    a
}

/// `3`, `G3` or `G03`.
fn parse_galaxy(s: &str) -> Option<GalaxyId> {
    let n: u16 = s.trim().trim_start_matches(['G', 'g']).parse().ok()?;
    ((n as usize) < atlas().galaxy_count()).then_some(GalaxyId(n))
}

fn default_chart_path() -> PathBuf {
    galaxy::zoom::default_disk_dir()
        .and_then(|d| d.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(std::env::temp_dir)
        .join("star_viewer_chart.json")
}

fn main() {
    let args = parse_args();
    let a = atlas();
    let chart_path = args.chart.clone().unwrap_or_else(default_chart_path);
    let mut net_route = None;
    let (chart, status) = if args.board.is_some() {
        (StarChart::at_home(a), "new chart at home (board)".into())
    } else if args.network_board.is_some() {
        let (c, r) = board_network(a);
        net_route = Some(r);
        (c, "scripted network (board)".into())
    } else if chart_path.exists() {
        match load_chart(&chart_path, a) {
            Ok(c) => (c, format!("loaded {}", chart_path.display())),
            Err(e) => (StarChart::at_home(a), format!("chart not loaded: {e}")),
        }
    } else {
        (StarChart::at_home(a), "new chart at home".into())
    };
    let mut v = Viewer {
        mode: Mode::Galaxy,
        galaxy: chart.current.galaxy,
        system: Some(chart.current),
        level: MAX_LEVEL,
        reveal_all: args.reveal_all,
        filters: Filters::default(),
        chart,
        chart_path,
        status,
        open_sky: false,
        tier: args.engine_tier.unwrap_or(DEFAULT_ENGINE_TIER),
        route_from: None,
        route: None,
    };
    if let Some(r) = net_route {
        v.tier = args.engine_tier.unwrap_or(NET_BOARD_TIER);
        v.system = Some(r.to());
        v.status = format!("route {}", route_text(&r));
        v.route = Some(r);
    }
    if let Some(g) = &args.galaxy {
        v.galaxy = parse_galaxy(g).unwrap_or_else(|| usage(&format!("no galaxy {g}")));
        v.system = None;
    }
    if let Some(s) = &args.system {
        let id = a
            .by_designation(s)
            .unwrap_or_else(|| usage(&format!("no system {s}")));
        v.galaxy = id.galaxy;
        v.system = Some(id);
    }
    if let Some(m) = &args.mode {
        let m = Mode::parse(m).unwrap_or_else(|| usage(&format!("no mode {m}")));
        act(&mut v, Action::Mode(m));
    }
    if args.board.is_some() {
        v.open_sky = true;
    }
    if let Some(l) = args.level {
        v.level = l;
    }

    let mut app = App::new();
    let window = Window {
        title: "Oni Spacewar — star viewer".into(),
        resolution: WindowResolution::new(SIZE.x, SIZE.y),
        ..default()
    };
    if let Some(out) = args
        .offscreen
        .as_ref()
        .or(args.board.as_ref())
        .or(args.network_board.as_ref())
    {
        // As the model gallery: no winit, so no window and no focus change.
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        resolution: window.resolution.clone().with_scale_factor_override(1.0),
                        ..window
                    }),
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    close_when_requested: false,
                    ..default()
                })
                .disable::<bevy::winit::WinitPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_nanos(
            16_666_667,
        )));
        let image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba8UnormSrgb, None);
        let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.insert_resource(TelescopeTarget(Some(RenderTarget::Image(
            handle.clone().into(),
        ))))
        .insert_resource(Offscreen {
            image: handle,
            out: out.clone(),
            frames: args.frames,
        });
        if args.board.is_some() {
            app.init_resource::<Board>().add_systems(Last, board);
        } else if args.network_board.is_some() {
            app.init_resource::<Board>()
                .add_systems(Last, network_board);
        } else {
            app.add_systems(Last, capture);
        }
    } else {
        app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(window),
            ..default()
        }));
    }
    app.add_plugins(TelescopePlugin)
        .insert_resource(TelescopeChart(v.chart.clone()))
        .insert_resource(TelescopeWallet {
            funds: Cost::UNLIMITED,
            tier: v.tier,
        })
        .insert_resource(v)
        .insert_resource(Maps {
            universe: None,
            galaxies: HashMap::new(),
            zoom: ZoomCache::with_default_disk(),
        })
        .init_resource::<Centre>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (clicks, keys, open_sky, sync_chart, centre, rebuild_ui).chain(),
        )
        .run();
}

// ------------------------------------------------------------------ state

#[derive(Resource, Clone, Debug)]
struct Viewer {
    mode: Mode,
    galaxy: GalaxyId,
    /// `None`: the galaxy itself is selected.
    system: Option<SystemId>,
    level: u8,
    reveal_all: bool,
    filters: Filters,
    chart: StarChart,
    chart_path: PathBuf,
    status: String,
    /// Sky was pressed: open the telescope this frame.
    open_sky: bool,
    /// Wormhole engine tier for Open tunnel (and the telescope).
    tier: u8,
    /// The route planner's start (`None`: the current system).
    route_from: Option<SystemId>,
    /// The plotted route.
    route: Option<Route>,
}

impl Viewer {
    /// The level the zoom image is drawn at.
    fn shown_level(&self) -> u8 {
        if self.reveal_all {
            MAX_LEVEL
        } else {
            self.level
        }
    }

    /// The systems of the selected galaxy that pass the filters.
    fn matching(&self) -> Vec<SystemId> {
        let a = atlas();
        let mut list = a.search(&self.filters.to_filter(self.galaxy));
        list.sort_by_key(|&s| a.rank(s));
        list
    }

    /// The system the Sky mode looks from: the selection, else the galaxy's first.
    fn sky_system(&self) -> SystemId {
        self.system.unwrap_or_else(|| SystemId {
            galaxy: self.galaxy,
            star: atlas().systems(self.galaxy)[0].id,
        })
    }
}

/// Built images, kept for the run.
#[derive(Resource)]
struct Maps {
    universe: Option<UniverseMap>,
    galaxies: HashMap<GalaxyId, GalaxyMap>,
    zoom: ZoomCache,
}

/// What the centre shows: an image (Universe, Galaxy, Zoom) or the sky.
#[derive(Resource, Default)]
struct Centre {
    key: Option<String>,
    image: Option<(Handle<Image>, UVec2)>,
    note: String,
}

#[derive(Resource)]
struct Offscreen {
    image: Handle<Image>,
    out: PathBuf,
    frames: u32,
}

#[derive(Component)]
struct UiRoot;
/// The clickable centre image.
#[derive(Component)]
struct CentreImage;

#[derive(Component, Clone, Debug)]
enum Action {
    Galaxy(GalaxyId),
    System(SystemId),
    Mode(Mode),
    Level(u8),
    RevealAll,
    /// The level from the chart's observations of the selection.
    ChartLevel,
    Filter(FilterKind),
    ClearFilters,
    SetCurrent,
    Save,
    Load,
    OpenTunnel,
    RemoveTunnel,
    RouteFrom,
    PlotRoute,
    Travel,
    Tier,
}

// ------------------------------------------------------------------ setup

fn setup(mut commands: Commands, offscreen: Option<Res<Offscreen>>) {
    let target = offscreen
        .as_ref()
        .map(|o| RenderTarget::Image(o.image.clone().into()));
    // 1. clears the whole target
    let mut clear = commands.spawn((
        Camera2d,
        Camera {
            order: -1,
            clear_color: ClearColorConfig::Custom(PANEL),
            ..default()
        },
        Hdr,
        RenderLayers::layer(UI_LAYER - 1),
    ));
    if let Some(t) = &target {
        clear.insert(t.clone());
    }
    // 3. the UI
    let mut ui = commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        IsDefaultUiCamera,
        Hdr,
        RenderLayers::layer(UI_LAYER),
    ));
    if let Some(t) = target {
        ui.insert(t);
    }
}

// ------------------------------------------------------------------ input

fn act(v: &mut Viewer, action: Action) {
    let a = atlas();
    match action {
        Action::Galaxy(g) => {
            v.galaxy = g;
            v.system = None;
        }
        Action::System(s) => {
            v.galaxy = s.galaxy;
            v.system = Some(s);
        }
        // Sky: the telescope at the selection, over the whole window
        Action::Mode(Mode::Sky) => v.open_sky = true,
        Action::Mode(m) => v.mode = m,
        Action::Level(l) => v.level = l.min(MAX_LEVEL),
        Action::RevealAll => v.reveal_all ^= true,
        Action::ChartLevel => {
            v.level = match v.system {
                Some(s) => v.chart.level(s),
                None => v.chart.galaxy_level(v.galaxy),
            };
            v.reveal_all = false;
        }
        Action::Filter(k) => v.filters.cycle(k),
        Action::ClearFilters => v.filters = Filters::default(),
        Action::SetCurrent => {
            if let Some(s) = v.system {
                v.chart.arrive(s);
                v.status = format!("current system {}", designation(s));
            } else {
                v.status = "select a system to make it current".into();
            }
        }
        Action::OpenTunnel => {
            let from = v.chart.current;
            v.status = match v.system {
                None => "select a system to tunnel to".into(),
                Some(s) => {
                    match wormhole::open(a, &mut v.chart, from, s, v.tier, Cost::UNLIMITED) {
                        Ok(c) => format!(
                            "tunnel {} - {} opened ({})",
                            designation(from),
                            designation(s),
                            c.text()
                        ),
                        Err(r) => format!("Open tunnel: {}", r.text()),
                    }
                }
            };
        }
        Action::RemoveTunnel => {
            let link = v.system.and_then(|s| Link::new(v.chart.current, s));
            v.status = match link {
                Some(l) if v.chart.links.remove(&l) => "tunnel removed".into(),
                _ => "no tunnel of yours between the current system and the selection".into(),
            };
            v.route = None;
        }
        Action::RouteFrom => {
            v.route_from = v.system;
            v.route = None;
            v.status = format!(
                "route planner starts at {}",
                designation(v.route_from.unwrap_or(v.chart.current))
            );
        }
        Action::PlotRoute => {
            let from = v.route_from.unwrap_or(v.chart.current);
            match v.system {
                None => v.status = "select the route's end".into(),
                Some(to) => match wormhole::route(a, &v.chart, from, to) {
                    Some(r) => {
                        v.status = format!("route {}", route_text(&r));
                        v.route = Some(r);
                    }
                    None => {
                        v.status = format!(
                            "no tunnel route {} > {}",
                            designation(from),
                            designation(to)
                        );
                        v.route = None;
                    }
                },
            }
        }
        Action::Travel => {
            v.status = match v.system {
                None => "select where to travel".into(),
                Some(to) => match wormhole::travel(a, &mut v.chart, to) {
                    Ok(r) => format!("travelled {}", route_text(&r)),
                    Err(e) => format!("Travel: {}", e.text()),
                },
            };
            v.route = None;
            v.route_from = None;
        }
        Action::Tier => {
            v.tier = v.tier % MAX_ENGINE_TIER + 1;
            v.status = format!("engine tier {}", v.tier);
        }
        Action::Save => {
            v.status = match save_chart(&v.chart, &v.chart_path) {
                Ok(()) => format!("saved {}", v.chart_path.display()),
                Err(e) => format!("save failed: {e}"),
            }
        }
        Action::Load => {
            v.status = match load_chart(&v.chart_path, a) {
                Ok(c) => {
                    v.chart = c;
                    format!("loaded {}", v.chart_path.display())
                }
                Err(e) => format!("load failed: {e}"),
            }
        }
    }
}

fn designation(id: SystemId) -> String {
    atlas().designation(id).unwrap_or_else(|| format!("{id:?}"))
}

type Clicked<'w, 's> = Query<
    'w,
    's,
    (
        &'static Interaction,
        Option<&'static Action>,
        Option<&'static RelativeCursorPosition>,
    ),
    Changed<Interaction>,
>;

fn clicks(clicked: Clicked, centre: Res<Centre>, maps: Res<Maps>, mut v: ResMut<Viewer>) {
    let a = atlas();
    for (i, action, rel) in &clicked {
        if *i != Interaction::Pressed {
            continue;
        }
        if let Some(action) = action {
            act(&mut v, action.clone());
            continue;
        }
        // the centre image: pick a galaxy or a system under the cursor
        let (Some(n), Some((_, size))) = (rel.and_then(|r| r.normalized), &centre.image) else {
            continue;
        };
        let (x, y) = (
            ((n.x + 0.5) * size.x as f32) as f64,
            ((n.y + 0.5) * size.y as f32) as f64,
        );
        match v.mode {
            Mode::Universe => {
                if let Some(g) = maps.universe.as_ref().and_then(|m| m.pick(a, x, y)) {
                    act(&mut v, Action::Galaxy(g));
                }
            }
            Mode::Galaxy => {
                if let Some(s) = maps.galaxies.get(&v.galaxy).and_then(|m| m.pick(a, x, y)) {
                    act(&mut v, Action::System(s));
                }
            }
            _ => {}
        }
    }
}

fn keys(input: Res<ButtonInput<KeyCode>>, mut v: ResMut<Viewer>) {
    let a = atlas();
    let n_gal = a.galaxy_count() as u16;
    for key in input.get_just_pressed() {
        let action = match key {
            KeyCode::Digit1 => Action::Mode(Mode::Universe),
            KeyCode::Digit2 => Action::Mode(Mode::Galaxy),
            KeyCode::Digit3 => Action::Mode(Mode::Sky),
            KeyCode::Digit4 => Action::Mode(Mode::Zoom),
            KeyCode::PageDown => Action::Galaxy(GalaxyId((v.galaxy.0 + 1) % n_gal)),
            KeyCode::PageUp => Action::Galaxy(GalaxyId((v.galaxy.0 + n_gal - 1) % n_gal)),
            KeyCode::ArrowDown | KeyCode::ArrowUp => {
                let list = v.matching();
                if list.is_empty() {
                    continue;
                }
                let at = v.system.and_then(|s| list.iter().position(|x| *x == s));
                let i = match (at, *key == KeyCode::ArrowDown) {
                    (None, _) => 0,
                    (Some(i), true) => (i + 1) % list.len(),
                    (Some(i), false) => (i + list.len() - 1) % list.len(),
                };
                Action::System(list[i])
            }
            KeyCode::Escape => Action::Galaxy(v.galaxy),
            KeyCode::BracketLeft => Action::Level(v.level.saturating_sub(1)),
            KeyCode::BracketRight => Action::Level(v.level + 1),
            KeyCode::KeyA => Action::RevealAll,
            KeyCode::KeyV => Action::ChartLevel,
            KeyCode::KeyC => Action::SetCurrent,
            KeyCode::KeyS => Action::Save,
            KeyCode::KeyL => Action::Load,
            KeyCode::KeyO => Action::OpenTunnel,
            KeyCode::KeyR => Action::PlotRoute,
            KeyCode::KeyT => Action::Travel,
            _ => continue,
        };
        act(&mut v, action);
    }
}

// ------------------------------------------------------------------ centre

fn to_image(c: Canvas) -> (Image, UVec2) {
    let size = UVec2::new(c.w as u32, c.h as u32);
    let image = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        c.rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    (image, size)
}

/// Rebuild the centre image when what it shows changes.
fn centre(
    v: Res<Viewer>,
    mut maps: ResMut<Maps>,
    mut c: ResMut<Centre>,
    mut images: ResMut<Assets<Image>>,
) {
    let a = atlas();
    let level = v.shown_level();
    let key = match v.mode {
        Mode::Universe => format!("u {:?} {:?}", v.galaxy, v.chart.current.galaxy),
        Mode::Galaxy => format!(
            "g {:?} {:?} {:?} {:?} {:?} {:?}",
            v.galaxy,
            v.system,
            v.chart.current,
            v.filters,
            v.chart.links,
            v.route.as_ref().map(|r| &r.systems)
        ),
        Mode::Sky => "s".into(),
        Mode::Zoom => format!("z {:?} {:?} {level}", v.galaxy, v.system),
    };
    if c.key.as_ref() == Some(&key) {
        return;
    }
    c.key = Some(key);
    if let Some((old, _)) = c.image.take() {
        images.remove(&old);
    }
    let t = std::time::Instant::now();
    let canvas = match v.mode {
        Mode::Universe => {
            let m = maps
                .universe
                .get_or_insert_with(|| UniverseMap::new(a, UNIVERSE_PANEL_PX));
            c.note = "Universe map: x-y (left) and x-z (right). Click a galaxy. \
                      White ring: selected, green: the chart's current system."
                .into();
            Some(m.draw(a, v.galaxy, v.chart.current.galaxy))
        }
        Mode::Galaxy => {
            let m = maps
                .galaxies
                .entry(v.galaxy)
                .or_insert_with(|| GalaxyMap::new(a, v.galaxy, GALAXY_MAP_PX));
            let shown = v.matching();
            c.note = format!(
                "{} face-on, +/-{}. {} of {} systems match the filters (dim: filtered out). Click a system. \
                 Lines: tunnels (blue), starter links (grey), route (green); pink ring: a tunnel out of the galaxy.",
                galaxy_designation(v.galaxy),
                fmt_pc(m.half),
                shown.len(),
                a.systems(v.galaxy).len()
            );
            Some(m.draw_network(
                a,
                &shown,
                v.system,
                &v.chart,
                v.route.as_ref().map(|r| r.systems.as_slice()),
            ))
        }
        Mode::Sky => None,
        Mode::Zoom => {
            let key = match v.system {
                Some(s) => ZoomKey::system(s, level, ZOOM_RES),
                None => ZoomKey::galaxy(v.galaxy, level, ZOOM_RES),
            };
            c.note = format!(
                "Zoom-in of {} at level {level}{}.",
                v.system
                    .map(designation)
                    .unwrap_or_else(|| galaxy_designation(v.galaxy)),
                if v.reveal_all { " (reveal-all)" } else { "" }
            );
            maps.zoom.get(a, &key).map(|z| Canvas {
                w: z.size,
                h: z.size,
                rgba: z.rgba.clone(),
            })
        }
    };
    if let Some(canvas) = canvas {
        let (image, size) = to_image(canvas);
        c.image = Some((images.add(image), size));
        debug!("centre {:?} in {:?}", v.mode, t.elapsed());
    }
}

/// Sky: open the telescope at the selection on the scratch chart.
fn open_sky(
    mut v: ResMut<Viewer>,
    mut chart: ResMut<TelescopeChart>,
    mut wallet: ResMut<TelescopeWallet>,
    mut open: MessageWriter<OpenTelescope>,
) {
    if !v.open_sky {
        return;
    }
    v.open_sky = false;
    chart.0 = v.chart.clone();
    wallet.tier = v.tier;
    open.write(OpenTelescope {
        at: v.sky_system(),
        focus: None,
    });
}

/// Observations, tunnels and travel in the telescope go into the scratch
/// chart.
fn sync_chart(
    mut v: ResMut<Viewer>,
    chart: Res<TelescopeChart>,
    mut observed: MessageReader<TelescopeObserved>,
    mut opened: MessageReader<TelescopeTunnelOpened>,
    mut traveled: MessageReader<TelescopeTraveled>,
) {
    for o in opened.read() {
        v.chart = chart.0.clone();
        v.status = format!(
            "tunnel {} - {} opened (S saves)",
            designation(o.link.a),
            designation(o.link.b)
        );
    }
    for t in traveled.read() {
        v.chart = chart.0.clone();
        v.route = None;
        v.status = format!("travelled {} (S saves)", route_text(&t.route));
    }
    for o in observed.read() {
        v.chart = chart.0.clone();
        let name = match o.target {
            Target::System(s) => designation(s),
            Target::Galaxy(g) => galaxy_designation(g),
        };
        v.status = format!("observed {name} to level {} (S saves)", o.level);
    }
}

// ------------------------------------------------------------------ UI

fn text(s: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(s),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

fn button_c(p: &mut ChildSpawnerCommands, action: Action, label: impl Into<String>, bg: Color) {
    p.spawn((
        Button,
        action,
        BackgroundColor(bg),
        Node {
            padding: UiRect::axes(Val::Px(6.0), Val::Px(1.0)),
            ..default()
        },
    ))
    .with_child(text(label, 12.0, TEXT));
}

fn button(p: &mut ChildSpawnerCommands, action: Action, label: impl Into<String>, on: bool) {
    button_c(p, action, label, if on { ACTIVE } else { BUTTON });
}

/// An absolutely placed panel (`node` sets its place and layout).
fn panel(node: Node) -> impl Bundle {
    (
        UiRoot,
        BackgroundColor(PANEL),
        Node {
            position_type: PositionType::Absolute,
            ..node
        },
    )
}

/// The panels' default layout: a clipped column.
fn column() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        padding: UiRect::all(Val::Px(8.0)),
        row_gap: Val::Px(2.0),
        overflow: Overflow::clip(),
        ..default()
    }
}

fn row() -> Node {
    Node {
        column_gap: Val::Px(4.0),
        row_gap: Val::Px(3.0),
        align_items: AlignItems::Center,
        flex_wrap: FlexWrap::Wrap,
        ..default()
    }
}

#[allow(clippy::too_many_arguments)]
fn rebuild_ui(
    mut commands: Commands,
    v: Res<Viewer>,
    centre: Res<Centre>,
    old: Query<Entity, With<UiRoot>>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    if !v.is_changed() && !centre.is_changed() {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    let a = atlas();
    let home = a.home();

    // ---- sidebar: galaxies, filters, systems
    let matching = v.matching();
    commands
        .spawn(panel(Node {
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            bottom: Val::Px(0.0),
            width: Val::Px(SIDEBAR_W),
            ..column()
        }))
        .with_children(|p| {
            p.spawn(text("Star viewer", 18.0, TEXT));
            p.spawn(text("Galaxies (type, mood, from home)", 13.0, HEAD));
            for g in a.galaxy_ids() {
                let rec = a.galaxy(g);
                let label = format!(
                    "{} {}, {}, {}",
                    galaxy_designation(g),
                    rec.kind.name(),
                    rec.mood.mood().name,
                    fmt_pc(galaxy_distance(a, home.galaxy, g))
                );
                let bg = if g == v.galaxy {
                    ACTIVE
                } else if g == v.chart.current.galaxy {
                    CURRENT
                } else {
                    PANEL
                };
                p.spawn((
                    Button,
                    Action::Galaxy(g),
                    BackgroundColor(bg),
                    Node {
                        padding: UiRect::horizontal(Val::Px(4.0)),
                        ..default()
                    },
                ))
                .with_child(text(label, 11.0, TEXT));
            }
            p.spawn((
                text(
                    format!(
                        "Systems of {} ({} of {})",
                        galaxy_designation(v.galaxy),
                        matching.len(),
                        a.systems(v.galaxy).len()
                    ),
                    13.0,
                    HEAD,
                ),
                Node {
                    margin: UiRect::top(Val::Px(6.0)),
                    ..default()
                },
            ));
            p.spawn(row()).with_children(|r| {
                for k in FilterKind::ALL {
                    let i = v.filters.get(k);
                    button(
                        r,
                        Action::Filter(k),
                        format!("{}: {}", k.name(), k.label(i)),
                        i != 0,
                    );
                }
                if !v.filters.is_empty() {
                    button(r, Action::ClearFilters, "clear", false);
                }
            });
            p.spawn(Node {
                margin: UiRect::top(Val::Px(4.0)),
                column_gap: Val::Px(3.0),
                row_gap: Val::Px(3.0),
                flex_wrap: FlexWrap::Wrap,
                ..default()
            })
            .with_children(|r| {
                for &s in &matching {
                    let star = a.star(s).expect("matching systems exist");
                    let rank = a.rank(s).unwrap_or(0);
                    let bg = if Some(s) == v.system {
                        ACTIVE
                    } else if s == v.chart.current {
                        CURRENT
                    } else {
                        BUTTON
                    };
                    button_c(
                        r,
                        Action::System(s),
                        format!("{rank:03} {:?}", star.spectral),
                        bg,
                    );
                }
                if matching.is_empty() {
                    r.spawn(text("no system matches", 12.0, MUTED));
                }
            });
        });

    // ---- right panel: attributes at the level
    let lines: Vec<Line> = match v.system {
        Some(s) => system_lines(a, s).unwrap_or_default(),
        None => galaxy_lines(a, v.galaxy),
    };
    let shown = visible(&lines, v.level, v.reveal_all);
    let hidden = lines.len() - visible(&lines, v.level, false).len();
    commands
        .spawn(panel(Node {
            right: Val::Px(0.0),
            top: Val::Px(0.0),
            bottom: Val::Px(0.0),
            width: Val::Px(INFO_W),
            ..column()
        }))
        .with_children(|p| {
            p.spawn(text(
                if v.system.is_some() {
                    "System"
                } else {
                    "Galaxy"
                },
                12.0,
                MUTED,
            ));
            p.spawn(row()).with_children(|r| {
                r.spawn(text("Observation level", 12.0, MUTED));
                for l in 0..=MAX_LEVEL {
                    button(r, Action::Level(l), l.to_string(), l == v.level);
                }
                button(r, Action::RevealAll, "Reveal all", v.reveal_all);
                button(r, Action::ChartLevel, "Chart's", false);
            });
            for (i, l) in shown.iter().enumerate() {
                let hidden_here = l.level > v.level;
                let tag = match (hidden_here, l.level) {
                    (false, _) => String::new(),
                    (true, DEV_LEVEL) => "[dev] ".into(),
                    (true, n) => format!("[L{n}] "),
                };
                let size = if i == 0 {
                    20.0
                } else if l.head {
                    14.0
                } else {
                    12.5
                };
                let color = if hidden_here {
                    MUTED
                } else if l.head {
                    HEAD
                } else {
                    TEXT
                };
                let mut e = p.spawn(text(format!("{tag}{}", l.text), size, color));
                if l.head && i > 0 {
                    e.insert(Node {
                        margin: UiRect::top(Val::Px(4.0)),
                        ..default()
                    });
                }
            }
            let (chart_level, visited) = match v.system {
                Some(s) => (v.chart.level(s), v.chart.is_visited(s)),
                None => (v.chart.galaxy_level(v.galaxy), false),
            };
            p.spawn((
                text(
                    format!(
                        "chart: level {chart_level}{}",
                        if visited { ", visited" } else { "" }
                    ),
                    12.0,
                    MUTED,
                ),
                Node {
                    margin: UiRect::top(Val::Px(6.0)),
                    ..default()
                },
            ));
            if !v.reveal_all && hidden > 0 {
                let more = if v.level == MAX_LEVEL {
                    format!("{hidden} generator values (reveal all)")
                } else {
                    format!("{hidden} more at higher levels (or reveal all)")
                };
                p.spawn(text(
                    more,
                    12.0,
                    MUTED,
                ));
            }
            p.spawn((
                text(
                    "1-4 mode | Up/Down system | PgUp/PgDn galaxy\nEsc galaxy | [ ] level | A reveal all\nV chart's level | C set current | S save | L load chart",
                    11.0,
                    MUTED,
                ),
                Node {
                    margin: UiRect::top(Val::Px(10.0)),
                    ..default()
                },
            ));
        });

    // ---- top bar: modes
    commands
        .spawn(panel(Node {
            left: Val::Px(SIDEBAR_W),
            right: Val::Px(INFO_W),
            top: Val::Px(0.0),
            height: Val::Px(TOP_H),
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            padding: UiRect::horizontal(Val::Px(8.0)),
            ..default()
        }))
        .with_children(|p| {
            for m in Mode::ALL {
                button(p, Action::Mode(m), m.name(), m == v.mode);
            }
            let sel = v
                .system
                .map(designation)
                .unwrap_or_else(|| galaxy_designation(v.galaxy));
            p.spawn(text(format!("  selected {sel}"), 13.0, TEXT));
        });

    // ---- centre: the image
    let (w, h) = windows
        .single()
        .map(|w| (w.width(), w.height()))
        .unwrap_or((SIZE.x as f32, SIZE.y as f32));
    let (cw, ch) = (w - SIDEBAR_W - INFO_W, h - TOP_H - BOTTOM_H);
    {
        let mut root = commands.spawn((
            UiRoot,
            BackgroundColor(CENTRE_BG),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(SIDEBAR_W),
                top: Val::Px(TOP_H),
                width: Val::Px(cw),
                height: Val::Px(ch),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ));
        if let Some((img, size)) = &centre.image {
            let k = (cw / size.x as f32).min(ch / size.y as f32);
            root.with_child((
                CentreImage,
                ImageNode::new(img.clone()),
                Interaction::default(),
                RelativeCursorPosition::default(),
                Node {
                    width: Val::Px(size.x as f32 * k),
                    height: Val::Px(size.y as f32 * k),
                    ..default()
                },
            ));
        } else {
            root.with_child(text("nothing to show", 14.0, MUTED));
        }
    }

    // ---- bottom bar: what the centre shows, the scratch chart
    commands
        .spawn(panel(Node {
            left: Val::Px(SIDEBAR_W),
            right: Val::Px(INFO_W),
            bottom: Val::Px(0.0),
            height: Val::Px(BOTTOM_H),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            ..column()
        }))
        .with_children(|p| {
            p.spawn(text(centre.note.clone(), 11.0, MUTED));
            p.spawn(row()).with_children(|r| {
                r.spawn(text(
                    format!("Chart: current {}", designation(v.chart.current)),
                    12.0,
                    TEXT,
                ));
                button(r, Action::SetCurrent, "Set current", false);
                button(r, Action::Save, "Save", false);
                button(r, Action::Load, "Load", false);
                r.spawn(text(
                    format!(
                        "| {} tunnels, route from {}",
                        v.chart.links.len(),
                        designation(v.route_from.unwrap_or(v.chart.current))
                    ),
                    12.0,
                    TEXT,
                ));
            });
            p.spawn(row()).with_children(|r| {
                button(r, Action::OpenTunnel, "Open tunnel", false);
                button(r, Action::RemoveTunnel, "Remove tunnel", false);
                button(r, Action::RouteFrom, "Route from", v.route_from.is_some());
                button(r, Action::PlotRoute, "Plot route", v.route.is_some());
                button(r, Action::Travel, "Travel", false);
                button(r, Action::Tier, format!("Tier {}", v.tier), false);
            });
            p.spawn(text(v.status.clone(), 11.0, MUTED));
        });
}

// ------------------------------------------------------------------ still

/// `--offscreen`: one screenshot once the centre is ready (with the
/// telescope open, `--mode sky`: once its sky is attached), then quit.
#[allow(clippy::too_many_arguments)]
fn capture(
    mut commands: Commands,
    shot: Res<Offscreen>,
    v: Res<Viewer>,
    telescope: Res<Telescope>,
    mut frame: Local<u32>,
    mut ready_at: Local<Option<u32>>,
    mut taken: Local<Option<u32>>,
    mut exit: MessageWriter<AppExit>,
) {
    *frame += 1;
    let ready = !v.open_sky && telescope.session.as_ref().is_none_or(|s| s.sky_ready());
    if ready && ready_at.is_none() {
        *ready_at = Some(*frame);
    }
    match (*taken, *ready_at) {
        (None, Some(at)) if *frame >= at + shot.frames => {
            commands
                .spawn(Screenshot::image(shot.image.clone()))
                .observe(save_to_disk(shot.out.clone()));
            *taken = Some(*frame);
        }
        (None, None) if *frame >= 1200 => {
            error!("the sky never became ready");
            exit.write(AppExit::error());
        }
        (Some(at), _) if *frame >= at + 30 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

/// Captured stills: (index, RGB bytes).
type Shots = Arc<Mutex<Vec<(usize, Vec<u8>)>>>;

/// `--telescope-board`: the scripted telescope stills.
#[derive(Resource, Default)]
struct Board {
    stage: u32,
    /// Frame the current stage started.
    since: u32,
    frame: u32,
    target: Option<Target>,
    /// The network board's route (the viewer's is cleared by Travel).
    route: Option<Route>,
    shots: Shots,
}

impl Board {
    fn shoot(&self, commands: &mut Commands, image: &Handle<Image>, i: usize) {
        let shots = self.shots.clone();
        commands.spawn(Screenshot::image(image.clone())).observe(
            move |c: On<ScreenshotCaptured>| match c.image.clone().try_into_dynamic() {
                Ok(d) => shots.lock().unwrap().push((i, d.to_rgb8().into_raw())),
                Err(e) => error!("board still {i}: {e:?}"),
            },
        );
    }

    fn next(&mut self) {
        self.stage += 1;
        self.since = self.frame;
    }
}

/// Four stills, each after the previous step settles: (1) the sky with its
/// labels, (2) the system nearest the observer selected (observed to level 1
/// first, so the panel has content) and framed at 25°, (3) half-way through
/// an Observe, (4) the zoom-in at the new level. Stitched 2×2 at half size.
#[allow(clippy::too_many_arguments)]
fn board(
    mut commands: Commands,
    shot: Res<Offscreen>,
    mut b: ResMut<Board>,
    telescope: Res<Telescope>,
    mut chart: ResMut<TelescopeChart>,
    mut cmds: MessageWriter<TelescopeCommand>,
    mut exit: MessageWriter<AppExit>,
) {
    b.frame += 1;
    let waited = b.frame - b.since;
    let Some(s) = telescope.session.as_ref() else {
        if b.frame > 600 {
            error!("the telescope never opened");
            exit.write(AppExit::error());
        }
        return;
    };
    let settle = shot.frames.max(10);
    match b.stage {
        0 if s.sky_ready() && waited >= settle => {
            b.shoot(&mut commands, &shot.image, 0);
            b.next();
        }
        0 if b.frame > 1200 => {
            error!("the sky never became ready");
            exit.write(AppExit::error());
        }
        1 => {
            let near = s
                .objects()
                .iter()
                .filter(|o| o.target.system().is_some())
                .min_by(|x, y| x.dist_pc.total_cmp(&y.dist_pc));
            let Some(o) = near else {
                error!("no system in the sky");
                exit.write(AppExit::error());
                return;
            };
            b.target = Some(o.target);
            if let Some(id) = o.target.system() {
                chart.0.observe(id, 1);
            }
            cmds.write(TelescopeCommand::Look {
                dir: o.dir,
                fov_deg: 25.0,
            });
            cmds.write(TelescopeCommand::Select(Some(o.target)));
            b.next();
        }
        2 if waited >= settle => {
            b.shoot(&mut commands, &shot.image, 1);
            cmds.write(TelescopeCommand::Observe);
            b.next();
        }
        3 if waited as f32 >= OBSERVE_SECONDS * 0.5 * 60.0 => {
            b.shoot(&mut commands, &shot.image, 2);
            b.next();
        }
        4 if s.observing.is_none() => {
            cmds.write(TelescopeCommand::ZoomIn);
            b.next();
        }
        5 if waited >= settle => {
            b.shoot(&mut commands, &shot.image, 3);
            b.next();
        }
        6 => {
            let shots = b.shots.lock().unwrap();
            if shots.len() == 4 {
                let out = stitch(&shots, SIZE.x as usize, SIZE.y as usize, 2);
                match image::save_buffer_with_format(
                    &shot.out,
                    &out,
                    SIZE.x,
                    SIZE.y,
                    image::ColorType::Rgb8,
                    image::ImageFormat::Png,
                ) {
                    Ok(()) => {
                        info!("telescope board saved to {}", shot.out.display());
                        exit.write(AppExit::Success);
                    }
                    Err(e) => {
                        error!("board: {e}");
                        exit.write(AppExit::error());
                    }
                }
            } else if waited > 300 {
                error!("board: only {} of 4 stills arrived", shots.len());
                exit.write(AppExit::error());
            }
        }
        _ => {}
    }
}

/// `w`×`h` RGB stills at half size, two per row and `rows` rows (still `i`
/// at column `i % 2`, row `i / 2`), with a 2 px grey gutter.
fn stitch(shots: &[(usize, Vec<u8>)], w: usize, h: usize, rows: usize) -> Vec<u8> {
    let (hw, hh) = (w / 2, h / 2);
    let mut out = vec![60u8; w * hh * rows * 3];
    for (i, px) in shots {
        let (ox, oy) = ((i % 2) * hw, (i / 2) * hh);
        for y in 1..hh - 1 {
            for x in 1..hw - 1 {
                for c in 0..3 {
                    let at =
                        |dx: usize, dy: usize| px[((2 * y + dy) * w + 2 * x + dx) * 3 + c] as u32;
                    let v = (at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4;
                    out[((oy + y) * w + ox + x) * 3 + c] = v as u8;
                }
            }
        }
    }
    out
}

// ------------------------------------------------------------------ network board

/// The network board's engine tier: tier 1 reaches no new system from home
/// (its nearest notable system is a starter link, the next 4.2 kpc away).
const NET_BOARD_TIER: u8 = 2;
/// Stills on the network board.
const NET_STILLS: usize = 6;

/// The board's chart: at home, with a chain of three tunnels (each to the
/// nearest system the tier reaches that isn't on the network yet, observed
/// to level 2 first), and the route from home to the chain's end.
fn board_network(a: &galaxy::Atlas) -> (StarChart, Route) {
    let mut c = StarChart::at_home(a);
    let home = c.current;
    let mut on: std::collections::BTreeSet<SystemId> = c
        .all_links(a)
        .into_iter()
        .flat_map(|l| [l.a, l.b])
        .collect();
    on.insert(home);
    let mut at = home;
    for _ in 0..3 {
        let next = a
            .nearest(at, usize::MAX, None, galaxy::Scope::Galaxy)
            .into_iter()
            .map(|(s, _)| s)
            .find(|s| {
                let mut t = c.clone();
                t.observe(*s, 2);
                !on.contains(s)
                    && wormhole::can_open(a, &t, at, *s, NET_BOARD_TIER, Cost::UNLIMITED).is_ok()
            });
        let Some(next) = next else { break };
        c.observe(next, 2);
        wormhole::open(a, &mut c, at, next, NET_BOARD_TIER, Cost::UNLIMITED)
            .expect("checked above");
        on.insert(next);
        at = next;
    }
    let r = wormhole::route(a, &c, home, at).expect("the chain joins home");
    (c, r)
}

/// `--network-board`: (0) the Galaxy map with the network and the route,
/// then the telescope at home: (1) a system in reach with Open tunnel
/// allowed, (2) one beyond it with the refusal, (3) the route's end with the
/// route plotted, before Travel, (4) the jump's fade, (5) the sky at the
/// destination after it. Stitched 2×3 at half size.
#[allow(clippy::too_many_arguments)]
fn network_board(
    mut commands: Commands,
    shot: Res<Offscreen>,
    mut b: ResMut<Board>,
    mut v: ResMut<Viewer>,
    centre: Res<Centre>,
    telescope: Res<Telescope>,
    mut chart: ResMut<TelescopeChart>,
    mut cmds: MessageWriter<TelescopeCommand>,
    mut exit: MessageWriter<AppExit>,
) {
    b.frame += 1;
    let waited = b.frame - b.since;
    let settle = shot.frames.max(10);
    if b.frame > 3000 {
        error!("network board: stuck at stage {}", b.stage);
        exit.write(AppExit::error());
        return;
    }
    let a = atlas();
    let Some(route) = v.route.clone().or_else(|| b.route.clone()) else {
        error!("network board: no route");
        exit.write(AppExit::error());
        return;
    };
    let tier = v.tier;
    let look = |cmds: &mut MessageWriter<TelescopeCommand>,
                s: &starmap::telescope_view::Session,
                t: Target| {
        if let Some(o) = s.objects().iter().find(|o| o.target == t) {
            cmds.write(TelescopeCommand::Look {
                dir: o.dir,
                fov_deg: 40.0,
            });
        }
        cmds.write(TelescopeCommand::Select(Some(t)));
    };
    match b.stage {
        0 if centre.image.is_some() && waited >= settle => {
            b.shoot(&mut commands, &shot.image, 0);
            b.route = Some(route.clone());
            v.system = Some(v.chart.current);
            v.open_sky = true;
            b.next();
        }
        1 => {
            let Some(s) = telescope.session.as_ref().filter(|s| s.sky_ready()) else {
                return;
            };
            if waited < settle {
                return;
            }
            let (reach, _) = wormhole::reach(tier);
            let reach = reach.unwrap_or(f64::INFINITY);
            let all = chart.0.all_links(a);
            let on: Vec<SystemId> = all.iter().flat_map(|l| [l.a, l.b]).collect();
            let ok = s
                .objects()
                .iter()
                .filter_map(|o| o.target.system().map(|id| (id, o.dist_pc)))
                .filter(|(id, d)| {
                    id.galaxy == s.at.galaxy
                        && *d <= reach
                        && !on.contains(id)
                        && Link::new(s.at, *id).is_some_and(|l| !all.contains(&l))
                })
                .min_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)));
            let Some((id, _)) = ok else {
                error!("network board: no system in tunnel reach");
                exit.write(AppExit::error());
                return;
            };
            chart.0.observe(id, 2);
            look(&mut cmds, s, Target::System(id));
            b.next();
        }
        2 if waited >= settle => {
            b.shoot(&mut commands, &shot.image, 1);
            let Some(s) = telescope.session.as_ref() else {
                return;
            };
            let (reach, _) = wormhole::reach(tier);
            let far = s
                .objects()
                .iter()
                .filter_map(|o| o.target.system().map(|id| (id, o.dist_pc)))
                .filter(|(id, d)| id.galaxy == s.at.galaxy && reach.is_some_and(|r| *d > r))
                .min_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)));
            if let Some((id, _)) = far {
                chart.0.observe(id, 2);
                look(&mut cmds, s, Target::System(id));
            }
            b.next();
        }
        3 if waited >= settle => {
            b.shoot(&mut commands, &shot.image, 2);
            if let Some(s) = telescope.session.as_ref() {
                look(&mut cmds, s, Target::System(route.to()));
                cmds.write(TelescopeCommand::PlotRoute);
            }
            b.next();
        }
        4 if waited >= settle => {
            b.shoot(&mut commands, &shot.image, 3);
            cmds.write(TelescopeCommand::Travel);
            b.next();
        }
        5 if waited as f32 >= starmap::telescope_view::JUMP_FADE_SECONDS * 0.75 * 60.0 => {
            b.shoot(&mut commands, &shot.image, 4);
            b.next();
        }
        6 => {
            let Some(s) = telescope.session.as_ref() else {
                return;
            };
            if s.at != route.to() || !s.sky_ready() || telescope.fade_in.is_some() {
                b.since = b.frame;
                return;
            }
            if waited == 1 {
                // look back home: Plot route offers the way back
                look(&mut cmds, s, Target::System(route.from()));
            }
            if waited >= settle {
                b.shoot(&mut commands, &shot.image, 5);
                b.next();
            }
        }
        7 => {
            let shots = b.shots.lock().unwrap();
            if shots.len() == NET_STILLS {
                let rows = NET_STILLS.div_ceil(2);
                let h = SIZE.y / 2 * rows as u32;
                let out = stitch(&shots, SIZE.x as usize, SIZE.y as usize, rows);
                match image::save_buffer_with_format(
                    &shot.out,
                    &out,
                    SIZE.x,
                    h,
                    image::ColorType::Rgb8,
                    image::ImageFormat::Png,
                ) {
                    Ok(()) => {
                        info!(
                            "network board saved to {} (route {})",
                            shot.out.display(),
                            route_text(&route)
                        );
                        exit.write(AppExit::Success);
                    }
                    Err(e) => {
                        error!("network board: {e}");
                        exit.write(AppExit::error());
                    }
                }
            } else if waited > 300 {
                error!(
                    "network board: only {} of {NET_STILLS} stills arrived",
                    shots.len()
                );
                exit.write(AppExit::error());
            }
        }
        _ => {}
    }
}
