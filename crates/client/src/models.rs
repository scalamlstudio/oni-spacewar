//! 3D battle models by stable content ID (design/BATTLE_3D_PLAN.md § 6).
//!
//! Code names a model only by its ID (`core.battle.model.<name>`). When the
//! content pack ships that ID (a `.glb` under
//! `assets/source/core/battle/model/`, copied by `content-pipeline`), it is
//! loaded with Bevy's glTF loader **as-is**; otherwise the placeholder
//! registry ([`placeholder`]) gives the primitive the battle drew before
//! Art's model, so a model drops in with no code change.
//!
//! The only transform the client applies to a shipped model is the § 6
//! contract's: the model's front is glTF +Z and the sim's forward is -Z, so
//! it is turned half a turn about +Y ([`MODEL_FACING`]). Scale, pivot,
//! pose and materials are Art's (ART_GUIDELINES § Who fixes art); a model
//! that doesn't meet the contract is reported to Art, never corrected here.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::art::ContentImages;

/// Every model ID the 3D battle asks for.
pub mod ids {
    /// The battleship (Art's `design/art/battleship-mech-3d/mech.glb`).
    pub const SHIP: &str = "core.battle.model.mech";
    pub const SWARMER: &str = "core.battle.model.swarmer";
    pub const SPITTER: &str = "core.battle.model.spitter";
    pub const HUNTER: &str = "core.battle.model.hunter";
    pub const WARDEN: &str = "core.battle.model.warden";
    pub const MISSILE: &str = "core.battle.model.missile";
    pub const ENEMY_SHOT: &str = "core.battle.model.enemy_shot";

    pub const ALL: [&str; 7] = [SHIP, SWARMER, SPITTER, HUNTER, WARDEN, MISSILE, ENEMY_SHOT];
}

/// glTF +Z front (§ 6) to the sim's -Z forward.
pub const MODEL_FACING: Quat = Quat::from_xyzw(0.0, 1.0, 0.0, 0.0);
/// The clip a shipped model loops while nothing else drives it.
pub const IDLE_CLIP: &str = "idle";
/// Every clip name the client plays (§ 6: the ship's `idle`, `fly`,
/// `dash`, `fire`, `hit`, `down`). A model's clips with these names go
/// into its animation graph; missing ones are simply not played.
pub const CLIP_NAMES: [&str; 6] = ["idle", "fly", "dash", "fire", "hit", "down"];

/// A shipped model's animation graph and the node of each clip it has.
#[derive(Clone, Debug)]
pub struct Clips {
    pub graph: Handle<AnimationGraph>,
    pub nodes: Vec<(&'static str, AnimationNodeIndex)>,
}

impl Clips {
    pub fn node(&self, name: &str) -> Option<AnimationNodeIndex> {
        self.nodes.iter().find(|(n, _)| *n == name).map(|&(_, i)| i)
    }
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
        ids::SHIP => p(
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
        ids::HUNTER => p(Shape::Sphere(3.0), (1.0, 0.1, 1.0), 6.0),
        ids::WARDEN => p(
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
        }
    }

    pub fn material(&self) -> StandardMaterial {
        StandardMaterial {
            base_color: Color::from(self.color),
            emissive: self.color * self.glow,
            ..default()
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

/// How an ID is drawn.
#[derive(Clone)]
pub enum Look {
    /// A shipped model: its glTF scene, and the [`CLIP_NAMES`] clips it has.
    Model {
        scene: Handle<WorldAsset>,
        clips: Option<Clips>,
    },
    Primitive {
        mesh: Handle<Mesh>,
        material: Handle<StandardMaterial>,
        facing: Quat,
    },
}

impl Look {
    /// Rotation from "facing the sim's -Z" to how the asset is authored.
    pub fn facing(&self) -> Quat {
        match self {
            Self::Model { .. } => MODEL_FACING,
            Self::Primitive { facing, .. } => *facing,
        }
    }
}

/// Resolved looks, by ID (client only).
#[derive(Resource, Default)]
pub struct Models(HashMap<&'static str, Look>);

impl Models {
    /// The look for `id`: the shipped model, else its placeholder.
    pub fn look(
        &mut self,
        id: &'static str,
        art: &mut ContentImages,
        server: Option<&AssetServer>,
        meshes: &mut Assets<Mesh>,
        mats: &mut Assets<StandardMaterial>,
        graphs: &mut Assets<AnimationGraph>,
    ) -> Look {
        if let Some(look) = self.0.get(id) {
            return look.clone();
        }
        let shipped = server.zip(art.model(id));
        let look = match shipped {
            Some((server, (path, bytes))) => {
                info!("model {id}: {path}");
                let found: Vec<(&'static str, usize)> = CLIP_NAMES
                    .iter()
                    .filter_map(|&name| clip_index(&bytes, name).map(|i| (name, i)))
                    .collect();
                let clips = (!found.is_empty()).then(|| {
                    let (graph, nodes) = AnimationGraph::from_clips(found.iter().map(|&(_, i)| {
                        server.load(GltfAssetLabel::Animation(i).from_asset(path.clone()))
                    }));
                    Clips {
                        graph: graphs.add(graph),
                        nodes: found.iter().map(|&(n, _)| n).zip(nodes).collect(),
                    }
                });
                Look::Model {
                    scene: server.load(GltfAssetLabel::Scene(0).from_asset(path)),
                    clips,
                }
            }
            None => {
                let p = placeholder(id);
                Look::Primitive {
                    mesh: meshes.add(p.mesh()),
                    material: mats.add(p.material()),
                    facing: p.facing(),
                }
            }
        };
        self.0.insert(id, look.clone());
        look
    }
}

/// Index of the animation called `name` in a `.glb`'s JSON chunk.
pub fn clip_index(glb: &[u8], name: &str) -> Option<usize> {
    let len = u32::from_le_bytes(glb.get(12..16)?.try_into().ok()?) as usize;
    if glb.get(16..20)? != b"JSON" {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(glb.get(20..20 + len)?).ok()?;
    json.get("animations")?
        .as_array()?
        .iter()
        .position(|a| a.get("name").and_then(|n| n.as_str()) == Some(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::ContentManifest;

    const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");

    #[test]
    fn every_model_id_is_stable_and_has_a_placeholder() {
        for id in ids::ALL {
            assert!(id.starts_with("core.battle.model."), "{id}");
            assert_ne!(placeholder(id).shape, Shape::Sphere(1.0), "{id}");
        }
    }

    /// The mech ships as Art's file, byte for byte, with every ship clip.
    #[test]
    fn the_mech_ships_as_is() {
        let manifest = ContentManifest::load(format!("{ROOT}/manifest.json")).unwrap();
        let asset = manifest.asset(ids::SHIP).unwrap();
        assert_eq!(asset.kind, "model/gltf-binary");
        let shipped = std::fs::read(manifest.processed_path(ROOT, ids::SHIP).unwrap()).unwrap();
        let art = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../design/art/battleship-mech-3d/mech.glb"
        ))
        .unwrap();
        assert!(shipped == art, "mech.glb differs from design/art");
        assert_eq!(content::sha256_hex(&shipped), asset.hash);
        for name in CLIP_NAMES {
            assert!(clip_index(&shipped, name).is_some(), "no `{name}` clip");
        }
        assert!(clip_index(&shipped, IDLE_CLIP).is_some());
    }

    #[test]
    fn unshipped_ids_fall_back_to_primitives() {
        let mut art = ContentImages::repo();
        let mut models = Models::default();
        let (mut meshes, mut mats, mut graphs) = (
            Assets::<Mesh>::default(),
            Assets::<StandardMaterial>::default(),
            Assets::<AnimationGraph>::default(),
        );
        for id in ids::ALL {
            let look = models.look(id, &mut art, None, &mut meshes, &mut mats, &mut graphs);
            assert!(matches!(look, Look::Primitive { .. }), "{id}");
        }
        // Without an asset server even the mech is a primitive; with one,
        // only the shipped IDs are models.
        for id in ids::ALL {
            assert_eq!(art.model(id).is_some(), id == ids::SHIP, "{id}");
        }
    }

    #[test]
    fn model_facing_turns_gltf_front_to_sim_forward() {
        let f = MODEL_FACING * Vec3::Z;
        assert!(f.distance(Vec3::NEG_Z) < 1e-6, "{f}");
    }
}
