//! Star system views (TAKOAI-198, design/STAR_SYSTEM_PLAN.md milestone G3):
//! the Bevy side of the star system module. `oni-galaxy` owns the data and
//! rules (no Bevy); this crate shows them.
//!
//! G3 gives every mission the sky of its star system:
//!
//! * [`MissionSky::request`] starts building the sky of a [`SystemId`] on
//!   Bevy's `AsyncComputeTaskPool` (the loading screen's stage 2), so the
//!   main thread and the progress bar keep moving. The cube is packed to f16
//!   on the task as well; the main thread only adds the finished `Image`.
//! * When it is ready, [`StarmapPlugin`] attaches it as the [`SkyCamera`]'s
//!   `Skybox`, spawns the system's star as the sun ([`sun`]) and turns the
//!   [`SunLight`] to it.
//! * One [`Atlas`] per run ([`atlas`]), shared by every build.
//!
//! G7 adds the telescope ([`telescope`] rules, [`TelescopePlugin`] view):
//! look at the sky from a system, pick, observe, zoom in.
//! G8 (TAKOAI-205) adds the wormhole buttons to it (Plot route, Open tunnel,
//! Travel, on `galaxy::wormhole`'s rules) and the network overlay to the
//! star viewer's Galaxy map ([`viewer::GalaxyMap::draw_network`]).
//!
//! Presentation only, outside any rollback schedule: no peer needs the same
//! pixels, and nothing here feeds the simulation.

pub mod sky;
pub mod sun;
pub mod telescope;
pub mod telescope_view;
pub mod viewer;

use std::sync::OnceLock;
use std::time::Instant;

use bevy::light::Skybox;
use bevy::prelude::*;
use bevy::tasks::{futures::check_ready, AsyncComputeTaskPool, Task};
pub use galaxy::{
    starter_links, Atlas, GalaxyId, Link, Scope, StarChart, SystemId, MAX_LEVEL, STARTER_LINKS,
};

pub use galaxy::wormhole;
pub use galaxy::{missions, MissionOffer, OfferKind};
pub use sky::{cube_image, sky_params, SKY_BRIGHTNESS, TO_GALAXY};
pub use sun::{SkyCamera, Sun, SunLight, BATTLE_STAR_OFFSET_AU};
pub use telescope::Target;
pub use telescope_view::{
    telescope_closed, CloseTelescope, OpenTelescope, Telescope, TelescopeChart, TelescopeCommand,
    TelescopeObserved, TelescopePlugin, TelescopeTarget, TelescopeTraveled, TelescopeTunnelOpened,
    TelescopeWallet,
};

/// Cubemap face size of a battle sky (plan § 5.1: < 1 s at 1024²).
pub const SKY_FACE_RES: usize = 1024;

/// The run's atlas of the shared universe (built on first use, ~40 ms).
pub fn atlas() -> &'static Atlas {
    static A: OnceLock<Atlas> = OnceLock::new();
    A.get_or_init(Atlas::shared)
}

/// The home system: where a new player's star chart starts (G4).
pub fn home() -> SystemId {
    static H: OnceLock<SystemId> = OnceLock::new();
    *H.get_or_init(|| atlas().home())
}

/// A new player's star chart: at [`home`] (TAKOAI-200, plan § 2.4).
pub fn home_chart() -> StarChart {
    static C: OnceLock<StarChart> = OnceLock::new();
    C.get_or_init(|| StarChart::at_home(atlas())).clone()
}

/// A system by designation (`G00-019`, case-insensitive).
pub fn by_designation(d: &str) -> Option<SystemId> {
    atlas().by_designation(d)
}

/// Designation of a system, or its id when it is not a system.
pub fn designation(id: SystemId) -> String {
    atlas().designation(id).unwrap_or_else(|| format!("{id:?}"))
}

/// Timings of one sky build (ms, wall clock, on the build task).
#[derive(Clone, Debug, Default)]
pub struct BuildTimes {
    /// Atlas lookups and the galaxy's notable systems (first use of a galaxy).
    pub prepare_ms: f64,
    /// The cubemap render (`Atlas::sky`).
    pub sky_ms: f64,
    /// f16 packing for the upload.
    pub pack_ms: f64,
    /// Request to ready, as seen by the main thread.
    pub total_ms: f64,
}

/// A finished sky: the cube image, the sun, and a report line.
pub struct ReadySky {
    pub system: SystemId,
    pub face_res: usize,
    pub designation: String,
    pub image: Handle<Image>,
    pub sun: Sun,
    pub times: BuildTimes,
    pub info: String,
}

/// What a build task returns (everything but the `Assets` insert).
pub struct BuiltSky {
    pub system: SystemId,
    pub face_res: usize,
    pub image: Image,
    pub sun: Sun,
    pub times: BuildTimes,
    pub info: String,
}

/// Build the sky of `system` at `face_res` (any thread; blocking).
pub fn build_sky(system: SystemId, face_res: usize) -> Result<BuiltSky, String> {
    let a = atlas();
    let t0 = Instant::now();
    let star = a
        .star(system)
        .cloned()
        .ok_or_else(|| format!("{system:?} is not a star system"))?;
    let designation = designation(system);
    let rec = a.galaxy(system.galaxy);
    let prepare_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let t1 = Instant::now();
    let cube = a
        .sky(system, &sky_params(face_res))
        .ok_or_else(|| format!("no sky for {designation}"))?;
    let sky_ms = t1.elapsed().as_secs_f64() * 1000.0;
    let t2 = Instant::now();
    let image = cube_image(&cube);
    let pack_ms = t2.elapsed().as_secs_f64() * 1000.0;
    let sun = sun::sun_for(system, &star);
    let s = &cube.stats;
    let info = format!(
        "sky {designation}: {} galaxy, {} mood, {:?} {:.0} K star (R ≈ {:.2} R☉) | {} systems, \
         {} stars, galaxies point/glow/full {:?} (+{} stylised points, {} neighbour systems) | \
         {face_res}² faces: prepare {prepare_ms:.0} ms, sky {sky_ms:.0} ms, pack {pack_ms:.0} ms",
        rec.kind.name(),
        rec.mood.mood().name,
        star.spectral,
        star.temperature,
        sun.radius_sun,
        s.notables_drawn,
        s.stars_drawn,
        s.galaxies_lod,
        s.lod_stars_drawn,
        s.neighbour_systems_drawn,
    );
    Ok(BuiltSky {
        system,
        face_res,
        image,
        sun,
        times: BuildTimes {
            prepare_ms,
            sky_ms,
            pack_ms,
            total_ms: 0.0,
        },
        info,
    })
}

/// The current mission's sky: requested on the loading screen (or at
/// start-up outside the demo flow), built off-thread, then attached.
#[derive(Resource)]
pub struct MissionSky {
    /// Cubemap face size for new requests.
    pub face_res: usize,
    want: Option<(SystemId, usize)>,
    task: Option<(Task<Result<BuiltSky, String>>, Instant)>,
    ready: Option<ReadySky>,
    /// Why the last build failed (the battle then keeps its plain sky).
    pub error: Option<String>,
}

impl Default for MissionSky {
    fn default() -> Self {
        MissionSky {
            face_res: SKY_FACE_RES,
            want: None,
            task: None,
            ready: None,
            error: None,
        }
    }
}

impl MissionSky {
    /// Start building `system`'s sky unless it is built or being built.
    pub fn request(&mut self, system: SystemId) {
        let key = (system, self.face_res);
        if self.want == Some(key) && (self.task.is_some() || self.ready.is_some()) {
            return;
        }
        self.want = Some(key);
        self.ready = None;
        self.error = None;
        let (id, res) = key;
        let task = AsyncComputeTaskPool::get().spawn(async move { build_sky(id, res) });
        self.task = Some((task, Instant::now()));
    }

    /// The requested system, if any.
    pub fn wanted(&self) -> Option<SystemId> {
        self.want.map(|(s, _)| s)
    }

    pub fn ready(&self) -> Option<&ReadySky> {
        self.ready.as_ref()
    }

    /// Nothing is being built (the request is ready, failed, or there is none).
    pub fn settled(&self) -> bool {
        self.task.is_none()
    }

    /// Take the finished task's result into `images` (main thread).
    fn poll(&mut self, images: &mut Assets<Image>) {
        let Some((task, t0)) = &mut self.task else {
            return;
        };
        let Some(result) = check_ready(task) else {
            return;
        };
        let total = t0.elapsed().as_secs_f64() * 1000.0;
        self.task = None;
        match result {
            Ok(b) => {
                let mut times = b.times;
                times.total_ms = total;
                info!("{} | ready {total:.0} ms after the request", b.info);
                self.ready = Some(ReadySky {
                    system: b.system,
                    face_res: b.face_res,
                    designation: designation(b.system),
                    image: images.add(b.image),
                    sun: b.sun,
                    times,
                    info: b.info,
                });
            }
            Err(e) => {
                warn!("mission sky failed: {e}");
                self.error = Some(e);
            }
        }
    }
}

/// Builds requested skies off-thread and attaches them to the [`SkyCamera`].
pub struct StarmapPlugin;

impl Plugin for StarmapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MissionSky>().add_systems(
            PostUpdate,
            (poll_sky, attach_sky, sun::follow_camera, despawn_orphans)
                .chain()
                .before(TransformSystems::Propagate),
        );
    }
}

fn poll_sky(mut sky: ResMut<MissionSky>, mut images: ResMut<Assets<Image>>) {
    sky.poll(&mut images);
}

/// Which system's sky a camera shows.
#[derive(Component)]
pub struct SkyAttached(pub SystemId);

type Cams<'w, 's> =
    Query<'w, 's, (Entity, Option<&'static SkyAttached>), (With<SkyCamera>, With<Camera3d>)>;

#[allow(clippy::too_many_arguments)]
fn attach_sky(
    mut commands: Commands,
    sky: Res<MissionSky>,
    cams: Cams,
    mut lights: Query<(&mut DirectionalLight, &mut Transform), With<SunLight>>,
    parts: Query<Entity, With<sun::SunPart>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut mats: Option<ResMut<Assets<StandardMaterial>>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(ready) = sky.ready() else {
        return;
    };
    for (cam, attached) in &cams {
        if attached.is_some_and(|a| a.0 == ready.system) {
            continue;
        }
        commands.entity(cam).insert((
            Skybox {
                image: Some(ready.image.clone()),
                brightness: SKY_BRIGHTNESS,
                rotation: Quat::IDENTITY,
            },
            SkyAttached(ready.system),
        ));
        for e in &parts {
            commands.entity(e).despawn();
        }
        if let (Some(meshes), Some(mats)) = (meshes.as_deref_mut(), mats.as_deref_mut()) {
            sun::spawn_sun(&mut commands, meshes, mats, &mut images, &ready.sun);
        }
        for (mut light, mut tf) in &mut lights {
            light.color = Color::from(ready.sun.color);
            light.illuminance = sun::SUN_ILLUMINANCE;
            tf.rotation = ready.sun.light_rotation();
        }
    }
}

/// The sun leaves with its camera (the battle scene's teardown).
fn despawn_orphans(
    mut commands: Commands,
    cams: Query<(), With<SkyCamera>>,
    parts: Query<Entity, With<sun::SunPart>>,
) {
    if cams.is_empty() {
        for e in &parts {
            commands.entity(e).despawn();
        }
    }
}
