//! `oni-spacewar --console-board OUT.png` (TAKOAI-207): the Command
//! Console's Missions panel at three systems of different threat (home's
//! patrol, the nearest system offering a Guardian Hunt, a quiet system),
//! rendered offscreen (no window, no sound) and stacked into one PNG.
//! The panel is the game's own ([`crate::carrier::spawn_missions_panel`]).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::app::ScheduleRunnerPlugin;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::time::TimeUpdateStrategy;
use bevy::window::WindowResolution;

use crate::carrier::{spawn_missions_panel, MissionsPanel};
use crate::save::SaveGame;

const SIZE: UVec2 = UVec2::new(1280, 720);
/// Frames each panel settles before its still.
const SETTLE: u32 = 12;
/// The rows of each still kept on the board (the panel sits at y 84).
const CROP: [u32; 2] = [70, 540];

/// `--console-board OUT.png` anywhere in the arguments.
pub fn arg() -> Option<PathBuf> {
    let args: Vec<String> = std::env::args().collect();
    let i = args.iter().position(|a| a == "--console-board")?;
    Some(PathBuf::from(args.get(i + 1).unwrap_or_else(|| {
        eprintln!("--console-board needs OUT.png");
        std::process::exit(2)
    })))
}

/// The boarded saves: home, the nearest Guardian Hunt system, a quiet one.
pub fn board_saves() -> Vec<SaveGame> {
    let atlas = starmap::atlas();
    let home = atlas.home();
    let near: Vec<starmap::SystemId> = atlas
        .nearest(home, 64, None, starmap::Scope::Galaxy)
        .into_iter()
        .map(|(s, _)| s)
        .collect();
    let at = |s: starmap::SystemId| {
        let mut g = SaveGame::default();
        g.star_chart.arrive(s);
        g
    };
    let mut saves = vec![SaveGame::default()];
    let offers = |g: &SaveGame| crate::mission::offers(g);
    if let Some(g) = near.iter().map(|s| at(*s)).find(|g| offers(g).len() > 1) {
        saves.push(g);
    }
    if let Some(g) = near.iter().map(|s| at(*s)).find(|g| offers(g).is_empty()) {
        saves.push(g);
    }
    saves
}

#[derive(Resource)]
struct Board {
    out: PathBuf,
    image: Handle<Image>,
    camera: Option<Entity>,
    saves: Vec<SaveGame>,
    index: usize,
    frame: u32,
    shot: bool,
    stills: Arc<Mutex<Vec<(usize, image::RgbImage)>>>,
}

#[derive(Component)]
struct PanelRoot;

pub fn run(out: PathBuf) {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Oni Spacewar — console board".into(),
                    resolution: WindowResolution::new(SIZE.x, SIZE.y)
                        .with_scale_factor_override(1.0),
                    ..default()
                }),
                exit_condition: bevy::window::ExitCondition::DontExit,
                close_when_requested: false,
                ..default()
            })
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
    )));
    let image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba8UnormSrgb, None);
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.insert_resource(Board {
        out,
        image,
        camera: None,
        saves: board_saves(),
        index: 0,
        frame: 0,
        shot: false,
        stills: Arc::default(),
    })
    .add_systems(Startup, setup)
    .add_systems(Update, step);
    app.run();
}

fn setup(mut commands: Commands, mut board: ResMut<Board>) {
    let cam = commands
        .spawn((
            Camera2d,
            Camera {
                clear_color: ClearColorConfig::Custom(Color::srgb(0.02, 0.03, 0.05)),
                ..default()
            },
            RenderTarget::Image(board.image.clone().into()),
        ))
        .id();
    board.camera = Some(cam);
}

fn step(
    mut commands: Commands,
    mut board: ResMut<Board>,
    roots: Query<Entity, With<PanelRoot>>,
    mut exit: MessageWriter<AppExit>,
) {
    let b = &mut *board;
    let done = b.stills.lock().unwrap().len();
    if b.index >= b.saves.len() {
        if done == b.saves.len() {
            stitch(&b.out, &b.stills.lock().unwrap());
            exit.write(AppExit::Success);
        }
        return;
    }
    if b.frame == 0 {
        for e in &roots {
            commands.entity(e).despawn();
        }
        let game = &b.saves[b.index];
        let mission = crate::mission::chosen_offer(game)
            .map(|o| crate::mission::offer_kind(o.kind))
            .unwrap_or(game.mission_kind);
        let kill = sim::mission::kill_target_for(10_000 + game.mission_count as u64);
        let panel = MissionsPanel::new(game, 0, mission, true, None, None, kill);
        let cam = b.camera.expect("camera");
        spawn_missions_panel(&mut commands, &panel, (PanelRoot, UiTargetCamera(cam)));
        println!(
            "console board: {} -> {} offers",
            crate::carrier::console_system_line(game),
            panel.offers.len()
        );
    }
    b.frame += 1;
    if b.frame == SETTLE && !b.shot {
        b.shot = true;
        let i = b.index;
        let stills = b.stills.clone();
        commands.spawn(Screenshot::image(b.image.clone())).observe(
            move |c: On<ScreenshotCaptured>| match c.image.clone().try_into_dynamic() {
                Ok(d) => stills.lock().unwrap().push((i, d.to_rgb8())),
                Err(e) => error!("console board still {i}: {e:?}"),
            },
        );
    }
    // The next panel once this still is in.
    if b.shot && done > b.index {
        b.index += 1;
        b.frame = 0;
        b.shot = false;
    }
}

/// The stills stacked top to bottom in board order, each cropped to the
/// panel's rows (`CROP`).
fn stitch(out: &PathBuf, stills: &[(usize, image::RgbImage)]) {
    let mut stills: Vec<&(usize, image::RgbImage)> = stills.iter().collect();
    stills.sort_by_key(|(i, _)| *i);
    let h = CROP[1] - CROP[0];
    let mut board = image::RgbImage::new(SIZE.x, h * stills.len() as u32);
    for (k, (_, img)) in stills.iter().enumerate() {
        for y in 0..h.min(img.height().saturating_sub(CROP[0])) {
            for x in 0..SIZE.x.min(img.width()) {
                board.put_pixel(x, k as u32 * h + y, *img.get_pixel(x, CROP[0] + y));
            }
        }
    }
    board.save(out).expect("write the console board");
    println!("console board: wrote {}", out.display());
}
