//! The system's star as the battle's sun (design/STAR_SYSTEM_PLAN.md § 5.1,
//! § 8 D11): the battle takes place `BATTLE_STAR_OFFSET_AU` from the star,
//! which is left out of the skybox (`SkyParams::min_star_distance`) and drawn
//! instead as an emissive disc with a glow billboard, far away in its
//! direction. The battle's [`DirectionalLight`] (marked [`SunLight`]) takes
//! its direction and colour. Placeholder look until Art tunes it (optional).
//!
//! Presentation only: the direction is a pure function of the `SystemId`,
//! the rest of the star's record; nothing reads the clock.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use galaxy::rng::{hash, Rng};
use galaxy::{Star, SystemId};

/// Observer offset from the system's star in battle (plan § 5.3). At this
/// distance the rest of the sky is the star's own (3 AU ≈ 1.5e-5 pc).
pub const BATTLE_STAR_OFFSET_AU: f64 = 3.0;
/// The sun's elevation above the battle's horizontal plane (the galactic
/// plane), degrees: picked per system in this range, so the ships are lit
/// from above in every system.
pub const SUN_ELEVATION_DEG: [f32; 2] = [15.0, 45.0];
/// Sun disc angular radius for a Sun-sized star, degrees (stylised: the real
/// Sun at 3 AU would be 0.09°). Scales with radius^(1/4), clamped.
pub const SUN_ANG_RADIUS_DEG: f32 = 1.2;
pub const SUN_ANG_RADIUS_CLAMP: [f32; 2] = [0.7, 3.0];
/// Emissive strength of the disc (× the star's colour; bloom does the rest).
pub const SUN_DISC_EMISSIVE: f32 = 25.0;
/// The glow billboard: edge length in disc radii, and emissive strength.
pub const SUN_GLOW_SCALE: f32 = 14.0;
pub const SUN_GLOW_EMISSIVE: f32 = 3.0;
/// Distance of the sun from the camera, m (inside the battle camera's far
/// plane of 6 000 m, beyond the arena).
pub const SUN_DISTANCE: f32 = 5000.0;
/// The battle's sun light, lux (the TAKOAI-174 battle light, kept so every
/// system reads equally well).
pub const SUN_ILLUMINANCE: f32 = 4000.0;
/// Solar effective temperature, K.
const T_SUN: f64 = 5772.0;

/// The sun of one battle.
#[derive(Clone, Debug, PartialEq)]
pub struct Sun {
    /// World direction from the battle towards the star (unit).
    pub dir: Vec3,
    /// The star's colour, linear, brightest channel 1.
    pub color: LinearRgba,
    /// Drawn disc angular radius, radians.
    pub ang_radius: f32,
    /// Star radius estimate, solar radii.
    pub radius_sun: f64,
    pub temperature: f64,
}

/// Star radius in solar radii from luminosity and temperature
/// (L = R² T⁴; V-band luminosity, so a rough estimate for hot stars).
pub fn star_radius(star: &Star) -> f64 {
    let t = (T_SUN / star.temperature.max(1000.0)).powi(2);
    star.luminosity.max(1e-6).sqrt() * t
}

/// The sun of system `id` whose star is `star`.
pub fn sun_for(id: SystemId, star: &Star) -> Sun {
    let s = &id.star;
    let mut r = Rng::new(hash(&[
        0x5a11_d1ec,
        id.galaxy.0 as u64,
        s.grid as u64,
        s.sector[0] as u32 as u64,
        s.sector[1] as u32 as u64,
        s.sector[2] as u32 as u64,
        s.index as u64,
    ]));
    let az = r.range(0.0, std::f64::consts::TAU) as f32;
    let [lo, hi] = SUN_ELEVATION_DEG;
    let el = (r.range(lo as f64, hi as f64) as f32).to_radians();
    let dir = Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).normalize();
    let c = star.color;
    let m = c[0].max(c[1]).max(c[2]).max(1e-6);
    let radius_sun = star_radius(star);
    let [a, b] = SUN_ANG_RADIUS_CLAMP;
    let ang = SUN_ANG_RADIUS_DEG * (radius_sun.powf(0.25) as f32).clamp(a, b);
    Sun {
        dir,
        color: LinearRgba::rgb(c[0] / m, c[1] / m, c[2] / m),
        ang_radius: ang.to_radians(),
        radius_sun,
        temperature: star.temperature,
    }
}

impl Sun {
    /// Rotation of a `DirectionalLight` shining from the star.
    pub fn light_rotation(&self) -> Quat {
        Transform::default().looking_to(-self.dir, Vec3::Y).rotation
    }
}

/// The camera the sky and sun belong to (the battle camera).
#[derive(Component, Default)]
pub struct SkyCamera;

/// The directional light the sun drives (direction and colour).
#[derive(Component, Default)]
pub struct SunLight;

/// Every entity of the sun (disc and glow), despawned with its camera.
#[derive(Component, Default)]
pub struct SunPart;

/// The sun's disc; follows its [`SkyCamera`].
#[derive(Component)]
pub struct SunDisc;

/// The sun's glow billboard; follows and faces its [`SkyCamera`].
#[derive(Component)]
pub struct SunGlow;

/// Radial falloff texture for the glow (placeholder, procedural).
pub fn glow_image(size: u32) -> Image {
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    let c = (size as f32 - 1.0) * 0.5;
    for y in 0..size {
        for x in 0..size {
            let r = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt() / c;
            // soft core, long tail, zero at the edge
            let core = 1.0 / (1.0 + (r * 9.0).powi(2));
            let a = (core * (1.0 - r).clamp(0.0, 1.0).powi(2)).clamp(0.0, 1.0);
            let v = (a * 255.0) as u8;
            data.extend_from_slice(&[255, 255, 255, v]);
        }
    }
    Image::new(
        bevy::render::render_resource::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    )
}

/// Spawn the sun's disc and glow (they follow the [`SkyCamera`]).
pub fn spawn_sun(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    sun: &Sun,
) {
    let r = SUN_DISTANCE * sun.ang_radius.tan();
    commands.spawn((
        SunPart,
        SunDisc,
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap())),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color: Color::from(sun.color),
            emissive: sun.color * SUN_DISC_EMISSIVE,
            unlit: true,
            ..default()
        })),
        Transform::from_translation(sun.dir * SUN_DISTANCE).with_scale(Vec3::splat(r)),
        NotShadowCaster,
        NotShadowReceiver,
    ));
    commands.spawn((
        SunPart,
        SunGlow,
        Mesh3d(meshes.add(Rectangle::new(1.0, 1.0))),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color: Color::from(sun.color),
            base_color_texture: Some(images.add(glow_image(128))),
            emissive: sun.color * SUN_GLOW_EMISSIVE,
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        })),
        Transform::from_translation(sun.dir * (SUN_DISTANCE * 0.99))
            .with_scale(Vec3::splat(r * SUN_GLOW_SCALE)),
        NotShadowCaster,
        NotShadowReceiver,
    ));
}

type SunParts<'w, 's> =
    Query<'w, 's, (&'static mut Transform, Has<SunGlow>), (With<SunPart>, Without<SkyCamera>)>;

/// Keep the disc and glow at their direction from the camera, so they never
/// show parallax (like the skybox), and turn the glow to the camera.
pub fn follow_camera(
    sky: Res<crate::MissionSky>,
    cam: Query<&GlobalTransform, With<SkyCamera>>,
    mut parts: SunParts,
) {
    let (Some(ready), Ok(cam)) = (sky.ready(), cam.single()) else {
        return;
    };
    let eye = cam.translation();
    for (mut tf, glow) in &mut parts {
        if glow {
            tf.translation = eye + ready.sun.dir * (SUN_DISTANCE * 0.99);
            tf.rotation = cam.rotation();
        } else {
            tf.translation = eye + ready.sun.dir * SUN_DISTANCE;
        }
    }
}
