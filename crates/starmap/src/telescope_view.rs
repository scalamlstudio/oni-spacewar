//! The telescope view (TAKOAI-203, `design/STAR_SYSTEM_PLAN.md` § 3.1,
//! milestone G7): [`TelescopePlugin`]. The rules it applies are in
//! [`crate::telescope`].
//!
//! * **UI-agnostic.** Any screen sends [`OpenTelescope`]; Esc or
//!   [`CloseTelescope`] closes it. While open it has its own `Camera3d`
//!   (the sky) and `Camera2d` (its UI root) at [`TELESCOPE_CAMERA_ORDER`],
//!   drawn over everything, and it is modal: it reads the keyboard and mouse
//!   in `PreUpdate` and then clears them, so the opener's own input systems
//!   see nothing until it closes. It doesn't know the carrier or the save.
//! * **The chart.** It observes into the [`TelescopeChart`] resource; the
//!   opener puts its chart there before opening and copies each
//!   [`TelescopeObserved`] back into its save.
//! * **The sky** is the battle's cubemap of the system ([`crate::build_sky`]
//!   at [`crate::SKY_FACE_RES`]); when the [`MissionSky`] already holds it,
//!   that image is reused.
//! * **Scripted use** (tools, the offscreen board): [`TelescopeCommand`]s do
//!   what the buttons do.
//! * **The network** (TAKOAI-205, G8): Plot route, Open tunnel and Travel
//!   follow `galaxy::wormhole`'s rules from the carrier's system, with the
//!   opener's [`TelescopeWallet`] (funds and engine tier). An opened tunnel
//!   sends [`TelescopeTunnelOpened`]; Travel fades out, arrives along the
//!   route (sending [`TelescopeTraveled`]), reopens the telescope at the
//!   destination and fades in (placeholder jump; Art designs it).
//!
//! Placeholder look (plain rings, labels, a panel); Art designs it later.
//! UI only: it may use the clock, and nothing here feeds the simulation.

use std::collections::{BTreeSet, HashSet};
use std::time::Instant;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Hdr, RenderTarget, Viewport};
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::{
    AccumulatedMouseMotion, AccumulatedMouseScroll, MouseButtonInput, MouseScrollUnit,
};
use bevy::input::ButtonState;
use bevy::input::InputSystems;
use bevy::light::Skybox;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::{futures::check_ready, AsyncComputeTaskPool, Task};
use bevy::ui::{FocusPolicy, UiSystems};
use bevy::window::PrimaryWindow;
use galaxy::wormhole::{self, Cost, Route, DEFAULT_ENGINE_TIER};
use galaxy::{GalaxyId, Link, StarChart, SystemId, ZoomCache, ZoomKey, MAX_LEVEL, ZOOM_RES};

use crate::telescope::{
    can_observe, filtered, galaxy_ellipse, label_text, labels, level, observe, pick, range_cap,
    route_button, route_text, sky_objects, tunnel_button, SkyObject, Target, View, OBSERVE_SECONDS,
    TELESCOPE_MAX_FOV_DEG, TELESCOPE_MIN_FOV_DEG,
};
use crate::viewer::{galaxy_lines, system_lines, visible, FilterKind, Filters, Line};
use crate::{atlas, build_sky, BuiltSky, MissionSky, SKY_BRIGHTNESS, SKY_FACE_RES};

/// Camera order of the telescope's sky; its UI camera is one above.
pub const TELESCOPE_CAMERA_ORDER: isize = 100;
/// Render layer of the telescope's cameras (nothing else is on it, so the
/// opener's 3D scene doesn't show through).
pub const TELESCOPE_LAYER: usize = 29;
/// Right side panel width and top bar height, logical px.
pub const PANEL_W: f32 = 340.0;
pub const BAR_H: f32 = 40.0;
/// A click that moved less than this is a pick, not a drag (px).
const CLICK_SLOP_PX: f32 = 4.0;
/// Progress ring image size, px.
const RING_PX: usize = 64;
/// The placeholder jump: fade to black, then back, seconds each.
pub const JUMP_FADE_SECONDS: f32 = 0.4;

const TEXT: Color = Color::srgb(0.9, 0.92, 0.95);
const MUTED: Color = Color::srgb(0.5, 0.54, 0.62);
const HEAD: Color = Color::srgb(0.7, 0.82, 1.0);
const PANEL: Color = Color::srgb(0.05, 0.06, 0.08);
const BUTTON: Color = Color::srgb(0.16, 0.18, 0.22);
const ACTIVE: Color = Color::srgb(0.24, 0.44, 0.74);
const DISABLED: Color = Color::srgb(0.1, 0.11, 0.13);
const LABEL: Color = Color::srgba(0.82, 0.88, 1.0, 0.9);
const LABEL_SELECTED: Color = Color::srgb(1.0, 0.95, 0.6);
const RETICLE: Color = Color::srgba(0.7, 0.85, 1.0, 0.8);
const RETICLE_SELECTED: Color = Color::srgb(1.0, 0.9, 0.4);
const ROUTE: Color = Color::srgb(0.35, 1.0, 0.6);

/// Open the telescope at system `at`, optionally looking at and selecting
/// `focus`.
#[derive(Message, Clone, Debug)]
pub struct OpenTelescope {
    pub at: SystemId,
    pub focus: Option<Target>,
}

/// Close the telescope (Esc does the same).
#[derive(Message, Clone, Debug, Default)]
pub struct CloseTelescope;

/// An Observe finished: `target` is now at `level` in [`TelescopeChart`].
#[derive(Message, Clone, Debug)]
pub struct TelescopeObserved {
    pub target: Target,
    pub level: u8,
}

/// A tunnel was opened from the carrier's system: `link` is in
/// [`TelescopeChart`] and `cost` was taken from [`TelescopeWallet`]; the
/// opener stores both.
#[derive(Message, Clone, Debug)]
pub struct TelescopeTunnelOpened {
    pub link: Link,
    pub cost: Cost,
}

/// The carrier travelled along `route`: [`TelescopeChart`] arrived at each
/// of its systems; the opener stores it (its next mission's sky follows).
#[derive(Message, Clone, Debug)]
pub struct TelescopeTraveled {
    pub route: Route,
}

/// What the opener's player can spend on tunnels, and their wormhole engine
/// tier (plan § 4.2). Set before opening.
#[derive(Resource, Clone, Copy, Debug)]
pub struct TelescopeWallet {
    pub funds: Cost,
    pub tier: u8,
}

impl Default for TelescopeWallet {
    fn default() -> Self {
        TelescopeWallet {
            funds: Cost::default(),
            tier: DEFAULT_ENGINE_TIER,
        }
    }
}

/// What the telescope's buttons do, for scripted use.
#[derive(Message, Component, Clone, Debug)]
pub enum TelescopeCommand {
    Select(Option<Target>),
    Observe,
    ZoomIn,
    CloseZoom,
    /// Look along a world direction with this FOV (degrees).
    Look {
        dir: Vec3,
        fov_deg: f32,
    },
    Filter(FilterKind),
    ClearFilters,
    Close,
    /// Plot the route to the selection (shown until the selection changes).
    PlotRoute,
    /// Open a tunnel to the selection.
    OpenTunnel,
    /// Jump along the plotted route.
    Travel,
    /// A disabled button.
    Nothing,
}

/// The chart the telescope reads and observes into (the opener's copy).
#[derive(Resource, Clone, Debug)]
pub struct TelescopeChart(pub StarChart);

impl Default for TelescopeChart {
    fn default() -> Self {
        TelescopeChart(crate::home_chart())
    }
}

/// Where the telescope draws (`None`: the primary window). Tools rendering
/// offscreen set an image target.
#[derive(Resource, Clone, Debug, Default)]
pub struct TelescopeTarget(pub Option<RenderTarget>);

enum SkyState {
    Building(Task<Result<BuiltSky, String>>, Instant),
    Ready(Handle<Image>),
    Failed(String),
}

/// One open telescope.
pub struct Session {
    pub at: SystemId,
    pub yaw: f32,
    pub pitch: f32,
    pub fov_deg: f32,
    pub selected: Option<Target>,
    pub hover: Option<Target>,
    /// The target being observed and the seconds spent so far.
    pub observing: Option<(Target, f32)>,
    /// The zoom-in image of the selection is open.
    pub zoom: bool,
    pub filters: Filters,
    pub status: String,
    /// The plotted route (from here to the selection).
    pub route: Option<Route>,
    /// Open tunnel was pressed: opened in [`network`].
    want_tunnel: bool,
    /// Travel was pressed: the fade-out's seconds so far.
    pub jumping: Option<f32>,
    objects: Vec<SkyObject>,
    /// The chart's levels the objects were built from (galaxies at level 2
    /// add their systems).
    objects_for: Vec<GalaxyId>,
    shown: Option<BTreeSet<SystemId>>,
    shown_for: Option<Filters>,
    sky: SkyState,
    held: HashSet<KeyCode>,
    drag_from: Option<Vec2>,
    cameras: [Entity; 2],
    root: Entity,
    ring: Handle<Image>,
    ui_key: String,
    lines: Option<(Target, u8, Vec<Line>)>,
    zoom_image: Option<(ZoomKey, Handle<Image>)>,
}

impl Session {
    pub fn view(&self, size: Vec2) -> View {
        View {
            yaw: self.yaw,
            pitch: self.pitch,
            fov_deg: self.fov_deg,
            size,
        }
    }

    /// The sky cube is attached.
    pub fn sky_ready(&self) -> bool {
        matches!(self.sky, SkyState::Ready(_))
    }

    pub fn objects(&self) -> &[SkyObject] {
        &self.objects
    }

    fn is_shown(&self, t: Target) -> bool {
        match (t, &self.shown) {
            (Target::System(s), Some(set)) => set.contains(&s),
            _ => true,
        }
    }
}

/// The telescope's state: `None` while closed.
#[derive(Resource, Default)]
pub struct Telescope {
    pub session: Option<Session>,
    zoom_cache: Option<ZoomCache>,
    /// After a jump: seconds of fade-in left (over the new session).
    pub fade_in: Option<f32>,
}

impl Telescope {
    pub fn is_open(&self) -> bool {
        self.session.is_some()
    }
}

/// Run condition: the telescope is closed.
pub fn telescope_closed(t: Option<Res<Telescope>>) -> bool {
    t.is_none_or(|t| !t.is_open())
}

/// See the module docs.
pub struct TelescopePlugin;

impl Plugin for TelescopePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Telescope>()
            .init_resource::<TelescopeChart>()
            .init_resource::<TelescopeTarget>()
            .add_message::<OpenTelescope>()
            .add_message::<CloseTelescope>()
            .add_message::<TelescopeObserved>()
            .add_message::<TelescopeCommand>()
            .add_message::<TelescopeTunnelOpened>()
            .add_message::<TelescopeTraveled>()
            .init_resource::<TelescopeWallet>()
            .add_systems(
                PreUpdate,
                input
                    .after(InputSystems)
                    .after(UiSystems::Focus)
                    .run_if(|t: Res<Telescope>| t.is_open()),
            )
            .add_systems(
                Update,
                (
                    open_close, commands, network, poll_sky, tick, refresh, layout, rebuild_ui,
                )
                    .chain(),
            );
    }
}

/// Logical size of the telescope's target (window or image).
fn target_size(cams: &Query<&Camera, With<TelescopeUiCam>>, s: &Session) -> Option<Vec2> {
    cams.get(s.cameras[1]).ok()?.logical_target_size()
}

fn sky_size(full: Vec2) -> Vec2 {
    Vec2::new(full.x - PANEL_W, full.y - BAR_H).max(Vec2::splat(16.0))
}

#[derive(Component)]
struct TelescopeSkyCam;
#[derive(Component)]
struct TelescopeUiCam;
#[derive(Component)]
struct TelescopeRoot;

fn ring_image() -> Image {
    Image::new(
        Extent3d {
            width: RING_PX as u32,
            height: RING_PX as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; RING_PX * RING_PX * 4],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// The observe progress ring: a dim ring, lit clockwise from the top up to
/// `f` (0–1).
fn draw_ring(data: &mut [u8], f: f32) {
    let c = RING_PX as f32 * 0.5;
    for y in 0..RING_PX {
        for x in 0..RING_PX {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let r = (dx * dx + dy * dy).sqrt();
            let o = (y * RING_PX + x) * 4;
            if !(c - 7.0..=c - 1.0).contains(&r) {
                data[o..o + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            // angle from the top, clockwise, 0–1
            let a = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.0);
            let px = if a <= f {
                [255, 220, 90, 255]
            } else {
                [80, 90, 110, 160]
            };
            data[o..o + 4].copy_from_slice(&px);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn open_close(
    mut commands: Commands,
    mut open: MessageReader<OpenTelescope>,
    mut close: MessageReader<CloseTelescope>,
    mut t: ResMut<Telescope>,
    chart: Res<TelescopeChart>,
    target: Res<TelescopeTarget>,
    mission: Option<Res<MissionSky>>,
    mut images: ResMut<Assets<Image>>,
) {
    let closing = close.read().count() > 0;
    let request = open.read().last().cloned();
    if closing || request.is_some() {
        if let Some(s) = t.session.take() {
            for e in s.cameras.into_iter().chain([s.root]) {
                commands.entity(e).try_despawn();
            }
            images.remove(&s.ring);
            if let Some((_, z)) = s.zoom_image {
                images.remove(&z);
            }
        }
    }
    let Some(req) = request else {
        return;
    };
    let a = atlas();
    if a.star(req.at).is_none() {
        warn!("telescope: {:?} is not a star system", req.at);
        return;
    }
    let mut sky_cam = commands.spawn((
        TelescopeSkyCam,
        Camera3d::default(),
        Camera {
            order: TELESCOPE_CAMERA_ORDER,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        Hdr,
        Projection::Perspective(PerspectiveProjection {
            fov: 60f32.to_radians(),
            near: 0.1,
            far: 10.0,
            ..default()
        }),
        Transform::default(),
        RenderLayers::layer(TELESCOPE_LAYER),
    ));
    if let Some(rt) = &target.0 {
        sky_cam.insert(rt.clone());
    }
    let sky_cam = sky_cam.id();
    let mut ui_cam = commands.spawn((
        TelescopeUiCam,
        Camera2d,
        Camera {
            order: TELESCOPE_CAMERA_ORDER + 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Hdr,
        RenderLayers::layer(TELESCOPE_LAYER),
    ));
    if let Some(rt) = &target.0 {
        ui_cam.insert(rt.clone());
    }
    let ui_cam = ui_cam.id();
    let root = commands
        .spawn((
            TelescopeRoot,
            UiTargetCamera(ui_cam),
            GlobalZIndex(i32::MAX - 16),
            FocusPolicy::Block,
            Interaction::default(),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
        ))
        .id();
    let sky = match mission.as_ref().and_then(|m| m.ready()) {
        Some(r) if r.system == req.at && r.face_res == SKY_FACE_RES => {
            commands.entity(sky_cam).insert(skybox(&r.image));
            SkyState::Ready(r.image.clone())
        }
        _ => {
            let at = req.at;
            let task =
                AsyncComputeTaskPool::get().spawn(async move { build_sky(at, SKY_FACE_RES) });
            SkyState::Building(task, Instant::now())
        }
    };
    // Face the galactic centre, or the focus.
    let s = a.star(req.at).expect("checked");
    let centre = crate::sky::galactic_to_world([-s.pos[0], -s.pos[1], -s.pos[2]]);
    let mut session = Session {
        at: req.at,
        yaw: 0.0,
        pitch: 0.0,
        fov_deg: 60.0,
        selected: None,
        hover: None,
        observing: None,
        zoom: false,
        filters: Filters::default(),
        status: String::new(),
        route: None,
        want_tunnel: false,
        jumping: None,
        objects: sky_objects(a, &chart.0, req.at),
        objects_for: resolved(&chart.0),
        shown: None,
        shown_for: None,
        sky,
        held: HashSet::new(),
        drag_from: None,
        cameras: [sky_cam, ui_cam],
        root,
        ring: images.add(ring_image()),
        ui_key: String::new(),
        lines: None,
        zoom_image: None,
    };
    let v = View::looking(centre, session.fov_deg, Vec2::ONE);
    (session.yaw, session.pitch) = (v.yaw, v.pitch);
    if let Some(f) = req.focus {
        focus(&mut session, f);
    }
    info!("telescope open at {}", crate::designation(req.at));
    t.session = Some(session);
}

/// Galaxies observed to level 2 (their systems are targets).
fn resolved(chart: &StarChart) -> Vec<GalaxyId> {
    chart
        .galaxies_observed
        .iter()
        .filter(|(_, l)| **l >= 2)
        .map(|(g, _)| *g)
        .collect()
}

fn focus(s: &mut Session, t: Target) {
    if let Some(o) = s.objects.iter().find(|o| o.target == t) {
        let v = View::looking(o.dir, s.fov_deg, Vec2::ONE);
        (s.yaw, s.pitch) = (v.yaw, v.pitch);
    }
    select(s, Some(t));
}

fn select(s: &mut Session, t: Option<Target>) {
    if s.selected != t {
        s.observing = None;
        s.zoom = false;
        s.status.clear();
        s.route = None;
    }
    s.selected = t;
}

fn apply(
    s: &mut Session,
    cmd: TelescopeCommand,
    chart: &StarChart,
    close: &mut MessageWriter<CloseTelescope>,
) {
    let a = atlas();
    match cmd {
        TelescopeCommand::Select(t) => select(s, t),
        TelescopeCommand::Observe => {
            if let Some(t) = s.selected {
                match can_observe(a, chart, s.at, t) {
                    Ok(_) => s.observing = Some((t, 0.0)),
                    Err(r) => s.status = r.text(),
                }
            }
        }
        TelescopeCommand::ZoomIn => s.zoom = s.selected.is_some(),
        TelescopeCommand::CloseZoom => s.zoom = false,
        TelescopeCommand::Look { dir, fov_deg } => {
            let v = View::looking(dir, fov_deg, Vec2::ONE);
            (s.yaw, s.pitch, s.fov_deg) = (v.yaw, v.pitch, v.fov_deg);
        }
        TelescopeCommand::Filter(k) => s.filters.cycle(k),
        TelescopeCommand::ClearFilters => s.filters = Filters::default(),
        TelescopeCommand::Close => {
            close.write(CloseTelescope);
        }
        TelescopeCommand::PlotRoute => {
            if let Some(t) = s.selected {
                match route_button(a, chart, s.at, t) {
                    Ok(r) => {
                        s.status = format!("route: {}", route_text(&r));
                        s.route = Some(r);
                    }
                    Err(e) => s.status = format!("no route: {e}"),
                }
            }
        }
        TelescopeCommand::OpenTunnel => s.want_tunnel = s.selected.is_some(),
        TelescopeCommand::Travel => {
            if s.route.is_some() && s.jumping.is_none() {
                s.jumping = Some(0.0);
            }
        }
        TelescopeCommand::Nothing => {}
    }
}

/// Modal input (PreUpdate, after UI focus): buttons, Esc, look, zoom and
/// picking; then the keyboard and mouse are cleared for everyone else.
#[allow(clippy::too_many_arguments)]
fn input(
    mut t: ResMut<Telescope>,
    chart: Res<TelescopeChart>,
    buttons: Query<(&Interaction, &TelescopeCommand), Changed<Interaction>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut key_events: MessageReader<KeyboardInput>,
    mut mouse_events: MessageReader<MouseButtonInput>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut scroll: ResMut<AccumulatedMouseScroll>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_cams: Query<&Camera, With<TelescopeUiCam>>,
    time: Res<Time<Real>>,
    mut close: MessageWriter<CloseTelescope>,
) {
    let Some(s) = t.session.as_mut() else {
        return;
    };
    for (i, cmd) in &buttons {
        if *i == Interaction::Pressed {
            apply(s, cmd.clone(), &chart.0, &mut close);
        }
    }
    for e in key_events.read() {
        match e.state {
            ButtonState::Pressed => s.held.insert(e.key_code),
            ButtonState::Released => s.held.remove(&e.key_code),
        };
    }
    if keys.just_pressed(KeyCode::Escape) {
        if s.zoom {
            s.zoom = false;
        } else {
            close.write(CloseTelescope);
        }
    }
    // WASD / arrows turn at a rate that follows the zoom.
    let rate = s.fov_deg.to_radians() * 0.8 * time.delta_secs();
    let held = |k: &[KeyCode]| k.iter().any(|k| s.held.contains(k));
    let (mut dyaw, mut dpitch) = (0.0, 0.0);
    if held(&[KeyCode::KeyA, KeyCode::ArrowLeft]) {
        dyaw += rate;
    }
    if held(&[KeyCode::KeyD, KeyCode::ArrowRight]) {
        dyaw -= rate;
    }
    if held(&[KeyCode::KeyW, KeyCode::ArrowUp]) {
        dpitch += rate;
    }
    if held(&[KeyCode::KeyS, KeyCode::ArrowDown]) {
        dpitch -= rate;
    }
    let full = target_size(&ui_cams, s);
    let cursor = windows
        .single()
        .ok()
        .and_then(|w| w.cursor_position())
        .map(|p| p - Vec2::new(0.0, BAR_H));
    let in_sky = |p: Vec2, full: Vec2| {
        let sz = sky_size(full);
        p.x >= 0.0 && p.y >= 0.0 && p.x < sz.x && p.y < sz.y
    };
    let over_sky = match (cursor, full) {
        (Some(c), Some(f)) => in_sky(c, f) && !s.zoom,
        _ => false,
    };
    for e in mouse_events.read() {
        if e.button != MouseButton::Left {
            continue;
        }
        match e.state {
            ButtonState::Pressed if over_sky => s.drag_from = cursor,
            ButtonState::Pressed => {}
            ButtonState::Released => {
                if let (Some(from), Some(c), Some(f)) = (s.drag_from.take(), cursor, full) {
                    if from.distance(c) < CLICK_SLOP_PX && in_sky(c, f) {
                        let view = s.view(sky_size(f));
                        let p = pick(&s.objects, &view, c, |t| s.is_shown(t));
                        select(s, p);
                    }
                }
            }
        }
    }
    if s.drag_from.is_some() {
        let k = s.fov_deg.to_radians() / 600.0;
        dyaw += motion.delta.x * k;
        dpitch += motion.delta.y * k;
    }
    s.yaw += dyaw;
    s.pitch = (s.pitch + dpitch).clamp(-1.55, 1.55);
    if over_sky && scroll.delta.y != 0.0 {
        let step = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y * 0.1,
            MouseScrollUnit::Pixel => scroll.delta.y * 0.004,
        };
        s.fov_deg = (s.fov_deg * (1.0 - step)).clamp(TELESCOPE_MIN_FOV_DEG, TELESCOPE_MAX_FOV_DEG);
    }
    s.hover = match (cursor, full) {
        (Some(c), Some(f)) if over_sky => {
            let view = s.view(sky_size(f));
            pick(&s.objects, &view, c, |t| s.is_shown(t))
        }
        _ => None,
    };
    // Modal: nothing under the telescope sees this frame's input.
    keys.reset_all();
    mouse.reset_all();
    motion.delta = Vec2::ZERO;
    scroll.delta = Vec2::ZERO;
}

fn commands(
    mut t: ResMut<Telescope>,
    chart: Res<TelescopeChart>,
    mut cmds: MessageReader<TelescopeCommand>,
    mut close: MessageWriter<CloseTelescope>,
) {
    let Some(s) = t.session.as_mut() else {
        cmds.clear();
        return;
    };
    for c in cmds.read() {
        apply(s, c.clone(), &chart.0, &mut close);
    }
}

/// Opens the requested tunnel, and plays the jump: fade out, travel and
/// reopen at the destination, fade in.
#[allow(clippy::too_many_arguments)]
fn network(
    mut t: ResMut<Telescope>,
    mut chart: ResMut<TelescopeChart>,
    mut wallet: ResMut<TelescopeWallet>,
    time: Res<Time>,
    mut opened: MessageWriter<TelescopeTunnelOpened>,
    mut traveled: MessageWriter<TelescopeTraveled>,
    mut reopen: MessageWriter<OpenTelescope>,
) {
    let a = atlas();
    let dt = time.delta_secs();
    if let Some(f) = t.fade_in.as_mut() {
        *f -= dt;
        if *f <= 0.0 {
            t.fade_in = None;
        }
    }
    let Some(s) = t.session.as_mut() else {
        return;
    };
    if std::mem::take(&mut s.want_tunnel) {
        if let Some(tg) = s.selected {
            let w = *wallet;
            match tunnel_button(a, &chart.0, s.at, tg, w.tier, w.funds) {
                Ok(_) => {
                    let b = tg.system().expect("a tunnel target is a system");
                    match wormhole::open(a, &mut chart.0, s.at, b, w.tier, w.funds) {
                        Ok(cost) => {
                            wallet.funds = w.funds.minus(&cost);
                            s.status = format!("tunnel opened for {}", cost.text());
                            opened.write(TelescopeTunnelOpened {
                                link: Link::new(s.at, b).expect("two systems"),
                                cost,
                            });
                        }
                        Err(r) => s.status = format!("Open tunnel: {}", r.text()),
                    }
                }
                Err(e) => s.status = format!("Open tunnel: {e}"),
            }
        }
    }
    let Some(secs) = s.jumping.as_mut() else {
        return;
    };
    *secs += dt;
    if *secs < JUMP_FADE_SECONDS {
        return;
    }
    s.jumping = None;
    let Some(to) = s.route.take().map(|r| r.to()) else {
        return;
    };
    match wormhole::travel(a, &mut chart.0, to) {
        Ok(route) => {
            info!("telescope: travelled {}", route_text(&route));
            traveled.write(TelescopeTraveled { route });
            reopen.write(OpenTelescope {
                at: to,
                focus: None,
            });
            t.fade_in = Some(JUMP_FADE_SECONDS);
        }
        Err(e) => s.status = format!("Travel: {}", e.text()),
    }
}

/// How dark the jump's fade is now (0 = clear, 1 = black).
fn fade_alpha(t: &Telescope) -> f32 {
    let out = t
        .session
        .as_ref()
        .and_then(|s| s.jumping)
        .map(|x| x / JUMP_FADE_SECONDS);
    let back = t.fade_in.map(|x| x / JUMP_FADE_SECONDS);
    out.or(back).unwrap_or(0.0).clamp(0.0, 1.0)
}

fn poll_sky(mut commands: Commands, mut t: ResMut<Telescope>, mut images: ResMut<Assets<Image>>) {
    let Some(s) = t.session.as_mut() else {
        return;
    };
    let SkyState::Building(task, t0) = &mut s.sky else {
        return;
    };
    let Some(result) = check_ready(task) else {
        return;
    };
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    s.sky = match result {
        Ok(b) => {
            info!("telescope sky: {} | ready {ms:.0} ms after opening", b.info);
            SkyState::Ready(images.add(b.image))
        }
        Err(e) => {
            warn!("telescope sky failed: {e}");
            SkyState::Failed(e)
        }
    };
    if let SkyState::Ready(img) = &s.sky {
        commands.entity(s.cameras[0]).insert(skybox(img));
    }
}

fn skybox(image: &Handle<Image>) -> Skybox {
    Skybox {
        image: Some(image.clone()),
        brightness: SKY_BRIGHTNESS,
        rotation: Quat::IDENTITY,
    }
}

/// Observe progress; a finished one raises the level in the chart.
fn tick(
    mut t: ResMut<Telescope>,
    mut chart: ResMut<TelescopeChart>,
    time: Res<Time>,
    mut images: ResMut<Assets<Image>>,
    mut observed: MessageWriter<TelescopeObserved>,
) {
    let Some(s) = t.session.as_mut() else {
        return;
    };
    let Some((target, secs)) = s.observing.as_mut() else {
        return;
    };
    *secs += time.delta_secs();
    let f = (*secs / OBSERVE_SECONDS).min(1.0);
    if let Some(mut img) = images.get_mut(&s.ring) {
        if let Some(data) = img.data.as_mut() {
            draw_ring(data, f);
        }
    }
    if f < 1.0 {
        return;
    }
    let target = *target;
    s.observing = None;
    match observe(atlas(), &mut chart.0, s.at, target) {
        Ok(l) => {
            s.status = format!("observed: level {l}");
            observed.write(TelescopeObserved { target, level: l });
        }
        Err(r) => s.status = r.text(),
    }
}

/// Rebuild the target list when a galaxy reaches level 2, and the filter
/// matches when the filters or the chart change.
fn refresh(mut t: ResMut<Telescope>, chart: Res<TelescopeChart>) {
    let Some(s) = t.session.as_mut() else {
        return;
    };
    let a = atlas();
    let now = resolved(&chart.0);
    if now != s.objects_for {
        s.objects = sky_objects(a, &chart.0, s.at);
        s.objects_for = now;
        s.shown_for = None;
    }
    if s.shown_for != Some(s.filters) || chart.is_changed() {
        s.shown = filtered(a, &chart.0, &s.filters, &s.objects);
        s.shown_for = Some(s.filters);
    }
}

/// The sky camera follows the look and draws left of the panel, below the bar.
fn layout(
    t: Res<Telescope>,
    mut cams: Query<(&mut Transform, &mut Camera, &mut Projection), With<TelescopeSkyCam>>,
    ui_cams: Query<&Camera, (With<TelescopeUiCam>, Without<TelescopeSkyCam>)>,
) {
    let Some(s) = t.session.as_ref() else {
        return;
    };
    let Ok((mut tf, mut cam, mut proj)) = cams.get_mut(s.cameras[0]) else {
        return;
    };
    let Some(ui) = ui_cams.get(s.cameras[1]).ok() else {
        return;
    };
    let (Some(full), Some(scale)) = (ui.logical_target_size(), ui.target_scaling_factor()) else {
        return;
    };
    let size = sky_size(full);
    tf.rotation = s.view(size).rotation();
    if let Projection::Perspective(p) = proj.as_mut() {
        p.fov = s.fov_deg.to_radians();
    }
    cam.viewport = Some(Viewport {
        physical_position: (Vec2::new(0.0, BAR_H) * scale).as_uvec2(),
        physical_size: (size * scale).as_uvec2(),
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

fn button(
    p: &mut ChildSpawnerCommands,
    cmd: TelescopeCommand,
    label: impl Into<String>,
    bg: Color,
) {
    let color = if bg == DISABLED { MUTED } else { TEXT };
    p.spawn((
        Button,
        cmd,
        BackgroundColor(bg),
        Node {
            padding: UiRect::axes(Val::Px(7.0), Val::Px(2.0)),
            ..default()
        },
    ))
    .with_child(text(label, 12.0, color));
}

fn ring_node(centre: Vec2, r: f32, color: Color, width: f32) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(centre.x - r),
            top: Val::Px(centre.y - r),
            width: Val::Px(2.0 * r),
            height: Val::Px(2.0 * r),
            border: UiRect::all(Val::Px(width)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor::all(color),
        FocusPolicy::Pass,
    )
}

#[allow(clippy::too_many_arguments)]
fn rebuild_ui(
    mut commands: Commands,
    mut t: ResMut<Telescope>,
    chart: Res<TelescopeChart>,
    wallet: Res<TelescopeWallet>,
    ui_cams: Query<&Camera, With<TelescopeUiCam>>,
    mut images: ResMut<Assets<Image>>,
) {
    let a = atlas();
    let fade = fade_alpha(&t);
    let Telescope {
        session,
        zoom_cache,
        ..
    } = t.as_mut();
    let Some(s) = session.as_mut() else {
        return;
    };
    let Some(full) = target_size(&ui_cams, s) else {
        return;
    };
    let size = sky_size(full);
    let view = s.view(size);
    let observing = s
        .observing
        .map(|(t, secs)| (t, (secs / OBSERVE_SECONDS * 50.0) as u32));
    let key = format!(
        "{:.4} {:.4} {:.3} {size:?} {:?} {:?} {observing:?} {} {:?} {} {:?} {} {}",
        s.yaw,
        s.pitch,
        s.fov_deg,
        s.selected,
        s.hover,
        s.zoom,
        s.filters,
        s.status,
        s.shown.as_ref().map(|x| x.len()),
        chart.0.observed.len() + chart.0.galaxies_observed.len(),
        s.selected.map(|t| level(&chart.0, t)).unwrap_or(0),
    ) + &format!(
        " {:?} {} {:?} {:?} {}",
        s.route.as_ref().map(|r| r.systems.len()),
        chart.0.links.len(),
        chart.0.current,
        *wallet,
        (fade * 20.0) as u32
    ) + if s.sky_ready() { " ready" } else { "" };
    if key == s.ui_key {
        return;
    }
    s.ui_key = key;
    commands.entity(s.root).despawn_children();

    // ---- labels and reticles over the sky
    let mut pinned = Vec::new();
    pinned.extend(s.selected);
    pinned.extend(s.hover);
    let placed = labels(
        &s.objects,
        &view,
        |t| label_text(a, &chart.0, t),
        |t| s.is_shown(t),
        &pinned,
        s.shown.is_some(),
    );
    let reticle = |tg: Target| -> Option<(Vec2, f32)> {
        let o = s.objects.iter().find(|o| o.target == tg)?;
        let c = view.project(o.dir)?;
        let r = match galaxy_ellipse(&view, o) {
            Some((_, a, b)) => a.length().max(b.length()).clamp(14.0, 200.0),
            None => 14.0,
        };
        Some((c, r))
    };
    let root = s.root;
    let ring = s.ring.clone();
    commands.entity(root).with_children(|p| {
        // the sky area (clipped, so nothing draws under the panel)
        p.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(BAR_H),
                width: Val::Px(size.x),
                height: Val::Px(size.y),
                overflow: Overflow::clip(),
                ..default()
            },
            FocusPolicy::Pass,
        ))
        .with_children(|sky| {
            for l in &placed {
                let selected = Some(l.target) == s.selected;
                sky.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(l.anchor.x - 1.5),
                        top: Val::Px(l.anchor.y - 1.5),
                        width: Val::Px(3.0),
                        height: Val::Px(3.0),
                        ..default()
                    },
                    BackgroundColor(LABEL),
                ));
                sky.spawn((
                    text(
                        l.text.clone(),
                        11.0,
                        if selected { LABEL_SELECTED } else { LABEL },
                    ),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(l.pos.x),
                        top: Val::Px(l.pos.y),
                        ..default()
                    },
                ));
            }
            if let Some((c, r)) = s.hover.filter(|h| Some(*h) != s.selected).and_then(reticle) {
                sky.spawn(ring_node(c, r, RETICLE, 1.5));
            }
            // the plotted route's stops (placeholder; Art designs the look)
            for id in s.route.iter().flat_map(|r| r.systems.iter().skip(1)) {
                if let Some((c, r)) = reticle(Target::System(*id)) {
                    sky.spawn(ring_node(c, r + 9.0, ROUTE, 1.5));
                }
            }
            if let Some((c, r)) = s.selected.and_then(reticle) {
                sky.spawn(ring_node(c, r + 4.0, RETICLE_SELECTED, 2.0));
                if s.observing.is_some() {
                    let rr = r + 16.0;
                    sky.spawn((
                        ImageNode::new(ring.clone()),
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(c.x - rr),
                            top: Val::Px(c.y - rr),
                            width: Val::Px(2.0 * rr),
                            height: Val::Px(2.0 * rr),
                            ..default()
                        },
                    ));
                }
            }
        });

        // ---- top bar: where, FOV, filters, close
        p.spawn((
            BackgroundColor(PANEL),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Px(full.x),
                height: Val::Px(BAR_H),
                align_items: AlignItems::Center,
                column_gap: Val::Px(4.0),
                padding: UiRect::horizontal(Val::Px(8.0)),
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .with_children(|bar| {
            bar.spawn(text(
                format!(
                    "Telescope at {}   FOV {:.1} deg   labels +{:.1} mag   ",
                    crate::designation(s.at),
                    s.fov_deg,
                    view.label_gain()
                ),
                13.0,
                TEXT,
            ));
            for k in FilterKind::ALL {
                let i = s.filters.get(k);
                button(
                    bar,
                    TelescopeCommand::Filter(k),
                    format!("{}: {}", k.name(), k.label(i)),
                    if i != 0 { ACTIVE } else { BUTTON },
                );
            }
            if !s.filters.is_empty() {
                button(bar, TelescopeCommand::ClearFilters, "clear", BUTTON);
            }
        });

        // ---- side panel
        p.spawn((
            BackgroundColor(PANEL),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(full.x - PANEL_W),
                top: Val::Px(BAR_H),
                width: Val::Px(PANEL_W),
                height: Val::Px(size.y),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(10.0)),
                row_gap: Val::Px(3.0),
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .with_children(|panel| {
            let Some(tg) = s.selected else {
                panel.spawn(text("No target", 18.0, TEXT));
                panel.spawn(text(
                    format!(
                        "{} targets in view range{}.\nClick a star or a galaxy.",
                        s.objects.len(),
                        s.shown
                            .as_ref()
                            .map(|x| format!(", {} systems match the filters", x.len()))
                            .unwrap_or_default()
                    ),
                    12.0,
                    MUTED,
                ));
                hints(panel);
                return;
            };
            let lv = level(&chart.0, tg);
            let cap = range_cap(a, s.at, tg);
            let lines = match &s.lines {
                Some((t0, l0, lines)) if *t0 == tg && *l0 == lv => lines.clone(),
                _ => {
                    let lines = match tg {
                        Target::System(id) => system_lines(a, id).unwrap_or_default(),
                        Target::Galaxy(g) => galaxy_lines(a, g),
                    };
                    s.lines = Some((tg, lv, lines.clone()));
                    lines
                }
            };
            panel.spawn(text(label_text(a, &chart.0, tg), 18.0, TEXT));
            let dist = s
                .objects
                .iter()
                .find(|o| o.target == tg)
                .map(|o| crate::viewer::fmt_pc(o.dist_pc))
                .unwrap_or_default();
            let visited = tg.system().is_some_and(|id| chart.0.is_visited(id));
            panel.spawn(text(
                format!(
                    "level {lv}/{MAX_LEVEL} (range allows {cap}){}{}",
                    if visited { ", visited" } else { "" },
                    if lv >= 1 {
                        format!(", {dist} away")
                    } else {
                        String::new()
                    }
                ),
                12.0,
                MUTED,
            ));
            for l in visible(&lines, lv, false).iter().skip(1) {
                panel.spawn(text(
                    l.text.clone(),
                    if l.head { 13.5 } else { 12.0 },
                    if l.head { HEAD } else { TEXT },
                ));
            }
            panel.spawn(Node {
                height: Val::Px(8.0),
                ..default()
            });
            panel
                .spawn(Node {
                    column_gap: Val::Px(5.0),
                    row_gap: Val::Px(5.0),
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|row| {
                    match s.observing {
                        Some((_, secs)) => {
                            row.spawn((
                                ImageNode::new(ring.clone()),
                                Node {
                                    width: Val::Px(26.0),
                                    height: Val::Px(26.0),
                                    ..default()
                                },
                            ));
                            row.spawn(text(
                                format!("Observing... {:.0}%", secs / OBSERVE_SECONDS * 100.0),
                                12.0,
                                TEXT,
                            ));
                        }
                        None => match can_observe(a, &chart.0, s.at, tg) {
                            Ok(next) => button(
                                row,
                                TelescopeCommand::Observe,
                                format!("Observe (to level {next})"),
                                ACTIVE,
                            ),
                            Err(r) => button(
                                row,
                                TelescopeCommand::Nothing,
                                format!("Observe: {}", r.text()),
                                DISABLED,
                            ),
                        },
                    }
                    button(row, TelescopeCommand::ZoomIn, "Zoom-in", BUTTON);
                    button(row, TelescopeCommand::Select(None), "Deselect", BUTTON);
                });
            if tg.system().is_some() {
                panel.spawn(text("Wormholes", 13.5, HEAD));
                panel
                    .spawn(Node {
                        row_gap: Val::Px(5.0),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Stretch,
                        width: Val::Percent(100.0),
                        ..default()
                    })
                    .with_children(|col| {
                        match route_button(a, &chart.0, s.at, tg) {
                            Ok(r) => button(
                                col,
                                TelescopeCommand::PlotRoute,
                                format!("Plot route ({} jumps)", r.hops()),
                                ACTIVE,
                            ),
                            Err(e) => button(
                                col,
                                TelescopeCommand::Nothing,
                                format!("Plot route: {e}"),
                                DISABLED,
                            ),
                        }
                        match tunnel_button(a, &chart.0, s.at, tg, wallet.tier, wallet.funds) {
                            Ok(c) => button(
                                col,
                                TelescopeCommand::OpenTunnel,
                                format!("Open tunnel ({})", c.text()),
                                ACTIVE,
                            ),
                            Err(e) => button(
                                col,
                                TelescopeCommand::Nothing,
                                format!("Open tunnel: {e}"),
                                DISABLED,
                            ),
                        }
                        match &s.route {
                            Some(r) => button(
                                col,
                                TelescopeCommand::Travel,
                                format!("Travel to {}", crate::designation(r.to())),
                                ACTIVE,
                            ),
                            None => button(
                                col,
                                TelescopeCommand::Nothing,
                                "Travel: plot a route first",
                                DISABLED,
                            ),
                        }
                    });
                let funds = if wallet.funds == Cost::UNLIMITED {
                    "unlimited funds".to_string()
                } else {
                    wallet.funds.text()
                };
                panel.spawn(text(
                    format!("engine tier {}, {funds}", wallet.tier),
                    11.0,
                    MUTED,
                ));
            }
            if !s.status.is_empty() {
                panel.spawn(text(s.status.clone(), 12.0, HEAD));
            }
            hints(panel);
        });

        // ---- sky status
        let sky_line = match &s.sky {
            SkyState::Building(..) => Some("Building the sky...".to_string()),
            SkyState::Failed(e) => Some(format!("Sky failed: {e}")),
            SkyState::Ready(_) => None,
        };
        if let Some(line) = sky_line {
            p.spawn((
                text(line, 14.0, MUTED),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(12.0),
                    top: Val::Px(BAR_H + 10.0),
                    ..default()
                },
            ));
        }

        // ---- the jump's fade (placeholder transition)
        if fade > 0.0 {
            p.spawn((
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, fade)),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    width: Val::Px(full.x),
                    height: Val::Px(full.y),
                    ..default()
                },
                ZIndex(10),
            ));
        }

        // ---- zoom-in pop-out
        if let (true, Some(tg)) = (s.zoom, s.selected) {
            let lv = level(&chart.0, tg);
            let key = match tg {
                Target::System(id) => ZoomKey::system(id, lv, ZOOM_RES),
                Target::Galaxy(g) => ZoomKey::galaxy(g, lv, ZOOM_RES),
            };
            let cached = s
                .zoom_image
                .as_ref()
                .filter(|(k, _)| *k == key)
                .map(|(_, h)| h.clone());
            let img = cached.or_else(|| {
                let cache = zoom_cache.get_or_insert_with(ZoomCache::with_default_disk);
                let z = cache.get(a, &key)?;
                let mut image = Image::new(
                    Extent3d {
                        width: z.size as u32,
                        height: z.size as u32,
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    z.rgba.clone(),
                    TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::RENDER_WORLD,
                );
                image.sampler = bevy::image::ImageSampler::linear();
                let h = images.add(image);
                if let Some((_, old)) = s.zoom_image.replace((key, h.clone())) {
                    images.remove(&old);
                }
                Some(h)
            });
            let side = (size.y - 80.0).clamp(128.0, ZOOM_RES as f32);
            p.spawn((
                BackgroundColor(PANEL),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px((size.x - side) * 0.5 - 10.0),
                    top: Val::Px(BAR_H + (size.y - side) * 0.5 - 30.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(10.0)),
                    row_gap: Val::Px(6.0),
                    ..default()
                },
            ))
            .with_children(|z| {
                z.spawn(Node {
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|r| {
                    r.spawn(text(
                        format!("Zoom-in: {} at level {lv}", label_text(a, &chart.0, tg)),
                        14.0,
                        TEXT,
                    ));
                    button(r, TelescopeCommand::CloseZoom, "Close (Esc)", BUTTON);
                });
                match img {
                    Some(h) => {
                        z.spawn((
                            ImageNode::new(h),
                            Node {
                                width: Val::Px(side),
                                height: Val::Px(side),
                                ..default()
                            },
                        ));
                    }
                    None => {
                        z.spawn(text("no image", 12.0, MUTED));
                    }
                }
            });
        }
    });
}

fn hints(panel: &mut ChildSpawnerCommands) {
    panel.spawn((
        text(
            "Drag or WASD: look | wheel: zoom\nClick: pick | Esc: close",
            11.0,
            MUTED,
        ),
        Node {
            margin: UiRect::top(Val::Px(10.0)),
            ..default()
        },
    ));
}
