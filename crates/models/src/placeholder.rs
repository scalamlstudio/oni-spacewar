//! The Bevy side (feature `bevy`): the placeholder registry (the primitive
//! drawn for an ID while no model ships under it, so a model drops in with
//! no code change), the § 6 facing, the per-player tints and the
//! `models://` asset source.

use bevy::asset::io::AssetSourceBuilder;
use bevy::asset::AssetApp;
use bevy::prelude::*;

use crate::ids;

/// glTF +Z front (design/BATTLE_3D_PLAN.md § 6) to the sim's -Z forward:
/// half a turn about +Y. The only transform applied to a shipped model.
pub const MODEL_FACING: Quat = Quat::from_xyzw(0.0, 1.0, 0.0, 0.0);

/// Player tints for the grayscale mech's `primary` material (§ 6) and the
/// placeholder cone, by player handle (mod 4).
pub const PLAYER_TINTS: [LinearRgba; 4] = [
    LinearRgba::rgb(0.3, 0.8, 1.0),
    LinearRgba::rgb(1.0, 0.75, 0.2),
    LinearRgba::rgb(0.4, 1.0, 0.4),
    LinearRgba::rgb(1.0, 0.4, 0.9),
];

/// `base` (a mech's `primary` material) multiplied by `tint`, then by `k`
/// (1 live, 0.25 down).
pub fn tinted(base: &StandardMaterial, tint: LinearRgba, k: f32) -> StandardMaterial {
    let c = base.base_color.to_linear();
    StandardMaterial {
        base_color: Color::from(LinearRgba::rgb(
            c.red * tint.red * k,
            c.green * tint.green * k,
            c.blue * tint.blue * k,
        )),
        ..base.clone()
    }
}

/// Registers the `models://` asset source ([`crate::asset_dir`]). Call it
/// before `AssetPlugin` (i.e. before `DefaultPlugins`).
pub fn register_asset_source(app: &mut App) {
    let dir = crate::asset_dir();
    app.register_asset_source(
        crate::ASSET_SOURCE,
        AssetSourceBuilder::platform_default(&dir.to_string_lossy(), None),
    );
}

/// A placeholder primitive (the prototype's shapes), sized to the sim's
/// hit radius like the model it stands in for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// Tip along +Y.
    Cone {
        radius: f32,
        height: f32,
    },
    Sphere(f32),
    /// Lies in the XZ plane.
    Torus {
        inner: f32,
        outer: f32,
    },
    /// Long axis along +Y.
    Capsule {
        radius: f32,
        length: f32,
    },
    /// A cube with this half size.
    Cube(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placeholder {
    pub shape: Shape,
    pub color: LinearRgba,
    /// Emissive multiplier (bloom).
    pub glow: f32,
}

/// The primitive drawn for `id` while no model ships under it. Unknown IDs
/// get a small grey sphere, so a typo is visible rather than invisible.
pub fn placeholder(id: &str) -> Placeholder {
    let p = |shape, (r, g, b), glow| Placeholder {
        shape,
        color: LinearRgba::rgb(r, g, b),
        glow,
    };
    match id {
        ids::SHIP | ids::SHIP_SLAB => p(
            Shape::Cone {
                radius: 1.2,
                height: 3.2,
            },
            (0.3, 0.8, 1.0),
            1.5,
        ),
        ids::SWARMER => p(
            Shape::Cone {
                radius: 0.9,
                height: 2.6,
            },
            (0.9, 0.12, 0.1),
            2.0,
        ),
        ids::SPITTER => p(
            Shape::Cone {
                radius: 0.9,
                height: 2.6,
            },
            (0.9, 0.35, 0.6),
            2.0,
        ),
        // The roles: one distinct shape and colour each, sized to the hit
        // sphere (plan § 6).
        ids::LANCER => p(
            Shape::Cone {
                radius: 0.8,
                height: 4.2,
            },
            (1.0, 0.55, 0.05),
            3.0,
        ),
        ids::BLOATER => p(Shape::Sphere(2.1), (0.45, 1.0, 0.15), 2.5),
        ids::BROOD => p(
            Shape::Capsule {
                radius: 1.7,
                length: 2.0,
            },
            (0.55, 0.15, 1.0),
            2.5,
        ),
        ids::WARDEN => p(Shape::Cube(1.5), (0.1, 0.9, 1.0), 3.0),
        ids::ELITE_AURA => p(Shape::Sphere(1.0), (1.0, 0.35, 0.05), 3.0),
        ids::HUNTER => p(Shape::Sphere(3.0), (1.0, 0.1, 1.0), 6.0),
        ids::GOLD_WARDEN => p(
            Shape::Torus {
                inner: 4.0,
                outer: 8.0,
            },
            (1.0, 0.8, 0.1),
            4.0,
        ),
        ids::MISSILE => p(
            Shape::Capsule {
                radius: 0.25,
                length: 1.4,
            },
            (0.2, 0.9, 1.0),
            10.0,
        ),
        ids::ENEMY_SHOT => p(Shape::Sphere(0.5), (1.0, 0.3, 0.1), 12.0),
        _ => p(Shape::Sphere(1.0), (0.5, 0.5, 0.5), 0.0),
    }
}

impl Placeholder {
    pub fn mesh(&self) -> Mesh {
        match self.shape {
            Shape::Cone { radius, height } => Cone { radius, height }.into(),
            Shape::Sphere(r) => Sphere::new(r).mesh().ico(1).unwrap(),
            Shape::Torus { inner, outer } => Torus::new(inner, outer).into(),
            Shape::Capsule { radius, length } => Capsule3d::new(radius, length).into(),
            Shape::Cube(h) => Cuboid::from_length(h * 2.0).into(),
        }
    }

    pub fn material(&self) -> StandardMaterial {
        StandardMaterial {
            base_color: Color::from(self.color),
            emissive: self.color * self.glow,
            ..default()
        }
    }

    /// The elite aura's placeholder: a faint additive shell (unlit, so it
    /// reads as a glow around the model, not a solid ball).
    pub fn aura_material(&self) -> StandardMaterial {
        StandardMaterial {
            base_color: Color::from(self.color).with_alpha(0.22),
            emissive: self.color * self.glow * 0.4,
            alpha_mode: AlphaMode::Add,
            unlit: true,
            cull_mode: None,
            ..default()
        }
    }

    /// The material `id`'s placeholder is drawn with.
    pub fn material_for(&self, id: &str) -> StandardMaterial {
        if id == ids::ELITE_AURA {
            self.aura_material()
        } else {
            self.material()
        }
    }

    /// The tip of a cone (or capsule) in its own frame (+Y); the centre for
    /// round shapes. The placeholder ship puts its nose marker here.
    pub fn nose(&self) -> Vec3 {
        match self.shape {
            Shape::Cone { height, .. } => Vec3::Y * height * 0.5,
            Shape::Capsule { radius, length } => Vec3::Y * (length * 0.5 + radius),
            _ => Vec3::ZERO,
        }
    }

    /// Rotation that points the primitive's long axis (+Y) along -Z, the
    /// sim's forward; round shapes don't care.
    pub fn facing(&self) -> Quat {
        match self.shape {
            Shape::Cone { .. } | Shape::Capsule { .. } => {
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
            }
            _ => Quat::IDENTITY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_id_is_stable_and_has_a_placeholder() {
        for id in ids::ALL {
            assert!(id.starts_with("core.battle.model."), "{id}");
            assert_ne!(
                placeholder(id),
                placeholder("core.battle.model.unknown"),
                "{id}"
            );
        }
    }

    /// Every role reads apart before Art's models: no two share a shape
    /// and colour.
    #[test]
    fn role_placeholders_are_distinct() {
        let roles = [
            ids::SWARMER,
            ids::SPITTER,
            ids::LANCER,
            ids::BLOATER,
            ids::BROOD,
            ids::WARDEN,
            ids::HUNTER,
            ids::GOLD_WARDEN,
        ];
        for (i, a) in roles.iter().enumerate() {
            for b in &roles[i + 1..] {
                assert_ne!(placeholder(a), placeholder(b), "{a} vs {b}");
            }
        }
    }

    /// The placeholder ship's nose marker sits on its tip, which `facing`
    /// turns to the sim's forward (-Z).
    #[test]
    fn placeholder_ship_nose_points_forward() {
        let p = placeholder(ids::SHIP);
        let nose = p.facing() * p.nose();
        assert!(nose.normalize().distance(Vec3::NEG_Z) < 1e-6, "{nose}");
    }

    #[test]
    fn model_facing_turns_gltf_front_to_sim_forward() {
        let f = MODEL_FACING * Vec3::Z;
        assert!(f.distance(Vec3::NEG_Z) < 1e-6, "{f}");
    }
}
