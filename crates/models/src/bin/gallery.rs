//! The model gallery (TAKOAI-191): every battle model from
//! `catalogue.toml`, grouped by category, on a turntable. No game, no sim.
//!
//!     cargo run -p oni-models --bin gallery [-- options]
//!
//! Sidebar: the categories in catalogue order (empty ones say "planned");
//! click a model (or a category name for its first model). Drag in the view
//! to orbit, wheel to zoom. The bar below switches auto-rotate, the
//! background (neutral grey or the battle's dark sky), the hit sphere, the
//! line-up (the whole category side by side at true scale), the clip speed
//! (1× / 0.5×) and loop / once, plays a clip from the model's list, and for
//! the mechs picks the player tint. The panel on the right is the
//! catalogue entry, the `.glb`'s measurements and its contract result.
//!
//! Keys: ↑/↓ model, R rotate, B background, H hit sphere, L line-up,
//! S speed, O loop/once, Space replay, T tint, 0–9 clip (0: rest pose).
//!
//! Options: `--model ID` (or its short name, e.g. `lancer`), `--clip NAME`,
//! `--sky`, `--hit-sphere`, `--lineup`, `--no-rotate`, `--tint 1-4`,
//! `--offscreen OUT.png [--frames N]`: render one still into a 1280×720
//! image with no window (no focus change, works with the screen locked)
//! and quit.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use bevy::app::ScheduleRunnerPlugin;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Hdr, RenderTarget, Viewport};
use bevy::gltf::GltfMaterialName;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PrimaryWindow, WindowResolution};
use bevy::world_serialization::WorldInstanceReady;

use oni_models::placeholder::{
    placeholder, register_asset_source, tinted, MODEL_FACING, PLAYER_TINTS,
};
use oni_models::{catalogue, contract, glb, ModelEntry};

const SIZE: UVec2 = UVec2::new(1280, 720);
const SIDEBAR_W: f32 = 250.0;
const INFO_W: f32 = 340.0;
const BAR_H: f32 = 104.0;
/// Gap between models in the line-up, metres.
const LINEUP_GAP: f32 = 1.5;
const SPIN_RAD_PER_S: f32 = 0.6;
/// Layer the UI camera draws (nothing in the scene is on it), so the 3D
/// gizmos only show in the 3D view.
const UI_LAYER: usize = 31;

const TEXT: Color = Color::srgb(0.9, 0.92, 0.95);
const MUTED: Color = Color::srgb(0.58, 0.62, 0.7);
const PANEL: Color = Color::srgba(0.06, 0.07, 0.09, 0.9);
const BUTTON: Color = Color::srgb(0.16, 0.18, 0.22);
const ACTIVE: Color = Color::srgb(0.24, 0.44, 0.74);
const PASS: Color = Color::srgb(0.45, 0.9, 0.5);
const FAIL: Color = Color::srgb(1.0, 0.45, 0.4);
const GREY_BG: Color = Color::srgb(0.36, 0.37, 0.39);
const SKY_BG: Color = Color::srgb(0.01, 0.01, 0.025);

#[derive(Clone, Debug, Default)]
struct Args {
    model: Option<String>,
    clip: Option<String>,
    sky: bool,
    hit_sphere: bool,
    lineup: bool,
    no_rotate: bool,
    tint: usize,
    offscreen: Option<PathBuf>,
    frames: u32,
}

fn usage(msg: &str) -> ! {
    eprintln!("{msg}\nusage: gallery [--model ID] [--clip NAME] [--sky] [--hit-sphere] [--lineup] [--no-rotate] [--tint 1-4] [--offscreen OUT.png [--frames N]]");
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut a = Args {
        frames: 150,
        ..Args::default()
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .unwrap_or_else(|| usage(&format!("{arg} needs a value")))
        };
        match arg.as_str() {
            "--model" => a.model = Some(value()),
            "--clip" => a.clip = Some(value()),
            "--sky" => a.sky = true,
            "--hit-sphere" => a.hit_sphere = true,
            "--lineup" => a.lineup = true,
            "--no-rotate" => a.no_rotate = true,
            "--tint" => {
                a.tint = value()
                    .parse::<usize>()
                    .ok()
                    .filter(|t| (1..=PLAYER_TINTS.len()).contains(t))
                    .unwrap_or_else(|| usage("--tint takes 1-4"))
                    - 1
            }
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

/// The index of the model `--model` names (full ID or the last segment).
fn find_model(name: &str) -> Option<usize> {
    catalogue()
        .models
        .iter()
        .position(|m| m.id == name || m.id.rsplit('.').next() == Some(name))
}

fn main() {
    let args = parse_args();
    let mut gallery = Gallery {
        selected: 0,
        lineup: args.lineup,
        auto_rotate: !args.no_rotate,
        sky: args.sky,
        hit_sphere: args.hit_sphere,
        clip: Some(oni_models::IDLE_CLIP.into()),
        looping: true,
        half_speed: false,
        tint: args.tint,
        replay: 0,
    };
    if let Some(name) = &args.model {
        gallery.selected = find_model(name).unwrap_or_else(|| usage(&format!("no model {name}")));
    }
    if let Some(clip) = &args.clip {
        gallery.clip = (clip != "rest").then(|| clip.clone());
    }

    let mut app = App::new();
    register_asset_source(&mut app);
    let window = Window {
        title: "Oni Spacewar — model gallery".into(),
        resolution: WindowResolution::new(SIZE.x, SIZE.y),
        ..default()
    };
    if let Some(out) = &args.offscreen {
        // Like the client's `--offscreen` (TAKOAI-177): no winit, so no
        // window and no focus change; the cameras render into an image.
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
    app.insert_resource(gallery)
        .init_resource::<Orbit>()
        .init_resource::<Infos>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                clicks,
                keys,
                show_models,
                rebuild_ui,
                apply_rigs,
                spin,
                orbit,
                background,
                hit_spheres,
            )
                .chain(),
        )
        .add_observer(model_ready)
        .run();
}

// ------------------------------------------------------------------ state

#[derive(Resource, Clone, Debug, PartialEq)]
struct Gallery {
    /// Index into `catalogue().models`.
    selected: usize,
    lineup: bool,
    auto_rotate: bool,
    sky: bool,
    hit_sphere: bool,
    /// The clip to play (`None`: the rest pose).
    clip: Option<String>,
    looping: bool,
    half_speed: bool,
    /// Index into `PLAYER_TINTS`.
    tint: usize,
    /// Bumped to restart the clip.
    replay: u32,
}

impl Gallery {
    fn entry(&self) -> &'static ModelEntry {
        &catalogue().models[self.selected]
    }

    /// The models on show: the selected one, or its whole category.
    fn shown(&self) -> Vec<usize> {
        let cat = &self.entry().category;
        if self.lineup {
            (0..catalogue().models.len())
                .filter(|&i| catalogue().models[i].category == *cat)
                .collect()
        } else {
            vec![self.selected]
        }
    }

    /// The clips of the models on show (union, catalogue order).
    fn clips(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for i in self.shown() {
            for c in &catalogue().models[i].clips {
                if !out.contains(c) {
                    out.push(c.clone());
                }
            }
        }
        out
    }

    fn tinted(&self) -> bool {
        self.shown().iter().any(|&i| catalogue().models[i].tint)
    }
}

#[derive(Resource)]
struct Orbit {
    yaw: f32,
    pitch: f32,
    /// Distance from the target, metres.
    dist: f32,
    target: Vec3,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            yaw: 0.6,
            pitch: 0.3,
            dist: 10.0,
            target: Vec3::ZERO,
        }
    }
}

/// The info panel's lines per model, computed once.
#[derive(Resource, Default)]
struct Infos(HashMap<usize, Vec<(String, Color)>>);

#[derive(Resource)]
struct Offscreen {
    image: Handle<Image>,
    out: PathBuf,
    frames: u32,
}

/// A model on the turntable.
#[derive(Component)]
struct Shown {
    entry: usize,
    /// Rotation from the turntable's frame to how the asset is authored.
    base: Quat,
    /// The model's clips in its animation graph.
    graph: Option<ClipGraph>,
}

/// A model's animation graph and the node of each clip.
type ClipGraph = (Handle<AnimationGraph>, Vec<(String, AnimationNodeIndex)>);
/// Shipped models whose scene hasn't spawned yet.
type Loading = (With<Shown>, With<WorldAssetRoot>, Without<Rig>);

/// A shipped model's spawned scene: its animation player and the parts
/// drawn with the `primary` material (tinted for the mechs).
#[derive(Component, Default)]
struct Rig {
    player: Option<Entity>,
    primary: Vec<Entity>,
    base: Option<StandardMaterial>,
    anim: Option<(Option<String>, bool, bool, u32)>,
    tint: Option<usize>,
}

#[derive(Component)]
struct MainCam;
#[derive(Component)]
struct UiRoot;
#[derive(Component)]
struct Star;

#[derive(Component, Clone, Debug)]
enum Action {
    Select(usize),
    Rotate,
    Background,
    HitSphere,
    Lineup,
    Speed,
    Loop,
    Clip(Option<String>),
    Tint(usize),
}

// ------------------------------------------------------------------ setup

fn setup(
    mut commands: Commands,
    offscreen: Option<Res<Offscreen>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let target = offscreen
        .as_ref()
        .map(|o| RenderTarget::Image(o.image.clone().into()));
    let mut cam = commands.spawn((
        MainCam,
        Camera3d::default(),
        Hdr,
        Bloom::NATURAL,
        Projection::Perspective(PerspectiveProjection {
            fov: 0.7,
            near: 0.05,
            far: 5000.0,
            ..default()
        }),
        Transform::from_xyz(0.0, 3.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    if let Some(t) = &target {
        cam.insert((t.clone(), bevy::camera::ShadowLodOrigin));
    }
    let mut ui = commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        IsDefaultUiCamera,
        // Cameras sharing a target must agree on HDR: a plain UI camera
        // over the HDR 3D view left the view magenta offscreen.
        Hdr,
        RenderLayers::layer(UI_LAYER),
    ));
    if let Some(t) = target {
        ui.insert(t);
    }
    commands.spawn((
        DirectionalLight {
            illuminance: 4000.0,
            ..default()
        },
        Transform::from_xyz(1.0, 2.0, 1.5).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // The battle sky's stars: a fixed scatter far away (view only).
    let star = meshes.add(Sphere::new(1.2).mesh().ico(0).unwrap());
    let white = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        emissive: LinearRgba::rgb(4.0, 4.0, 5.0),
        unlit: true,
        ..default()
    });
    let mut seed: u32 = 0x9e37_79b9;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    for _ in 0..700 {
        let (u, v) = (next() * 2.0 - 1.0, next() * std::f32::consts::TAU);
        let r = (1.0 - u * u).sqrt();
        let dir = Vec3::new(r * v.cos(), u, r * v.sin());
        commands.spawn((
            Star,
            Mesh3d(star.clone()),
            MeshMaterial3d(white.clone()),
            Transform::from_translation(dir * 1500.0).with_scale(Vec3::splat(0.3 + next())),
            Visibility::Hidden,
        ));
    }
}

// ------------------------------------------------------------------ input

fn clicks(clicked: Query<(&Interaction, &Action), Changed<Interaction>>, mut g: ResMut<Gallery>) {
    for (_, action) in clicked.iter().filter(|(i, _)| **i == Interaction::Pressed) {
        act(&mut g, action.clone());
    }
}

fn act(g: &mut Gallery, action: Action) {
    match action {
        Action::Select(i) => g.selected = i,
        Action::Rotate => g.auto_rotate ^= true,
        Action::Background => g.sky ^= true,
        Action::HitSphere => g.hit_sphere ^= true,
        Action::Lineup => g.lineup ^= true,
        Action::Speed => g.half_speed ^= true,
        Action::Loop => g.looping ^= true,
        Action::Clip(c) => {
            g.clip = c;
            g.replay += 1;
        }
        Action::Tint(t) => g.tint = t,
    }
}

fn keys(input: Res<ButtonInput<KeyCode>>, mut g: ResMut<Gallery>) {
    let n = catalogue().models.len();
    for key in input.get_just_pressed() {
        let action = match key {
            KeyCode::ArrowDown => Action::Select((g.selected + 1) % n),
            KeyCode::ArrowUp => Action::Select((g.selected + n - 1) % n),
            KeyCode::KeyR => Action::Rotate,
            KeyCode::KeyB => Action::Background,
            KeyCode::KeyH => Action::HitSphere,
            KeyCode::KeyL => Action::Lineup,
            KeyCode::KeyS => Action::Speed,
            KeyCode::KeyO => Action::Loop,
            KeyCode::KeyT => Action::Tint((g.tint + 1) % PLAYER_TINTS.len()),
            KeyCode::Space => Action::Clip(g.clip.clone()),
            KeyCode::Digit0 => Action::Clip(None),
            k => {
                let digits = [
                    KeyCode::Digit1,
                    KeyCode::Digit2,
                    KeyCode::Digit3,
                    KeyCode::Digit4,
                    KeyCode::Digit5,
                    KeyCode::Digit6,
                    KeyCode::Digit7,
                    KeyCode::Digit8,
                    KeyCode::Digit9,
                ];
                match digits.iter().position(|d| d == k) {
                    Some(i) => match g.clips().get(i) {
                        Some(c) => Action::Clip(Some(c.clone())),
                        None => continue,
                    },
                    None => continue,
                }
            }
        };
        act(&mut g, action);
    }
}

/// Drag in the 3D view to orbit, wheel to zoom.
fn orbit(
    mut orbit: ResMut<Orbit>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cams: Query<(&mut Transform, &mut Camera), With<MainCam>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let in_view = window.cursor_position().is_some_and(|p| {
        p.x > SIDEBAR_W && p.x < window.width() - INFO_W && p.y < window.height() - BAR_H
    });
    if in_view && buttons.pressed(MouseButton::Left) {
        orbit.yaw -= motion.delta.x * 0.008;
        orbit.pitch = (orbit.pitch + motion.delta.y * 0.008).clamp(-1.5, 1.5);
    }
    if in_view && scroll.delta.y != 0.0 {
        let step = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y * 0.1,
            MouseScrollUnit::Pixel => scroll.delta.y * 0.004,
        };
        orbit.dist = (orbit.dist * (1.0 - step)).clamp(0.5, 2000.0);
    }
    let Ok((mut tf, mut cam)) = cams.single_mut() else {
        return;
    };
    let dir = Vec3::new(
        orbit.pitch.cos() * orbit.yaw.sin(),
        orbit.pitch.sin(),
        orbit.pitch.cos() * orbit.yaw.cos(),
    );
    *tf = Transform::from_translation(orbit.target + dir * orbit.dist)
        .looking_at(orbit.target, Vec3::Y);
    // The 3D view is the area between the sidebar, the info panel and the
    // control bar (physical pixels).
    let s = window.scale_factor();
    let (w, h) = (window.width(), window.height());
    let size = Vec2::new(w - SIDEBAR_W - INFO_W, h - BAR_H).max(Vec2::splat(16.0));
    cam.viewport = Some(Viewport {
        physical_position: (Vec2::new(SIDEBAR_W, 0.0) * s).as_uvec2(),
        physical_size: (size * s).as_uvec2(),
        ..default()
    });
}

// ------------------------------------------------------------------ scene

/// Draw size of an entry (hit radius, else the placeholder's).
fn radius(m: &ModelEntry) -> f32 {
    m.hit_radius.unwrap_or(1.0).max(0.3)
}

/// (Re)spawns the models on show when the selection or line-up changes.
#[allow(clippy::too_many_arguments)]
fn show_models(
    mut commands: Commands,
    g: Res<Gallery>,
    mut last: Local<Option<Vec<usize>>>,
    old: Query<Entity, With<Shown>>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut orbit: ResMut<Orbit>,
) {
    let shown = g.shown();
    if last.as_ref() == Some(&shown) {
        return;
    }
    *last = Some(shown.clone());
    for e in &old {
        commands.entity(e).despawn();
    }
    let models = &catalogue().models;
    let width: f32 = shown.iter().map(|&i| radius(&models[i]) * 2.0).sum::<f32>()
        + LINEUP_GAP * (shown.len().saturating_sub(1)) as f32;
    let mut x = -width * 0.5;
    let mut tallest = 0.0f32;
    for &i in &shown {
        let m = &models[i];
        let r = radius(m);
        tallest = tallest.max(r);
        let at = Transform::from_xyz(x + r, 0.0, 0.0);
        x += r * 2.0 + LINEUP_GAP;
        match oni_models::asset_path(&m.id).zip(oni_models::read(&m.id)) {
            Some((path, bytes)) => {
                let found: Vec<(String, usize)> = m
                    .clips
                    .iter()
                    .filter_map(|c| glb::clip_index(&bytes, c).map(|k| (c.clone(), k)))
                    .collect();
                let graph = (!found.is_empty()).then(|| {
                    let (graph, nodes) = AnimationGraph::from_clips(found.iter().map(|(_, k)| {
                        server.load(GltfAssetLabel::Animation(*k).from_asset(path.clone()))
                    }));
                    (
                        graphs.add(graph),
                        found.iter().map(|(n, _)| n.clone()).zip(nodes).collect(),
                    )
                });
                // glTF +Z is the model's front: facing the camera as
                // authored (the game turns it by MODEL_FACING to -Z).
                commands.spawn((
                    Shown {
                        entry: i,
                        base: Quat::IDENTITY,
                        graph,
                    },
                    WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
                    at,
                ));
            }
            None => {
                let p = placeholder(&m.id);
                commands.spawn((
                    Shown {
                        entry: i,
                        // The game's placeholder facing, then turned to
                        // face the camera like a model.
                        base: MODEL_FACING * p.facing(),
                        graph: None,
                    },
                    Mesh3d(meshes.add(p.mesh())),
                    MeshMaterial3d(mats.add(p.material_for(&m.id))),
                    at.with_rotation(MODEL_FACING * p.facing()),
                ));
            }
        }
    }
    orbit.target = Vec3::ZERO;
    orbit.dist = if shown.len() > 1 {
        width * 0.95 + tallest * 2.0 + 4.0
    } else {
        tallest * 3.6 + 1.5
    };
}

/// A shipped model's scene has spawned: hook up its clips and find the
/// parts to tint.
fn model_ready(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    shown: Query<&Shown>,
    children: Query<&Children>,
    players: Query<(), With<AnimationPlayer>>,
    names: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mats: Res<Assets<StandardMaterial>>,
) {
    let root = ready.entity;
    let Ok(s) = shown.get(root) else {
        return;
    };
    let mut rig = Rig::default();
    for child in children.iter_descendants(root) {
        if rig.player.is_none() && players.contains(child) {
            rig.player = Some(child);
            if let Some((graph, _)) = &s.graph {
                commands
                    .entity(child)
                    .insert(AnimationGraphHandle(graph.clone()));
            }
        }
        if let Ok((name, mat)) = names.get(child) {
            if name.0 == "primary" {
                rig.primary.push(child);
                if rig.base.is_none() {
                    rig.base = mats.get(&mat.0).cloned();
                }
            }
        }
    }
    commands.entity(root).insert(rig);
}

/// Plays the chosen clip and applies the tint on every rig whose state
/// differs from the gallery's.
fn apply_rigs(
    mut commands: Commands,
    g: Res<Gallery>,
    mut rigs: Query<(&Shown, &mut Rig)>,
    mut players: Query<&mut AnimationPlayer>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let anim = (g.clip.clone(), g.looping, g.half_speed, g.replay);
    for (s, mut rig) in &mut rigs {
        if rig.anim.as_ref() != Some(&anim) {
            rig.anim = Some(anim.clone());
            if let Some(mut player) = rig.player.and_then(|p| players.get_mut(p).ok()) {
                player.stop_all();
                let node = s.graph.as_ref().and_then(|(_, nodes)| {
                    nodes
                        .iter()
                        .find(|(n, _)| Some(n) == g.clip.as_ref())
                        .map(|&(_, i)| i)
                });
                if let Some(node) = node {
                    let a = player.play(node);
                    a.set_speed(if g.half_speed { 0.5 } else { 1.0 });
                    if g.looping {
                        a.repeat();
                    }
                }
            }
        }
        let tint = catalogue().models[s.entry].tint.then_some(g.tint);
        if tint.is_some() && rig.tint != tint {
            rig.tint = tint;
            if let (Some(base), Some(t)) = (&rig.base, tint) {
                let mat = mats.add(tinted(base, PLAYER_TINTS[t], 1.0));
                for &p in &rig.primary {
                    commands.entity(p).insert(MeshMaterial3d(mat.clone()));
                }
            }
        }
    }
}

fn spin(
    time: Res<Time>,
    g: Res<Gallery>,
    mut angle: Local<f32>,
    mut shown: Query<(&Shown, &mut Transform)>,
) {
    if g.auto_rotate {
        *angle = (*angle + time.delta_secs() * SPIN_RAD_PER_S) % std::f32::consts::TAU;
    }
    for (s, mut tf) in &mut shown {
        tf.rotation = Quat::from_rotation_y(*angle) * s.base;
    }
}

fn background(
    mut commands: Commands,
    g: Res<Gallery>,
    mut stars: Query<&mut Visibility, With<Star>>,
    mut last: Local<Option<bool>>,
) {
    if *last == Some(g.sky) {
        return;
    }
    *last = Some(g.sky);
    // The battle's sky colour and ambient light (`space::build_scene`), or a
    // neutral grey with brighter ambient for reading the shapes.
    commands.insert_resource(ClearColor(if g.sky { SKY_BG } else { GREY_BG }));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::WHITE,
        brightness: if g.sky { 250.0 } else { 600.0 },
        ..default()
    });
    for mut v in &mut stars {
        *v = if g.sky {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

fn hit_spheres(g: Res<Gallery>, shown: Query<(&Shown, &Transform)>, mut gizmos: Gizmos) {
    if !g.hit_sphere {
        return;
    }
    for (s, tf) in &shown {
        if let Some(r) = catalogue().models[s.entry].hit_radius {
            gizmos.sphere(
                Isometry3d::from_translation(tf.translation),
                r,
                Color::srgb(1.0, 0.85, 0.2),
            );
        }
    }
}

// ------------------------------------------------------------------ info

fn info(i: usize) -> Vec<(String, Color)> {
    let m = &catalogue().models[i];
    let cat = catalogue()
        .category(&m.category)
        .map_or("?", |c| c.name.as_str());
    let mut l = vec![
        (m.name.clone(), TEXT),
        (m.id.clone(), MUTED),
        (
            if m.sub.is_empty() {
                cat.to_string()
            } else {
                format!("{cat} > {}", m.sub)
            },
            MUTED,
        ),
        (
            match m.hit_radius {
                Some(r) => format!("hit sphere r {r} m"),
                None => "hit sphere: none (hits by distance)".into(),
            },
            TEXT,
        ),
    ];
    let Some(bytes) = oni_models::read(&m.id) else {
        l.push(("no model ships yet: placeholder primitive".into(), MUTED));
        return l;
    };
    l.push((
        format!(
            "file {}  ({} KB)",
            m.file.as_deref().unwrap_or("?"),
            bytes.len() / 1024
        ),
        MUTED,
    ));
    if let Some(art) = &m.art {
        l.push((format!("art design/art/{art}"), MUTED));
    }
    match glb::Glb::parse(&bytes) {
        Ok(g) => {
            let s = std::panic::catch_unwind(|| glb::stats(&g)).unwrap_or_default();
            l.push((
                format!(
                    "size {:.2} x {:.2} x {:.2} m",
                    s.size[0], s.size[1], s.size[2]
                ),
                TEXT,
            ));
            l.push((
                format!("bounding r {:.2} m about the pivot", s.radius),
                TEXT,
            ));
            l.push((
                format!(
                    "{} triangles, {}",
                    s.triangles,
                    if s.skinned { "skinned" } else { "rigid" }
                ),
                TEXT,
            ));
            l.push((format!("materials: {}", s.materials.join(", ")), TEXT));
            l.push((
                format!(
                    "clips: {}",
                    if s.clips.is_empty() {
                        "none".into()
                    } else {
                        s.clips.join(", ")
                    }
                ),
                TEXT,
            ));
        }
        Err(e) => l.push((format!("unreadable .glb: {e}"), FAIL)),
    }
    match (m.contract, m.hit_radius) {
        (Some(class), Some(hit)) => {
            let r = contract::check(&bytes, class, hit);
            if r.pass() {
                l.push((format!("contract ({class:?}): PASS"), PASS));
            } else {
                l.push((format!("contract ({class:?}): FAIL"), FAIL));
                for (_, d) in &r.failures {
                    l.push((format!("- {d}"), FAIL));
                }
            }
        }
        _ => l.push(("contract: not checked".into(), MUTED)),
    }
    l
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

fn button(p: &mut ChildSpawnerCommands, action: Action, label: impl Into<String>, on: bool) {
    p.spawn((
        Button,
        action,
        BackgroundColor(if on { ACTIVE } else { BUTTON }),
        Node {
            padding: UiRect::axes(Val::Px(8.0), Val::Px(1.0)),
            ..default()
        },
    ))
    .with_child(text(label, 13.0, TEXT));
}

fn panel(node: Node) -> impl Bundle {
    (
        UiRoot,
        BackgroundColor(PANEL),
        Node {
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(Val::Px(10.0)),
            row_gap: Val::Px(2.0),
            ..node
        },
    )
}

fn rebuild_ui(
    mut commands: Commands,
    g: Res<Gallery>,
    old: Query<Entity, With<UiRoot>>,
    mut infos: ResMut<Infos>,
) {
    if !g.is_changed() {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    let cat = catalogue();
    // Sidebar: categories in catalogue order.
    commands
        .spawn(panel(Node {
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            bottom: Val::Px(0.0),
            width: Val::Px(SIDEBAR_W),
            overflow: Overflow::clip(),
            ..default()
        }))
        .with_children(|p| {
            p.spawn(text("Model gallery", 18.0, TEXT));
            for c in &cat.categories {
                let models: Vec<usize> = (0..cat.models.len())
                    .filter(|&i| cat.models[i].category == c.id)
                    .collect();
                p.spawn(Node {
                    margin: UiRect::top(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|row| match models.first() {
                    Some(&first) => {
                        row.spawn((Button, Action::Select(first), Node::default()))
                            .with_child(text(format!("{} ({})", c.name, models.len()), 14.0, TEXT));
                    }
                    None => {
                        row.spawn(text(format!("{} - planned", c.name), 14.0, MUTED));
                    }
                });
                if let Some(note) = &c.note {
                    p.spawn(text(note.clone(), 11.0, MUTED));
                }
                // The category's models, wrapped.
                p.spawn(Node {
                    margin: UiRect::left(Val::Px(10.0)),
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    row_gap: Val::Px(2.0),
                    ..default()
                })
                .with_children(|row| {
                    for i in models {
                        let m = &cat.models[i];
                        let label = if m.file.is_some() {
                            m.name.clone()
                        } else {
                            format!("{} (placeholder)", m.name)
                        };
                        button(row, Action::Select(i), label, i == g.selected);
                    }
                });
            }
        });
    // Info panel.
    let lines = infos
        .0
        .entry(g.selected)
        .or_insert_with(|| info(g.selected));
    commands
        .spawn(panel(Node {
            right: Val::Px(0.0),
            top: Val::Px(0.0),
            bottom: Val::Px(0.0),
            width: Val::Px(INFO_W),
            ..default()
        }))
        .with_children(|p| {
            for (i, (line, color)) in lines.iter().enumerate() {
                p.spawn(text(line.clone(), if i == 0 { 20.0 } else { 13.0 }, *color));
            }
            p.spawn((
                text(
                    "drag: orbit | wheel: zoom | Up/Down: model\nR rotate | B background | H hit sphere\nL line-up | S speed | O loop | Space replay\nT tint | 0-9 clip (0: rest)",
                    11.0,
                    MUTED,
                ),
                Node {
                    margin: UiRect::top(Val::Px(12.0)),
                    ..default()
                },
            ));
        });
    // Control bar.
    commands
        .spawn(panel(Node {
            left: Val::Px(SIDEBAR_W),
            right: Val::Px(INFO_W),
            bottom: Val::Px(0.0),
            height: Val::Px(BAR_H),
            row_gap: Val::Px(6.0),
            ..default()
        }))
        .with_children(|p| {
            let row = Node {
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                ..default()
            };
            p.spawn(row.clone()).with_children(|r| {
                let on_off = |b: bool| if b { "on" } else { "off" };
                button(
                    r,
                    Action::Rotate,
                    format!("Auto-rotate {}", on_off(g.auto_rotate)),
                    g.auto_rotate,
                );
                button(
                    r,
                    Action::Background,
                    if g.sky { "Battle sky" } else { "Grey" },
                    g.sky,
                );
                button(
                    r,
                    Action::HitSphere,
                    format!("Hit sphere {}", on_off(g.hit_sphere)),
                    g.hit_sphere,
                );
                button(
                    r,
                    Action::Lineup,
                    format!("Line-up {}", on_off(g.lineup)),
                    g.lineup,
                );
                button(
                    r,
                    Action::Speed,
                    if g.half_speed { "0.5x" } else { "1x" },
                    g.half_speed,
                );
                button(
                    r,
                    Action::Loop,
                    if g.looping { "Loop" } else { "Once" },
                    !g.looping,
                );
            });
            p.spawn(row.clone()).with_children(|r| {
                r.spawn(text("Clips", 13.0, MUTED));
                button(r, Action::Clip(None), "rest", g.clip.is_none());
                let clips = g.clips();
                if clips.is_empty() {
                    r.spawn(text("none (rigid)", 13.0, MUTED));
                }
                for c in clips {
                    let on = g.clip.as_ref() == Some(&c);
                    button(r, Action::Clip(Some(c.clone())), c, on);
                }
            });
            if g.tinted() {
                p.spawn(row).with_children(|r| {
                    r.spawn(text("Player tint", 13.0, MUTED));
                    for (t, c) in PLAYER_TINTS.iter().enumerate() {
                        r.spawn((
                            Button,
                            Action::Tint(t),
                            BackgroundColor(Color::from(*c)),
                            BorderColor::all(if t == g.tint {
                                Color::WHITE
                            } else {
                                Color::BLACK
                            }),
                            Node {
                                width: Val::Px(34.0),
                                height: Val::Px(20.0),
                                border: UiRect::all(Val::Px(2.0)),
                                justify_content: JustifyContent::Center,
                                ..default()
                            },
                        ))
                        .with_child(text(
                            format!("P{}", t + 1),
                            12.0,
                            Color::BLACK,
                        ));
                    }
                });
            }
        });
}

// ------------------------------------------------------------------ still

/// `--offscreen`: one screenshot once the models are ready (or after the
/// frame budget), then quit.
fn capture(
    mut commands: Commands,
    shot: Res<Offscreen>,
    pending: Query<(), Loading>,
    mut frame: Local<u32>,
    mut taken: Local<Option<u32>>,
    mut exit: MessageWriter<AppExit>,
) {
    *frame += 1;
    match *taken {
        None if (*frame >= shot.frames && pending.is_empty()) || *frame >= shot.frames * 8 => {
            if !pending.is_empty() {
                warn!("models still loading at frame {}", *frame);
            }
            commands
                .spawn(Screenshot::image(shot.image.clone()))
                .observe(save_to_disk(shot.out.clone()));
            *taken = Some(*frame);
        }
        Some(at) if *frame >= at + 30 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
