//! The 3D battle's client side (design/BATTLE_3D_PLAN.md M1–M2): local
//! input, a scripted pilot, and a placeholder 3D view of [`SpaceWorld`].
//!
//! Everything here runs outside the rollback schedule and only reads the
//! sim. Floats and `Time` are fine: nothing here feeds back into gameplay
//! except the [`NetInput`]s built from the local player's keys and aim.
//!
//! The view builds its scene (3D camera, lights, fissures, HUD) whenever a
//! [`SpaceWorld`] exists and tears it down when the world is removed, so
//! the same plugin serves SyncTest / p2p runs (world inserted at startup)
//! and the demo flow (world inserted on entering Battle, removed on exit).
//! While the scene is up the 2D camera is switched off and the 3D camera
//! draws the UI (pause menu, Settings).
//!
//! Controls: mouse look (click to grab the cursor, Esc releases), WASD fly
//! forward / back / strafe along the aim, Space / Ctrl up / down, Shift dash,
//! hold left mouse for missile batches, right mouse for the radial burst.
//!
//! Aim latency (plan § 1.7): the local camera, crosshair and lock-cone ring
//! use the local, undelayed aim; the sim sees it `input_delay` frames late.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::camera::Hdr;
use bevy::gltf::GltfMaterialName;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::platform::collections::HashMap;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use bevy::world_serialization::WorldInstanceReady;
use bevy_ggrs::{LocalInputs, LocalPlayers};
use sim::input::{
    INPUT_ASCEND, INPUT_BURST, INPUT_DASH, INPUT_DESCEND, INPUT_DOWN, INPUT_FIRE, INPUT_LEFT,
    INPUT_RIGHT, INPUT_UP,
};
use sim::space::{
    self, FxVec3, SpaceEnemy, SpaceEnemyKind, SpaceEvent, SpaceState, BURST_RADIUS, CAM_BACK,
    CAM_UP, PITCH_LIMIT, SPLASH_RADIUS, SUB_M,
};
use sim::{MissionStatus, NetInput};

use crate::art::ContentImages;
use crate::fx::{self, FxArt, SpaceEvents};
use crate::input::KeyboardPlayer;
use crate::models::{self, Look, Models, ShipMechs};
use crate::rollback::{GameConfig, SpaceWorld};

/// Camera field of view (vertical; 55°, TAKOAI-174 — the prototype had 70°).
/// Client-only: the sim's virtual eye (`CAM_BACK` / `CAM_UP`) is unchanged,
/// and the lock-cone ring is projected from this value, so it still matches
/// the sim's cone.
pub const FOV: f32 = 55.0 * std::f32::consts::PI / 180.0;
/// Battle camera bloom intensity (`Bloom::NATURAL` is 0.15; ×2, TAKOAI-174).
pub const BLOOM_INTENSITY: f32 = 0.3;
/// Fissure point light (lm). Local, not battlefield-wide (TAKOAI-174; was
/// 5e9 at 1500 m, which tinted every fissure-facing surface violet).
pub const FISSURE_LIGHT_LUMENS: f32 = 1.0e9;
/// Fissure point light range (m).
pub const FISSURE_LIGHT_RANGE: f32 = 300.0;
/// Lock cone half-angle, for the ring (the sim tests cos² of the same 20°).
const LOCK_CONE: f32 = 20.0 * std::f32::consts::PI / 180.0;
/// Mouse look: aim steps (65 536 per turn) per pixel (prototype 0.0025 rad).
const LOOK_STEPS_PER_PX: f32 = 0.0025 * 65_536.0 / TAU;
/// HUD plane distance in front of the camera (gizmo HUD, as the prototype).
pub const HUD_D: f32 = 1.0;

const C_LOCK: Color = Color::srgb(0.2, 1.0, 1.0);

/// Sim position to Bevy metres.
pub fn to_vec3(v: FxVec3) -> Vec3 {
    Vec3::new(v.x as f32, v.y as f32, v.z as f32) / SUB_M as f32
}

fn aim_rotation(yaw: f32, pitch: f32) -> Quat {
    let k = TAU / 65_536.0;
    Quat::from_euler(EulerRot::YXZ, yaw * k, pitch * k, 0.0)
}

/// Aim steps (yaw, pitch) that look from `from` toward `to` (forward is -Z
/// at yaw 0, the sim's `basis` convention).
pub fn aim_at(from: Vec3, to: Vec3) -> (f32, f32) {
    let d = to - from;
    let k = 65_536.0 / TAU;
    let yaw = (-d.x).atan2(-d.z) * k;
    let pitch = d.y.atan2(Vec2::new(d.x, d.z).length()) * k;
    (yaw, pitch.clamp(-(PITCH_LIMIT as f32), PITCH_LIMIT as f32))
}

// ------------------------------------------------------------------ input

/// The local player's aim, integrated from mouse motion (aim steps).
#[derive(Resource, Default)]
pub struct LocalAim {
    pub yaw: f32,
    pub pitch: f32,
    /// Whether the local player is the mouse + keyboard (else a bot).
    pub human: bool,
    /// Whether the cursor is grabbed (mouse look on).
    pub grabbed: bool,
}

/// Pauses mouse look (the demo flow's pause menu is open).
#[derive(Resource, Default)]
pub struct SpaceLookPaused(pub bool);

/// Mouse look for the local human (`Update`): click grabs the cursor, Esc
/// or a pause releases it; motion while grabbed turns the aim.
#[allow(clippy::too_many_arguments)]
pub fn update_aim(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    motion: Option<Res<AccumulatedMouseMotion>>,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
    keyboard: Res<KeyboardPlayer>,
    paused: Option<Res<SpaceLookPaused>>,
    world: Option<Res<SpaceWorld>>,
    mut aim: ResMut<LocalAim>,
) {
    aim.human = keyboard.0;
    let (Ok(mut cursor), Some(keys), Some(mouse)) = (cursor.single_mut(), keys, mouse) else {
        return;
    };
    let paused = paused.is_some_and(|p| p.0);
    if !keyboard.0 || world.is_none() || paused || keys.just_pressed(KeyCode::Escape) {
        release_cursor(&mut cursor);
    } else if cursor.grab_mode == CursorGrabMode::None && mouse.just_pressed(MouseButton::Left) {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
    aim.grabbed = cursor.grab_mode != CursorGrabMode::None;
    if aim.grabbed {
        if let Some(m) = &motion {
            aim.yaw -= m.delta.x * LOOK_STEPS_PER_PX;
            aim.pitch = (aim.pitch - m.delta.y * LOOK_STEPS_PER_PX)
                .clamp(-(PITCH_LIMIT as f32), PITCH_LIMIT as f32);
        }
    }
}

fn release_cursor(cursor: &mut CursorOptions) {
    if cursor.grab_mode != CursorGrabMode::None {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}

/// `--autopilot`: bots fly [`autopilot`] instead of the scripted pilot;
/// `reckless` (`--reckless`): the first local ship flies
/// [`reckless_autopilot`] instead.
#[derive(Resource, Default)]
pub struct Autopilot {
    pub on: bool,
    pub reckless: bool,
}

/// GGRS `ReadInputs` for SyncTest / p2p: the human on the first local
/// handle, scripted pilots on the rest (or all of them with `--bot`), or
/// the autoplay pilot with `--autopilot` (it reads the current world, so
/// its inputs are as deterministic as any player's).
#[allow(clippy::too_many_arguments)]
pub fn read_space_inputs(
    mut commands: Commands,
    local_players: Res<LocalPlayers>,
    world: Res<SpaceWorld>,
    pilot: Option<Res<Autopilot>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    keyboard: Res<KeyboardPlayer>,
    mut aim: ResMut<LocalAim>,
    mut tick: Local<u32>,
) {
    *tick += 1;
    let mut local_inputs = HashMap::new();
    for (i, &handle) in local_players.0.iter().enumerate() {
        let input = match (&keys, &mouse) {
            (Some(keys), Some(mouse)) if i == 0 && keyboard.0 => human_input(keys, mouse, &aim),
            _ => {
                let input = if pilot.as_ref().is_some_and(|p| p.on && p.reckless && i == 0) {
                    reckless_autopilot(&world, handle)
                } else if pilot.as_ref().is_some_and(|p| p.on) {
                    autopilot(&world, handle, false)
                } else {
                    space::scripted_inputs(*tick, handle + 1)[handle]
                };
                if i == 0 {
                    aim.yaw = input.aim_yaw as f32;
                    aim.pitch = input.aim_pitch as f32;
                }
                input
            }
        };
        local_inputs.insert(handle, input);
    }
    commands.insert_resource(LocalInputs::<GameConfig>(local_inputs));
}

/// The local human's input this tick: keys, mouse buttons, the local aim.
pub fn human_input(
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    aim: &LocalAim,
) -> NetInput {
    let mut buttons = 0;
    for (key, bit) in [
        (KeyCode::KeyW, INPUT_UP),
        (KeyCode::KeyS, INPUT_DOWN),
        (KeyCode::KeyA, INPUT_LEFT),
        (KeyCode::KeyD, INPUT_RIGHT),
        (KeyCode::Space, INPUT_ASCEND),
        (KeyCode::ControlLeft, INPUT_DESCEND),
        (KeyCode::ShiftLeft, INPUT_DASH),
    ] {
        if keys.pressed(key) {
            buttons |= bit;
        }
    }
    // The click that grabs the cursor doesn't fire.
    if aim.grabbed && mouse.pressed(MouseButton::Left) && !mouse.just_pressed(MouseButton::Left) {
        buttons |= INPUT_FIRE;
    }
    if aim.grabbed && mouse.pressed(MouseButton::Right) {
        buttons |= INPUT_BURST;
    }
    aim_input(buttons, aim.yaw, aim.pitch)
}

fn aim_input(buttons: u16, yaw: f32, pitch: f32) -> NetInput {
    NetInput {
        buttons,
        aim_yaw: (yaw.round() as i64).rem_euclid(65_536) as u16,
        aim_pitch: pitch.round() as i16,
        ..default()
    }
}

/// Scripted pilot for the demo flow's `--autoplay` (input only, like a
/// player): looks at the nearest priority target (else the nearest enemy),
/// closes to ~110 m and strafes around it, holds fire, bursts when trash
/// crowds in and dashes now and then. `passive`: drifts, never fires (lets
/// the mission fail, for the failure capture).
pub fn autopilot(world: &SpaceState, handle: usize, passive: bool) -> NetInput {
    let Some(ship) = world.ships.get(handle) else {
        return NetInput::default();
    };
    let me = to_vec3(ship.pos);
    let nearest = |filter: fn(&SpaceEnemy) -> bool| {
        world
            .enemies
            .iter()
            .filter(|e| filter(e))
            .min_by_key(|e| (e.pos.dist_squared(ship.pos), e.id))
    };
    let target = nearest(SpaceEnemy::priority).or_else(|| nearest(|_| true));
    let Some(target) = target else {
        return NetInput::default();
    };
    let at = to_vec3(target.pos);
    let (yaw, pitch) = aim_at(me, at);
    if passive {
        return aim_input(0, yaw, pitch);
    }
    let dist = me.distance(at);
    let t = world.frame;
    let mut buttons = INPUT_FIRE;
    buttons |= if dist > 140.0 {
        INPUT_UP
    } else if dist < 70.0 {
        INPUT_DOWN
    } else {
        0
    };
    buttons |= if (t / 120).is_multiple_of(2) {
        INPUT_LEFT
    } else {
        INPUT_RIGHT
    };
    if (t / 200).is_multiple_of(3) {
        buttons |= INPUT_ASCEND;
    }
    let crowd = world
        .enemies
        .iter()
        .filter(|e| e.pos.dist_squared(ship.pos) < (BURST_RADIUS as i64 * 6 / 10).pow(2))
        .count();
    if crowd >= 4 && ship.burst_cd == 0 && t.is_multiple_of(2) {
        buttons |= INPUT_BURST;
    }
    if t % 180 == 90 {
        buttons |= INPUT_DASH;
    }
    aim_input(buttons, yaw, pitch)
}

/// Capture pilot (`--reckless`): [`autopilot`]'s aim, strafe and dashes,
/// but it always presses in, never bursts and fires only one batch every
/// 4 s, so it takes hits and goes down within seconds; shows every ship
/// clip in one run.
pub fn reckless_autopilot(world: &SpaceState, handle: usize) -> NetInput {
    let mut input = autopilot(world, handle, false);
    let keep = INPUT_DASH | INPUT_ASCEND | INPUT_LEFT | INPUT_RIGHT;
    input.buttons = (input.buttons & keep) | INPUT_UP;
    if world.frame % 240 < 20 {
        input.buttons |= INPUT_FIRE;
    }
    input
}

// ------------------------------------------------------------------ view

/// Windowed 3D view: models by content ID (placeholder primitives until
/// Art ships one), chase camera, gizmo HUD, readability (`space_hud`).
pub struct SpaceViewPlugin {
    /// `--shots DIR` (SyncTest / p2p only): save frames for a capture, then
    /// quit.
    pub shots: Option<std::path::PathBuf>,
    /// `--offscreen` (with `--shots`): the camera renders into an image of
    /// this size instead of a window (no winit, no window, works with the
    /// screen locked; TAKOAI-177), and `--shots` reads that image.
    pub offscreen: Option<UVec2>,
    /// Capture and debug knobs (SyncTest / p2p flags; defaults elsewhere).
    pub view: ViewOptions,
}

/// View-only knobs for captures and debugging. None of them touches the sim.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ViewOptions {
    /// `--shots-from S`: the capture starts at this sim second.
    pub shots_from: f32,
    /// `--shots-every N`: one screenshot every N ticks (4 = 15 fps; 1 =
    /// every tick, for a 60 fps MP4).
    pub shots_every: u32,
    /// `--shots-secs S`: how many sim seconds the capture lasts.
    pub shots_secs: f32,
    /// `--chase M`: chase camera distance behind the ship (m); `CAM_UP`
    /// scales with it. The default is the sim's virtual eye (`CAM_BACK`),
    /// which the lock-cone ring is drawn for; another distance is for
    /// close-up captures only. Negative: that far in front of the ship,
    /// looking back at it.
    pub chase: f32,
    /// `--hit-spheres`: draw each ship's sim hit sphere (`SHIP_RADIUS`).
    pub hit_spheres: bool,
    /// `--cam-yaw DEG`: orbit the chase camera this far about the ship's
    /// up axis (0 = behind, 90 = its right side, 180 = in front), looking
    /// at the ship. 0 keeps the normal chase view.
    pub cam_yaw: f32,
    /// `--frame-all`: pull the camera back along the chase direction until
    /// every ship is in frame (4-player tint captures).
    pub frame_all: bool,
    /// `--clean`: hide enemies, enemy shots, missiles, FX, billboards and
    /// the HUD; only ships, fissures, dust and the sky stay.
    pub clean: bool,
    /// `--clip-tour`: from `--shots-from`, the followed ship plays
    /// [`CLIP_TOUR`] at [`CLIP_TOUR_SPEED`], each held [`CLIP_TOUR_HOLD`],
    /// whatever its sim state; a label names the clip. View only.
    pub clip_tour: bool,
    /// `--fps`: an on-screen frame-rate counter (real-time captures).
    pub fps: bool,
}

/// `--clip-tour`'s clips, in order.
pub const CLIP_TOUR: [ShipClip; 5] = [
    ShipClip::Fly,
    ShipClip::Dash,
    ShipClip::Fire,
    ShipClip::Hit,
    ShipClip::Down,
];
/// `--clip-tour` playback speed (1 = Art's timing).
pub const CLIP_TOUR_SPEED: f32 = 0.5;
/// `--clip-tour`: seconds each clip's last pose is held before the next.
pub const CLIP_TOUR_HOLD: f32 = 0.4;

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            shots_from: 5.0,
            shots_every: 4,
            shots_secs: 10.0,
            chase: CAM_BACK as f32 / SUB_M as f32,
            hit_spheres: false,
            cam_yaw: 0.0,
            frame_all: false,
            clean: false,
            clip_tour: false,
            fps: false,
        }
    }
}

#[derive(Resource, Clone)]
struct Shots(std::path::PathBuf);

/// `--offscreen`: the image the battle camera renders into.
#[derive(Resource, Clone)]
pub struct OffscreenTarget(pub Handle<Image>);

/// Updates [`capture`] keeps running after its last screenshot, so the
/// GPU readbacks still in flight are saved before the app quits.
const CAPTURE_DRAIN_UPDATES: u32 = 30;

impl Plugin for SpaceViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SpaceEvents>()
            .init_resource::<Pool>()
            .init_resource::<LocalAim>()
            .init_resource::<Models>()
            .init_resource::<ContentImages>()
            .insert_resource(self.view)
            .add_plugins((
                crate::space_hud::SpaceHudPlugin,
                crate::space_roles::SpaceRolesPlugin,
                crate::audio::SpaceAudioPlugin,
            ))
            .add_systems(Startup, make_kit)
            .add_systems(Update, update_aim)
            .add_systems(
                Update,
                (
                    build_scene,
                    spawn_fx,
                    sync_ships,
                    animate_ships,
                    sync_enemies,
                    animate_roles,
                    sync_missiles,
                    sync_shots,
                    animate_fx,
                    camera,
                    animate_billboards,
                    hud,
                    hit_spheres,
                    fps_counter,
                )
                    .chain()
                    .after(update_aim)
                    .run_if(resource_exists::<SpaceWorld>),
            )
            .add_systems(
                Update,
                teardown_scene.run_if(not(resource_exists::<SpaceWorld>)),
            )
            .add_systems(Last, |mut events: ResMut<SpaceEvents>| events.clear_fresh());
        if self.view.clean {
            app.add_systems(
                PostUpdate,
                clean_view
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    .run_if(resource_exists::<SpaceWorld>),
            );
        }
        if let Some(size) = self.offscreen {
            let image = Image::new_target_texture(
                size.x,
                size.y,
                bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                None,
            );
            let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
            app.insert_resource(OffscreenTarget(handle));
        }
        if let Some(dir) = &self.shots {
            app.insert_resource(Shots(dir.clone()))
                .add_systems(Last, capture.run_if(resource_exists::<SpaceWorld>));
        }
    }
}

// ------------------------------------------------------------ FX tuning

/// Art's strips as camera-facing billboards: longest side in metres.
pub const FX_HIT_M: f32 = 4.0;
pub const FX_HIT_SHIP_M: f32 = 6.0;
pub const FX_DEATH_TRASH_M: f32 = 8.0;
pub const FX_DEATH_HUNTER_M: f32 = 18.0;
/// Lancer / Bloater / Brood / Warden death key poses.
pub const FX_DEATH_ROLE_M: f32 = 12.0;
pub const FX_DEATH_WARDEN_M: f32 = 34.0;
/// Most billboards alive at once; extra ones are skipped.
pub const MAX_BILLBOARDS: usize = 96;
/// Burst ring: how long it takes to reach `BURST_RADIUS` (s).
pub const BURST_RING_SECS: f32 = 0.45;

/// Placeholder ship: nose marker radius, dorsal fin length (along the
/// cone's axis) and height, and how far above the axis the fin's centre is.
const SHIP_NOSE_R: f32 = 0.35;
const SHIP_FIN: (f32, f32) = (1.8, 1.4);
const SHIP_FIN_Z: f32 = 1.2;

/// Player tints for the grayscale mech's `primary` material (§ 6) and the
/// placeholder cone.
const TINTS: [LinearRgba; 4] = [
    LinearRgba::rgb(0.3, 0.8, 1.0),
    LinearRgba::rgb(1.0, 0.75, 0.2),
    LinearRgba::rgb(0.4, 1.0, 0.4),
    LinearRgba::rgb(1.0, 0.4, 0.9),
];

#[derive(Resource)]
struct Kit {
    ship_mats: Vec<Handle<StandardMaterial>>,
    down_mat: Handle<StandardMaterial>,
    /// Placeholder ship's front marker (a glowing white nose tip) and dorsal
    /// fin (plain neutral grey, no glow: facing and "up" read, and the
    /// scene's light colour shows on a neutral surface).
    nose_mesh: Handle<Mesh>,
    nose_mat: Handle<StandardMaterial>,
    fin_mesh: Handle<Mesh>,
    fin_mat: Handle<StandardMaterial>,
    boom_mesh: Handle<Mesh>,
    splash_mat: Handle<StandardMaterial>,
    boom_mat: Handle<StandardMaterial>,
    burst_mat: Handle<StandardMaterial>,
    /// Thin unit ring (radius 1) in the XZ plane, for burst rings.
    burst_ring_mesh: Handle<Mesh>,
    burst_ring_mat: Handle<StandardMaterial>,
    /// Unit quad facing +Z, for billboards.
    quad: Handle<Mesh>,
    tear_mesh: Handle<Mesh>,
    tear_mat: Handle<StandardMaterial>,
    ring_mesh: Handle<Mesh>,
    ring_mat: Handle<StandardMaterial>,
    dust_mesh: Handle<Mesh>,
    dust_mat: Handle<StandardMaterial>,
}

/// Everything the battle scene spawned; despawned on teardown.
#[derive(Component)]
pub struct SpaceScene;
#[derive(Component)]
pub struct MainCam;
#[derive(Component)]
struct HudText;
#[derive(Component)]
struct Banner;
#[derive(Component)]
struct ShipView(usize);
/// `--clip-tour`'s clip label (kept by `--clean`).
#[derive(Component)]
struct TourLabel;

/// `--fps`: the frame-rate counter's text and its current window.
#[derive(Component, Default)]
struct FpsLabel {
    frames: u32,
    secs: f32,
    worst: f32,
}

/// How often the `--fps` counter refreshes (s).
const FPS_WINDOW: f32 = 0.5;

/// A shipped ship model's tintable parts (its `primary` material's mesh
/// entities), found once the glTF scene has spawned.
#[derive(Component)]
struct ShipParts {
    parts: Vec<Entity>,
    live: Handle<StandardMaterial>,
    down: Handle<StandardMaterial>,
}

/// Client-side entity bookkeeping (not sim state).
#[derive(Resource, Default)]
struct Pool {
    built: bool,
    enemies: HashMap<u32, (Entity, SpaceEnemyKind)>,
    /// Killed role models still playing `death`, by enemy ID (view only;
    /// despawned when the clip ends, or at once if a rollback brings the
    /// enemy back).
    corpses: HashMap<u32, Entity>,
    missiles: Vec<Entity>,
    shots: Vec<Entity>,
}

/// A short-lived growing mesh (splash sphere, burst ring, ship-down boom).
#[derive(Component)]
struct Fx {
    t: f32,
    max: f32,
    size: f32,
    /// Grows linearly (rings) rather than with a fast start (spheres).
    linear: bool,
}

/// One of Art's strips playing on a camera-facing quad.
#[derive(Component)]
struct Billboard {
    t: f32,
    frame_secs: f32,
    frames: u32,
    material: Handle<StandardMaterial>,
}

/// Strip images the 3D battle plays (preloaded with the scene).
const STRIPS: [&FxArt; 9] = [
    &fx::HIT_ENEMY,
    &fx::HIT_SHIP,
    &fx::DEATH_SWARMER,
    &fx::DEATH_SPITTER,
    &fx::DEATH_LANCER,
    &fx::DEATH_BLOATER,
    &fx::DEATH_BROOD,
    &fx::DEATH_WARDEN,
    &fx::BLOATER_EXPLOSION,
];

fn make_kit(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let emissive = |mats: &mut Assets<StandardMaterial>, c: LinearRgba, k: f32| {
        mats.add(StandardMaterial {
            base_color: Color::from(c),
            emissive: c * k,
            ..default()
        })
    };
    let additive = |mats: &mut Assets<StandardMaterial>, c: Color, e: LinearRgba| {
        mats.add(StandardMaterial {
            base_color: c,
            emissive: e,
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        })
    };
    let kit = Kit {
        ship_mats: TINTS.iter().map(|&c| emissive(&mut mats, c, 1.5)).collect(),
        down_mat: mats.add(StandardMaterial {
            base_color: Color::srgb(0.25, 0.25, 0.28),
            ..default()
        }),
        nose_mesh: meshes.add(Sphere::new(SHIP_NOSE_R).mesh().ico(1).unwrap()),
        nose_mat: emissive(&mut mats, LinearRgba::WHITE, 4.0),
        fin_mesh: meshes.add(Cuboid::new(0.12, SHIP_FIN.0, SHIP_FIN.1)),
        fin_mat: mats.add(StandardMaterial {
            base_color: Color::from(LinearRgba::rgb(0.5, 0.5, 0.5)),
            ..default()
        }),
        boom_mesh: meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap()),
        splash_mat: additive(
            &mut mats,
            Color::srgba(0.6, 0.9, 1.0, 0.25),
            LinearRgba::rgb(1.5, 2.5, 3.0),
        ),
        boom_mat: additive(
            &mut mats,
            Color::srgba(1.0, 0.6, 0.2, 0.5),
            LinearRgba::rgb(4.0, 1.6, 0.3),
        ),
        burst_mat: additive(
            &mut mats,
            Color::srgba(0.4, 0.8, 1.0, 0.08),
            LinearRgba::rgb(0.15, 0.35, 0.8),
        ),
        burst_ring_mesh: meshes.add(Torus::new(0.97, 1.0)),
        burst_ring_mat: additive(
            &mut mats,
            Color::srgba(0.5, 0.9, 1.0, 0.6),
            LinearRgba::rgb(1.2, 2.6, 4.0),
        ),
        quad: meshes.add(Rectangle::new(1.0, 1.0)),
        tear_mesh: meshes.add(Capsule3d::new(5.0, 160.0)),
        tear_mat: emissive(&mut mats, LinearRgba::rgb(0.7, 0.3, 1.0), 12.0),
        ring_mesh: meshes.add(Torus::new(55.0, 58.0)),
        ring_mat: emissive(&mut mats, LinearRgba::rgb(0.5, 0.1, 0.9), 6.0),
        dust_mesh: meshes.add(Cuboid::new(0.4, 0.4, 0.4)),
        dust_mat: mats.add(StandardMaterial {
            base_color: Color::srgb(0.3, 0.3, 0.4),
            ..default()
        }),
    };
    commands.insert_resource(kit);
}

/// Asset stores the model registry needs.
#[derive(bevy::ecs::system::SystemParam)]
struct ModelStores<'w> {
    models: ResMut<'w, Models>,
    art: ResMut<'w, ContentImages>,
    server: Option<Res<'w, AssetServer>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    mats: ResMut<'w, Assets<StandardMaterial>>,
    graphs: ResMut<'w, Assets<AnimationGraph>>,
    images: ResMut<'w, Assets<Image>>,
}

impl ModelStores<'_> {
    fn look(&mut self, id: &'static str) -> Look {
        self.models.look(
            id,
            &mut self.art,
            self.server.as_deref(),
            &mut self.meshes,
            &mut self.mats,
            &mut self.graphs,
        )
    }
}

/// The bundle that draws `look` (primitive) or spawns its glTF scene.
fn spawn_look(commands: &mut Commands, look: &Look, tf: Transform) -> Entity {
    match look {
        Look::Primitive { mesh, material, .. } => commands
            .spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), tf))
            .id(),
        Look::Model { scene, .. } => commands.spawn((WorldAssetRoot(scene.clone()), tf)).id(),
    }
}

/// Spawns the battle scene the first frame a [`SpaceWorld`] exists, and
/// switches the 2D camera off for it.
#[allow(clippy::too_many_arguments)]
fn build_scene(
    mut commands: Commands,
    kit: Res<Kit>,
    world: Res<SpaceWorld>,
    mut pool: ResMut<Pool>,
    mut gizmo_store: ResMut<GizmoConfigStore>,
    mut cams2d: Query<&mut Camera, With<Camera2d>>,
    mut events: ResMut<SpaceEvents>,
    mut stores: ModelStores,
    (view, mechs, offscreen): (
        Res<ViewOptions>,
        Option<Res<ShipMechs>>,
        Option<Res<OffscreenTarget>>,
    ),
) {
    let mechs = mechs.map(|m| m.clone()).unwrap_or_default();
    if pool.built {
        return;
    }
    pool.built = true;
    events.reset();
    for mut cam in &mut cams2d {
        cam.is_active = false;
    }
    // Decode the strips now, so the first kill doesn't hitch.
    for strip in STRIPS {
        let ModelStores { art, images, .. } = &mut stores;
        art.get(images, strip.id);
    }
    commands.insert_resource(ClearColor(Color::srgb(0.01, 0.01, 0.025)));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::WHITE,
        brightness: 250.0,
        ..default()
    });
    let (gc, _) = gizmo_store.config_mut::<DefaultGizmoConfigGroup>();
    gc.depth_bias = -1.0; // gizmos are HUD: always on top
    gc.line.width = 2.0;
    crate::space_hud::spawn_hud(&mut commands, &mut gizmo_store);
    if view.clean {
        for (_, gc, _) in gizmo_store.iter_mut() {
            gc.enabled = false;
        }
    }
    if view.fps {
        commands.spawn((
            SpaceScene,
            FpsLabel::default(),
            Text::new("FPS --"),
            TextFont {
                font_size: FontSize::Px(24.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 1.0, 0.3)),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(16.0),
                top: Val::Px(12.0),
                ..default()
            },
        ));
    }
    if view.clip_tour {
        commands.spawn((
            SpaceScene,
            TourLabel,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(28.0),
                ..default()
            },
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(16.0),
                bottom: Val::Px(16.0),
                ..default()
            },
        ));
    }
    let cam = commands.spawn((
        SpaceScene,
        MainCam,
        Camera3d::default(),
        Camera {
            order: 1,
            ..default()
        },
        IsDefaultUiCamera,
        Hdr,
        Bloom {
            intensity: BLOOM_INTENSITY,
            ..Bloom::NATURAL
        },
        Projection::Perspective(PerspectiveProjection {
            fov: FOV,
            near: 0.1,
            far: 6000.0,
            ..default()
        }),
        Transform::from_xyz(0.0, 7.0, 28.0),
    ));
    if let Some(target) = &offscreen {
        let id = cam.id();
        commands.entity(id).insert((
            bevy::camera::RenderTarget::Image(target.0.clone().into()),
            // Bevy picks the shadow LOD origin from the camera that
            // renders to the window; offscreen there is none.
            bevy::camera::ShadowLodOrigin,
        ));
    }
    commands.spawn((
        SpaceScene,
        DirectionalLight {
            illuminance: 4000.0,
            ..default()
        },
        Transform::from_xyz(1.0, 2.0, 1.5).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // Resolve every model ID now (shipped model or placeholder), so the
    // first spawn of each doesn't stall.
    for id in models::ids::ALL {
        stores.look(id);
    }
    for (i, _) in world.ships.iter().enumerate() {
        // Each player's mech from the launch config (view only).
        let ship_look = stores.look(mechs.get(i).model_id());
        let ent = spawn_look(&mut commands, &ship_look, Transform::default());
        let mut e = commands.entity(ent);
        e.insert((SpaceScene, ShipView(i)));
        match &ship_look {
            Look::Primitive { .. } => {
                e.insert(MeshMaterial3d(
                    kit.ship_mats[i % kit.ship_mats.len()].clone(),
                ));
                // In the cone's frame: +Y is its tip (the sim's forward
                // after `facing`), +Z its top (the ship's up).
                let tip = models::placeholder(models::ids::SHIP).nose();
                e.with_children(|c| {
                    c.spawn((
                        Mesh3d(kit.nose_mesh.clone()),
                        MeshMaterial3d(kit.nose_mat.clone()),
                        Transform::from_translation(tip),
                    ));
                    c.spawn((
                        Mesh3d(kit.fin_mesh.clone()),
                        MeshMaterial3d(kit.fin_mat.clone()),
                        Transform::from_xyz(0.0, -0.2 * tip.y, SHIP_FIN_Z),
                    ));
                });
            }
            Look::Model { clips, .. } => {
                if let Some(clips) = clips {
                    e.insert(ShipClips(clips.clone()));
                }
                e.observe(ship_model_ready);
            }
        }
    }
    // Void fissures: a glowing tear with rings and a light, at the sim's points.
    for &f in &world.fissures {
        let at = to_vec3(f);
        commands.spawn((
            SpaceScene,
            Mesh3d(kit.tear_mesh.clone()),
            MeshMaterial3d(kit.tear_mat.clone()),
            Transform::from_translation(at),
        ));
        for k in 0..3 {
            commands.spawn((
                SpaceScene,
                Mesh3d(kit.ring_mesh.clone()),
                MeshMaterial3d(kit.ring_mat.clone()),
                Transform::from_translation(at)
                    .with_rotation(
                        Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_z(k as f32 * 0.7),
                    )
                    .with_scale(Vec3::splat(1.0 + k as f32 * 0.35)),
            ));
        }
        commands.spawn((
            SpaceScene,
            PointLight {
                intensity: FISSURE_LIGHT_LUMENS,
                range: FISSURE_LIGHT_RANGE,
                color: Color::srgb(0.7, 0.4, 1.0),
                ..default()
            },
            Transform::from_translation(at + Vec3::Z * 20.0),
        ));
    }
    // Dust so speed reads (fixed pattern; visual only).
    let mut r = 0x9E37_79B9_7F4A_7C15u64;
    let mut f = |lo: f32, hi: f32| {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        lo + (hi - lo) * ((r >> 40) as f32 / (1u64 << 24) as f32)
    };
    for _ in 0..1200 {
        let p = Vec3::new(f(-400., 400.), f(-250., 250.), f(-600., 250.));
        commands.spawn((
            SpaceScene,
            Mesh3d(kit.dust_mesh.clone()),
            MeshMaterial3d(kit.dust_mat.clone()),
            Transform::from_translation(p),
        ));
    }
    commands.spawn((
        SpaceScene,
        HudText,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::srgba(0.85, 0.95, 1.0, 0.6)),
        TextLayout::justify(Justify::Right),
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(10.0),
            bottom: Val::Px(8.0),
            ..default()
        },
    ));
    commands
        .spawn((
            SpaceScene,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                top: Val::Percent(30.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_child((
            Banner,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(44.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
}

/// The ship model's clips, played once its scene has spawned.
#[derive(Component)]
struct ShipClips(models::Clips);

/// Crossfade between two ship clips (s).
pub const CLIP_FADE_SECS: f32 = 0.15;

/// A ship clip (plan § 6). The order is the one-shots' priority: a
/// higher one interrupts a lower one, never the reverse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShipClip {
    Idle,
    Fly,
    Fire,
    Dash,
    Hit,
    Down,
}

impl ShipClip {
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Fly => "fly",
            Self::Fire => "fire",
            Self::Dash => "dash",
            Self::Hit => "hit",
            Self::Down => "down",
        }
    }

    /// `idle` and `fly` loop; the rest play once (`down` holds its last pose).
    pub fn looping(self) -> bool {
        matches!(self, Self::Idle | Self::Fly)
    }

    /// The one-shot a sim event starts for `ship` (its handle), if any
    /// (`down` comes from the hull, not an event).
    pub fn for_event(ev: &SpaceEvent, ship: u8) -> Option<Self> {
        match *ev {
            SpaceEvent::BatchLaunched { ship: s, .. } | SpaceEvent::BurstFired { ship: s, .. }
                if s == ship =>
            {
                Some(Self::Fire)
            }
            SpaceEvent::Dashed { ship: s } if s == ship => Some(Self::Dash),
            SpaceEvent::ShipHit { ship: s, .. } if s == ship => Some(Self::Hit),
            _ => None,
        }
    }
}

/// A ship moving faster than this (sub-units per tick) plays `fly`.
pub const FLY_SPEED: i64 = (space::SHIP_SPEED / 4) as i64;

/// The clip a ship should switch to, or `None` to keep `current`.
/// `done`: `current` is a one-shot that has finished. `trigger`: the
/// highest one-shot this frame's events started. At hull 0 the ship plays
/// `down` and holds it; a trigger replaces a looping clip, a finished
/// one-shot or a one-shot it doesn't rank below; otherwise, once nothing
/// plays, `fly` while moving and `idle` while still.
pub fn next_ship_clip(
    current: ShipClip,
    done: bool,
    trigger: Option<ShipClip>,
    down: bool,
    moving: bool,
) -> Option<ShipClip> {
    if down {
        return (current != ShipClip::Down).then_some(ShipClip::Down);
    }
    let busy = !current.looping() && !done;
    if let Some(t) = trigger {
        if !busy || t >= current {
            return Some(t);
        }
    }
    if busy {
        return None;
    }
    let want = if moving {
        ShipClip::Fly
    } else {
        ShipClip::Idle
    };
    (want != current).then_some(want)
}

/// A role / elite clip (§ 6; TAKOAI-182). Swarmer and Spitter are rigid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoleClip {
    Idle,
    Move,
    Windup,
    Attack,
    Death,
}

impl RoleClip {
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Move => "move",
            Self::Windup => "windup",
            Self::Attack => "attack",
            Self::Death => "death",
        }
    }

    /// `idle` and `move` loop; the rest play once and hold their last pose.
    pub fn looping(self) -> bool {
        matches!(self, Self::Idle | Self::Move)
    }
}

/// What an enemy's clip is chosen from this frame: its sim state and this
/// frame's (deduplicated, so rollback-safe) events. View only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoleCue {
    /// A telegraph is up: Lancer charge line / Brood sac pulse (`windup`),
    /// or a Blinking elite's mark.
    pub windup: bool,
    /// A Lancer dashing along its charge line.
    pub charging: bool,
    /// It fired this frame (`ShotFired`).
    pub fired: bool,
    pub moving: bool,
}

/// An enemy moving faster than this (sub-units per tick, 2 m/s) plays `move`.
pub const ROLE_MOVE_SPEED: i64 = space::mps(2) as i64;

impl RoleCue {
    pub fn of(e: &SpaceEnemy, fired: bool) -> Self {
        Self {
            windup: e.windup > 0 || e.elite.as_ref().is_some_and(|el| el.blink > 0),
            charging: e.dash > 0,
            fired,
            moving: e.vel.length_squared() > ROLE_MOVE_SPEED * ROLE_MOVE_SPEED,
        }
    }
}

/// The clip a role should switch to, or `None` to keep `current` (`done`:
/// `current` has finished). `windup` holds while the telegraph is up; the
/// telegraph's end (the Lancer's dash, the Brood's release), a dash or a
/// shot plays `attack` once (a new shot restarts it); otherwise `move`
/// while moving and `idle` while still. `death` is never chosen here: it
/// plays when the enemy leaves the sim killed.
pub fn next_role_clip(current: RoleClip, done: bool, cue: RoleCue) -> Option<RoleClip> {
    use RoleClip::*;
    if current == Death {
        return None;
    }
    if cue.windup {
        return (current != Windup).then_some(Windup);
    }
    if cue.charging {
        return (current != Attack).then_some(Attack);
    }
    if current == Windup || cue.fired {
        return Some(Attack);
    }
    if current == Attack && !done {
        return None;
    }
    let want = if cue.moving { Move } else { Idle };
    (want != current).then_some(want)
}

/// `--clip-tour`: the clip playing `secs` after the tour starts (`None`
/// before it starts; the last clip holds after it ends). `len`: a clip's
/// length at speed 1 (s), if the model has it.
pub fn clip_tour_at(secs: f32, len: impl Fn(ShipClip) -> Option<f32>) -> Option<ShipClip> {
    if secs < 0.0 {
        return None;
    }
    let mut t = secs;
    for c in CLIP_TOUR {
        let span = len(c).unwrap_or(0.0) / CLIP_TOUR_SPEED + CLIP_TOUR_HOLD;
        if t < span {
            return Some(c);
        }
        t -= span;
    }
    CLIP_TOUR.last().copied()
}

/// `--fps`: average FPS, frame time and the worst frame of the last
/// [`FPS_WINDOW`], from wall-clock frame times (view only).
fn fps_counter(time: Res<Time<Real>>, mut q: Query<(&mut FpsLabel, &mut Text)>) {
    let dt = time.delta_secs();
    for (mut l, mut text) in &mut q {
        l.frames += 1;
        l.secs += dt;
        l.worst = l.worst.max(dt);
        if l.secs >= FPS_WINDOW {
            let ms = 1000.0 * l.secs / l.frames as f32;
            text.0 = format!(
                "FPS {:.0}  {ms:.1} ms  worst {:.1} ms",
                1000.0 / ms,
                1000.0 * l.worst
            );
            *l = FpsLabel::default();
        }
    }
}

/// `--clean`: hides everything but ships, fissures, dust and the sky (and
/// the `--clip-tour` label).
#[allow(clippy::type_complexity)]
fn clean_view(
    pool: Res<Pool>,
    mut q: Query<&mut Visibility>,
    fx: Query<Entity, Or<(With<Fx>, With<Billboard>)>>,
    ui: Query<
        Entity,
        (
            With<Node>,
            Without<ChildOf>,
            Without<TourLabel>,
            Without<FpsLabel>,
        ),
    >,
) {
    let hide: Vec<Entity> = fx
        .iter()
        .chain(ui.iter())
        .chain(pool.enemies.values().map(|&(e, _)| e))
        .chain(pool.missiles.iter().copied())
        .chain(pool.shots.iter().copied())
        .collect();
    for e in hide {
        if let Ok(mut vis) = q.get_mut(e) {
            *vis = Visibility::Hidden;
        }
    }
}

/// A spawned ship model's clip state (client only).
#[derive(Component)]
struct ShipAnim {
    /// The entity with the scene's `AnimationPlayer`.
    player: Entity,
    clips: models::Clips,
    current: ShipClip,
}

/// Plays each ship model's clip from its sim state and this frame's
/// events ([`next_ship_clip`]), crossfading [`CLIP_FADE_SECS`].
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn animate_ships(
    world: Res<SpaceWorld>,
    events: Res<SpaceEvents>,
    opts: Res<ViewOptions>,
    local: Option<Res<LocalPlayers>>,
    mut ships: Query<(&ShipView, &mut ShipAnim)>,
    mut players: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
    mut label: Query<&mut Text, With<TourLabel>>,
    graphs: Res<Assets<AnimationGraph>>,
    anim_clips: Res<Assets<AnimationClip>>,
) {
    let me = local_handle(local.as_deref());
    for (view, mut anim) in &mut ships {
        if opts.clip_tour && view.0 == me {
            let secs = (world.frame as f32 - opts.shots_from.max(0.0) * 60.0) / 60.0;
            let Ok((mut player, mut transitions)) = players.get_mut(anim.player) else {
                continue;
            };
            let len = |c: ShipClip| {
                let node = anim.clips.node(c.name())?;
                let graph = graphs.get(&anim.clips.graph)?;
                match &graph.get(node)?.node_type {
                    AnimationNodeType::Clip(h) => anim_clips.get(h).map(|a| a.duration()),
                    _ => None,
                }
            };
            let want = clip_tour_at(secs, len);
            if let Ok(mut text) = label.single_mut() {
                text.0 = match want {
                    Some(c) => format!("clip: {} ({CLIP_TOUR_SPEED}x)", c.name()),
                    None => "clip: idle".into(),
                };
            }
            let want = want.unwrap_or(ShipClip::Idle);
            if want == anim.current {
                continue;
            }
            anim.current = want;
            if let Some(node) = anim.clips.node(want.name()) {
                let fade = std::time::Duration::from_secs_f32(CLIP_FADE_SECS);
                let active = transitions.play(&mut player, node, fade);
                if want == ShipClip::Idle {
                    active.repeat();
                } else {
                    active.set_speed(CLIP_TOUR_SPEED);
                }
            }
            continue;
        }
        let Some(s) = world.ships.get(view.0) else {
            continue;
        };
        let Ok((mut player, mut transitions)) = players.get_mut(anim.player) else {
            continue;
        };
        let trigger = events
            .fresh()
            .filter_map(|ev| ShipClip::for_event(ev, s.handle))
            .max();
        let done = anim
            .clips
            .node(anim.current.name())
            .and_then(|n| player.animation(n))
            .is_none_or(|a| a.is_finished());
        let moving = s.vel.length_squared() > FLY_SPEED * FLY_SPEED;
        let Some(next) = next_ship_clip(anim.current, done, trigger, s.down(), moving) else {
            continue;
        };
        anim.current = next;
        let Some(node) = anim
            .clips
            .node(next.name())
            .or_else(|| anim.clips.node(models::IDLE_CLIP))
        else {
            continue;
        };
        let fade = std::time::Duration::from_secs_f32(CLIP_FADE_SECS);
        let active = transitions.play(&mut player, node, fade);
        if next.looping() {
            active.repeat();
        }
    }
}

/// A ship's glTF scene has spawned: start its clips ([`animate_ships`]
/// drives them) and give its `primary` material the player's tint (§ 6:
/// grayscale mechs are tinted per player by the client). Nothing else
/// about the model is touched.
#[allow(clippy::too_many_arguments)]
fn ship_model_ready(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    views: Query<(&ShipView, Option<&ShipClips>)>,
    mut players: Query<&mut AnimationPlayer>,
    names: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let root = ready.entity;
    let Ok((view, clips)) = views.get(root) else {
        return;
    };
    let mut parts = Vec::new();
    let mut source = None;
    for child in children.iter_descendants(root) {
        if let (Some(ShipClips(clips)), Ok(mut player)) = (clips, players.get_mut(child)) {
            let mut transitions = AnimationTransitions::new();
            if let Some(node) = clips.node(models::IDLE_CLIP) {
                transitions
                    .play(&mut player, node, std::time::Duration::ZERO)
                    .repeat();
            }
            commands
                .entity(child)
                .insert((AnimationGraphHandle(clips.graph.clone()), transitions));
            commands.entity(root).insert(ShipAnim {
                player: child,
                clips: clips.clone(),
                current: ShipClip::Idle,
            });
        }
        if let Ok((name, mat)) = names.get(child) {
            if name.0 == "primary" {
                parts.push(child);
                source.get_or_insert(mat.0.clone());
            }
        }
    }
    let Some(base) = source.and_then(|h| mats.get(&h).cloned()) else {
        warn!("ship model has no `primary` material to tint");
        return;
    };
    let tint = TINTS[view.0 % TINTS.len()];
    let tinted = |k: f32| {
        let c = base.base_color.to_linear();
        StandardMaterial {
            base_color: Color::from(LinearRgba::rgb(
                c.red * tint.red * k,
                c.green * tint.green * k,
                c.blue * tint.blue * k,
            )),
            ..base.clone()
        }
    };
    let live = mats.add(tinted(1.0));
    let down = mats.add(tinted(0.25));
    for &p in &parts {
        commands.entity(p).insert(MeshMaterial3d(live.clone()));
    }
    commands
        .entity(root)
        .insert(ShipParts { parts, live, down });
}

/// The world is gone (the demo flow left Battle): despawn the scene, hand
/// the screen back to the 2D camera and free the cursor.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn teardown_scene(
    mut commands: Commands,
    mut pool: ResMut<Pool>,
    scene: Query<Entity, With<SpaceScene>>,
    fx: Query<Entity, Or<(With<Fx>, With<Billboard>)>>,
    mut cams2d: Query<&mut Camera, With<Camera2d>>,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if !pool.built {
        return;
    }
    let pool = &mut *pool;
    pool.built = false;
    for e in scene
        .iter()
        .chain(fx.iter())
        .chain(pool.enemies.drain().map(|(_, (e, _))| e))
        .chain(pool.corpses.drain().map(|(_, e)| e))
        .chain(pool.missiles.drain(..))
        .chain(pool.shots.drain(..))
    {
        commands.entity(e).despawn();
    }
    for mut cam in &mut cams2d {
        cam.is_active = true;
    }
    if let Ok(mut cursor) = cursor.single_mut() {
        release_cursor(&mut cursor);
    }
}

/// The first local handle (the ship the camera follows).
pub fn local_handle(local: Option<&LocalPlayers>) -> usize {
    local.and_then(|l| l.0.first().copied()).unwrap_or(0)
}

/// The rotation drawn for a ship: the local undelayed aim for the local
/// human, the sim's aim otherwise.
fn ship_rotation(world: &SpaceState, i: usize, local: usize, aim: &LocalAim) -> Quat {
    let s = &world.ships[i];
    if i == local && aim.human && !s.down() {
        aim_rotation(aim.yaw, aim.pitch)
    } else {
        aim_rotation(s.yaw as f32, s.pitch as f32)
    }
}

#[allow(clippy::type_complexity)]
fn sync_ships(
    mut commands: Commands,
    world: Res<SpaceWorld>,
    kit: Res<Kit>,
    local: Option<Res<LocalPlayers>>,
    (aim, mechs): (Res<LocalAim>, Option<Res<ShipMechs>>),
    mut stores: ModelStores,
    mut ships: Query<(
        &ShipView,
        &mut Transform,
        Option<&mut MeshMaterial3d<StandardMaterial>>,
        Option<&ShipParts>,
    )>,
) {
    let me = local_handle(local.as_deref());
    let mechs = mechs.map(|m| m.clone()).unwrap_or_default();
    for (view, mut tf, mat, parts) in &mut ships {
        let Some(s) = world.ships.get(view.0) else {
            continue;
        };
        let facing = stores.look(mechs.get(view.0).model_id()).facing();
        tf.translation = to_vec3(s.pos);
        tf.rotation = ship_rotation(&world, view.0, me, &aim) * facing;
        if let Some(mut mat) = mat {
            let want = if s.down() {
                &kit.down_mat
            } else {
                &kit.ship_mats[view.0 % kit.ship_mats.len()]
            };
            if mat.0 != *want {
                mat.0 = want.clone();
            }
        }
        if let Some(p) = parts {
            let want = if s.down() { &p.down } else { &p.live };
            for &e in &p.parts {
                commands.entity(e).insert(MeshMaterial3d(want.clone()));
            }
        }
    }
}

/// Rotation from the sim's forward (-Z) to the velocity's direction.
fn along_velocity(v: FxVec3) -> Quat {
    let v = to_vec3(v);
    if v.length_squared() > 1e-6 {
        Quat::from_rotation_arc(Vec3::NEG_Z, v.normalize())
    } else {
        Quat::IDENTITY
    }
}

pub fn enemy_model(kind: SpaceEnemyKind) -> &'static str {
    match kind {
        SpaceEnemyKind::Swarmer => models::ids::SWARMER,
        SpaceEnemyKind::Spitter => models::ids::SPITTER,
        SpaceEnemyKind::Lancer => models::ids::LANCER,
        SpaceEnemyKind::Bloater => models::ids::BLOATER,
        SpaceEnemyKind::Brood => models::ids::BROOD,
        SpaceEnemyKind::Warden => models::ids::WARDEN,
        SpaceEnemyKind::Hunter => models::ids::HUNTER,
        SpaceEnemyKind::GoldWarden => models::ids::GOLD_WARDEN,
    }
}

/// An elite is drawn this much bigger than its kind (the sim's
/// `ELITE_SIZE_PCT`, from its hit radius): the gameplay size, not a fix
/// to a model.
fn enemy_scale(e: &SpaceEnemy) -> f32 {
    e.radius as f32 / e.kind.radius().max(1) as f32
}

/// The elite aura's radius around an elite's hit sphere (m per m).
const AURA_SCALE: f32 = 1.6;

#[allow(clippy::too_many_arguments)]
fn sync_enemies(
    mut commands: Commands,
    time: Res<Time>,
    world: Res<SpaceWorld>,
    events: Res<SpaceEvents>,
    mut stores: ModelStores,
    mut pool: ResMut<Pool>,
    mut tfs: Query<&mut Transform>,
    roles: Query<(), With<RoleAnim>>,
) {
    let pool = &mut *pool;
    let spin = time.elapsed_secs();
    for e in &world.enemies {
        let look = stores.look(enemy_model(e.kind));
        let model = matches!(look, Look::Model { .. });
        let rot = match e.kind {
            // The placeholders' motion: the gold ring faces the ship and
            // turns slowly, the Warden's cube tumbles, the Brood bobs
            // upright. Art's models fly along their velocity and play
            // their own clips (`animate_roles`).
            SpaceEnemyKind::GoldWarden if !model => Quat::from_rotation_z(spin),
            SpaceEnemyKind::Warden if !model => {
                Quat::from_euler(EulerRot::YXZ, spin * 0.7, spin * 0.4, 0.0)
            }
            SpaceEnemyKind::Brood if !model => Quat::from_rotation_y(spin * 0.3),
            // A Lancer winding up already faces its charge line.
            SpaceEnemyKind::Lancer if e.windup > 0 || e.dash > 0 => {
                along_velocity(e.aim) * look.facing()
            }
            _ => along_velocity(e.vel) * look.facing(),
        };
        let tf = Transform::from_translation(to_vec3(e.pos))
            .with_rotation(rot)
            .with_scale(Vec3::splat(enemy_scale(e)));
        match pool.enemies.get(&e.id) {
            Some(&(ent, _)) => {
                if let Ok(mut t) = tfs.get_mut(ent) {
                    *t = tf;
                }
            }
            None => {
                // A rollback brought a killed enemy back: drop its corpse.
                if let Some(corpse) = pool.corpses.remove(&e.id) {
                    commands.entity(corpse).despawn();
                }
                let ent = spawn_look(&mut commands, &look, tf);
                if let Look::Model {
                    clips: Some(clips), ..
                } = &look
                {
                    commands
                        .entity(ent)
                        .insert((EnemyView(e.id), RoleClips(clips.clone())))
                        .observe(role_model_ready);
                }
                if e.elite.is_some() {
                    // The aura is a child sized to the elite's hit sphere
                    // (in the model's unscaled frame): Art's unit-radius
                    // shell, scaled by code (§ 6 allows it for the aura,
                    // never for the creature).
                    let aura = stores.look(models::ids::ELITE_AURA);
                    let r = e.kind.radius() as f32 / SUB_M as f32 * AURA_SCALE;
                    let child =
                        spawn_look(&mut commands, &aura, Transform::from_scale(Vec3::splat(r)));
                    commands.entity(ent).add_child(child);
                }
                pool.enemies.insert(e.id, (ent, e.kind));
            }
        }
    }
    // Gone from the sim (killed, recalled, or rolled back before its
    // spawn). A killed role model stays as a corpse playing `death`.
    let killed: Vec<u32> = events
        .fresh()
        .filter_map(|ev| match *ev {
            SpaceEvent::Killed { id, .. } => Some(id),
            _ => None,
        })
        .collect();
    let corpses = &mut pool.corpses;
    pool.enemies.retain(|id, (ent, _)| {
        let alive = world.enemy_index(*id).is_some();
        if !alive {
            if killed.contains(id) && roles.contains(*ent) {
                commands.entity(*ent).insert(Dying(0.0));
                if let Some(old) = corpses.insert(*id, *ent) {
                    commands.entity(old).despawn();
                }
            } else {
                commands.entity(*ent).despawn();
            }
        }
        alive
    });
}

/// A role model's clips, until its glTF scene has spawned.
#[derive(Component)]
struct RoleClips(models::Clips);

/// The sim ID of the enemy a role model draws.
#[derive(Component)]
struct EnemyView(u32);

/// A spawned role model's clip state (client only).
#[derive(Component)]
struct RoleAnim {
    /// The entity with the scene's `AnimationPlayer`.
    player: Entity,
    clips: models::Clips,
    current: RoleClip,
}

/// A killed role model playing `death`; seconds since the kill.
#[derive(Component)]
struct Dying(f32);

/// A corpse is despawned this long after the kill even if its `death`
/// clip hasn't reported finished (s).
const CORPSE_MAX_SECS: f32 = 3.0;

/// A role model's glTF scene has spawned: give its `AnimationPlayer` the
/// role's graph and start `idle`. Nothing about the model is touched.
fn role_model_ready(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    clips: Query<&RoleClips>,
    mut players: Query<&mut AnimationPlayer>,
) {
    let root = ready.entity;
    let Ok(RoleClips(clips)) = clips.get(root) else {
        return;
    };
    for child in children.iter_descendants(root) {
        let Ok(mut player) = players.get_mut(child) else {
            continue;
        };
        let mut transitions = AnimationTransitions::new();
        if let Some(node) = clips.node(RoleClip::Idle.name()) {
            transitions
                .play(&mut player, node, std::time::Duration::ZERO)
                .repeat();
        }
        commands
            .entity(child)
            .insert((AnimationGraphHandle(clips.graph.clone()), transitions));
        commands.entity(root).insert(RoleAnim {
            player: child,
            clips: clips.clone(),
            current: RoleClip::Idle,
        });
        break;
    }
}

/// Plays each role model's clip from its sim state and this frame's events
/// ([`next_role_clip`]), crossfading [`CLIP_FADE_SECS`]; plays `death` on
/// corpses and despawns them when it ends. View only: it reads the sim,
/// never writes it, so a rollback just picks the clip again.
#[allow(clippy::type_complexity)]
fn animate_roles(
    mut commands: Commands,
    time: Res<Time>,
    world: Res<SpaceWorld>,
    events: Res<SpaceEvents>,
    mut pool: ResMut<Pool>,
    mut roles: Query<(Entity, &EnemyView, &mut RoleAnim, Option<&mut Dying>)>,
    mut players: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    let fired: Vec<u32> = events
        .fresh()
        .filter_map(|ev| match *ev {
            SpaceEvent::ShotFired { enemy, .. } => Some(enemy),
            _ => None,
        })
        .collect();
    let fade = std::time::Duration::from_secs_f32(CLIP_FADE_SECS);
    for (ent, view, mut anim, dying) in &mut roles {
        let Ok((mut player, mut transitions)) = players.get_mut(anim.player) else {
            continue;
        };
        let done = anim
            .clips
            .node(anim.current.name())
            .and_then(|n| player.animation(n))
            .is_none_or(|a| a.is_finished());
        if let Some(mut dying) = dying {
            dying.0 += time.delta_secs();
            if anim.current != RoleClip::Death {
                anim.current = RoleClip::Death;
                match anim.clips.node(RoleClip::Death.name()) {
                    Some(node) => {
                        transitions.play(&mut player, node, fade);
                    }
                    None => dying.0 = CORPSE_MAX_SECS,
                }
            } else if done || dying.0 >= CORPSE_MAX_SECS {
                commands.entity(ent).despawn();
                if pool.corpses.get(&view.0) == Some(&ent) {
                    pool.corpses.remove(&view.0);
                }
            }
            continue;
        }
        let Some(i) = world.enemy_index(view.0) else {
            continue;
        };
        let cue = RoleCue::of(&world.enemies[i], fired.contains(&view.0));
        let Some(next) = next_role_clip(anim.current, done, cue) else {
            continue;
        };
        anim.current = next;
        let Some(node) = anim.clips.node(next.name()) else {
            continue;
        };
        let active = transitions.play(&mut player, node, fade);
        if next.looping() {
            active.repeat();
        }
    }
}

/// Keeps `pool` at least `n` hidden entities long, then places the first
/// `n` at `place(i)` and hides the rest.
fn sync_pool(
    commands: &mut Commands,
    pool: &mut Vec<Entity>,
    look: &Look,
    n: usize,
    q: &mut Query<(&mut Transform, &mut Visibility)>,
    place: impl Fn(usize) -> Transform,
) {
    while pool.len() < n {
        let ent = spawn_look(commands, look, Transform::default());
        commands.entity(ent).insert(Visibility::Hidden);
        pool.push(ent);
    }
    for (i, &ent) in pool.iter().enumerate() {
        let Ok((mut tf, mut vis)) = q.get_mut(ent) else {
            continue;
        };
        if i < n {
            *tf = place(i);
            *vis = Visibility::Visible;
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

fn sync_missiles(
    mut commands: Commands,
    world: Res<SpaceWorld>,
    mut stores: ModelStores,
    mut pool: ResMut<Pool>,
    mut q: Query<(&mut Transform, &mut Visibility)>,
) {
    let look = stores.look(models::ids::MISSILE);
    let facing = look.facing();
    sync_pool(
        &mut commands,
        &mut pool.missiles,
        &look,
        world.missiles.len(),
        &mut q,
        |i| {
            let m = &world.missiles[i];
            Transform::from_translation(to_vec3(m.pos))
                .with_rotation(along_velocity(m.vel) * facing)
        },
    );
}

fn sync_shots(
    mut commands: Commands,
    world: Res<SpaceWorld>,
    mut stores: ModelStores,
    mut pool: ResMut<Pool>,
    mut q: Query<(&mut Transform, &mut Visibility)>,
) {
    let look = stores.look(models::ids::ENEMY_SHOT);
    sync_pool(
        &mut commands,
        &mut pool.shots,
        &look,
        world.shots.len(),
        &mut q,
        |i| Transform::from_translation(to_vec3(world.shots[i].pos)),
    );
}

/// Which of Art's strips an event plays, and how big (m), and where.
fn strip_for(
    ev: &SpaceEvent,
    world: &SpaceState,
    pool: &Pool,
    me: usize,
) -> Option<(&'static FxArt, f32, FxVec3)> {
    let kind_of = |id: u32| {
        world
            .enemy_index(id)
            .map(|i| world.enemies[i].kind)
            .or_else(|| pool.enemies.get(&id).map(|e| e.1))
    };
    Some(match *ev {
        SpaceEvent::Impact { pos, .. } => (&fx::HIT_ENEMY, FX_HIT_M, pos),
        SpaceEvent::Killed { id, pos, .. } => match kind_of(id)? {
            SpaceEnemyKind::Swarmer => (&fx::DEATH_SWARMER, FX_DEATH_TRASH_M, pos),
            SpaceEnemyKind::Spitter => (&fx::DEATH_SPITTER, FX_DEATH_TRASH_M, pos),
            SpaceEnemyKind::Lancer => (&fx::DEATH_LANCER, FX_DEATH_ROLE_M, pos),
            SpaceEnemyKind::Bloater => (&fx::DEATH_BLOATER, FX_DEATH_ROLE_M, pos),
            SpaceEnemyKind::Brood => (&fx::DEATH_BROOD, FX_DEATH_ROLE_M, pos),
            SpaceEnemyKind::Warden => (&fx::DEATH_WARDEN, FX_DEATH_ROLE_M, pos),
            SpaceEnemyKind::Hunter => (&fx::DEATH_SPITTER, FX_DEATH_HUNTER_M, pos),
            SpaceEnemyKind::GoldWarden => (&fx::DEATH_WARDEN, FX_DEATH_WARDEN_M, pos),
        },
        SpaceEvent::BlastBurst { pos, radius, .. } => (
            &fx::BLOATER_EXPLOSION,
            radius as f32 / SUB_M as f32 * 2.0,
            pos,
        ),
        SpaceEvent::ShipHit { ship, .. } if ship as usize == me => {
            (&fx::HIT_SHIP, FX_HIT_SHIP_M, world.ships.get(me)?.pos)
        }
        _ => return None,
    })
}

/// One-shot FX from the deduped events (`fx::SpaceEvents`): Art's strips
/// as billboards, splash spheres, burst rings.
#[allow(clippy::too_many_arguments)]
fn spawn_fx(
    mut commands: Commands,
    kit: Res<Kit>,
    world: Res<SpaceWorld>,
    pool: Res<Pool>,
    local: Option<Res<LocalPlayers>>,
    events: Res<SpaceEvents>,
    mut stores: ModelStores,
    billboards: Query<(), With<Billboard>>,
) {
    let me = local_handle(local.as_deref());
    let splash = SPLASH_RADIUS as f32 / SUB_M as f32;
    let burst = BURST_RADIUS as f32 / SUB_M as f32;
    let mut live = billboards.iter().count();
    for ev in events.fresh() {
        if let Some((strip, size, at)) = strip_for(ev, &world, &pool, me) {
            let ModelStores {
                art, images, mats, ..
            } = &mut stores;
            if let Some(image) = art.get(images, strip.id).filter(|_| live < MAX_BILLBOARDS) {
                live += 1;
                let material = mats.add(StandardMaterial {
                    base_color_texture: Some(image),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    cull_mode: None,
                    uv_transform: strip_uv(0, strip.frames),
                    ..default()
                });
                commands.spawn((
                    Billboard {
                        t: 0.0,
                        frame_secs: strip.frame_ms as f32 / 1000.0,
                        frames: strip.frames,
                        material: material.clone(),
                    },
                    Mesh3d(kit.quad.clone()),
                    MeshMaterial3d(material),
                    Transform::from_translation(to_vec3(at)).with_scale(Vec3::splat(size)),
                ));
            }
        }
        let (at, mesh, mat, max, size, linear) = match *ev {
            SpaceEvent::Impact { pos, .. } => {
                (pos, &kit.boom_mesh, &kit.splash_mat, 0.3, splash, false)
            }
            SpaceEvent::BurstFired { pos, .. } => {
                // A ring racing out to the burst's reach, over a faint shell.
                commands.spawn((
                    Fx {
                        t: 0.0,
                        max: 0.45,
                        size: burst,
                        linear: false,
                    },
                    Mesh3d(kit.boom_mesh.clone()),
                    MeshMaterial3d(kit.burst_mat.clone()),
                    Transform::from_translation(to_vec3(pos)).with_scale(Vec3::splat(0.1)),
                ));
                (
                    pos,
                    &kit.burst_ring_mesh,
                    &kit.burst_ring_mat,
                    BURST_RING_SECS,
                    burst,
                    true,
                )
            }
            SpaceEvent::ShipDown { pos, .. } => {
                (pos, &kit.boom_mesh, &kit.boom_mat, 0.8, 12.0, false)
            }
            _ => continue,
        };
        commands.spawn((
            Fx {
                t: 0.0,
                max,
                size,
                linear,
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(to_vec3(at)).with_scale(Vec3::splat(0.1)),
        ));
    }
}

/// UV window of frame `i` of an `n`-frame one-row strip.
fn strip_uv(i: u32, n: u32) -> bevy::math::Affine2 {
    let w = 1.0 / n.max(1) as f32;
    bevy::math::Affine2::from_scale_angle_translation(
        Vec2::new(w, 1.0),
        0.0,
        Vec2::new(i as f32 * w, 0.0),
    )
}

fn animate_fx(
    mut commands: Commands,
    time: Res<Time>,
    cam: Single<&Transform, (With<MainCam>, Without<Fx>)>,
    mut q: Query<(Entity, &mut Fx, &mut Transform)>,
) {
    for (e, mut fx, mut tf) in &mut q {
        fx.t += time.delta_secs();
        if fx.t >= fx.max {
            commands.entity(e).despawn();
            continue;
        }
        let k = fx.t / fx.max;
        if fx.linear {
            // Rings lie in their XZ plane: turn them to face the camera.
            tf.rotation = cam.rotation * Quat::from_rotation_x(FRAC_PI_2);
            tf.scale = Vec3::splat(0.1 + fx.size * k);
        } else {
            tf.scale = Vec3::splat(0.1 + fx.size * k.sqrt());
        }
    }
}

/// Steps each billboard's strip frame, faces it to the camera, and fades
/// the last frame out.
fn animate_billboards(
    mut commands: Commands,
    time: Res<Time>,
    cam: Single<&Transform, (With<MainCam>, Without<Billboard>)>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut q: Query<(Entity, &mut Billboard, &mut Transform)>,
) {
    for (e, mut b, mut tf) in &mut q {
        b.t += time.delta_secs();
        let total = b.frame_secs * b.frames as f32;
        if b.t >= total {
            commands.entity(e).despawn();
            continue;
        }
        tf.rotation = cam.rotation;
        let frame = ((b.t / b.frame_secs) as u32).min(b.frames - 1);
        if let Some(mut m) = mats.get_mut(&b.material) {
            m.uv_transform = strip_uv(frame, b.frames);
            let last = frame + 1 == b.frames;
            let fade = if last {
                1.0 - (b.t - frame as f32 * b.frame_secs) / b.frame_secs
            } else {
                1.0
            };
            m.base_color = Color::srgba(1.0, 1.0, 1.0, fade);
        }
    }
}

/// Chase camera at the sim's virtual eye offset (`CAM_BACK` / `CAM_UP`), so
/// the drawn lock-cone ring matches the sim's cone. A down ship's camera
/// pulls back and keeps watching.
pub fn camera(
    time: Res<Time>,
    world: Res<SpaceWorld>,
    local: Option<Res<LocalPlayers>>,
    aim: Res<LocalAim>,
    view: Res<ViewOptions>,
    mut cam: Single<&mut Transform, With<MainCam>>,
) {
    let me = local_handle(local.as_deref());
    let Some(ship) = world.ships.get(me) else {
        return;
    };
    let rot = ship_rotation(&world, me, me, &aim);
    let m = SUB_M as f32;
    let down = if ship.down() { 3.0 } else { 1.0 };
    let mut back = down * view.chase * m / CAM_BACK as f32;
    let mut focus = to_vec3(ship.pos);
    if view.frame_all {
        // Centre on the group and back off until its bounding sphere fits
        // the vertical FOV (with a margin).
        let n = world.ships.len().max(1) as f32;
        let c = world.ships.iter().map(|s| to_vec3(s.pos)).sum::<Vec3>() / n;
        let r = world
            .ships
            .iter()
            .map(|s| to_vec3(s.pos).distance(c))
            .fold(0.0, f32::max)
            + 3.0;
        // `back` is a multiple of the virtual eye's offset.
        let need = 1.3 * r / (FOV * 0.5).sin() / (CAM_BACK as f32 / m);
        focus = c;
        back = back.signum() * back.abs().max(need);
    }
    let offset = Vec3::new(
        0.0,
        back.abs() * CAM_UP as f32 / m,
        back * CAM_BACK as f32 / m,
    );
    let orbit = Quat::from_rotation_y(view.cam_yaw.to_radians());
    let target = focus + rot * (orbit * offset);
    let k = 1.0 - (-20.0 * time.delta_secs()).exp();
    cam.translation = cam.translation.lerp(target, k);
    if view.cam_yaw != 0.0 || view.frame_all {
        let up = rot * Vec3::Y;
        cam.look_at(focus, up);
        return;
    }
    // `--chase` < 0: in front of the ship, looking back at it (captures of
    // the model's front, where its `glow` parts are).
    cam.rotation = if view.chase < 0.0 {
        rot * Quat::from_rotation_y(std::f32::consts::PI)
    } else {
        rot
    };
}

/// Crosshair, lock-cone ring, lock diamonds, a small status line and the
/// end banners (markers, pointers, glow and the hull / cooldown / goal HUD
/// are `space_hud`'s).
#[allow(clippy::too_many_arguments)]
fn hud(
    mut g: Gizmos,
    world: Res<SpaceWorld>,
    local: Option<Res<LocalPlayers>>,
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<&Transform, With<MainCam>>,
    mut text: Single<&mut Text, (With<HudText>, Without<Banner>)>,
    mut banner: Single<(&mut Text, &mut TextColor), With<Banner>>,
    status: Res<crate::NetStatus>,
    aim: Res<LocalAim>,
) {
    let me = local_handle(local.as_deref());
    let Some(ship) = world.ships.get(me) else {
        return;
    };
    let v = crate::space_hud::View::new(&cam, window.width() / window.height().max(1.0));
    let tan = (FOV * 0.5).tan();
    let ring = |g: &mut Gizmos, c: Vec2, r: f32, color: Color| {
        g.linestrip(
            (0..=32).map(|i| v.world_at(c + Vec2::from_angle(i as f32 / 32.0 * TAU) * r)),
            color,
        );
    };
    if !ship.down() {
        let hit = world
            .events
            .iter()
            .any(|e| matches!(e, SpaceEvent::ShipHit { ship: s, .. } if *s as usize == me));
        let ch = if hit {
            Color::srgb(1.0, 0.2, 0.2)
        } else {
            Color::srgba(0.8, 1.0, 1.0, 0.9)
        };
        ring(&mut g, Vec2::ZERO, 0.018, ch);
        // Lock cone ring: the cone's half-angle projected at the eye.
        ring(
            &mut g,
            Vec2::ZERO,
            LOCK_CONE.tan() / tan,
            Color::srgba(0.4, 0.9, 1.0, 0.35),
        );
    }
    // Lock markers: enemies this ship's missiles are chasing.
    let mut chased: Vec<u32> = world
        .missiles
        .iter()
        .filter(|m| m.owner as usize == me)
        .map(|m| m.target)
        .collect();
    chased.sort_unstable();
    chased.dedup();
    for id in chased {
        let Some(e) = world.enemy_index(id).map(|i| &world.enemies[i]) else {
            continue;
        };
        let (s, depth) = v.project(to_vec3(e.pos));
        if !v.visible(s, depth) {
            continue;
        }
        let r = 0.012;
        g.linestrip(
            [Vec2::Y, Vec2::X, -Vec2::Y, -Vec2::X, Vec2::Y].map(|d| v.world_at(s + d * r)),
            C_LOCK,
        );
    }
    let out = ship.pos.length() > sim::space::BOUNDARY_RADIUS as i64;
    let look = if aim.human && !aim.grabbed {
        "\nclick to grab the mouse"
    } else {
        ""
    };
    text.0 = format!(
        "P{}  kills {}  team kills {}  enemies {}  shots {}  | {} | frame {}{}{look}",
        me + 1,
        ship.kills,
        world.kills,
        world.enemies.len(),
        world.shots.len(),
        status.0,
        world.frame,
        if out {
            "\nOUTSIDE THE MISSION BOUNDARY: turning back"
        } else {
            ""
        },
    );
    let (banner_text, color) = match world.mission.status {
        MissionStatus::Success => ("MISSION SUCCESS", Color::srgb(0.45, 0.95, 0.55)),
        MissionStatus::Failed => ("MISSION FAILED", Color::srgb(1.0, 0.4, 0.35)),
        MissionStatus::InProgress if ship.down() => ("SHIP DOWN", Color::srgb(1.0, 0.55, 0.35)),
        MissionStatus::InProgress => ("", Color::WHITE),
    };
    let (b, c) = &mut *banner;
    if b.0 != banner_text {
        b.0 = banner_text.to_string();
        c.0 = color;
    }
}

/// `--hit-spheres`: each ship's sim hit sphere as a wire sphere, to check
/// that the model sits on it (plan § 6: pivot = hit-sphere centre).
fn hit_spheres(view: Res<ViewOptions>, world: Res<SpaceWorld>, mut gizmos: Gizmos) {
    if !view.hit_spheres {
        return;
    }
    let r = space::SHIP_RADIUS as f32 / SUB_M as f32;
    for s in &world.ships {
        let at = to_vec3(s.pos);
        gizmos.sphere(
            Isometry3d::from_translation(at),
            r,
            Color::srgb(1.0, 0.2, 0.2),
        );
        gizmos.cross(Isometry3d::from_translation(at), 0.3, Color::WHITE);
    }
}

/// `--shots DIR` (SyncTest / p2p): from `--shots-from` (default sim
/// second 5), one screenshot every `--shots-every` frames (default 4: 15
/// fps) for `--shots-secs` (default 10 s), then quit (SyncTest pins the
/// clock to one 60 Hz tick per update for it). With `--offscreen` the
/// frames come from [`OffscreenTarget`] instead of the window.
#[allow(clippy::too_many_arguments)]
fn capture(
    mut commands: Commands,
    shots: Res<Shots>,
    view: Res<ViewOptions>,
    world: Res<SpaceWorld>,
    offscreen: Option<Res<OffscreenTarget>>,
    mut taken: Local<u32>,
    mut last: Local<u32>,
    mut drain: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    let every = view.shots_every.max(1);
    let count = (view.shots_secs.max(0.0) * 60.0) as u32 / every;
    let start = (view.shots_from.max(0.0) * 60.0) as u32;
    if world.frame < start || (*taken > 0 && world.frame < *last + every) {
        return;
    }
    if *taken >= count {
        *drain += 1;
        if *drain >= CAPTURE_DRAIN_UPDATES {
            exit.write(AppExit::Success);
        }
        return;
    }
    *last = world.frame;
    let path = shots.0.join(format!("frame_{:04}.png", *taken));
    let shot = match &offscreen {
        Some(target) => Screenshot::image(target.0.clone()),
        None => Screenshot::primary_window(),
    };
    commands.spawn(shot).observe(save_to_disk(path));
    *taken += 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission;

    /// Flies the demo flow's first 3D mission with the autoplay pilot for
    /// at most `minutes`; returns the world.
    fn fly(passive: bool, minutes: u32) -> SpaceState {
        let config = mission::config_from_save(&crate::save::SaveGame::default(), None);
        let mut world = mission::launch_space(&config);
        for _ in 0..minutes * 3600 {
            let input = autopilot(&world, 0, passive);
            world.step(&[input]);
            if world.mission.ended() {
                break;
            }
        }
        world
    }

    #[test]
    fn aim_at_matches_the_sim_basis() {
        for to in [
            Vec3::new(0.0, 0.0, -10.0),
            Vec3::new(10.0, 3.0, 0.0),
            Vec3::new(-4.0, -6.0, 9.0),
        ] {
            let (yaw, pitch) = aim_at(Vec3::ZERO, to);
            let input = aim_input(0, yaw, pitch);
            let (fwd, _, _) = space::basis(input.aim_yaw, input.aim_pitch);
            let f = Vec3::new(fwd.x as f32, fwd.y as f32, fwd.z as f32) / 65_536.0;
            assert!(f.dot(to.normalize()) > 0.999, "{to}: {f}");
        }
    }

    #[test]
    fn the_autoplay_pilot_wins_the_first_3d_mission() {
        let world = fly(false, 4);
        assert_eq!(
            world.mission.status,
            MissionStatus::Success,
            "{:?}",
            world.mission
        );
        assert!(!world.ships[0].down());
        let r = mission::result_from_space(&world, mission::space_outcome(&world).unwrap());
        println!(
            "won in {} with hull {} and {} kills",
            crate::flow::mission_time(r.ticks),
            world.ships[0].hull,
            r.kills
        );
    }

    #[test]
    fn role_clips_follow_the_telegraph() {
        use RoleClip::*;
        let cue = |windup, charging, fired, moving| RoleCue {
            windup,
            charging,
            fired,
            moving,
        };
        let still = cue(false, false, false, false);
        // Idle ↔ move with speed.
        assert_eq!(next_role_clip(Idle, true, still), None);
        assert_eq!(
            next_role_clip(Idle, true, cue(false, false, false, true)),
            Some(Move)
        );
        assert_eq!(next_role_clip(Move, false, still), Some(Idle));
        // The telegraph holds `windup`, its end plays `attack` once.
        assert_eq!(
            next_role_clip(Move, false, cue(true, false, false, true)),
            Some(Windup)
        );
        assert_eq!(
            next_role_clip(Windup, true, cue(true, false, false, false)),
            None
        );
        assert_eq!(next_role_clip(Windup, true, still), Some(Attack));
        assert_eq!(next_role_clip(Attack, false, still), None);
        assert_eq!(next_role_clip(Attack, true, still), Some(Idle));
        // A Lancer's dash is `attack`; a shot (re)starts it.
        assert_eq!(
            next_role_clip(Windup, true, cue(false, true, false, true)),
            Some(Attack)
        );
        assert_eq!(
            next_role_clip(Attack, false, cue(false, true, false, true)),
            None
        );
        assert_eq!(
            next_role_clip(Move, false, cue(false, false, true, true)),
            Some(Attack)
        );
        assert_eq!(
            next_role_clip(Attack, false, cue(false, false, true, false)),
            Some(Attack)
        );
        // `death` is final.
        assert_eq!(
            next_role_clip(Death, true, cue(true, true, true, true)),
            None
        );
        for c in [Idle, Move, Windup, Attack, Death] {
            assert!(models::ROLE_CLIP_NAMES.contains(&c.name()), "{c:?}");
        }
    }

    #[test]
    fn ship_clips_follow_ship_state() {
        use ShipClip::*;
        // Looping clips follow movement.
        assert_eq!(next_ship_clip(Idle, false, None, false, true), Some(Fly));
        assert_eq!(next_ship_clip(Fly, false, None, false, false), Some(Idle));
        assert_eq!(next_ship_clip(Fly, false, None, false, true), None);
        // A one-shot replaces a loop and plays to its end.
        assert_eq!(
            next_ship_clip(Fly, false, Some(Dash), false, true),
            Some(Dash)
        );
        assert_eq!(next_ship_clip(Dash, false, None, false, true), None);
        assert_eq!(next_ship_clip(Dash, true, None, false, true), Some(Fly));
        assert_eq!(next_ship_clip(Fire, true, None, false, false), Some(Idle));
        // A higher (or the same) one-shot interrupts; a lower one waits.
        assert_eq!(
            next_ship_clip(Fire, false, Some(Hit), false, true),
            Some(Hit)
        );
        assert_eq!(
            next_ship_clip(Fire, false, Some(Fire), false, true),
            Some(Fire)
        );
        assert_eq!(next_ship_clip(Hit, false, Some(Fire), false, true), None);
        assert_eq!(
            next_ship_clip(Hit, true, Some(Fire), false, true),
            Some(Fire)
        );
        // Hull 0: `down`, held, whatever else happens.
        assert_eq!(
            next_ship_clip(Fire, false, Some(Hit), true, true),
            Some(Down)
        );
        assert_eq!(next_ship_clip(Down, true, Some(Hit), true, false), None);
        // Events map to the right ship only.
        let dash = SpaceEvent::Dashed { ship: 1 };
        assert_eq!(ShipClip::for_event(&dash, 1), Some(Dash));
        assert_eq!(ShipClip::for_event(&dash, 0), None);
        let batch = SpaceEvent::BatchLaunched {
            ship: 0,
            missiles: 24,
        };
        assert_eq!(ShipClip::for_event(&batch, 0), Some(Fire));
        let hit = SpaceEvent::ShipHit {
            ship: 0,
            damage: 40,
            source: 7,
        };
        assert_eq!(ShipClip::for_event(&hit, 0), Some(Hit));
        for c in [Idle, Fly, Fire, Dash, Hit, Down] {
            assert!(models::CLIP_NAMES.contains(&c.name()), "{c:?}");
        }
    }

    /// The `--reckless` capture pilot (synctest's 1-player mission) fires,
    /// dashes, gets hit and goes down early enough for a 10 s capture.
    #[test]
    fn the_clip_tour_plays_each_clip_slowed_then_holds_down() {
        let len = |c: ShipClip| Some(if c == ShipClip::Fly { 1.0 } else { 0.5 });
        assert_eq!(clip_tour_at(-0.1, len), None);
        assert_eq!(clip_tour_at(0.0, len), Some(ShipClip::Fly));
        // fly spans 1.0 / speed + hold.
        let fly = 1.0 / CLIP_TOUR_SPEED + CLIP_TOUR_HOLD;
        assert_eq!(clip_tour_at(fly - 0.01, len), Some(ShipClip::Fly));
        assert_eq!(clip_tour_at(fly + 0.01, len), Some(ShipClip::Dash));
        assert_eq!(clip_tour_at(100.0, len), Some(ShipClip::Down));
        // A clip the model lacks is skipped after its hold.
        let none = |c: ShipClip| (c != ShipClip::Dash).then_some(0.5);
        let t = 0.5 / CLIP_TOUR_SPEED + CLIP_TOUR_HOLD + CLIP_TOUR_HOLD + 0.01;
        assert_eq!(clip_tour_at(t, none), Some(ShipClip::Fire));
    }

    #[test]
    fn the_reckless_pilot_fires_dashes_and_goes_down() {
        let mut world = SpaceState::new(space::SpaceParams::mission(1, 42));
        let (mut fired, mut dashed, mut hit) = (false, false, false);
        while !world.ships[0].down() && world.frame < 3 * 3600 {
            let input = reckless_autopilot(&world, 0);
            world.step(&[input]);
            for ev in &world.events {
                match ShipClip::for_event(ev, 0) {
                    Some(ShipClip::Fire) => fired = true,
                    Some(ShipClip::Dash) => dashed = true,
                    Some(ShipClip::Hit) => hit = true,
                    _ => {}
                }
            }
        }
        assert!(
            world.ships[0].down(),
            "still flying at {}: {:?}",
            world.frame,
            world.mission
        );
        assert!(fired && dashed && hit);
        println!("down at frame {}", world.frame);
    }

    #[test]
    fn a_pilot_who_never_fires_goes_down_and_fails() {
        let world = fly(true, 4);
        assert_eq!(world.mission.status, MissionStatus::Failed);
        assert!(world.ships[0].down());
        println!(
            "down at {}",
            crate::flow::mission_time(world.mission.end_frame)
        );
    }
}
