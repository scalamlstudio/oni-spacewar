//! Cubemap upload (moved from `proto_flight`, TAKOAI-198): a `galaxy`
//! [`SkyCube`] packed into a Bevy cube [`Image`] for [`Skybox`], and the
//! frame conventions between the galaxy and the Bevy world.
//!
//! Frames: galactic (x, y, z) pc, +z = north galactic pole, maps to Bevy
//! world (x, z, -y), so the galactic plane is the world's horizontal plane.
//! Bevy samples the cubemap at `world_dir * (1, 1, -1)`, hence [`TO_GALAXY`].
//!
//! [`Skybox`]: bevy::light::Skybox

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use galaxy::{SkyCube, SkyParams};

/// Cubemap lookup direction → galactic direction (rows: galactic x, y, z).
pub const TO_GALAXY: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];
/// Skybox brightness (cd/m² per unit of cube value; camera default exposure ≈ 1/1000).
pub const SKY_BRIGHTNESS: f32 = 1000.0;
/// Cube values are clamped here before the f16 conversion (f16 max ≈ 65 504).
const F16_CLAMP: f32 = 60_000.0;

/// The sky parameters of a battle or proto_flight sky at `face_res`.
pub fn sky_params(face_res: usize) -> SkyParams {
    SkyParams {
        face_res,
        to_galaxy: TO_GALAXY,
        ..SkyParams::default()
    }
}

/// Galactic direction → Bevy world direction.
pub fn galactic_to_world(g: [f64; 3]) -> Vec3 {
    Vec3::new(g[0] as f32, g[2] as f32, -g[1] as f32)
}

/// Bevy world direction → galactic direction.
pub fn world_to_galactic(w: Vec3) -> [f64; 3] {
    [w.x as f64, -w.z as f64, w.y as f64]
}

/// The six faces as `Rgba16Float` bytes, stacked (+X, -X, +Y, -Y, +Z, -Z).
pub fn pack_faces(cube: &SkyCube) -> Vec<u8> {
    let mut data = Vec::with_capacity(cube.res * cube.res * 6 * 8);
    for face in &cube.faces {
        for px in face {
            for c in [px[0], px[1], px[2], 1.0] {
                data.extend_from_slice(&half::f16::from_f32(c.min(F16_CLAMP)).to_le_bytes());
            }
        }
    }
    data
}

/// A cube [`Image`] of `cube` (render world only: no CPU copy is kept).
pub fn cube_image(cube: &SkyCube) -> Image {
    let res = cube.res as u32;
    let mut image = Image::new(
        Extent3d {
            width: res,
            height: res * 6,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pack_faces(cube),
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
    image
}
