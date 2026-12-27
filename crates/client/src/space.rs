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
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::platform::collections::HashMap;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use bevy_ggrs::{LocalInputs, LocalPlayers};
use sim::input::{
    INPUT_ASCEND, INPUT_BURST, INPUT_DASH, INPUT_DESCEND, INPUT_DOWN, INPUT_FIRE, INPUT_LEFT,
    INPUT_RIGHT, INPUT_UP,
};
use sim::space::{
    self, FxVec3, SpaceEnemyKind, SpaceEvent, SpaceState, BURST_COOLDOWN, BURST_RADIUS, CAM_BACK,
    CAM_UP, DASH_COOLDOWN, PITCH_LIMIT, SHIP_HULL, SPLASH_RADIUS, SUB_M,
};
use sim::{MissionStatus, NetInput};

use crate::fx::SpaceEvents;
use crate::input::KeyboardPlayer;
use crate::rollback::{GameConfig, SpaceWorld};

/// Camera field of view (the prototype's 70°).
const FOV: f32 = 70.0 * std::f32::consts::PI / 180.0;
/// Lock cone half-angle, for the ring (the sim tests cos² of the same 20°).
const LOCK_CONE: f32 = 20.0 * std::f32::consts::PI / 180.0;
/// Mouse look: aim steps (65 536 per turn) per pixel (prototype 0.0025 rad).
const LOOK_STEPS_PER_PX: f32 = 0.0025 * 65_536.0 / TAU;
/// HUD plane distance in front of the camera (gizmo HUD, as the prototype).
const HUD_D: f32 = 1.0;

const C_LOCK: Color = Color::srgb(0.2, 1.0, 1.0);
const C_HUNTER: Color = Color::srgb(1.0, 0.2, 1.0);
const C_WARDEN: Color = Color::srgb(1.0, 0.9, 0.2);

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

/// GGRS `ReadInputs` for SyncTest / p2p: the human on the first local
/// handle, scripted pilots on the rest (or all of them with `--bot`).
pub fn read_space_inputs(
    mut commands: Commands,
    local_players: Res<LocalPlayers>,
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
                let input = space::scripted_inputs(*tick, handle + 1)[handle];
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
    let nearest = |filter: fn(SpaceEnemyKind) -> bool| {
        world
            .enemies
            .iter()
            .filter(|e| filter(e.kind))
            .min_by_key(|e| (e.pos.dist_squared(ship.pos), e.id))
    };
    let target = nearest(SpaceEnemyKind::priority).or_else(|| nearest(|_| true));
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

// ------------------------------------------------------------------ view

/// Windowed 3D view: placeholder primitives, chase camera, gizmo HUD.
pub struct SpaceViewPlugin {
    /// `--shots DIR` (SyncTest / p2p only): save frames for a capture, then
    /// quit.
    pub shots: Option<std::path::PathBuf>,
}

#[derive(Resource, Clone)]
struct Shots(std::path::PathBuf);

impl Plugin for SpaceViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SpaceEvents>()
            .init_resource::<Pool>()
            .init_resource::<LocalAim>()
            .add_systems(Startup, make_kit)
            .add_systems(Update, update_aim)
            .add_systems(
                Update,
                (
                    build_scene,
                    sync_ships,
                    sync_enemies,
                    sync_missiles,
                    sync_shots,
                    spawn_fx,
                    animate_fx,
                    camera,
                    hud,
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
        if let Some(dir) = &self.shots {
            app.insert_resource(Shots(dir.clone()))
                .add_systems(Last, capture.run_if(resource_exists::<SpaceWorld>));
        }
    }
}

#[derive(Resource)]
struct Kit {
    ship_mesh: Handle<Mesh>,
    ship_mats: Vec<Handle<StandardMaterial>>,
    down_mat: Handle<StandardMaterial>,
    trash_mesh: Handle<Mesh>,
    swarmer_mat: Handle<StandardMaterial>,
    spitter_mat: Handle<StandardMaterial>,
    hunter_mesh: Handle<Mesh>,
    hunter_mat: Handle<StandardMaterial>,
    warden_mesh: Handle<Mesh>,
    warden_mat: Handle<StandardMaterial>,
    missile_mesh: Handle<Mesh>,
    missile_mat: Handle<StandardMaterial>,
    shot_mesh: Handle<Mesh>,
    shot_mat: Handle<StandardMaterial>,
    boom_mesh: Handle<Mesh>,
    splash_mat: Handle<StandardMaterial>,
    boom_mat: Handle<StandardMaterial>,
    burst_mat: Handle<StandardMaterial>,
    tear_mesh: Handle<Mesh>,
    tear_mat: Handle<StandardMaterial>,
    ring_mesh: Handle<Mesh>,
    ring_mat: Handle<StandardMaterial>,
    dust_mesh: Handle<Mesh>,
    dust_mat: Handle<StandardMaterial>,
}

/// Everything the battle scene spawned; despawned on teardown.
#[derive(Component)]
struct SpaceScene;
#[derive(Component)]
struct MainCam;
#[derive(Component)]
struct HudText;
#[derive(Component)]
struct Banner;
#[derive(Component)]
struct ShipView(usize);

/// Client-side entity bookkeeping (not sim state).
#[derive(Resource, Default)]
struct Pool {
    built: bool,
    enemies: HashMap<u32, Entity>,
    missiles: Vec<Entity>,
    shots: Vec<Entity>,
}

/// A short-lived growing sphere (splash, kill, burst).
#[derive(Component)]
struct Fx {
    t: f32,
    max: f32,
    size: f32,
}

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
    // Player tints (placeholder; Art's mech arrives in M3).
    let tints = [
        LinearRgba::rgb(0.3, 0.8, 1.0),
        LinearRgba::rgb(1.0, 0.75, 0.2),
        LinearRgba::rgb(0.4, 1.0, 0.4),
        LinearRgba::rgb(1.0, 0.4, 0.9),
    ];
    let kit = Kit {
        ship_mesh: meshes.add(Cone {
            radius: 1.2,
            height: 3.2,
        }),
        ship_mats: tints.iter().map(|&c| emissive(&mut mats, c, 1.5)).collect(),
        down_mat: mats.add(StandardMaterial {
            base_color: Color::srgb(0.25, 0.25, 0.28),
            ..default()
        }),
        trash_mesh: meshes.add(Cone {
            radius: 0.9,
            height: 2.6,
        }),
        swarmer_mat: emissive(&mut mats, LinearRgba::rgb(0.9, 0.12, 0.1), 2.0),
        spitter_mat: emissive(&mut mats, LinearRgba::rgb(0.9, 0.35, 0.6), 2.0),
        hunter_mesh: meshes.add(Sphere::new(3.0).mesh().ico(1).unwrap()),
        hunter_mat: emissive(&mut mats, LinearRgba::rgb(1.0, 0.1, 1.0), 6.0),
        warden_mesh: meshes.add(Torus::new(4.0, 8.0)),
        warden_mat: emissive(&mut mats, LinearRgba::rgb(1.0, 0.8, 0.1), 4.0),
        missile_mesh: meshes.add(Capsule3d::new(0.25, 1.4)),
        missile_mat: emissive(&mut mats, LinearRgba::rgb(0.2, 0.9, 1.0), 10.0),
        shot_mesh: meshes.add(Sphere::new(0.5).mesh().ico(1).unwrap()),
        shot_mat: emissive(&mut mats, LinearRgba::rgb(1.0, 0.3, 0.1), 12.0),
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
            Color::srgba(0.4, 0.8, 1.0, 0.12),
            LinearRgba::rgb(0.2, 0.5, 1.0),
        ),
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
) {
    if pool.built {
        return;
    }
    pool.built = true;
    events.reset();
    for mut cam in &mut cams2d {
        cam.is_active = false;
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
    commands.spawn((
        SpaceScene,
        MainCam,
        Camera3d::default(),
        Camera {
            order: 1,
            ..default()
        },
        IsDefaultUiCamera,
        Hdr,
        Bloom::NATURAL,
        Projection::Perspective(PerspectiveProjection {
            fov: FOV,
            near: 0.1,
            far: 6000.0,
            ..default()
        }),
        Transform::from_xyz(0.0, 7.0, 28.0),
    ));
    commands.spawn((
        SpaceScene,
        DirectionalLight {
            illuminance: 4000.0,
            ..default()
        },
        Transform::from_xyz(1.0, 2.0, 1.5).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    for (i, _) in world.ships.iter().enumerate() {
        commands.spawn((
            SpaceScene,
            ShipView(i),
            Mesh3d(kit.ship_mesh.clone()),
            MeshMaterial3d(kit.ship_mats[i % kit.ship_mats.len()].clone()),
            Transform::default(),
        ));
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
                intensity: 5.0e9,
                range: 1500.0,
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
            font_size: FontSize::Px(15.0),
            ..default()
        },
        TextColor(Color::srgb(0.85, 0.95, 1.0)),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(10.0),
            top: Val::Px(8.0),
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

/// The world is gone (the demo flow left Battle): despawn the scene, hand
/// the screen back to the 2D camera and free the cursor.
fn teardown_scene(
    mut commands: Commands,
    mut pool: ResMut<Pool>,
    scene: Query<Entity, With<SpaceScene>>,
    fx: Query<Entity, With<Fx>>,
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
        .chain(pool.enemies.drain().map(|(_, e)| e))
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
fn local_handle(local: Option<&LocalPlayers>) -> usize {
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

fn sync_ships(
    world: Res<SpaceWorld>,
    kit: Res<Kit>,
    local: Option<Res<LocalPlayers>>,
    aim: Res<LocalAim>,
    mut ships: Query<(
        &ShipView,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let me = local_handle(local.as_deref());
    for (view, mut tf, mut mat) in &mut ships {
        let Some(s) = world.ships.get(view.0) else {
            continue;
        };
        tf.translation = to_vec3(s.pos);
        // The cone's tip is +Y; point it along the aim (-Z).
        tf.rotation = ship_rotation(&world, view.0, me, &aim) * Quat::from_rotation_x(-FRAC_PI_2);
        let want = if s.down() {
            &kit.down_mat
        } else {
            &kit.ship_mats[view.0 % kit.ship_mats.len()]
        };
        if mat.0 != *want {
            mat.0 = want.clone();
        }
    }
}

fn along_velocity(v: FxVec3) -> Quat {
    let v = to_vec3(v);
    if v.length_squared() > 1e-6 {
        Quat::from_rotation_arc(Vec3::Y, v.normalize())
    } else {
        Quat::IDENTITY
    }
}

fn enemy_look(kit: &Kit, kind: SpaceEnemyKind) -> (&Handle<Mesh>, &Handle<StandardMaterial>) {
    match kind {
        SpaceEnemyKind::Swarmer => (&kit.trash_mesh, &kit.swarmer_mat),
        SpaceEnemyKind::Spitter => (&kit.trash_mesh, &kit.spitter_mat),
        SpaceEnemyKind::Hunter => (&kit.hunter_mesh, &kit.hunter_mat),
        SpaceEnemyKind::Warden => (&kit.warden_mesh, &kit.warden_mat),
    }
}

fn sync_enemies(
    mut commands: Commands,
    time: Res<Time>,
    world: Res<SpaceWorld>,
    kit: Res<Kit>,
    mut pool: ResMut<Pool>,
    mut tfs: Query<&mut Transform>,
) {
    let pool = &mut *pool;
    let spin = time.elapsed_secs();
    for e in &world.enemies {
        let rot = if e.kind == SpaceEnemyKind::Warden {
            // The gold ring faces the ship and turns slowly.
            Quat::from_rotation_z(spin)
        } else {
            along_velocity(e.vel)
        };
        let tf = Transform::from_translation(to_vec3(e.pos)).with_rotation(rot);
        match pool.enemies.get(&e.id) {
            Some(&ent) => {
                if let Ok(mut t) = tfs.get_mut(ent) {
                    *t = tf;
                }
            }
            None => {
                let (mesh, mat) = enemy_look(&kit, e.kind);
                let ent = commands
                    .spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), tf))
                    .id();
                pool.enemies.insert(e.id, ent);
            }
        }
    }
    // Gone from the sim (killed, or rolled back before its spawn).
    pool.enemies.retain(|id, ent| {
        let alive = world.enemy_index(*id).is_some();
        if !alive {
            commands.entity(*ent).despawn();
        }
        alive
    });
}

/// Keeps `pool` at least `n` hidden entities long, then places the first
/// `n` at `place(i)` and hides the rest.
fn sync_pool(
    commands: &mut Commands,
    pool: &mut Vec<Entity>,
    mesh: &Handle<Mesh>,
    mat: &Handle<StandardMaterial>,
    n: usize,
    q: &mut Query<(&mut Transform, &mut Visibility)>,
    place: impl Fn(usize) -> Transform,
) {
    while pool.len() < n {
        let ent = commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::default(),
                Visibility::Hidden,
            ))
            .id();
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
    kit: Res<Kit>,
    mut pool: ResMut<Pool>,
    mut q: Query<(&mut Transform, &mut Visibility)>,
) {
    sync_pool(
        &mut commands,
        &mut pool.missiles,
        &kit.missile_mesh,
        &kit.missile_mat,
        world.missiles.len(),
        &mut q,
        |i| {
            let m = &world.missiles[i];
            Transform::from_translation(to_vec3(m.pos)).with_rotation(along_velocity(m.vel))
        },
    );
}

fn sync_shots(
    mut commands: Commands,
    world: Res<SpaceWorld>,
    kit: Res<Kit>,
    mut pool: ResMut<Pool>,
    mut q: Query<(&mut Transform, &mut Visibility)>,
) {
    sync_pool(
        &mut commands,
        &mut pool.shots,
        &kit.shot_mesh,
        &kit.shot_mat,
        world.shots.len(),
        &mut q,
        |i| Transform::from_translation(to_vec3(world.shots[i].pos)),
    );
}

/// One-shot spheres from the deduped events (`fx::SpaceEvents`).
fn spawn_fx(mut commands: Commands, kit: Res<Kit>, events: Res<SpaceEvents>) {
    let splash = SPLASH_RADIUS as f32 / SUB_M as f32;
    let burst = BURST_RADIUS as f32 / SUB_M as f32;
    for ev in events.fresh() {
        let (at, mat, max, size) = match *ev {
            SpaceEvent::Impact { pos, .. } => (pos, &kit.splash_mat, 0.3, splash),
            SpaceEvent::Killed { pos, .. } => (pos, &kit.boom_mat, 0.35, 2.4),
            SpaceEvent::BurstFired { pos, .. } => (pos, &kit.burst_mat, 0.45, burst),
            SpaceEvent::ShipDown { pos, .. } => (pos, &kit.boom_mat, 0.8, 12.0),
            _ => continue,
        };
        commands.spawn((
            Fx { t: 0.0, max, size },
            Mesh3d(kit.boom_mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(to_vec3(at)).with_scale(Vec3::splat(0.1)),
        ));
    }
}

fn animate_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Fx, &mut Transform)>,
) {
    for (e, mut fx, mut tf) in &mut q {
        fx.t += time.delta_secs();
        if fx.t >= fx.max {
            commands.entity(e).despawn();
            continue;
        }
        tf.scale = Vec3::splat(0.1 + fx.size * (fx.t / fx.max).sqrt());
    }
}

/// Chase camera at the sim's virtual eye offset (`CAM_BACK` / `CAM_UP`), so
/// the drawn lock-cone ring matches the sim's cone. A down ship's camera
/// pulls back and keeps watching.
fn camera(
    time: Res<Time>,
    world: Res<SpaceWorld>,
    local: Option<Res<LocalPlayers>>,
    aim: Res<LocalAim>,
    mut cam: Single<&mut Transform, With<MainCam>>,
) {
    let me = local_handle(local.as_deref());
    let Some(ship) = world.ships.get(me) else {
        return;
    };
    let rot = ship_rotation(&world, me, me, &aim);
    let m = SUB_M as f32;
    let back = if ship.down() { 3.0 } else { 1.0 };
    let target = to_vec3(ship.pos)
        + rot * Vec3::new(0.0, back * CAM_UP as f32 / m, back * CAM_BACK as f32 / m);
    let k = 1.0 - (-20.0 * time.delta_secs()).exp();
    cam.translation = cam.translation.lerp(target, k);
    cam.rotation = rot;
}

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
    let tan = (FOV * 0.5).tan();
    let aspect = window.width() / window.height().max(1.0);
    let inv = cam.to_matrix().inverse();
    // Screen space in "height units": y in [-1, 1].
    let world_at = |s: Vec2| {
        cam.translation + cam.rotation * Vec3::new(s.x * HUD_D * tan, s.y * HUD_D * tan, -HUD_D)
    };
    let to_screen = |p: FxVec3| {
        let v = inv.transform_point3(to_vec3(p));
        let depth = -v.z;
        let s = Vec2::new(v.x, v.y) / (depth.max(1e-3) * tan);
        (depth > 0.5 && s.y.abs() <= 1.0 && s.x.abs() <= aspect).then_some(s)
    };
    let ring = |g: &mut Gizmos, c: Vec2, r: f32, color: Color| {
        g.linestrip(
            (0..=32).map(|i| world_at(c + Vec2::from_angle(i as f32 / 32.0 * TAU) * r)),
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
        let Some(s) = world
            .enemy_index(id)
            .and_then(|i| to_screen(world.enemies[i].pos))
        else {
            continue;
        };
        let r = 0.012;
        g.linestrip(
            [Vec2::Y, Vec2::X, -Vec2::Y, -Vec2::X, Vec2::Y].map(|d| world_at(s + d * r)),
            C_LOCK,
        );
    }
    // Priority targets: corner brackets and an HP bar (placeholder for M3's
    // markers and pointers).
    let mut targets = Vec::new();
    for e in world.priority_left() {
        let (color, name) = match e.kind {
            SpaceEnemyKind::Hunter => (C_HUNTER, "Hunter"),
            _ => (C_WARDEN, "Warden"),
        };
        let frac = e.hp as f32 / e.max_hp.max(1) as f32;
        let dist = e.pos.dist_squared(ship.pos).isqrt() / SUB_M as i64;
        targets.push(format!("{name} {:.0}% {dist} m", 100.0 * frac));
        let Some(s) = to_screen(e.pos) else {
            continue;
        };
        let r = 0.045;
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let c = s + Vec2::new(sx, sy) * r;
            g.line(
                world_at(c),
                world_at(c - Vec2::new(sx * r * 0.5, 0.0)),
                color,
            );
            g.line(
                world_at(c),
                world_at(c - Vec2::new(0.0, sy * r * 0.5)),
                color,
            );
        }
        let left = s + Vec2::new(-r, r * 1.4);
        g.line(
            world_at(left),
            world_at(left + Vec2::new(2.0 * r, 0.0)),
            Color::srgba(0.3, 0.3, 0.3, 0.8),
        );
        g.line(
            world_at(left),
            world_at(left + Vec2::new(2.0 * r * frac, 0.0)),
            color,
        );
    }
    let secs = |t: u16| t as f32 / 60.0;
    let ready = |cd: u16, full: u16| {
        if cd == 0 {
            "ready".to_string()
        } else {
            format!("{:.1}s", secs(cd).min(secs(full)))
        }
    };
    let out = ship.pos.length() > sim::space::BOUNDARY_RADIUS as i64;
    let goal = world.mission.goal_line().unwrap_or_default();
    let hull = if ship.down() {
        "DOWN".to_string()
    } else {
        format!("{:.0}%", 100.0 * ship.hull as f32 / SHIP_HULL as f32)
    };
    let look = if aim.human && !aim.grabbed {
        "\nclick to grab the mouse"
    } else {
        ""
    };
    text.0 = format!(
        "{goal}{}{}\n\
         P{} hull {hull}  kills {}  burst {}  dash {}\n\
         enemies {}  shots {}  team kills {}  | {} | frame {}{}{look}",
        if targets.is_empty() { "" } else { ":  " },
        targets.join("   "),
        me + 1,
        ship.kills,
        ready(ship.burst_cd, BURST_COOLDOWN),
        ready(ship.dash_cd, DASH_COOLDOWN),
        world.enemies.len(),
        world.shots.len(),
        world.kills,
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

/// `--shots DIR` (SyncTest / p2p): from sim frame 300, one screenshot every
/// 4 frames (15 fps) for 10 s, then quit.
fn capture(
    mut commands: Commands,
    shots: Res<Shots>,
    world: Res<SpaceWorld>,
    mut taken: Local<u32>,
    mut last: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    const START: u32 = 300;
    const COUNT: u32 = 150;
    if world.frame < START || world.frame < *last + 4 {
        return;
    }
    if *taken >= COUNT {
        exit.write(AppExit::Success);
        return;
    }
    *last = world.frame;
    let path = shots.0.join(format!("frame_{:04}.png", *taken));
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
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
