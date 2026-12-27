//! The 3D battle's client side (`--battle 3d`, design/BATTLE_3D_PLAN.md M1):
//! local input, and a placeholder 3D view of [`SpaceWorld`].
//!
//! Everything here runs outside the rollback schedule and only reads the
//! sim. Floats and `Time` are fine: nothing here feeds back into gameplay
//! except the [`NetInput`] built in `ReadInputs`.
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
    self, FxVec3, SpaceEvent, SpaceState, BURST_COOLDOWN, BURST_RADIUS, CAM_BACK, CAM_UP,
    DASH_COOLDOWN, PITCH_LIMIT, SHIP_HULL, SPLASH_RADIUS, SUB_M,
};
use sim::NetInput;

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

/// Sim position to Bevy metres.
pub fn to_vec3(v: FxVec3) -> Vec3 {
    Vec3::new(v.x as f32, v.y as f32, v.z as f32) / SUB_M as f32
}

fn aim_rotation(yaw: f32, pitch: f32) -> Quat {
    let k = TAU / 65_536.0;
    Quat::from_euler(EulerRot::YXZ, yaw * k, pitch * k, 0.0)
}

// ------------------------------------------------------------------ input

/// The local player's aim, integrated from mouse motion (aim steps).
#[derive(Resource, Default)]
pub struct LocalAim {
    pub yaw: f32,
    pub pitch: f32,
    /// Whether the local player is the mouse + keyboard (else a bot).
    pub human: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn read_space_inputs(
    mut commands: Commands,
    local_players: Res<LocalPlayers>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    motion: Option<Res<AccumulatedMouseMotion>>,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
    keyboard: Res<KeyboardPlayer>,
    mut aim: ResMut<LocalAim>,
    mut tick: Local<u32>,
) {
    *tick += 1;
    let mut grabbed = false;
    if let (Ok(mut cursor), Some(keys), Some(mouse)) = (cursor.single_mut(), &keys, &mouse) {
        if keyboard.0 {
            if keys.just_pressed(KeyCode::Escape) {
                cursor.grab_mode = CursorGrabMode::None;
                cursor.visible = true;
            } else if cursor.grab_mode == CursorGrabMode::None
                && mouse.just_pressed(MouseButton::Left)
            {
                cursor.grab_mode = CursorGrabMode::Locked;
                cursor.visible = false;
            }
        }
        grabbed = cursor.grab_mode != CursorGrabMode::None;
    }
    let mut local_inputs = HashMap::new();
    for (i, &handle) in local_players.0.iter().enumerate() {
        let input = match (&keys, &mouse) {
            (Some(keys), Some(mouse)) if i == 0 && keyboard.0 => {
                aim.human = true;
                if grabbed {
                    if let Some(m) = &motion {
                        aim.yaw -= m.delta.x * LOOK_STEPS_PER_PX;
                        aim.pitch = (aim.pitch - m.delta.y * LOOK_STEPS_PER_PX)
                            .clamp(-(PITCH_LIMIT as f32), PITCH_LIMIT as f32);
                    }
                }
                human_input(keys, mouse, grabbed, &aim)
            }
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

fn human_input(
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    grabbed: bool,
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
    if grabbed && mouse.pressed(MouseButton::Left) && !mouse.just_pressed(MouseButton::Left) {
        buttons |= INPUT_FIRE;
    }
    if grabbed && mouse.pressed(MouseButton::Right) {
        buttons |= INPUT_BURST;
    }
    NetInput {
        buttons,
        aim_yaw: (aim.yaw.round() as i64).rem_euclid(65_536) as u16,
        aim_pitch: aim.pitch.round() as i16,
        ..default()
    }
}

// ------------------------------------------------------------------ FX log

/// FX-worthy events of each newly simulated frame. Not rolled back: a frame
/// is recorded the first time it is simulated and re-simulations are
/// skipped. (M2 moves the 3D battle onto `fx::BattleEvents`' `(frame, key)`
/// dedupe, which also handles mispredicted frames.)
#[derive(Resource, Default)]
pub struct SpaceFxLog {
    last_frame: u32,
    pending: Vec<SpaceEvent>,
}

impl SpaceFxLog {
    pub fn record(&mut self, world: &SpaceState) {
        if world.frame <= self.last_frame {
            return;
        }
        self.last_frame = world.frame;
        self.pending.extend(world.events.iter().copied());
    }
}

// ------------------------------------------------------------------ view

/// Windowed 3D view: placeholder primitives, chase camera, gizmo HUD.
pub struct SpaceViewPlugin {
    /// `--shots DIR`: save frames for a capture, then quit.
    pub shots: Option<std::path::PathBuf>,
}

#[derive(Resource, Clone)]
struct Shots(std::path::PathBuf);

impl Plugin for SpaceViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SpaceFxLog>()
            .init_resource::<Pool>()
            .insert_resource(ClearColor(Color::srgb(0.01, 0.01, 0.025)))
            .insert_resource(GlobalAmbientLight {
                color: Color::WHITE,
                brightness: 250.0,
                ..default()
            })
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (
                    sync_ships,
                    sync_enemies,
                    sync_missiles,
                    spawn_fx,
                    animate_fx,
                    camera,
                    hud,
                )
                    .chain(),
            );
        if let Some(dir) = &self.shots {
            app.insert_resource(Shots(dir.clone()))
                .add_systems(Last, capture);
        }
    }
}

#[derive(Resource)]
struct Kit {
    ship_mesh: Handle<Mesh>,
    ship_mats: Vec<Handle<StandardMaterial>>,
    swarmer_mesh: Handle<Mesh>,
    swarmer_mat: Handle<StandardMaterial>,
    missile_mesh: Handle<Mesh>,
    missile_mat: Handle<StandardMaterial>,
    boom_mesh: Handle<Mesh>,
    splash_mat: Handle<StandardMaterial>,
    boom_mat: Handle<StandardMaterial>,
    burst_mat: Handle<StandardMaterial>,
}

#[derive(Component)]
struct MainCam;
#[derive(Component)]
struct HudText;
#[derive(Component)]
struct ShipView(usize);

/// Client-side entity bookkeeping (not sim state).
#[derive(Resource, Default)]
struct Pool {
    enemies: HashMap<u32, Entity>,
    missiles: Vec<Entity>,
}

/// A short-lived growing sphere (splash, kill, burst).
#[derive(Component)]
struct Fx {
    t: f32,
    max: f32,
    size: f32,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    world: Res<SpaceWorld>,
    mut gizmo_store: ResMut<GizmoConfigStore>,
) {
    let (gc, _) = gizmo_store.config_mut::<DefaultGizmoConfigGroup>();
    gc.depth_bias = -1.0; // gizmos are HUD: always on top
    gc.line.width = 2.0;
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
        swarmer_mesh: meshes.add(Cone {
            radius: 0.9,
            height: 2.6,
        }),
        swarmer_mat: emissive(&mut mats, LinearRgba::rgb(0.9, 0.12, 0.1), 2.0),
        missile_mesh: meshes.add(Capsule3d::new(0.25, 1.4)),
        missile_mat: emissive(&mut mats, LinearRgba::rgb(0.2, 0.9, 1.0), 10.0),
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
    };

    commands.spawn((
        MainCam,
        Camera3d::default(),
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
        DirectionalLight {
            illuminance: 4000.0,
            ..default()
        },
        Transform::from_xyz(1.0, 2.0, 1.5).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    for (i, _) in world.ships.iter().enumerate() {
        commands.spawn((
            ShipView(i),
            Mesh3d(kit.ship_mesh.clone()),
            MeshMaterial3d(kit.ship_mats[i % kit.ship_mats.len()].clone()),
            Transform::default(),
        ));
    }
    // Void fissures: a glowing tear with rings and a light, at the sim's points.
    let tear = meshes.add(Capsule3d::new(5.0, 160.0));
    let tear_mat = emissive(&mut mats, LinearRgba::rgb(0.7, 0.3, 1.0), 12.0);
    let ring = meshes.add(Torus::new(55.0, 58.0));
    let ring_mat = emissive(&mut mats, LinearRgba::rgb(0.5, 0.1, 0.9), 6.0);
    for &f in &world.fissures {
        let at = to_vec3(f);
        commands.spawn((
            Mesh3d(tear.clone()),
            MeshMaterial3d(tear_mat.clone()),
            Transform::from_translation(at),
        ));
        for k in 0..3 {
            commands.spawn((
                Mesh3d(ring.clone()),
                MeshMaterial3d(ring_mat.clone()),
                Transform::from_translation(at)
                    .with_rotation(
                        Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_z(k as f32 * 0.7),
                    )
                    .with_scale(Vec3::splat(1.0 + k as f32 * 0.35)),
            ));
        }
        commands.spawn((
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
    let dust = meshes.add(Cuboid::new(0.4, 0.4, 0.4));
    let dust_mat = mats.add(StandardMaterial {
        base_color: Color::srgb(0.3, 0.3, 0.4),
        ..default()
    });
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
            Mesh3d(dust.clone()),
            MeshMaterial3d(dust_mat.clone()),
            Transform::from_translation(p),
        ));
    }
    commands.spawn((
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
    commands.insert_resource(kit);
}

/// The first local handle (the ship the camera follows).
fn local_handle(local: Option<&LocalPlayers>) -> usize {
    local.and_then(|l| l.0.first().copied()).unwrap_or(0)
}

/// The rotation drawn for a ship: the local undelayed aim for the local
/// human, the sim's aim otherwise.
fn ship_rotation(world: &SpaceState, i: usize, local: usize, aim: &LocalAim) -> Quat {
    if i == local && aim.human {
        aim_rotation(aim.yaw, aim.pitch)
    } else {
        let s = &world.ships[i];
        aim_rotation(s.yaw as f32, s.pitch as f32)
    }
}

fn sync_ships(
    world: Res<SpaceWorld>,
    local: Option<Res<LocalPlayers>>,
    aim: Res<LocalAim>,
    mut ships: Query<(&ShipView, &mut Transform)>,
) {
    let me = local_handle(local.as_deref());
    for (view, mut tf) in &mut ships {
        let Some(s) = world.ships.get(view.0) else {
            continue;
        };
        tf.translation = to_vec3(s.pos);
        // The cone's tip is +Y; point it along the aim (-Z).
        tf.rotation = ship_rotation(&world, view.0, me, &aim) * Quat::from_rotation_x(-FRAC_PI_2);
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

fn sync_enemies(
    mut commands: Commands,
    world: Res<SpaceWorld>,
    kit: Res<Kit>,
    mut pool: ResMut<Pool>,
    mut tfs: Query<&mut Transform>,
) {
    let pool = &mut *pool;
    for e in &world.enemies {
        let tf = Transform::from_translation(to_vec3(e.pos)).with_rotation(along_velocity(e.vel));
        match pool.enemies.get(&e.id) {
            Some(&ent) => {
                if let Ok(mut t) = tfs.get_mut(ent) {
                    *t = tf;
                }
            }
            None => {
                let ent = commands
                    .spawn((
                        Mesh3d(kit.swarmer_mesh.clone()),
                        MeshMaterial3d(kit.swarmer_mat.clone()),
                        tf,
                    ))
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

fn sync_missiles(
    mut commands: Commands,
    world: Res<SpaceWorld>,
    kit: Res<Kit>,
    mut pool: ResMut<Pool>,
    mut q: Query<(&mut Transform, &mut Visibility)>,
) {
    while pool.missiles.len() < world.missiles.len() {
        let ent = commands
            .spawn((
                Mesh3d(kit.missile_mesh.clone()),
                MeshMaterial3d(kit.missile_mat.clone()),
                Transform::default(),
                Visibility::Hidden,
            ))
            .id();
        pool.missiles.push(ent);
    }
    for (i, &ent) in pool.missiles.iter().enumerate() {
        let Ok((mut tf, mut vis)) = q.get_mut(ent) else {
            continue;
        };
        match world.missiles.get(i) {
            Some(m) => {
                *tf = Transform::from_translation(to_vec3(m.pos))
                    .with_rotation(along_velocity(m.vel));
                *vis = Visibility::Visible;
            }
            None => *vis = Visibility::Hidden,
        }
    }
}

fn spawn_fx(mut commands: Commands, kit: Res<Kit>, mut log: ResMut<SpaceFxLog>) {
    let splash = SPLASH_RADIUS as f32 / SUB_M as f32;
    let burst = BURST_RADIUS as f32 / SUB_M as f32;
    for ev in log.pending.drain(..) {
        let (at, mat, max, size) = match ev {
            SpaceEvent::Impact { pos } => (pos, &kit.splash_mat, 0.3, splash),
            SpaceEvent::Killed { pos, .. } => (pos, &kit.boom_mat, 0.35, 2.4),
            SpaceEvent::BurstFired { pos, .. } => (pos, &kit.burst_mat, 0.45, burst),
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
/// the drawn lock-cone ring matches the sim's cone.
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
    let target = to_vec3(ship.pos) + rot * Vec3::new(0.0, CAM_UP as f32 / m, CAM_BACK as f32 / m);
    let k = 1.0 - (-20.0 * time.delta_secs()).exp();
    cam.translation = cam.translation.lerp(target, k);
    cam.rotation = rot;
}

fn hud(
    mut g: Gizmos,
    world: Res<SpaceWorld>,
    local: Option<Res<LocalPlayers>>,
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<&Transform, With<MainCam>>,
    mut text: Single<&mut Text, With<HudText>>,
    status: Res<crate::NetStatus>,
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
    let ring = |g: &mut Gizmos, c: Vec2, r: f32, color: Color| {
        g.linestrip(
            (0..=32).map(|i| world_at(c + Vec2::from_angle(i as f32 / 32.0 * TAU) * r)),
            color,
        );
    };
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
        let Some(i) = world.enemy_index(id) else {
            continue;
        };
        let v = inv.transform_point3(to_vec3(world.enemies[i].pos));
        let depth = -v.z;
        if depth <= 0.5 {
            continue;
        }
        let s = Vec2::new(v.x, v.y) / (depth * tan);
        if s.y.abs() > 1.0 || s.x.abs() > aspect {
            continue;
        }
        let r = 0.012;
        g.linestrip(
            [Vec2::Y, Vec2::X, -Vec2::Y, -Vec2::X, Vec2::Y].map(|d| world_at(s + d * r)),
            C_LOCK,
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
    text.0 = format!(
        "3D battle (M1 sim core) | {} | frame {}\n\
         P{} hull {:.0}%  kills {}  missiles {}  burst {}  dash {}\n\
         enemies {}  missiles in flight {}  team kills {}{}\n\
         mouse look (click to grab, Esc frees) | WASD fly | Space/Ctrl up/down | Shift dash | LMB missiles | RMB burst",
        status.0,
        world.frame,
        me + 1,
        100.0 * ship.hull as f32 / SHIP_HULL as f32,
        ship.kills,
        ship.missiles_fired,
        ready(ship.burst_cd, BURST_COOLDOWN),
        ready(ship.dash_cd, DASH_COOLDOWN),
        world.enemies.len(),
        world.missiles.len(),
        world.kills,
        if out { "\nOUTSIDE THE MISSION BOUNDARY: turning back" } else { "" },
    );
}

/// `--shots DIR`: from sim frame 300, one screenshot every 4 frames (15 fps)
/// for 10 s, then quit.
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
