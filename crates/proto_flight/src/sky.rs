//! Procedural galaxy skybox (TAKOAI-150, TAKOAI-155): the `galaxy` crate
//! builds the sky seen from the player's position inside one galaxy of the
//! universe into a cubemap once (mission load), shown with Bevy's `Skybox`.
//! The sky holds the galaxy's notable systems (glowing points), its diffuse
//! band, the other galaxies, and the galaxy's mood.
//!
//! Keys: G = next position in this galaxy (scaled inner / sun-like / above,
//! then the first notable systems), J = jump to the next galaxy, B = cycle the
//! resolved background star count (`BACKGROUND_PRESETS`).
//!
//! Frames: galactic (x, y, z) pc, +z = north galactic pole, maps to Bevy
//! world (x, z, -y), so the galactic plane is the world's horizontal plane.
//! Bevy samples the cubemap at `world_dir * (1, 1, -1)`, hence `TO_GALAXY`.

use bevy::asset::RenderAssetUsages;
use bevy::light::Skybox;
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use galaxy::{
    positions, Galaxy, GalaxyId, Scene, SkyParams, Star, Universe, UniverseParams,
    BACKGROUND_PRESETS, NOTABLE_COUNT,
};

/// Cubemap lookup direction → galactic direction (rows: galactic x, y, z).
pub const TO_GALAXY: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];
/// Notable systems G visits after the three named positions.
pub const NOTABLE_POSITIONS: usize = 3;
/// Skybox brightness (cd/m² per unit of cube value; camera default exposure ≈ 1/1000).
pub const SKY_BRIGHTNESS: f32 = 1000.0;

#[derive(Resource)]
pub struct Sky {
    pub universe: Universe,
    pub gid: GalaxyId,
    pub galaxy: Galaxy,
    pub notables: Vec<Star>,
    /// 0–2 named positions, then notable systems.
    pub preset: usize,
    /// Index into `BACKGROUND_PRESETS`.
    pub background: usize,
    pub name: String,
    pub pos: [f64; 3],
    pub info: String,
}

impl Sky {
    pub fn new(seed: u64, gid: u16, start: Option<[f64; 3]>) -> Sky {
        let universe = Universe::new(seed, UniverseParams::default());
        let gid = GalaxyId(gid.min(universe.galaxies.len() as u16 - 1));
        let mut s = Sky {
            galaxy: universe.galaxy(gid),
            universe,
            gid,
            notables: Vec::new(),
            preset: 1,
            background: BACKGROUND_PRESETS
                .iter()
                .position(|&b| b == galaxy::BACKGROUND_STARS)
                .unwrap_or(0),
            name: String::new(),
            pos: [0.0; 3],
            info: String::new(),
        };
        s.enter(gid);
        if let Some(p) = start {
            s.pos = p;
            s.name = "custom".into();
        }
        s
    }

    /// Switch to galaxy `gid` (sun-like position).
    pub fn enter(&mut self, gid: GalaxyId) {
        self.gid = gid;
        self.galaxy = self.universe.galaxy(gid);
        let t = std::time::Instant::now();
        self.notables = self.galaxy.notable_systems(NOTABLE_COUNT);
        println!(
            "galaxy {}: {} notable systems picked in {:.0} ms",
            gid.0,
            self.notables.len(),
            t.elapsed().as_secs_f64() * 1000.0
        );
        self.select(1);
    }

    pub fn positions(&self) -> usize {
        3 + NOTABLE_POSITIONS.min(self.notables.len())
    }

    /// Named position `i` (scaled to this galaxy), or notable system `i - 3`.
    pub fn select(&mut self, i: usize) {
        self.preset = i;
        let named = positions::scaled(&self.galaxy.model.p);
        if let Some((name, p)) = named.get(i) {
            self.name = (*name).into();
            self.pos = *p;
            return;
        }
        let s = &self.notables[(i - named.len()) % self.notables.len()];
        self.name = format!("notable #{} ({:?})", i - named.len(), s.spectral);
        // just outside the system: its own star is a local object, not sky
        self.pos = [s.pos[0] + 0.5, s.pos[1], s.pos[2]];
    }

    /// Build the sky at the current position into a cubemap image.
    pub fn build(&mut self) -> Image {
        let params = SkyParams {
            to_galaxy: TO_GALAXY,
            background_stars: BACKGROUND_PRESETS[self.background],
            ..default()
        };
        let t = std::time::Instant::now();
        let distant = self.universe.distant_from(self.gid, self.pos);
        let rec = self.universe.record_of(self.gid);
        let scene = Scene {
            notables: &self.notables,
            distant: &distant,
            face_on: self.universe.face_on(),
            mood: rec.mood.mood(),
        };
        let cube = self.galaxy.build_sky_scene(self.pos, &params, &scene);
        let scene_ms = t.elapsed().as_secs_f64() * 1000.0 - cube.stats.total_ms;
        let t = std::time::Instant::now();
        let res = cube.res;
        let mut data = Vec::with_capacity(res * res * 6 * 8);
        for face in &cube.faces {
            for px in face {
                for c in [px[0], px[1], px[2], 1.0] {
                    data.extend_from_slice(&half::f16::from_f32(c.min(60000.0)).to_le_bytes());
                }
            }
        }
        let mut image = Image::new(
            Extent3d {
                width: res as u32,
                height: (res * 6) as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba16Float,
            RenderAssetUsages::RENDER_WORLD,
        );
        image
            .reinterpret_stacked_2d_as_array(6)
            .expect("six stacked faces");
        image.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::Cube),
            ..default()
        });
        let s = &cube.stats;
        let pack_ms = t.elapsed().as_secs_f64() * 1000.0;
        self.info = format!(
            "sky: galaxy {}/{} {} ({}), {} ({:.0}, {:.0}, {:.0}) pc | {} notable systems, {} background stars, {} galaxies ({} as shapes) | built in {:.0} ms (+{:.0} ms scene, +{:.0} ms upload prep)\n\
             G = next position   J = next galaxy   B = background stars ({})",
            self.gid.0,
            self.universe.galaxies.len(),
            rec.kind.name(),
            rec.mood.mood().name,
            self.name,
            self.pos[0],
            self.pos[1],
            self.pos[2],
            s.notables_drawn,
            s.stars_drawn,
            s.galaxies_drawn,
            s.galaxies_resolved,
            s.total_ms,
            scene_ms,
            pack_ms,
            BACKGROUND_PRESETS[self.background],
        );
        println!("{}", self.info);
        image
    }
}

/// Startup: build the first sky and attach it to the camera.
pub fn setup_sky(
    mut commands: Commands,
    mut sky: ResMut<Sky>,
    mut images: ResMut<Assets<Image>>,
    cam: Single<Entity, With<Camera3d>>,
) {
    let image = images.add(sky.build());
    commands.entity(*cam).insert(Skybox {
        image: Some(image),
        brightness: SKY_BRIGHTNESS,
        rotation: Quat::IDENTITY,
    });
}

/// Rebuild the sky for the current `Sky` state (after `select` / `enter`).
pub fn rebuild(sky: &mut Sky, images: &mut Assets<Image>, skybox: &mut Skybox) {
    let new = images.add(sky.build());
    if let Some(old) = skybox.image.replace(new) {
        images.remove(&old);
    }
}

/// G: next position; J: next galaxy; B: next background star setting.
pub fn sky_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut sky: ResMut<Sky>,
    mut images: ResMut<Assets<Image>>,
    mut skybox: Single<&mut Skybox>,
) {
    let mut changed = false;
    if keys.just_pressed(KeyCode::KeyG) {
        let next = (sky.preset + 1) % sky.positions();
        sky.select(next);
        changed = true;
    }
    if keys.just_pressed(KeyCode::KeyJ) {
        let n = sky.universe.galaxies.len() as u16;
        let next = GalaxyId((sky.gid.0 + 1) % n);
        sky.enter(next);
        changed = true;
    }
    if keys.just_pressed(KeyCode::KeyB) {
        sky.background = (sky.background + 1) % BACKGROUND_PRESETS.len();
        changed = true;
    }
    if changed {
        rebuild(&mut sky, &mut images, &mut skybox);
    }
}

/// The `--sky-shots` list: (galaxy, position, background stars, file tag).
/// Three galaxies with different moods at their sun-like position, then the
/// home view at every background setting.
pub fn shot_list(u: &Universe) -> Vec<(GalaxyId, usize, usize, String)> {
    use galaxy::MoodId;
    let home = GalaxyId::HOME;
    let mut out = vec![(
        home,
        1,
        galaxy::BACKGROUND_STARS,
        "mood_natural".to_string(),
    )];
    let home_kind = u.record_of(home).kind;
    let mut used = vec![home_kind];
    for (mood, tag) in [
        (MoodId::VOID_VIOLET, "mood_void_violet"),
        (MoodId::PEARL_TEAL, "mood_pearl_teal"),
    ] {
        // prefer a big galaxy of a type not shown yet
        let pick = u
            .galaxies
            .iter()
            .filter(|g| g.mood == mood && !g.kind.is_dwarf())
            .find(|g| !used.contains(&g.kind))
            .or_else(|| u.galaxies.iter().find(|g| g.mood == mood));
        if let Some(g) = pick {
            used.push(g.kind);
            out.push((
                g.id,
                1,
                galaxy::BACKGROUND_STARS,
                format!("{tag}_{}", g.kind.name().replace(' ', "_")),
            ));
        }
    }
    for bg in BACKGROUND_PRESETS {
        out.push((home, 1, bg, format!("home_bg{bg}")));
    }
    out
}
