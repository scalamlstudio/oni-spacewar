//! The star viewer (TAKOAI-202, `design/STAR_SYSTEM_PLAN.md` § 6, milestone
//! G6): browse the whole universe without playing. No game, no sim.
//!
//!     cargo run -p oni-starmap --bin star_viewer [-- options]
//!
//! Left: the galaxies (designation, type, mood, distance from home), then the
//! selected galaxy's systems with the search filters (click a filter to cycle
//! it). Centre, four modes: **Universe** (the universe map; click a galaxy),
//! **Galaxy** (the face-on map with the systems as dots; click one), **Sky**
//! (the skybox seen from the selected system; drag to look, wheel to zoom)
//! and **Zoom** (the zoom-in image of the system, or of the galaxy when no
//! system is selected). Right: every attribute of the selection at the chosen
//! observation level (0–3), or all of them with reveal-all (hidden ones
//! muted and tagged with the level that reveals them). Bottom: a scratch
//! `StarChart` (G4; set the current system, load and save a JSON file;
//! "Chart's" sets the level to the chart's observation of the selection).
//!
//! Keys: 1–4 mode, Up/Down system, PageUp/PageDown galaxy, Esc galaxy only,
//! [ / ] level, A reveal-all, V the chart's level for the selection,
//! C set current, S save chart, L load chart.
//!
//! Options: `--galaxy G` (`3` or `G03`), `--system G00-017`,
//! `--mode universe|galaxy|sky|zoom`, `--level 0-3`, `--reveal-all`,
//! `--chart FILE`, `--offscreen OUT.png [--frames N]`: render one still into
//! a 1440×900 image with no window and quit.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use bevy::app::ScheduleRunnerPlugin;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Hdr, RenderTarget, Viewport};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::RelativeCursorPosition;
use bevy::window::{PrimaryWindow, WindowResolution};

use galaxy::atlas::galaxy_designation;
use galaxy::{GalaxyId, StarChart, SystemId, ZoomCache, ZoomKey, ZOOM_RES};
use starmap::sky::galactic_to_world;
use starmap::viewer::{
    fmt_pc, galaxy_distance, galaxy_lines, load_chart, save_chart, system_lines, visible, Canvas,
    FilterKind, Filters, GalaxyMap, Line, UniverseMap, DEV_LEVEL, MAX_LEVEL,
};
use starmap::{atlas, MissionSky, SkyAttached, SkyCamera, StarmapPlugin};

const SIZE: UVec2 = UVec2::new(1440, 900);
const SIDEBAR_W: f32 = 320.0;
const INFO_W: f32 = 360.0;
const TOP_H: f32 = 40.0;
const BOTTOM_H: f32 = 56.0;
/// Galaxy map render size, px (built once per galaxy).
const GALAXY_MAP_PX: usize = 720;
/// Universe map panel size, px (two panels side by side).
const UNIVERSE_PANEL_PX: usize = 372;
/// Sky face size in the viewer (the battle uses 1024).
const SKY_FACE_PX: usize = 512;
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
    frames: u32,
}

fn usage(msg: &str) -> ! {
    eprintln!(
        "{msg}\nusage: star_viewer [--galaxy G] [--system G00-017] [--mode universe|galaxy|sky|zoom] \
         [--level 0-3] [--reveal-all] [--chart FILE] [--offscreen OUT.png [--frames N]]"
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
    let (chart, status) = if chart_path.exists() {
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
    };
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
        v.mode = Mode::parse(m).unwrap_or_else(|| usage(&format!("no mode {m}")));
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
    if let Some(out) = &args.offscreen {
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
        app.insert_resource(Offscreen {
            image: handle,
            out: out.clone(),
            frames: args.frames,
        })
        .add_systems(Last, capture);
    } else {
        app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(window),
            ..default()
        }));
    }
    app.add_plugins(StarmapPlugin)
        .insert_resource({
            let mut sky = MissionSky::default();
            sky.face_res = SKY_FACE_PX;
            sky
        })
        .insert_resource(v)
        .insert_resource(Maps {
            universe: None,
            galaxies: HashMap::new(),
            zoom: ZoomCache::with_default_disk(),
        })
        .init_resource::<Centre>()
        .init_resource::<Look>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (clicks, keys, centre, request_sky, rebuild_ui, look).chain(),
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

/// Sky-mode camera look.
#[derive(Resource)]
struct Look {
    yaw: f32,
    pitch: f32,
    fov_deg: f32,
    facing: Option<SystemId>,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            yaw: 0.0,
            pitch: 0.0,
            fov_deg: 70.0,
            facing: None,
        }
    }
}

#[derive(Resource)]
struct Offscreen {
    image: Handle<Image>,
    out: PathBuf,
    frames: u32,
}

#[derive(Component)]
struct UiRoot;
#[derive(Component)]
struct SkyCam;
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
}

// ------------------------------------------------------------------ setup

fn setup(mut commands: Commands, offscreen: Option<Res<Offscreen>>) {
    let target = offscreen
        .as_ref()
        .map(|o| RenderTarget::Image(o.image.clone().into()));
    // 1. clears the whole target (the sky camera only draws the centre)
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
    // 2. the sky from the selected system (the star's sun comes with it)
    let mut sky = commands.spawn((
        SkyCam,
        SkyCamera,
        Camera3d::default(),
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(CENTRE_BG),
            ..default()
        },
        Hdr,
        Projection::Perspective(PerspectiveProjection {
            fov: 70f32.to_radians(),
            near: 0.1,
            far: 1.0e6,
            ..default()
        }),
        Transform::default(),
    ));
    if let Some(t) = &target {
        sky.insert(t.clone());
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
            "g {:?} {:?} {:?} {:?}",
            v.galaxy, v.system, v.chart.current, v.filters
        ),
        Mode::Sky => format!("s {:?}", v.sky_system()),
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
                "{} face-on, +/-{}. {} of {} systems match the filters (dim: filtered out). Click a system.",
                galaxy_designation(v.galaxy),
                fmt_pc(m.half),
                shown.len(),
                a.systems(v.galaxy).len()
            );
            Some(m.draw(a, &shown, v.system, Some(v.chart.current)))
        }
        Mode::Sky => {
            c.note = format!(
                "Sky from {}{}. Drag to look, wheel to zoom. (The telescope is G7.)",
                designation(v.sky_system()),
                if v.system.is_none() {
                    " (the galaxy's first system)"
                } else {
                    ""
                }
            );
            None
        }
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

fn request_sky(v: Res<Viewer>, mut sky: ResMut<MissionSky>) {
    if v.mode == Mode::Sky {
        sky.request(v.sky_system());
    }
}

/// Sky-mode look: drag to turn, wheel for the field of view; the camera
/// draws only the centre. Faces the galactic centre on a new system.
fn look(
    v: Res<Viewer>,
    mut look: ResMut<Look>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cams: Query<(&mut Transform, &mut Camera, &mut Projection), With<SkyCam>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let Ok((mut tf, mut cam, mut proj)) = cams.single_mut() else {
        return;
    };
    let sys = v.sky_system();
    if look.facing != Some(sys) {
        look.facing = Some(sys);
        if let Some(s) = atlas().star(sys) {
            let d = galactic_to_world([-s.pos[0], -s.pos[1], -s.pos[2]]).normalize_or(Vec3::NEG_Z);
            look.yaw = (-d.x).atan2(-d.z);
            look.pitch = d.y.clamp(-1.0, 1.0).asin();
        }
    }
    let (w, h) = (window.width(), window.height());
    let in_view = window
        .cursor_position()
        .is_some_and(|p| p.x > SIDEBAR_W && p.x < w - INFO_W && p.y > TOP_H && p.y < h - BOTTOM_H);
    if v.mode == Mode::Sky && in_view {
        let k = look.fov_deg.to_radians() / 600.0;
        if buttons.pressed(MouseButton::Left) {
            look.yaw += motion.delta.x * k;
            look.pitch = (look.pitch + motion.delta.y * k).clamp(-1.55, 1.55);
        }
        if scroll.delta.y != 0.0 {
            let step = match scroll.unit {
                MouseScrollUnit::Line => scroll.delta.y * 0.1,
                MouseScrollUnit::Pixel => scroll.delta.y * 0.004,
            };
            look.fov_deg = (look.fov_deg * (1.0 - step)).clamp(5.0, 110.0);
        }
    }
    tf.rotation = Quat::from_euler(EulerRot::YXZ, look.yaw, look.pitch, 0.0);
    if let Projection::Perspective(p) = proj.as_mut() {
        p.fov = look.fov_deg.to_radians();
    }
    let s = window.scale_factor();
    let size = Vec2::new(w - SIDEBAR_W - INFO_W, h - TOP_H - BOTTOM_H).max(Vec2::splat(16.0));
    cam.viewport = Some(Viewport {
        physical_position: (Vec2::new(SIDEBAR_W, TOP_H) * s).as_uvec2(),
        physical_size: (size * s).as_uvec2(),
        ..default()
    });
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
    sky: Res<MissionSky>,
    attached: Query<&SkyAttached>,
    old: Query<Entity, With<UiRoot>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut last_sky: Local<Option<SystemId>>,
) {
    let sky_now = attached.iter().next().map(|s| s.0);
    if !v.is_changed() && !centre.is_changed() && *last_sky == sky_now {
        return;
    }
    *last_sky = sky_now;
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

    // ---- centre: the image (Sky: transparent, the sky camera shows through)
    let (w, h) = windows
        .single()
        .map(|w| (w.width(), w.height()))
        .unwrap_or((SIZE.x as f32, SIZE.y as f32));
    let (cw, ch) = (w - SIDEBAR_W - INFO_W, h - TOP_H - BOTTOM_H);
    if v.mode != Mode::Sky {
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
    let sky_line = if v.mode == Mode::Sky {
        match (sky.ready(), &sky.error) {
            (Some(r), _) if Some(r.system) == sky_now => {
                format!(
                    " Sky {} px faces built in {:.0} ms.",
                    r.face_res, r.times.total_ms
                )
            }
            (_, Some(e)) => format!(" Sky failed: {e}"),
            _ => " Building the sky...".into(),
        }
    } else {
        String::new()
    };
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
            p.spawn(text(format!("{}{sky_line}", centre.note), 11.0, MUTED));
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
                    format!("{} | tunnels, routes: G8", v.status),
                    11.0,
                    MUTED,
                ));
            });
        });
}

// ------------------------------------------------------------------ still

/// `--offscreen`: one screenshot once the centre is ready (Sky: once the sky
/// is attached), then quit.
#[allow(clippy::too_many_arguments)]
fn capture(
    mut commands: Commands,
    shot: Res<Offscreen>,
    v: Res<Viewer>,
    attached: Query<&SkyAttached>,
    mut frame: Local<u32>,
    mut ready_at: Local<Option<u32>>,
    mut taken: Local<Option<u32>>,
    mut exit: MessageWriter<AppExit>,
) {
    *frame += 1;
    let ready = v.mode != Mode::Sky || attached.iter().any(|s| s.0 == v.sky_system());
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
