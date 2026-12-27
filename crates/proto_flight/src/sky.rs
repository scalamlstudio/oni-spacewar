//! Procedural galaxy skybox (TAKOAI-150): the `galaxy` crate builds the sky
//! seen from the player's galactic position into a cubemap once (mission
//! load), shown with Bevy's `Skybox`. G jumps to the next position.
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
use galaxy::{positions, Galaxy, GalaxyParams, SkyParams};

/// Cubemap lookup direction → galactic direction (rows: galactic x, y, z).
pub const TO_GALAXY: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];
/// Random disk positions G cycles through after the named ones.
pub const RANDOM_POSITIONS: usize = 3;
/// Skybox brightness (cd/m² per unit of cube value; camera default exposure ≈ 1/1000).
pub const SKY_BRIGHTNESS: f32 = 1000.0;

#[derive(Resource)]
pub struct Sky {
    pub galaxy: Galaxy,
    /// Index into `presets()`; past the named ones = random disk positions.
    pub preset: usize,
    pub name: String,
    pub pos: [f64; 3],
    pub info: String,
}

impl Sky {
    pub fn new(seed: u64, start: Option<[f64; 3]>) -> Sky {
        let mut s = Sky {
            galaxy: Galaxy::new(seed, GalaxyParams::default()),
            preset: 1,
            name: positions::ALL[1].0.into(),
            pos: positions::SUN_LIKE,
            info: String::new(),
        };
        if let Some(p) = start {
            s.pos = p;
            s.name = "custom".into();
        }
        s
    }

    /// Named position `i`, or a seeded random disk position past them.
    pub fn select(&mut self, i: usize) {
        self.preset = i;
        if let Some((name, p)) = positions::ALL.get(i) {
            self.name = (*name).into();
            self.pos = *p;
            return;
        }
        self.name = format!("random #{}", i - positions::ALL.len() + 1);
        self.pos = positions::random_disk(self.galaxy.seed, i as u64);
    }

    /// Build the sky at the current position into a cubemap image.
    pub fn build(&mut self) -> Image {
        let params = SkyParams {
            to_galaxy: TO_GALAXY,
            ..default()
        };
        let cube = self.galaxy.build_sky(self.pos, &params);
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
        let rho = self.galaxy.model.total_density(self.pos);
        self.info = format!(
            "sky: {} ({:.0}, {:.0}, {:.0}) pc  R {:.1} kpc  {:.3} stars/pc3 | {} stars drawn of {} to m{:.1} | built in {:.0} ms (+{:.0} ms upload prep)   G = jump",
            self.name,
            self.pos[0],
            self.pos[1],
            self.pos[2],
            (self.pos[0] * self.pos[0] + self.pos[1] * self.pos[1]).sqrt() / 1000.0,
            rho,
            s.stars_drawn,
            s.stars_gathered,
            params.mag_limit,
            s.total_ms,
            pack_ms,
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

/// Rebuild the sky for the current `Sky` position (after `select`).
pub fn rebuild(sky: &mut Sky, images: &mut Assets<Image>, skybox: &mut Skybox) {
    let new = images.add(sky.build());
    if let Some(old) = skybox.image.replace(new) {
        images.remove(&old);
    }
}

/// G: jump to the next position (named ones, then random disk positions).
pub fn sky_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut sky: ResMut<Sky>,
    mut images: ResMut<Assets<Image>>,
    mut skybox: Single<&mut Skybox>,
) {
    if keys.just_pressed(KeyCode::KeyG) {
        let next = (sky.preset + 1) % (positions::ALL.len() + RANDOM_POSITIONS);
        sky.select(next);
        rebuild(&mut sky, &mut images, &mut skybox);
    }
}
