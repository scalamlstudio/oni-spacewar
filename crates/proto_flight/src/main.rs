//! THROWAWAY prototype for TAKOAI-146 (round 2: TAKOAI-147, round 3:
//! TAKOAI-148): a 3D
//! space-flight battle with high enemy density (Archwing / Ace Combat / Rez
//! style test).
//!
//! This binary is isolated on purpose. It does not use `sim`, `client`,
//! rollback or netcode, it reads wall-clock frame time and it uses `f32`
//! trig freely. None of this code is meant to survive into the real game.
//!
//! Run: `cargo run -p proto_flight --release` (see `--help` for flags).
//!
//! The skybox comes from the procedural galaxy (TAKOAI-150/155, `sky.rs`): J jumps
//! to the next galaxy of the universe, B cycles the background star count; G jumps
//! the player to another galactic position.

#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use bevy::camera::Hdr;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::{CursorGrabMode, CursorOptions, PresentMode, WindowResolution};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

mod fissure;
mod sky;

pub(crate) const FISSURE: Vec3 = Vec3::new(0.0, 0.0, -450.0);
const FOV: f32 = 70.0 * PI / 180.0;
const HUD_D: f32 = 1.0; // distance of the HUD plane in front of the camera
                        // ---- tuning (TAKOAI-147/148: Wei asks for tweaks by these names)
/// Missiles launched together in one batch while the left button is held.
const MISSILES_PER_BATCH: usize = 24;
/// Batches per second while held (24 x 2 = 48 missiles/s). The first leaves on the press.
const BATCHES_PER_SECOND: f32 = 2.0;
/// Half-angle of the forward cone missile targets are picked from.
const LOCK_CONE: f32 = 20.0 * PI / 180.0;
/// Max distance of a missile target from the camera.
const LOCK_RANGE: f32 = 420.0;
/// Damage of a direct missile hit to elites / priority targets (elite 6 HP,
/// hunter 80, warden 450). Trash and shooters die from any hit (`one_hit`).
const MISSILE_DAMAGE: f32 = 3.0;
/// Radius of the explosion at each missile impact; trash inside dies.
const SPLASH_RADIUS: f32 = 7.0;
/// Splash damage to elites / priority targets (trash and shooters inside die).
const SPLASH_DAMAGE: f32 = 1.0;
/// Radial burst (right mouse) radius and cooldown.
const BURST_RADIUS: f32 = 50.0;
const BURST_COOLDOWN: f32 = 4.0;
/// How long the burst rings take to expand to BURST_RADIUS, and how many.
const BURST_FX_TIME: f32 = 0.45;
const BURST_RINGS: usize = 4;
/// Size of the player mech relative to the art (was 1.0 in round 1).
const MECH_SCALE: f32 = 0.5;
/// Chase camera offset behind / above the mech (round 1: 12 / 3).
const CAM_BACK: f32 = 28.0;
const CAM_UP: f32 = 7.0;
const CORRIDOR_RADIUS: f32 = 30.0;
const CORRIDOR_DRIFT: f32 = 14.0;
const PLAYER_SPEED: f32 = 42.0;

// ---------------------------------------------------------------- config

#[derive(Resource, Clone)]
pub(crate) struct Cfg {
    count: usize,
    corridor: bool,
    /// 0 = off, 1 = priority + 20 nearest trash, 2 = every enemy in range
    arrows: u8,
    autoplay: bool,
    bench: bool,
    capture: Option<String>,
    capsule: bool,
    vsync: bool,
    galaxy_seed: u64,
    galaxy: u16,
    galaxy_pos: Option<[f64; 3]>,
    sky_shots: Option<String>,
    /// TAKOAI-154 void fissure.
    fissure: bool,
    fissure_mood: Option<String>,
    fissure_params: Option<String>,
    fissure_shots: Option<String>,
    /// TAKOAI-160: fixed-step motion frames of the fissure and rings.
    fissure_motion: Option<String>,
    motion_caption: String,
}

fn parse_args() -> Option<Cfg> {
    let args: Vec<String> = std::env::args().collect();
    let mut cfg = Cfg {
        count: 300,
        corridor: false,
        arrows: 1,
        autoplay: false,
        bench: false,
        capture: None,
        capsule: false,
        vsync: false,
        galaxy_seed: 1,
        galaxy: 0,
        galaxy_pos: None,
        sky_shots: None,
        fissure: true,
        fissure_mood: None,
        fissure_params: None,
        fissure_shots: None,
        fissure_motion: None,
        motion_caption: String::new(),
    };
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--count" => {
                i += 1;
                cfg.count = args[i].parse().expect("--count N");
            }
            "--corridor" => cfg.corridor = true,
            "--no-arrows" => cfg.arrows = 0,
            "--all-arrows" => cfg.arrows = 2,
            "--autoplay" => cfg.autoplay = true,
            "--bench" => {
                cfg.bench = true;
                cfg.autoplay = true;
            }
            "--capture" => {
                i += 1;
                cfg.capture = Some(args[i].clone());
                cfg.autoplay = true;
            }
            "--capsule" => cfg.capsule = true,
            "--vsync" => cfg.vsync = true,
            "--galaxy-seed" => {
                i += 1;
                cfg.galaxy_seed = args[i].parse().expect("--galaxy-seed N");
            }
            "--galaxy" => {
                i += 1;
                cfg.galaxy = args[i].parse().expect("--galaxy N (0 = home)");
            }
            "--galaxy-pos" => {
                i += 1;
                let v: Vec<f64> = args[i]
                    .split(',')
                    .map(|x| x.parse().expect("--galaxy-pos X,Y,Z (pc)"))
                    .collect();
                cfg.galaxy_pos = Some([v[0], v[1], v[2]]);
            }
            "--sky-shots" => {
                i += 1;
                cfg.sky_shots = Some(args[i].clone());
                cfg.count = 0;
            }
            "--no-fissure" => cfg.fissure = false,
            "--fissure-mood" => {
                i += 1;
                cfg.fissure_mood = Some(args[i].clone());
            }
            "--fissure-params" => {
                i += 1;
                cfg.fissure_params = Some(args[i].clone());
            }
            "--fissure-shots" => {
                i += 1;
                cfg.fissure_shots = Some(args[i].clone());
            }
            "--fissure-motion" => {
                i += 1;
                cfg.fissure_motion = Some(args[i].clone());
            }
            "--fissure-dump" => {
                print!("{}", fissure::FissureParams::mood(&args[i + 1]).to_text());
                return None;
            }
            "--make-gif" => {
                make_gif(&args[i + 1], &args[i + 2]);
                return None;
            }
            "--help" | "-h" => {
                println!(
                    "proto_flight [--count 100|300|500] [--corridor] [--no-arrows|--all-arrows] [--capsule] [--vsync]\n\
                     \x20            [--galaxy-seed N] [--galaxy N] [--galaxy-pos X,Y,Z] [--sky-shots DIR]\n\
                     \x20            [--no-fissure] [--fissure-mood pearl|violet|natural|yellow|pink] [--fissure-params FILE]\n\
                     \x20            [--fissure-shots DIR] [--fissure-motion DIR] | --fissure-dump MOOD\n\
                     \x20            [--autoplay] [--bench] [--capture DIR] | --make-gif DIR OUT.gif"
                );
                return None;
            }
            other => panic!("unknown flag {other}"),
        }
        i += 1;
    }
    Some(cfg)
}

// ---------------------------------------------------------------- state

#[derive(Resource)]
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    fn unit(&mut self) -> Vec3 {
        loop {
            let v = Vec3::new(
                self.range(-1., 1.),
                self.range(-1., 1.),
                self.range(-1., 1.),
            );
            let l = v.length_squared();
            if l > 0.01 && l <= 1.0 {
                return v / l.sqrt();
            }
        }
    }
}

#[derive(Resource)]
struct Kit {
    trash_mesh: Handle<Mesh>,
    trash_mat: Handle<StandardMaterial>,
    shooter_mat: Handle<StandardMaterial>,
    elite_mesh: Handle<Mesh>,
    elite_mat: Handle<StandardMaterial>,
    hunter_mesh: Handle<Mesh>,
    hunter_mat: Handle<StandardMaterial>,
    warden_mesh: Handle<Mesh>,
    warden_mat: Handle<StandardMaterial>,
    bullet_mesh: Handle<Mesh>,
    ebullet_mat: Handle<StandardMaterial>,
    missile_mesh: Handle<Mesh>,
    missile_mat: Handle<StandardMaterial>,
    boom_mesh: Handle<Mesh>,
    boom_mat: Handle<StandardMaterial>,
    burst_mat: Handle<StandardMaterial>,
    ring_mesh: Handle<Mesh>,
    ring_mat: Handle<StandardMaterial>,
    splash_mat: Handle<StandardMaterial>,
}

#[derive(Component)]
struct Player {
    vel: Vec3,
    yaw: f32,
    pitch: f32,
    dash_cd: f32,
    iframes: f32,
    hp: f32,
    since_hit: f32,
    downs: u32,
    rail_z: f32,
    hit_flash: f32,
}

#[derive(Component)]
pub(crate) struct MainCam;
#[derive(Component)]
struct Hud;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Trash,
    Shooter,
    Elite,
    Hunter,
    Warden,
}
impl Kind {
    fn radius(self) -> f32 {
        match self {
            Kind::Trash | Kind::Shooter => 1.3,
            Kind::Elite => 2.2,
            Kind::Hunter => 3.5,
            Kind::Warden => 8.0,
        }
    }
    fn priority(self) -> bool {
        matches!(self, Kind::Hunter | Kind::Warden)
    }
    fn trash_like(self) -> bool {
        !self.priority()
    }
    /// Trash and shooters die from any missile hit, splash or burst (TAKOAI-148).
    fn one_hit(self) -> bool {
        matches!(self, Kind::Trash | Kind::Shooter)
    }
}

#[derive(Component)]
struct Enemy {
    kind: Kind,
    hp: f32,
    max: f32,
    vel: Vec3,
    cd: f32,
    offset: Vec3,
    burst_left: u8,
}

#[derive(Component)]
struct Bullet {
    vel: Vec3,
    life: f32,
    dmg: f32,
    hostile: bool,
}

#[derive(Component)]
struct Missile {
    target: Entity,
    vel: Vec3,
    life: f32,
}

#[derive(Component)]
struct Boom {
    t: f32,
    max: f32,
    size: f32,
}

#[derive(Component)]
struct BurstFx {
    t: f32,
    /// Base orientation of this ring (sphere shell when None).
    ring: Option<Quat>,
    spin: f32,
}

#[derive(Resource, Default)]
struct Combat {
    /// Time until the next batch may launch (counts down whether held or not,
    /// so tapping can't beat BATCHES_PER_SECOND).
    batch_cd: f32,
    fired: u32,
    batches: u32,
    burst_cd: f32,
    kills: u32,
    prio_kills: u32,
    hunter_respawn: f32,
    warden_respawn: f32,
    volley_kills_last: u32,
    splash_kills: u32,
}

/// What the player wants this frame, from keyboard/mouse or the autopilot.
#[derive(Resource, Default)]
struct Intent {
    mv: Vec3,
    look: Vec2,
    abs_look: Option<(f32, f32)>,
    /// Left mouse held: missile batches.
    missiles: bool,
    /// Right mouse pressed: radial burst.
    burst: bool,
    dash: bool,
}

#[derive(Resource)]
struct Bench {
    phase: usize,
    t: f32,
    frames: u32,
    time: f32,
    worst: f32,
    alive: u64,
    lines: Vec<String>,
    shots: u32,
    shot_t: f32,
}

// ---------------------------------------------------------------- app

fn main() {
    let Some(cfg) = parse_args() else { return };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..").to_string();
    let mut app = App::new();
    if cfg.fissure_motion.is_some() {
        // Every frame advances exactly one 15 fps step, whatever the real
        // frame rate, so captured motion plays back at true speed.
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / MOTION_FPS as f64),
        ));
    }
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "proto_flight — TAKOAI-146 throwaway".into(),
                    resolution: WindowResolution::new(1280, 720).with_scale_factor_override(1.0),
                    present_mode: if cfg.vsync {
                        PresentMode::AutoVsync
                    } else {
                        PresentMode::AutoNoVsync
                    },
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: root,
                ..default()
            }),
    )
    .add_plugins((
        FrameTimeDiagnosticsPlugin::default(),
        fissure::FissurePlugin,
    ))
    .insert_resource(fissure::params_from_cfg(&cfg))
    .insert_resource(sky::Sky::new(cfg.galaxy_seed, cfg.galaxy, cfg.galaxy_pos))
    .insert_resource(cfg)
    .insert_resource(Rng(0x9E37_79B9_7F4A_7C15))
    .insert_resource(ClearColor(Color::srgb(0.01, 0.01, 0.025)))
    .insert_resource(GlobalAmbientLight {
        color: Color::WHITE,
        brightness: 250.0,
        ..default()
    })
    .init_resource::<Combat>()
    .init_resource::<Intent>()
    .insert_resource(Bench {
        phase: 0,
        t: 0.0,
        frames: 0,
        time: 0.0,
        worst: 0.0,
        alive: 0,
        lines: vec![],
        shots: 0,
        shot_t: 0.0,
    })
    .add_systems(Startup, (setup, sky::setup_sky).chain())
    .add_systems(
        Update,
        (
            read_input,
            fissure::fissure_input,
            sky::sky_input,
            sky_shots,
            autopilot,
            move_player,
            follow_camera,
            fissure_shots,
            fissure_motion,
            fissure::orbit_camera,
            fissure::rebuild,
            fissure::animate,
            weapons,
            enemy_ai,
            projectiles,
            spawner,
            fx,
            hud_gizmos,
            hud_text,
            bench_and_capture,
        )
            .chain(),
    )
    .run();
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
    cfg: Res<Cfg>,
    mut gizmo_store: ResMut<GizmoConfigStore>,
    mut rng: ResMut<Rng>,
) {
    let (gc, _) = gizmo_store.config_mut::<DefaultGizmoConfigGroup>();
    gc.depth_bias = -1.0; // all gizmos are HUD: always on top
    gc.line.width = 2.0;

    let emissive = |mats: &mut Assets<StandardMaterial>, c: LinearRgba, k: f32| {
        mats.add(StandardMaterial {
            base_color: Color::from(c),
            emissive: c * k,
            ..default()
        })
    };
    let kit = Kit {
        trash_mesh: meshes.add(Cone {
            radius: 0.9,
            height: 2.6,
        }),
        trash_mat: emissive(&mut mats, LinearRgba::rgb(0.9, 0.12, 0.1), 2.0),
        shooter_mat: emissive(&mut mats, LinearRgba::rgb(0.9, 0.35, 0.6), 2.0),
        elite_mesh: meshes.add(Cuboid::new(2.6, 2.6, 2.6)),
        elite_mat: emissive(&mut mats, LinearRgba::rgb(1.0, 0.55, 0.05), 3.0),
        hunter_mesh: meshes.add(Sphere::new(3.0).mesh().ico(1).unwrap()),
        hunter_mat: emissive(&mut mats, LinearRgba::rgb(1.0, 0.1, 1.0), 6.0),
        warden_mesh: meshes.add(Torus::new(4.0, 8.0)),
        warden_mat: emissive(&mut mats, LinearRgba::rgb(1.0, 0.8, 0.1), 4.0),
        bullet_mesh: meshes.add(Sphere::new(0.35).mesh().ico(1).unwrap()),
        ebullet_mat: emissive(&mut mats, LinearRgba::rgb(1.0, 0.3, 0.05), 8.0),
        missile_mesh: meshes.add(Capsule3d::new(0.25, 1.4)),
        missile_mat: emissive(&mut mats, LinearRgba::rgb(0.2, 0.9, 1.0), 10.0),
        boom_mesh: meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap()),
        boom_mat: mats.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.6, 0.2, 0.5),
            emissive: LinearRgba::rgb(4.0, 1.6, 0.3),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        }),
        burst_mat: mats.add(StandardMaterial {
            base_color: Color::srgba(0.4, 0.8, 1.0, 0.12),
            emissive: LinearRgba::rgb(0.2, 0.5, 1.0),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        }),
        splash_mat: mats.add(StandardMaterial {
            base_color: Color::srgba(0.6, 0.9, 1.0, 0.25),
            emissive: LinearRgba::rgb(1.5, 2.5, 3.0),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        }),
        // unit-radius thin ring; scaled to the burst radius
        ring_mesh: meshes.add(
            Torus::new(0.97, 1.0)
                .mesh()
                .minor_resolution(6)
                .major_resolution(64),
        ),
        ring_mat: mats.add(StandardMaterial {
            base_color: Color::srgba(0.5, 0.9, 1.0, 0.9),
            emissive: LinearRgba::rgb(2.0, 6.0, 12.0),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        }),
    };

    // Camera
    commands.spawn((
        MainCam,
        Camera3d::default(),
        Hdr,
        Bloom::NATURAL,
        Projection::Perspective(PerspectiveProjection {
            fov: FOV,
            near: 0.1,
            far: 4000.0,
            ..default()
        }),
        Transform::from_xyz(0.0, CAM_UP, CAM_BACK),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 4000.0,
            ..default()
        },
        Transform::from_xyz(1.0, 2.0, 1.5).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    // Player
    let player = commands
        .spawn((
            Player {
                vel: Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
                dash_cd: 0.0,
                iframes: 0.0,
                hp: 100.0,
                since_hit: 10.0,
                downs: 0,
                rail_z: 0.0,
                hit_flash: 0.0,
            },
            Transform::default(),
            Visibility::default(),
        ))
        .id();
    // All player visuals hang off one scaled body so MECH_SCALE sizes them together.
    let body = commands
        .spawn((
            Transform::from_scale(Vec3::splat(MECH_SCALE)),
            Visibility::default(),
            ChildOf(player),
        ))
        .id();
    let player = body;
    if cfg.capsule {
        let m = meshes.add(Capsule3d::new(0.8, 2.0));
        let mat = mats.add(StandardMaterial {
            base_color: Color::srgb(0.6, 0.7, 0.8),
            ..default()
        });
        commands.entity(player).with_child((
            Mesh3d(m),
            MeshMaterial3d(mat),
            Transform::from_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
        ));
    } else {
        // Rounded mech study from Art; glTF faces +Z, Bevy forward is -Z.
        commands.entity(player).with_child((
            bevy::world_serialization::WorldAssetRoot(assets.load(
                GltfAssetLabel::Scene(0).from_asset("design/art/battleship-mech-3d/mech.glb"),
            )),
            Transform::from_xyz(0.0, -1.0, 0.0).with_rotation(Quat::from_rotation_y(PI)),
        ));
    }
    // engine glow so the player reads against the dark
    let glow = meshes.add(Sphere::new(0.35).mesh().ico(1).unwrap());
    let glow_mat = emissive(&mut mats, LinearRgba::rgb(0.3, 0.8, 1.0), 10.0);
    commands.entity(player).with_child((
        Mesh3d(glow),
        MeshMaterial3d(glow_mat),
        Transform::from_xyz(0.0, -0.6, 1.4),
    ));

    // The void fissure (TAKOAI-154) is built by `fissure::rebuild`.

    // The sky is the procedural galaxy skybox (sky.rs, TAKOAI-150).
    // Some dust near the play space so speed reads.
    let dust = meshes.add(Cuboid::new(0.4, 0.4, 0.4));
    let dust_mat = mats.add(StandardMaterial {
        base_color: Color::srgb(0.3, 0.3, 0.4),
        ..default()
    });
    for _ in 0..800 {
        let p = Vec3::new(
            rng.range(-300., 300.),
            rng.range(-200., 200.),
            rng.range(-500., 150.),
        );
        commands.spawn((
            Mesh3d(dust.clone()),
            MeshMaterial3d(dust_mat.clone()),
            Transform::from_translation(p),
        ));
    }

    commands.spawn((
        Hud,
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

// ---------------------------------------------------------------- input

fn read_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut cursor: Single<&mut CursorOptions>,
    mut intent: ResMut<Intent>,
    mut cfg: ResMut<Cfg>,
    mut commands: Commands,
    enemies: Query<Entity, With<Enemy>>,
    mut player: Single<(&mut Player, &mut Transform)>,
    mut combat: ResMut<Combat>,
) {
    if keys.just_pressed(KeyCode::Digit1) {
        cfg.count = 100;
    }
    if keys.just_pressed(KeyCode::Digit2) {
        cfg.count = 300;
    }
    if keys.just_pressed(KeyCode::Digit3) {
        cfg.count = 500;
    }
    if keys.just_pressed(KeyCode::KeyC) {
        cfg.corridor = !cfg.corridor;
        let (p, t) = &mut *player;
        p.rail_z = t.translation.z.clamp(-330.0, 0.0);
    }
    if keys.just_pressed(KeyCode::KeyI) {
        cfg.arrows = (cfg.arrows + 1) % 3;
    }
    if keys.just_pressed(KeyCode::KeyP) {
        cfg.autoplay = !cfg.autoplay;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        for e in &enemies {
            commands.entity(e).despawn();
        }
        let (p, t) = &mut *player;
        **t = Transform::default();
        p.vel = Vec3::ZERO;
        p.yaw = 0.0;
        p.pitch = 0.0;
        p.hp = 100.0;
        p.rail_z = 0.0;
        *combat = Combat::default();
    }
    if keys.just_pressed(KeyCode::Escape) {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
    let grabbed = cursor.grab_mode != CursorGrabMode::None;
    if !grabbed && mouse.just_pressed(MouseButton::Left) && !cfg.autoplay {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
        *intent = Intent::default();
        return;
    }
    if cfg.autoplay {
        return;
    }
    let axis =
        |a: KeyCode, b: KeyCode| keys.pressed(a) as i32 as f32 - keys.pressed(b) as i32 as f32;
    intent.mv = Vec3::new(
        axis(KeyCode::KeyD, KeyCode::KeyA),
        axis(KeyCode::Space, KeyCode::ControlLeft),
        axis(KeyCode::KeyW, KeyCode::KeyS),
    );
    intent.look = if grabbed {
        motion.delta * 0.0025
    } else {
        Vec2::ZERO
    };
    intent.abs_look = None;
    intent.missiles = grabbed && mouse.pressed(MouseButton::Left);
    intent.burst = grabbed && mouse.just_pressed(MouseButton::Right);
    intent.dash = keys.just_pressed(KeyCode::ShiftLeft);
}

/// Scripted pilot used for `--bench`, `--capture` and the P toggle: sweeps the
/// view across the fissure front, holds missile auto-fire and bursts.
fn autopilot(
    cfg: Res<Cfg>,
    time: Res<Time>,
    mut intent: ResMut<Intent>,
    player: Single<&Transform, With<Player>>,
    enemies: Query<&Transform, With<Enemy>>,
    combat: Res<Combat>,
) {
    if !cfg.autoplay {
        return;
    }
    let t = time.elapsed_secs();
    let to_f = FISSURE - player.translation;
    let yaw_f = (-to_f.x).atan2(-to_f.z);
    let yaw = yaw_f
        + 0.55 * (0.33 * t).sin()
        // turn away from the front during 9-18 s, so the capture window
        // (5-15 s) shows both on-screen targets and off-screen pointers
        + if (t / 9.0) as i32 % 3 == 1 {
            PI * 0.8
        } else {
            0.0
        };
    let pitch = 0.18 * (0.5 * t).sin();
    intent.abs_look = Some((yaw, pitch));
    intent.mv = Vec3::new((0.7 * t).sin(), 0.4 * (0.45 * t).cos(), 0.3);
    intent.missiles = (t % 2.5) < 1.9;
    let near = enemies
        .iter()
        .filter(|e| e.translation.distance_squared(player.translation) < 40.0 * 40.0)
        .count();
    intent.burst = near >= 2 && combat.burst_cd <= 0.0;
    intent.dash = (t % 3.3) < time.delta_secs();
}

// ---------------------------------------------------------------- player

fn move_player(
    time: Res<Time>,
    intent: Res<Intent>,
    cfg: Res<Cfg>,
    mut q: Single<(&mut Player, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.05);
    let (p, tf) = &mut *q;
    if let Some((y, pt)) = intent.abs_look {
        let k = (4.0 * dt).min(1.0);
        let mut d = y - p.yaw;
        d = (d + PI).rem_euclid(TAU) - PI;
        p.yaw += d * k;
        p.pitch += (pt - p.pitch) * k;
    } else {
        p.yaw -= intent.look.x;
        p.pitch = (p.pitch - intent.look.y).clamp(-1.45, 1.45);
    }
    let rot = Quat::from_euler(EulerRot::YXZ, p.yaw, p.pitch, 0.0);
    let local = Vec3::new(intent.mv.x, intent.mv.y, -intent.mv.z);
    let wish = if local.length_squared() > 0.0 {
        rot * local.normalize() * PLAYER_SPEED
    } else {
        Vec3::ZERO
    };
    p.vel = p.vel.lerp(wish, (3.5 * dt).min(1.0));
    p.dash_cd -= dt;
    p.iframes -= dt;
    p.hit_flash -= dt;
    p.since_hit += dt;
    if intent.dash && p.dash_cd <= 0.0 {
        let dir = if wish.length_squared() > 0.0 {
            wish.normalize()
        } else {
            rot * Vec3::NEG_Z
        };
        p.vel += dir * 120.0;
        p.dash_cd = 1.0;
        p.iframes = 0.3;
    }
    p.vel = p.vel.clamp_length_max(170.0);
    if p.since_hit > 3.0 {
        p.hp = (p.hp + 4.0 * dt).min(100.0);
    }
    let vel = p.vel;
    tf.translation += vel * dt;
    if cfg.corridor {
        p.rail_z -= CORRIDOR_DRIFT * dt;
        if p.rail_z < -330.0 {
            p.rail_z += 330.0;
            tf.translation.z += 330.0;
        }
        let rz = p.rail_z;
        tf.translation.z = tf.translation.z.clamp(rz - 12.0, rz + 6.0);
        let r = Vec2::new(tf.translation.x, tf.translation.y);
        if r.length() > CORRIDOR_RADIUS {
            let c = r.normalize() * CORRIDOR_RADIUS;
            tf.translation.x = c.x;
            tf.translation.y = c.y;
        }
    }
    tf.rotation = rot;
}

fn follow_camera(
    time: Res<Time>,
    player: Single<&Transform, (With<Player>, Without<MainCam>)>,
    mut cam: Single<&mut Transform, (With<MainCam>, Without<Player>)>,
) {
    let dt = time.delta_secs();
    let target = player.translation + player.rotation * Vec3::new(0.0, CAM_UP, CAM_BACK);
    let k = 1.0 - (-14.0 * dt).exp();
    cam.translation = cam.translation.lerp(target, k);
    cam.rotation = player.rotation;
}

// ---------------------------------------------------------------- combat

fn angle_to(cam: &Transform, p: Vec3) -> (f32, f32) {
    let d = p - cam.translation;
    let dist = d.length();
    let fwd = cam.rotation * Vec3::NEG_Z;
    let c = (d.dot(fwd) / dist.max(1e-3)).clamp(-1.0, 1.0);
    (c.acos(), dist)
}

/// Picks the next batch missile's target. Candidates are everything in the
/// forward cone as (entity, angle to crosshair, kind, hp). A batch spreads:
/// the target with the fewest missiles already inbound wins, priority targets
/// break ties first, then the one nearest the crosshair. Targets whose inbound
/// missiles already kill them (trash and shooters after one) are skipped.
fn pick_target(
    cands: &[(Entity, f32, Kind, f32)],
    inbound: &std::collections::HashMap<Entity, u32>,
) -> Option<Entity> {
    cands
        .iter()
        .filter_map(|&(e, a, k, hp)| {
            let n = inbound.get(&e).copied().unwrap_or(0);
            let needed = if k.one_hit() {
                n == 0
            } else {
                n as f32 * MISSILE_DAMAGE < hp
            };
            needed.then_some((e, a, k, n))
        })
        .min_by(|x, y| {
            x.3.cmp(&y.3)
                .then(y.2.priority().cmp(&x.2.priority()))
                .then(x.1.total_cmp(&y.1))
        })
        .map(|c| c.0)
}

/// Targets for one batch of up to `n` missiles: repeated `pick_target`, so
/// the batch spreads over as many different enemies as the cone holds before
/// any gets a second missile. Missiles nobody needs are not launched.
fn pick_batch(
    cands: &[(Entity, f32, Kind, f32)],
    inbound: &mut std::collections::HashMap<Entity, u32>,
    n: usize,
) -> Vec<Entity> {
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let Some(t) = pick_target(cands, inbound) else {
            break;
        };
        *inbound.entry(t).or_default() += 1;
        out.push(t);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn weapons(
    mut commands: Commands,
    time: Res<Time>,
    intent: Res<Intent>,
    kit: Res<Kit>,
    mut rng: ResMut<Rng>,
    mut combat: ResMut<Combat>,
    cam: Single<&Transform, With<MainCam>>,
    player: Single<&Transform, (With<Player>, Without<MainCam>)>,
    mut enemies: Query<(Entity, &Transform, &mut Enemy), (Without<Player>, Without<MainCam>)>,
    missiles: Query<&Missile>,
) {
    let dt = time.delta_secs().min(0.05);
    combat.burst_cd -= dt;
    let cam = *cam;
    let origin = player.translation + player.rotation * (Vec3::new(0.0, 0.3, -2.0) * MECH_SCALE);

    // Homing batches: while held, BATCHES_PER_SECOND batches of
    // MISSILES_PER_BATCH missiles, all launched together, each with its own
    // target (spread rules in `pick_target`). The first batch leaves on the press.
    combat.batch_cd -= dt;
    if intent.missiles && combat.batch_cd <= 0.0 {
        let mut inbound: std::collections::HashMap<Entity, u32> = std::collections::HashMap::new();
        for m in &missiles {
            *inbound.entry(m.target).or_default() += 1;
        }
        let cands: Vec<(Entity, f32, Kind, f32)> = enemies
            .iter()
            .filter(|(_, _, en)| en.hp > 0.0)
            .filter_map(|(e, tf, en)| {
                let (a, dist) = angle_to(cam, tf.translation);
                (dist < LOCK_RANGE && a < LOCK_CONE).then_some((e, a, en.kind, en.hp))
            })
            .collect();
        let targets = pick_batch(&cands, &mut inbound, MISSILES_PER_BATCH);
        if !targets.is_empty() {
            // Cooldown starts only once something launched, so a press with
            // nothing in the cone fires as soon as a target shows up.
            combat.batch_cd = combat.batch_cd.max(0.0) + 1.0 / BATCHES_PER_SECOND;
            combat.batches += 1;
            let fwd = player.rotation * Vec3::NEG_Z;
            let right = player.rotation * Vec3::X;
            let up = player.rotation * Vec3::Y;
            let n = targets.len();
            for (i, target) in targets.into_iter().enumerate() {
                combat.fired += 1;
                // Fan: a ring around the nose, alternating wide/narrow, then homing.
                let a = i as f32 / n as f32 * TAU + rng.range(-0.1, 0.1);
                let wide = if i % 2 == 0 { 1.1 } else { 0.6 };
                let side = (right * a.cos() + up * a.sin()) * wide;
                let launch = (fwd * 0.8 + side).normalize() * 70.0;
                commands.spawn((
                    Missile {
                        target,
                        vel: launch,
                        life: 4.0,
                    },
                    Mesh3d(kit.missile_mesh.clone()),
                    MeshMaterial3d(kit.missile_mat.clone()),
                    Transform::from_translation(origin),
                ));
            }
        }
    }
    if !intent.missiles {
        combat.batch_cd = combat.batch_cd.max(0.0);
    }

    // Radial burst (right mouse).
    if intent.burst && combat.burst_cd <= 0.0 {
        combat.burst_cd = BURST_COOLDOWN;
        // faint sphere shell + BURST_RINGS rings on different planes (gyroscope)
        commands.spawn((
            BurstFx {
                t: 0.0,
                ring: None,
                spin: 0.0,
            },
            Mesh3d(kit.boom_mesh.clone()),
            MeshMaterial3d(kit.burst_mat.clone()),
            Transform::from_translation(player.translation).with_scale(Vec3::splat(0.1)),
        ));
        for i in 0..BURST_RINGS {
            let k = i as f32 / BURST_RINGS as f32;
            let base = player.rotation
                * Quat::from_rotation_y(k * PI)
                * Quat::from_rotation_x(FRAC_PI_2 * (0.3 + 1.2 * k));
            commands.spawn((
                BurstFx {
                    t: 0.0,
                    ring: Some(base),
                    spin: if i % 2 == 0 { 2.5 } else { -2.5 },
                },
                Mesh3d(kit.ring_mesh.clone()),
                MeshMaterial3d(kit.ring_mat.clone()),
                Transform::from_translation(player.translation)
                    .with_rotation(base)
                    .with_scale(Vec3::splat(0.1)),
            ));
        }
        for (_, tf, mut en) in &mut enemies {
            let d = tf.translation - player.translation;
            if d.length() < BURST_RADIUS + en.kind.radius() {
                let dmg = match en.kind {
                    Kind::Trash | Kind::Shooter => 1.0, // one_hit: any damage kills
                    Kind::Elite => 10.0,
                    Kind::Hunter => 20.0,
                    Kind::Warden => 30.0,
                };
                en.vel += d.normalize_or_zero() * 50.0;
                hurt(
                    &mut commands,
                    &kit,
                    &mut combat,
                    &mut en,
                    tf.translation,
                    dmg,
                );
            }
        }
    }
}

fn hurt(
    commands: &mut Commands,
    kit: &Kit,
    combat: &mut Combat,
    en: &mut Enemy,
    at: Vec3,
    dmg: f32,
) -> bool {
    if en.hp <= 0.0 {
        return false;
    }
    en.hp -= if en.kind.one_hit() { en.hp } else { dmg };
    if en.hp <= 0.0 {
        combat.kills += 1;
        match en.kind {
            Kind::Hunter => {
                combat.prio_kills += 1;
                combat.hunter_respawn = 8.0;
            }
            Kind::Warden => {
                combat.prio_kills += 1;
                combat.warden_respawn = 15.0;
            }
            _ => {}
        }
        let size = en.kind.radius() * 1.8;
        commands.spawn((
            Boom {
                t: 0.0,
                max: 0.35,
                size,
            },
            Mesh3d(kit.boom_mesh.clone()),
            MeshMaterial3d(kit.boom_mat.clone()),
            Transform::from_translation(at).with_scale(Vec3::splat(0.1)),
        ));
        return true;
    }
    false
}

fn hit_player(p: &mut Player, dmg: f32) {
    if p.iframes > 0.0 {
        return;
    }
    p.hp -= dmg;
    p.since_hit = 0.0;
    p.hit_flash = 0.15;
    if p.hp <= 0.0 {
        p.downs += 1;
        p.hp = 100.0;
        p.iframes = 2.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn enemy_ai(
    mut commands: Commands,
    time: Res<Time>,
    kit: Res<Kit>,
    mut rng: ResMut<Rng>,
    mut combat: ResMut<Combat>,
    mut player: Single<(&mut Player, &Transform)>,
    mut enemies: Query<(Entity, &mut Transform, &mut Enemy), Without<Player>>,
) {
    let dt = time.delta_secs().min(0.05);
    let (p, ptf) = &mut *player;
    let pp = ptf.translation;
    for (e, mut tf, mut en) in &mut enemies {
        if en.hp <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        let to = pp - tf.translation;
        let dist = to.length();
        if dist > 1400.0 {
            commands.entity(e).despawn();
            continue;
        }
        let dir = to / dist.max(1e-3);
        let orbit = dir.cross(Vec3::Y).normalize_or_zero();
        let (speed, hold, turn) = match en.kind {
            Kind::Trash => (55.0, 0.0, 1.6),
            Kind::Shooter => (38.0, 75.0, 1.4),
            Kind::Elite => (44.0, 55.0, 1.8),
            Kind::Hunter => (75.0, 60.0, 2.5),
            Kind::Warden => (20.0, 0.0, 1.0),
        };
        let desired = match en.kind {
            Kind::Warden => {
                // Holds the line between the fissure and the player.
                let goal = pp + (FISSURE - pp).normalize_or_zero() * 130.0 + en.offset;
                (goal - tf.translation).clamp_length_max(1.0) * speed
            }
            _ if hold > 0.0 && dist < hold => {
                let side = if en.offset.x > 0.0 { 1.0 } else { -1.0 };
                orbit * side * speed * 0.6 - dir * (hold - dist).min(10.0)
            }
            _ => {
                let goal = if dist > 35.0 { pp + en.offset } else { pp };
                (goal - tf.translation).normalize_or_zero() * speed
            }
        };
        let v = en.vel.lerp(desired, (turn * dt).min(1.0));
        en.vel = v;
        tf.translation += v * dt;
        if v.length_squared() > 1.0 {
            tf.rotation = Quat::from_rotation_arc(Vec3::Y, v.normalize());
        }
        if en.kind == Kind::Warden {
            tf.rotate_local_z(dt);
        }

        // contact
        if dist < en.kind.radius() + 1.5 {
            if en.kind.trash_like() {
                hit_player(p, 4.0);
                en.hp = 0.0;
                commands.spawn((
                    Boom {
                        t: 0.0,
                        max: 0.3,
                        size: 3.0,
                    },
                    Mesh3d(kit.boom_mesh.clone()),
                    MeshMaterial3d(kit.boom_mat.clone()),
                    Transform::from_translation(tf.translation),
                ));
                commands.entity(e).despawn();
                continue;
            } else {
                hit_player(p, 10.0 * dt);
            }
        }

        // shooting
        en.cd -= dt;
        let shoot = |commands: &mut Commands, from: Vec3, vel: Vec3, dmg: f32| {
            commands.spawn((
                Bullet {
                    vel,
                    life: 6.0,
                    dmg,
                    hostile: true,
                },
                Mesh3d(kit.bullet_mesh.clone()),
                MeshMaterial3d(kit.ebullet_mat.clone()),
                Transform::from_translation(from).with_scale(Vec3::splat(1.6)),
            ));
        };
        if en.cd <= 0.0 {
            match en.kind {
                Kind::Trash => en.cd = 99.0,
                Kind::Shooter if dist < 170.0 => {
                    shoot(&mut commands, tf.translation, dir * 45.0, 2.0);
                    en.cd = rng.range(3.0, 5.0);
                }
                Kind::Elite if dist < 200.0 => {
                    if en.burst_left == 0 {
                        en.burst_left = 3;
                    }
                    shoot(&mut commands, tf.translation, dir * 60.0, 3.0);
                    en.burst_left -= 1;
                    en.cd = if en.burst_left > 0 {
                        0.2
                    } else {
                        rng.range(2.5, 4.0)
                    };
                }
                Kind::Hunter if dist < 250.0 => {
                    if en.burst_left == 0 {
                        en.burst_left = 4;
                    }
                    let lead = dir + p.vel / 110.0 * 0.5;
                    shoot(&mut commands, tf.translation, lead.normalize() * 110.0, 6.0);
                    en.burst_left -= 1;
                    en.cd = if en.burst_left > 0 { 0.12 } else { 2.2 };
                }
                Kind::Warden if dist < 300.0 => {
                    for _ in 0..24 {
                        let d = (dir + rng.unit() * 0.35).normalize();
                        shoot(&mut commands, tf.translation, d * 55.0, 5.0);
                    }
                    en.cd = 3.2;
                }
                _ => en.cd = 0.5,
            }
        }
    }
    let _ = &mut combat;
}

#[allow(clippy::too_many_arguments)]
fn projectiles(
    mut commands: Commands,
    time: Res<Time>,
    kit: Res<Kit>,
    mut combat: ResMut<Combat>,
    mut player: Single<(&mut Player, &Transform)>,
    mut bullets: Query<
        (Entity, &mut Transform, &mut Bullet),
        (Without<Player>, Without<Enemy>, Without<Missile>),
    >,
    mut missiles: Query<
        (Entity, &mut Transform, &mut Missile),
        (Without<Player>, Without<Enemy>, Without<Bullet>),
    >,
    mut enemies: Query<
        (Entity, &Transform, &mut Enemy),
        (Without<Player>, Without<Bullet>, Without<Missile>),
    >,
) {
    let dt = time.delta_secs().min(0.05);
    let mut impacts: Vec<(Vec3, Entity)> = Vec::new();
    let (p, ptf) = &mut *player;
    let pp = ptf.translation;
    for (e, mut tf, mut b) in &mut bullets {
        b.life -= dt;
        let a = tf.translation;
        let bpos = a + b.vel * dt;
        tf.translation = bpos;
        if b.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        if b.hostile {
            if seg_dist(a, bpos, pp) < 1.6 {
                hit_player(p, b.dmg);
                commands.entity(e).despawn();
            }
            continue;
        }
        for (_, etf, mut en) in &mut enemies {
            if en.hp > 0.0 && seg_dist(a, bpos, etf.translation) < en.kind.radius() + 0.4 {
                hurt(
                    &mut commands,
                    &kit,
                    &mut combat,
                    &mut en,
                    etf.translation,
                    b.dmg,
                );
                commands.entity(e).despawn();
                break;
            }
        }
    }
    for (e, mut tf, mut m) in &mut missiles {
        m.life -= dt;
        if m.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        if let Ok((_, etf, mut en)) = enemies.get_mut(m.target) {
            if en.hp > 0.0 {
                let to = etf.translation - tf.translation;
                let desired = to.normalize_or_zero() * 190.0;
                m.vel = m.vel.lerp(desired, (5.0 * dt).min(1.0));
                if to.length() < en.kind.radius() + 1.5 {
                    let at = etf.translation;
                    if hurt(
                        &mut commands,
                        &kit,
                        &mut combat,
                        &mut en,
                        at,
                        MISSILE_DAMAGE,
                    ) {
                        combat.volley_kills_last += 1;
                    }
                    impacts.push((at, m.target));
                    commands.entity(e).despawn();
                    continue;
                }
            }
        }
        let v = m.vel;
        tf.translation += v * dt;
        if v.length_squared() > 1.0 {
            tf.rotation = Quat::from_rotation_arc(Vec3::Y, v.normalize());
        }
    }
    // Impact explosions: trash and shooters inside SPLASH_RADIUS die, tougher enemies take
    // SPLASH_DAMAGE. One pass over the enemies for all of this frame's impacts.
    if impacts.is_empty() {
        return;
    }
    for &(at, _) in &impacts {
        commands.spawn((
            Boom {
                t: 0.0,
                max: 0.3,
                size: SPLASH_RADIUS,
            },
            Mesh3d(kit.boom_mesh.clone()),
            MeshMaterial3d(kit.splash_mat.clone()),
            Transform::from_translation(at).with_scale(Vec3::splat(0.1)),
        ));
    }
    for (ent, etf, mut en) in &mut enemies {
        if en.hp <= 0.0 {
            continue;
        }
        for &(at, target) in &impacts {
            if ent == target {
                continue; // already took the direct hit
            }
            if etf.translation.distance_squared(at) < (SPLASH_RADIUS + en.kind.radius()).powi(2) {
                let dmg = SPLASH_DAMAGE; // trash/shooters: one_hit in `hurt`
                if hurt(
                    &mut commands,
                    &kit,
                    &mut combat,
                    &mut en,
                    etf.translation,
                    dmg,
                ) {
                    combat.splash_kills += 1;
                }
                if en.hp <= 0.0 {
                    break;
                }
            }
        }
    }
}

fn seg_dist(a: Vec3, b: Vec3, p: Vec3) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    (a + ab * t).distance(p)
}

fn spawner(
    mut commands: Commands,
    time: Res<Time>,
    cfg: Res<Cfg>,
    kit: Res<Kit>,
    mut rng: ResMut<Rng>,
    mut combat: ResMut<Combat>,
    player: Single<&Transform, With<Player>>,
    enemies: Query<(Entity, &Enemy)>,
) {
    let dt = time.delta_secs().min(0.05);
    let mut trash = 0usize;
    let (mut hunter, mut warden) = (false, false);
    for (e, en) in &enemies {
        match en.kind {
            Kind::Hunter => hunter = true,
            Kind::Warden => warden = true,
            _ => {
                trash += 1;
                if trash > cfg.count {
                    commands.entity(e).despawn();
                }
            }
        }
    }
    let pp = player.translation;
    let mut budget = 30;
    while trash < cfg.count && budget > 0 {
        budget -= 1;
        trash += 1;
        let r = rng.f();
        let kind = if r < 0.015 {
            Kind::Elite
        } else if r < 0.25 {
            Kind::Shooter
        } else {
            Kind::Trash
        };
        // ~85% pour out of the fissure (the "front"), the rest flank.
        let pos = if rng.f() < 0.85 {
            FISSURE + rng.unit() * rng.range(10.0, 90.0)
        } else {
            pp + rng.unit() * rng.range(250.0, 350.0)
        };
        spawn_enemy(&mut commands, &kit, &mut rng, kind, pos, pp);
    }
    combat.hunter_respawn -= dt;
    combat.warden_respawn -= dt;
    if !hunter && combat.hunter_respawn <= 0.0 {
        combat.hunter_respawn = 1e9;
        let pos = FISSURE + rng.unit() * 40.0;
        spawn_enemy(&mut commands, &kit, &mut rng, Kind::Hunter, pos, pp);
    }
    if !warden && combat.warden_respawn <= 0.0 {
        combat.warden_respawn = 1e9;
        let pos = FISSURE + Vec3::Z * 60.0;
        spawn_enemy(&mut commands, &kit, &mut rng, Kind::Warden, pos, pp);
    }
}

fn spawn_enemy(commands: &mut Commands, kit: &Kit, rng: &mut Rng, kind: Kind, pos: Vec3, pp: Vec3) {
    let (mesh, mat, hp) = match kind {
        Kind::Trash => (&kit.trash_mesh, &kit.trash_mat, 1.0),
        Kind::Shooter => (&kit.trash_mesh, &kit.shooter_mat, 1.0),
        Kind::Elite => (&kit.elite_mesh, &kit.elite_mat, 6.0),
        Kind::Hunter => (&kit.hunter_mesh, &kit.hunter_mat, 80.0),
        Kind::Warden => (&kit.warden_mesh, &kit.warden_mat, 450.0),
    };
    let off = rng.unit() * rng.range(5.0, 30.0);
    commands.spawn((
        Enemy {
            kind,
            hp,
            max: hp,
            vel: (pp - pos).normalize_or_zero() * 20.0,
            cd: rng.range(1.0, 4.0),
            offset: if kind == Kind::Warden {
                Vec3::ZERO
            } else {
                off
            },
            burst_left: 0,
        },
        Mesh3d(mesh.clone()),
        MeshMaterial3d(mat.clone()),
        Transform::from_translation(pos),
    ));
}

fn fx(
    mut commands: Commands,
    time: Res<Time>,
    mut booms: Query<(Entity, &mut Transform, &mut Boom), Without<BurstFx>>,
    mut bursts: Query<(Entity, &mut Transform, &mut BurstFx), Without<Boom>>,
    player: Single<&Transform, (With<Player>, Without<Boom>, Without<BurstFx>)>,
) {
    let dt = time.delta_secs();
    for (e, mut tf, mut b) in &mut booms {
        b.t += dt;
        let k = b.t / b.max;
        if k >= 1.0 {
            commands.entity(e).despawn();
        } else {
            tf.scale = Vec3::splat(b.size * (0.3 + k));
        }
    }
    for (e, mut tf, mut b) in &mut bursts {
        b.t += dt;
        let k = b.t / BURST_FX_TIME;
        if k >= 1.0 {
            commands.entity(e).despawn();
        } else {
            // ease-out so the rings snap open and then settle at the edge
            let r = BURST_RADIUS * (1.0 - (1.0 - k) * (1.0 - k));
            tf.translation = player.translation;
            tf.scale = Vec3::splat(r.max(0.1));
            if let Some(base) = b.ring {
                tf.rotation = base * Quat::from_rotation_z(b.spin * b.t);
            }
        }
    }
}

// ---------------------------------------------------------------- HUD

/// Screen space in "height units": y in [-1, 1], x in [-aspect, aspect].
struct View {
    pos: Vec3,
    rot: Quat,
    inv: Mat4,
    tan: f32,
    aspect: f32,
}
impl View {
    /// Returns (screen point, view depth). Depth <= 0 means behind the camera.
    fn project(&self, p: Vec3) -> (Vec2, f32) {
        let v = self.inv.transform_point3(p);
        let depth = -v.z;
        if depth <= 0.01 {
            return (Vec2::new(v.x, v.y), depth);
        }
        (Vec2::new(v.x, v.y) / (depth * self.tan), depth)
    }
    fn on_screen(&self, s: Vec2, depth: f32) -> bool {
        depth > 0.01 && s.y.abs() < 1.0 && s.x.abs() < self.aspect
    }
    fn world(&self, s: Vec2) -> Vec3 {
        self.pos + self.rot * Vec3::new(s.x * HUD_D * self.tan, s.y * HUD_D * self.tan, -HUD_D)
    }
    fn poly(&self, g: &mut Gizmos, pts: &[Vec2], color: Color) {
        g.linestrip(pts.iter().map(|s| self.world(*s)), color);
    }
    fn ring(&self, g: &mut Gizmos, c: Vec2, r: f32, color: Color) {
        let pts: Vec<Vec2> = (0..=20)
            .map(|i| c + Vec2::from_angle(i as f32 / 20.0 * TAU) * r)
            .collect();
        self.poly(g, &pts, color);
    }
    fn diamond(&self, g: &mut Gizmos, c: Vec2, r: f32, color: Color) {
        self.poly(
            g,
            &[
                c + Vec2::Y * r,
                c + Vec2::X * r,
                c - Vec2::Y * r,
                c - Vec2::X * r,
                c + Vec2::Y * r,
            ],
            color,
        );
    }
    /// Health bar centred on `c`, half-width `w`: a frame in the enemy's HUD
    /// colour and a fill that goes green -> yellow -> red as HP drops.
    fn hp_bar(&self, g: &mut Gizmos, c: Vec2, w: f32, frac: f32, frame: Color) {
        let f = frac.clamp(0.0, 1.0);
        let h = HP_BAR_H;
        let (x0, x1) = (c.x - w, c.x + w);
        self.poly(
            g,
            &[
                Vec2::new(x0 - 0.003, c.y - h),
                Vec2::new(x1 + 0.003, c.y - h),
                Vec2::new(x1 + 0.003, c.y + h),
                Vec2::new(x0 - 0.003, c.y + h),
                Vec2::new(x0 - 0.003, c.y - h),
            ],
            frame,
        );
        let fill = if f > 0.5 {
            Color::srgb(2.0 * (1.0 - f), 1.0, 0.15)
        } else {
            Color::srgb(1.0, 2.0 * f, 0.1)
        };
        let xf = x0 + 2.0 * w * f;
        // a few stacked lines so the fill reads as a solid strip
        for k in 0..4 {
            let y = c.y - h * 0.6 + h * 0.4 * k as f32;
            self.poly(g, &[Vec2::new(x0, y), Vec2::new(xf, y)], fill);
        }
    }
    fn square(&self, g: &mut Gizmos, c: Vec2, r: f32, color: Color) {
        let (a, b) = (Vec2::new(r, r), Vec2::new(r, -r));
        self.poly(g, &[c + a, c + b, c - a, c - b, c + a], color);
    }
}

const C_TRASH: Color = Color::srgb(1.0, 0.25, 0.2);
const C_ELITE: Color = Color::srgb(1.0, 0.6, 0.1);
const C_HUNTER: Color = Color::srgb(1.0, 0.2, 1.0);
const C_WARDEN: Color = Color::srgb(1.0, 0.9, 0.2);
const C_LOCK: Color = Color::srgb(0.2, 1.0, 1.0);
/// Half-height of an HP bar and half-widths on targets / pointers (screen units).
const HP_BAR_H: f32 = 0.006;
const HP_BAR_W_ELITE: f32 = 0.035;
const HP_BAR_W_POINTER: f32 = 0.04;

fn kind_color(k: Kind) -> Color {
    match k {
        Kind::Trash | Kind::Shooter => C_TRASH,
        Kind::Elite => C_ELITE,
        Kind::Hunter => C_HUNTER,
        Kind::Warden => C_WARDEN,
    }
}

#[allow(clippy::too_many_arguments)]
fn hud_gizmos(
    mut g: Gizmos,
    cfg: Res<Cfg>,
    intent: Res<Intent>,
    window: Single<&Window>,
    cam: Single<&Transform, With<MainCam>>,
    player: Single<(&Transform, &Player), Without<MainCam>>,
    enemies: Query<(Entity, &Transform, &Enemy), Without<MainCam>>,
    missiles: Query<&Missile>,
) {
    if cfg.fissure_motion.is_some() {
        return; // clean review frames
    }
    let chased: std::collections::HashSet<Entity> = missiles.iter().map(|m| m.target).collect();
    let aspect = window.width() / window.height().max(1.0);
    let view = View {
        pos: cam.translation,
        rot: cam.rotation,
        inv: cam.to_matrix().inverse(),
        tan: (FOV * 0.5).tan(),
        aspect,
    };
    let (ptf, p) = *player;

    // crosshair + lock cone
    let ch = if p.hit_flash > 0.0 {
        Color::srgb(1.0, 0.2, 0.2)
    } else {
        Color::srgba(0.8, 1.0, 1.0, 0.9)
    };
    view.ring(&mut g, Vec2::ZERO, 0.018, ch);
    for d in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
        view.poly(&mut g, &[d * 0.03, d * 0.05], ch);
    }
    if intent.missiles {
        let r = LOCK_CONE.tan() / view.tan;
        view.ring(&mut g, Vec2::ZERO, r, Color::srgba(0.2, 1.0, 1.0, 0.35));
    }

    let arrow = |g: &mut Gizmos, d: Vec2, size: f32, color: Color, double: bool| {
        let (mx, my) = (view.aspect * 0.95, 0.9);
        let t = (mx / d.x.abs().max(1e-4)).min(my / d.y.abs().max(1e-4));
        let c = d * t - d * size;
        let perp = Vec2::new(-d.y, d.x);
        let tip = c + d * size * 0.6;
        let base = c - d * size * 0.4;
        view.poly(
            g,
            &[tip, base + perp * size * 0.5, base - perp * size * 0.5, tip],
            color,
        );
        if double {
            let c2 = c - d * size * 0.7;
            view.poly(
                g,
                &[
                    c2 + perp * size * 0.5,
                    c2 + d * size * 0.4,
                    c2 - perp * size * 0.5,
                ],
                color,
            );
            view.poly(g, &[tip, base], color);
        }
        c
    };
    // Pointer HP bar: just inside the arrow, towards the screen centre.
    let pointer_bar = |g: &mut Gizmos, c: Vec2, d: Vec2, size: f32, en: &Enemy| {
        let at = c - d * (size + 0.03);
        view.hp_bar(g, at, HP_BAR_W_POINTER, en.hp / en.max, kind_color(en.kind));
    };

    let mut small: Vec<(f32, Vec2, f32, Color, Option<&Enemy>)> = Vec::new();
    for (e, tf, en) in &enemies {
        let (s, depth) = view.project(tf.translation);
        let on = view.on_screen(s, depth);
        let locked = chased.contains(&e);
        let dist = tf.translation.distance(ptf.translation);
        if on {
            if locked {
                view.diamond(&mut g, s, 0.022, C_LOCK);
            }
            match en.kind {
                Kind::Elite => {
                    let r = 0.02;
                    view.poly(
                        &mut g,
                        &[
                            s + Vec2::new(-r, r * 1.6),
                            s + Vec2::new(r, r * 1.6),
                            s + Vec2::new(0.0, r * 0.8),
                            s + Vec2::new(-r, r * 1.6),
                        ],
                        C_ELITE,
                    );
                    view.hp_bar(
                        &mut g,
                        s + Vec2::Y * (r * 1.6 + 0.02),
                        HP_BAR_W_ELITE,
                        en.hp / en.max,
                        C_ELITE,
                    );
                }
                Kind::Hunter | Kind::Warden => {
                    let col = if en.kind == Kind::Hunter {
                        C_HUNTER
                    } else {
                        C_WARDEN
                    };
                    let r = (en.kind.radius() / (depth * view.tan)).max(0.04);
                    // corner brackets
                    for (sx, sy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)] {
                        let c = s + Vec2::new(sx, sy) * r;
                        view.poly(
                            &mut g,
                            &[
                                c - Vec2::new(sx * r * 0.45, 0.0),
                                c,
                                c - Vec2::new(0.0, sy * r * 0.45),
                            ],
                            col,
                        );
                    }
                    let icon = s + Vec2::Y * (r + 0.035);
                    if en.kind == Kind::Hunter {
                        view.diamond(&mut g, icon, 0.015, col);
                    } else {
                        view.square(&mut g, icon, 0.013, col);
                        view.square(&mut g, icon, 0.007, col);
                    }
                    // hp bar above the icon
                    let w = (r * 1.2).max(HP_BAR_W_POINTER);
                    view.hp_bar(&mut g, icon + Vec2::Y * 0.03, w, en.hp / en.max, col);
                }
                _ => {}
            }
        } else if cfg.arrows > 0 {
            let d = if s.length_squared() < 1e-8 {
                -Vec2::Y
            } else {
                s.normalize()
            };
            match en.kind {
                Kind::Hunter | Kind::Warden => {
                    let col = if en.kind == Kind::Hunter {
                        C_HUNTER
                    } else {
                        C_WARDEN
                    };
                    let size = 0.035 + 0.06 * (1.0 - (dist / 500.0).min(1.0));
                    let c = arrow(&mut g, d, size, col, true);
                    pointer_bar(&mut g, c, d, size, en);
                }
                Kind::Elite if dist < 250.0 => {
                    small.push((
                        dist * 0.6,
                        d,
                        0.02 + 0.04 * (1.0 - dist / 250.0),
                        C_ELITE,
                        Some(en),
                    ));
                }
                Kind::Trash | Kind::Shooter if dist < 150.0 => {
                    small.push((dist, d, 0.012 + 0.05 * (1.0 - dist / 150.0), C_TRASH, None));
                }
                _ => {}
            }
        }
    }
    if cfg.arrows == 1 {
        small.sort_by(|a, b| a.0.total_cmp(&b.0));
        small.truncate(20);
    }
    for (_, d, size, col, bar) in small {
        let c = arrow(&mut g, d, size, col, false);
        if let Some(en) = bar {
            pointer_bar(&mut g, c, d, size, en);
        }
    }
    // Fissure marker (where the "front" is).
    let (s, depth) = view.project(FISSURE);
    if view.on_screen(s, depth) {
        view.ring(&mut g, s, 0.05, Color::srgba(0.8, 0.5, 1.0, 0.6));
    } else if cfg.arrows > 0 {
        let d = if s.length_squared() < 1e-8 {
            -Vec2::Y
        } else {
            s.normalize()
        };
        arrow(&mut g, d, 0.05, Color::srgb(0.75, 0.5, 1.0), false);
    }
    // Corridor tube outline (a ring ahead on the rail).
    if cfg.corridor {
        for dz in [20.0, 60.0] {
            let c = Vec3::new(0.0, 0.0, p.rail_z - dz);
            let pts: Vec<Vec3> = (0..=32)
                .map(|i| {
                    c + (Quat::from_rotation_z(i as f32 / 32.0 * TAU) * Vec3::X) * CORRIDOR_RADIUS
                })
                .collect();
            g.linestrip(pts, Color::srgba(0.4, 0.7, 1.0, 0.25));
        }
    }
}

fn hud_text(
    diagnostics: Res<DiagnosticsStore>,
    cfg: Res<Cfg>,
    combat: Res<Combat>,
    player: Single<&Player>,
    enemies: Query<&Enemy>,
    missiles: Query<(), With<Missile>>,
    mut text: Single<&mut Text, With<Hud>>,
    sky: Res<sky::Sky>,
    fissure: Res<fissure::FissureState>,
    orbit: Res<fissure::Orbit>,
    params: Res<fissure::FissureParams>,
) {
    if cfg.fissure_motion.is_some() {
        text.0 = format!(
            "TAKOAI-160 void fissure, mood {}  |  mech height {:.2} m (beside the tear, same depth)  |  \
             tear {:.2} m tip to tip\nrings {:.1} -> {:.0} m diameter over {:.0} s, one every {:.0} s  |  \
             camera {:.0} m  |  {}",
            params.mood,
            fissure::ROBOT_H,
            3.0 * fissure::ROBOT_H,
            fissure::RING_START_D,
            fissure::RING_MAX_D,
            params.ring_life,
            params.ring_interval,
            orbit.dist,
            cfg.motion_caption
        );
        return;
    }
    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0);
    let mut n = [0usize; 5];
    for en in &enemies {
        n[en.kind as usize] += 1;
    }
    let alive: usize = n.iter().sum();
    let cd = |t: f32| {
        if t <= 0.0 {
            "ready".to_string()
        } else {
            format!("{t:.1}s")
        }
    };
    text.0 = format!(
        "FPS {fps:.0}   enemies {alive} (trash {} shooter {} elite {} | hunter {} warden {})   target {}\n\
         mode {}   arrows {}   kills {} (splash {})  priority kills {}\n\
         HP {:.0}  downs {}   missiles in flight {} ({}x{}/s, batches {}, fired {})   burst {}   dash {}{}\n\
         \n\
         WASD move  mouse look  Space/Ctrl up/down  Shift dash\n\
         LMB hold = homing missile batches  RMB radial burst\n\
         1/2/3 = 100/300/500 enemies  C corridor  I arrows (nearest/all/off)  P autopilot  R reset  Esc free mouse\n\
         O orbit fissure (arrows rotate, =/- zoom, Backspace spin)  M fissure mood  T reload params  F hide fissure\n\
         {}\n{}{}",
        n[0],
        n[1],
        n[2],
        n[3],
        n[4],
        cfg.count,
        if cfg.corridor { "CORRIDOR" } else { "FREE" },
        ["off", "nearest 20", "all"][cfg.arrows as usize],
        combat.kills,
        combat.splash_kills,
        combat.prio_kills,
        player.hp,
        player.downs,
        missiles.iter().count(),
        MISSILES_PER_BATCH,
        BATCHES_PER_SECOND,
        combat.batches,
        combat.fired,
        cd(combat.burst_cd),
        cd(player.dash_cd),
        if cfg.autoplay { "   [AUTOPILOT]" } else { "" },
        sky.info,
        fissure.info,
        if orbit.on {
            format!("   [ORBIT {:.0} m]", orbit.dist)
        } else {
            String::new()
        },
    );
}

// ---------------------------------------------------------------- bench/capture

/// `--sky-shots DIR`: one screenshot per entry of `sky::shot_list` (three
/// galaxies with different moods, then the home view at each background-star
/// setting), looking toward the galactic centre (world -X), then exit.
#[allow(clippy::too_many_arguments)]
fn sky_shots(
    mut commands: Commands,
    cfg: Res<Cfg>,
    mut frame: Local<u32>,
    mut sky: ResMut<sky::Sky>,
    mut images: ResMut<Assets<Image>>,
    mut skybox: Single<&mut bevy::light::Skybox>,
    mut player: Single<&mut Player>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(dir) = cfg.sky_shots.as_ref() else {
        return;
    };
    const PER: u32 = 45;
    let list = sky::shot_list(&sky.universe);
    let shot = (*frame / PER) as usize;
    let t = *frame % PER;
    *frame += 1;
    if shot >= list.len() {
        exit.write(AppExit::Success);
        return;
    }
    let (gid, pos, bg, ref tag) = list[shot];
    player.yaw = FRAC_PI_2;
    player.pitch = 0.08;
    if t == 0 {
        if sky.gid != gid {
            sky.enter(gid);
        }
        sky.select(pos);
        sky.background = galaxy::BACKGROUND_PRESETS
            .iter()
            .position(|&b| b == bg)
            .unwrap_or(0);
        sky::rebuild(&mut sky, &mut images, &mut skybox);
    }
    if t == PER - 5 {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(format!("{dir}/sky_{shot}_{tag}.png")));
    }
}

/// `--fissure-shots DIR`: orbit stills of the fissure from named angles, then
/// stills from inside the enemy stream at 300 enemies; prints FPS per shot.
fn fissure_shots(
    mut commands: Commands,
    mut cfg: ResMut<Cfg>,
    mut frame: Local<u32>,
    diagnostics: Res<DiagnosticsStore>,
    mut orbit: ResMut<fissure::Orbit>,
    mut player: Single<(&mut Player, &mut Transform), Without<MainCam>>,
    mut cam: Single<&mut Transform, With<MainCam>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(dir) = cfg.fissure_shots.clone() else {
        return;
    };
    cfg.count = 300;
    cfg.autoplay = false;
    // Stream shots: player this far in front of the fissure, facing it.
    const STREAM: [(&str, f32); 3] = [
        ("stream_near", 110.0),
        ("stream_mid", 220.0),
        ("stream_far", 380.0),
    ];
    const WARM: u32 = 360; // let 300 enemies spawn and pour out first
    const PER: u32 = 90;
    let f = *frame;
    *frame += 1;
    let n = fissure::SHOTS.len() as u32;
    let (name, fire) = if f < WARM {
        ("", false)
    } else {
        let k = (f - WARM) / PER;
        let t = (f - WARM) % PER;
        if k < n {
            let (name, yaw, pitch, dist) = fissure::SHOTS[k as usize];
            orbit.on = true;
            orbit.spin = false;
            orbit.yaw = yaw;
            orbit.pitch = pitch;
            orbit.dist = dist;
            (name, t == PER - 5)
        } else if k < n + STREAM.len() as u32 {
            let (name, d) = STREAM[(k - n) as usize];
            orbit.on = false;
            let (p, tf) = &mut *player;
            p.yaw = 0.0;
            p.pitch = 0.05;
            p.vel = Vec3::ZERO;
            p.hp = 100.0;
            tf.translation = FISSURE + Vec3::new(8.0, -6.0, d);
            tf.rotation = Quat::from_euler(EulerRot::YXZ, 0.0, 0.05, 0.0);
            **cam = Transform::from_translation(
                tf.translation + tf.rotation * Vec3::new(0.0, CAM_UP, CAM_BACK),
            )
            .with_rotation(tf.rotation);
            (name, t == PER - 5)
        } else {
            exit.write(AppExit::Success);
            return;
        }
    };
    if fire {
        let fps = diagnostics
            .get(&FrameTimeDiagnosticsPlugin::FPS)
            .and_then(|d| d.smoothed())
            .unwrap_or(0.0);
        println!("SHOT {name} fps={fps:.0}");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(format!("{dir}/fissure_{name}.png")));
    }
}

const MOTION_FPS: u32 = 15;

/// `--fissure-motion DIR`: fixed-step frames of the void fissure and its
/// expanding rings with the player mech beside the tear at the same depth for
/// scale. `close/` frames the tear and mech; `wide/` shows full ring cycles
/// out to the old 300 m tear size. Turn each into a GIF with `--make-gif`.
fn fissure_motion(
    mut commands: Commands,
    mut cfg: ResMut<Cfg>,
    mut frame: Local<u32>,
    mut orbit: ResMut<fissure::Orbit>,
    mut player: Single<(&mut Player, &mut Transform), Without<MainCam>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(dir) = cfg.fissure_motion.clone() else {
        return;
    };
    cfg.count = 0;
    cfg.autoplay = false;
    const WARM: u32 = 20;
    const TAIL: u32 = 5; // let the last async screenshots land
                         // (name, yaw, pitch, camera distance, seconds, save every Nth step).
                         // `wide` covers a whole ring lifetime as a 4x timelapse.
    const VIEWS: [(&str, f32, f32, f32, u32, u32); 2] = [
        ("close", 0.35, 0.12, 16.0, 8, 1),
        ("wide", 0.35, 0.25, 190.0, 32, 4),
    ];
    let f = *frame;
    *frame += 1;
    let mut t = f;
    let mut view = None;
    for v in VIEWS {
        let len = WARM + v.4 * MOTION_FPS + TAIL;
        if t < len {
            view = Some(v);
            break;
        }
        t -= len;
    }
    let Some((name, yaw, pitch, dist, secs, every)) = view else {
        exit.write(AppExit::Success);
        return;
    };
    cfg.motion_caption = format!("playback {every}x real time");
    orbit.on = true;
    orbit.spin = false;
    orbit.yaw = yaw;
    orbit.pitch = pitch;
    orbit.dist = dist;
    // Mech level with the tear centre, offset sideways in the camera's view
    // so both are at the same depth, facing the camera.
    let side = Quat::from_rotation_y(yaw) * Vec3::X;
    let (p, tf) = &mut *player;
    p.vel = Vec3::ZERO;
    p.hp = 100.0;
    p.yaw = yaw + PI;
    p.pitch = 0.0;
    tf.translation = FISSURE + side * (3.0 * fissure::ROBOT_H + 1.5);
    tf.rotation = Quat::from_rotation_y(yaw + PI);
    if t == 0 {
        std::fs::create_dir_all(format!("{dir}/{name}")).expect("--fissure-motion DIR");
    }
    if (WARM..WARM + secs * MOTION_FPS).contains(&t) && (t - WARM).is_multiple_of(every) {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(format!(
                "{dir}/{name}/frame_{:04}.png",
                (t - WARM) / every
            )));
    }
}

fn bench_and_capture(
    mut commands: Commands,
    time: Res<Time>,
    mut cfg: ResMut<Cfg>,
    mut bench: ResMut<Bench>,
    enemies: Query<(), With<Enemy>>,
    mut exit: MessageWriter<AppExit>,
) {
    let dt = time.delta_secs();
    bench.t += dt;
    if cfg.bench {
        const COUNTS: [usize; 3] = [100, 300, 500];
        const WARM: f32 = 6.0;
        const MEASURE: f32 = 15.0;
        cfg.count = COUNTS[bench.phase];
        if bench.t > WARM {
            bench.frames += 1;
            bench.time += dt;
            bench.worst = bench.worst.max(dt);
            bench.alive += enemies.iter().count() as u64;
        }
        if bench.t > WARM + MEASURE {
            let line = format!(
                "BENCH target={} alive_avg={} fps_avg={:.1} frame_avg_ms={:.2} worst_ms={:.1}",
                COUNTS[bench.phase],
                bench.alive / bench.frames.max(1) as u64,
                bench.frames as f32 / bench.time,
                bench.time * 1000.0 / bench.frames as f32,
                bench.worst * 1000.0
            );
            println!("{line}");
            bench.lines.push(line);
            bench.phase += 1;
            bench.t = 0.0;
            bench.frames = 0;
            bench.time = 0.0;
            bench.worst = 0.0;
            bench.alive = 0;
            if bench.phase >= COUNTS.len() {
                exit.write(AppExit::Success);
            }
        }
    }
    if let Some(dir) = cfg.capture.clone() {
        // 15 fps capture for 10 s after a 5 s warm-up.
        if bench.t > 5.0 && bench.shots < 150 {
            bench.shot_t -= dt;
            if bench.shot_t <= 0.0 {
                bench.shot_t += 1.0 / 15.0;
                let path = format!("{dir}/frame_{:04}.png", bench.shots);
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path));
                bench.shots += 1;
            }
        }
        if bench.shots >= 150 && bench.t > 17.0 {
            exit.write(AppExit::Success);
        }
    }
}

fn make_gif(dir: &str, out: &str) {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame};
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .expect("frame dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    files.sort();
    let f = std::fs::File::create(out).expect("create gif");
    let mut enc = GifEncoder::new_with_speed(f, 10);
    enc.set_repeat(Repeat::Infinite).unwrap();
    for p in files {
        let img = image::open(&p).expect("png").to_rgba8();
        let img = image::imageops::resize(&img, 640, 360, image::imageops::FilterType::Triangle);
        enc.encode_frame(Frame::from_parts(
            img,
            0,
            0,
            Delay::from_numer_denom_ms(66, 1),
        ))
        .unwrap();
    }
    println!("wrote {out}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn ents(n: u32) -> Vec<Entity> {
        (0..n)
            .map(|i| Entity::from_raw_u32(i + 1).unwrap())
            .collect()
    }

    #[test]
    fn batch_spreads_one_missile_per_trash_before_doubling_up() {
        let e = ents(30);
        let cands: Vec<_> = e
            .iter()
            .enumerate()
            .map(|(i, &x)| (x, i as f32 * 0.01, Kind::Trash, 1.0))
            .collect();
        let mut inbound = HashMap::new();
        let t = pick_batch(&cands, &mut inbound, MISSILES_PER_BATCH);
        assert_eq!(t.len(), MISSILES_PER_BATCH);
        let uniq: std::collections::HashSet<_> = t.iter().collect();
        assert_eq!(
            uniq.len(),
            MISSILES_PER_BATCH,
            "every missile has its own target"
        );
    }

    #[test]
    fn spare_missiles_go_to_tough_targets_and_the_rest_are_not_launched() {
        let e = ents(3);
        let cands = vec![
            (e[0], 0.1, Kind::Trash, 1.0),
            (e[1], 0.2, Kind::Shooter, 1.0),
            (e[2], 0.3, Kind::Elite, 6.0),
        ];
        let mut inbound = HashMap::new();
        let t = pick_batch(&cands, &mut inbound, MISSILES_PER_BATCH);
        // one each for trash + shooter, elite needs ceil(6 / MISSILE_DAMAGE)
        let elite_need = (6.0 / MISSILE_DAMAGE).ceil() as usize;
        assert_eq!(t.len(), 2 + elite_need);
        assert_eq!(t.iter().filter(|&&x| x == e[2]).count(), elite_need);
    }

    #[test]
    fn fissure_params_round_trip_through_the_text_file() {
        for mood in fissure::MOODS {
            let p = fissure::FissureParams::mood(mood);
            let mut q = fissure::FissureParams::mood("pearl");
            q.apply_text(&p.to_text()).unwrap();
            assert_eq!(p.to_text(), q.to_text());
        }
        let mut p = fissure::FissureParams::mood("pearl");
        p.apply_text("mood = violet\nrim_brightness = 9 // brighter\naccent = #112233")
            .unwrap();
        assert_eq!(p.mood, "violet");
        assert_eq!(p.rim_brightness, 9.0);
        assert!(p.apply_text("nope = 1").is_err());
    }

    #[test]
    fn trash_and_shooters_are_one_hit_elites_are_not() {
        assert!(Kind::Trash.one_hit() && Kind::Shooter.one_hit());
        assert!(!Kind::Elite.one_hit() && !Kind::Hunter.one_hit() && !Kind::Warden.one_hit());
    }
}
