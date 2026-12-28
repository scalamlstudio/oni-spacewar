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
    /// The battleship's default mech (Art's
    /// `design/art/battleship-mech-sd-3d/mech_default.glb`, TAKOAI-178).
    pub const SHIP: &str = "core.battle.model.mech";
    /// The alternative mech with the slab shield
    /// (`design/art/battleship-mech-sd-3d/mech_slab.glb`), picked per
    /// player ([`super::Mech`]).
    pub const SHIP_SLAB: &str = "core.battle.model.mech_slab";
    pub const SWARMER: &str = "core.battle.model.swarmer";
    pub const SPITTER: &str = "core.battle.model.spitter";
    pub const LANCER: &str = "core.battle.model.lancer";
    pub const BLOATER: &str = "core.battle.model.bloater";
    pub const BROOD: &str = "core.battle.model.brood";
    /// The shield Warden (the 2D roster's buffer).
    pub const WARDEN: &str = "core.battle.model.warden";
    pub const HUNTER: &str = "core.battle.model.hunter";
    /// The prototype's gold-ring Warden (a goal role since M5).
    pub const GOLD_WARDEN: &str = "core.battle.model.gold_warden";
    /// Drawn around every elite, scaled to its hit sphere (Art's elite
    /// aura treatment, TAKOAI-176).
    pub const ELITE_AURA: &str = "core.battle.model.elite_aura";
    pub const MISSILE: &str = "core.battle.model.missile";
    pub const ENEMY_SHOT: &str = "core.battle.model.enemy_shot";

    pub const ALL: [&str; 13] = [
        SHIP,
        SHIP_SLAB,
        SWARMER,
        SPITTER,
        LANCER,
        BLOATER,
        BROOD,
        WARDEN,
        HUNTER,
        GOLD_WARDEN,
        ELITE_AURA,
        MISSILE,
        ENEMY_SHOT,
    ];
}

/// glTF +Z front (§ 6) to the sim's -Z forward.
pub const MODEL_FACING: Quat = Quat::from_xyzw(0.0, 1.0, 0.0, 0.0);
/// The clip a shipped model loops while nothing else drives it.
pub const IDLE_CLIP: &str = "idle";
/// Every clip name the client plays (§ 6: the ship's `idle`, `fly`,
/// `dash`, `fire`, `hit`, `down`). A model's clips with these names go
/// into its animation graph; missing ones are simply not played.
pub const CLIP_NAMES: [&str; 6] = ["idle", "fly", "dash", "fire", "hit", "down"];
/// The role and elite clips (§ 6: `idle`, `move`, `windup`, `attack`,
/// `death`), played by `space::animate_roles`. Trash is rigid.
pub const ROLE_CLIP_NAMES: [&str; 5] = ["idle", "move", "windup", "attack", "death"];
/// The void roster Art ships under `design/art/void-3d/` (TAKOAI-176),
/// imported as-is (TAKOAI-182): (model ID, file).
#[cfg(test)]
pub const VOID_ROSTER: [(&str, &str); 9] = [
    (ids::SWARMER, "swarmer.glb"),
    (ids::SPITTER, "spitter.glb"),
    (ids::LANCER, "lancer.glb"),
    (ids::BLOATER, "bloater.glb"),
    (ids::BROOD, "brood.glb"),
    (ids::WARDEN, "warden.glb"),
    (ids::HUNTER, "hunter.glb"),
    (ids::GOLD_WARDEN, "gold_warden.glb"),
    (ids::ELITE_AURA, "elite_aura.glb"),
];
/// The roster models that carry the role clips (the rest are rigid).
#[cfg(test)]
pub const CLIPPED_ROLES: [&str; 6] = [
    ids::LANCER,
    ids::BLOATER,
    ids::BROOD,
    ids::WARDEN,
    ids::HUNTER,
    ids::GOLD_WARDEN,
];

/// Which mech a player's battleship is drawn as (Settings › Battle ›
/// Mech, `--mech`). Cosmetic: it travels in the launch config
/// (`mission::ShipLoadout::mech`) so every peer draws every ship the same,
/// and never reaches the sim.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Mech {
    #[default]
    Default,
    Slab,
}

impl Mech {
    /// The model ID this mech is drawn with.
    pub fn model_id(self) -> &'static str {
        match self {
            Self::Default => ids::SHIP,
            Self::Slab => ids::SHIP_SLAB,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Slab => "Slab shield",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Default => Self::Slab,
            Self::Slab => Self::Default,
        }
    }
    /// `--mech` values: `default`, `slab`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "default" => Some(Self::Default),
            "slab" => Some(Self::Slab),
            _ => None,
        }
    }
}

/// Each ship's mech by player handle, set at launch (view only). A handle
/// past the end draws the last entry, or [`Mech::Default`] when empty.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct ShipMechs(pub Vec<Mech>);

impl ShipMechs {
    pub fn get(&self, handle: usize) -> Mech {
        self.0
            .get(handle)
            .or(self.0.last())
            .copied()
            .unwrap_or_default()
    }

    /// `--mech default|slab[,...]`: one for every ship, or a list by
    /// player handle (every peer passes the same list).
    pub fn parse(s: &str) -> Option<Self> {
        s.split(',')
            .map(|m| Mech::parse(m.trim()))
            .collect::<Option<Vec<_>>>()
            .map(Self)
    }
}

/// Every clip name a model's animation graph is built from: the ship's,
/// then the roles' not already listed.
fn graph_clip_names() -> impl Iterator<Item = &'static str> {
    CLIP_NAMES.into_iter().chain(
        ROLE_CLIP_NAMES
            .into_iter()
            .filter(|n| !CLIP_NAMES.contains(n)),
    )
}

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

/// How an ID is drawn.
#[derive(Clone)]
pub enum Look {
    /// A shipped model: its glTF scene, and the [`CLIP_NAMES`] /
    /// [`ROLE_CLIP_NAMES`] clips it has.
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
                let found: Vec<(&'static str, usize)> = graph_clip_names()
                    .filter_map(|name| clip_index(&bytes, name).map(|i| (name, i)))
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
                let material = if id == ids::ELITE_AURA {
                    p.aura_material()
                } else {
                    p.material()
                };
                Look::Primitive {
                    mesh: meshes.add(p.mesh()),
                    material: mats.add(material),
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

    /// Both mechs ship as Art's files, byte for byte, with every ship clip.
    #[test]
    fn the_mechs_ship_as_is() {
        let manifest = ContentManifest::load(format!("{ROOT}/manifest.json")).unwrap();
        for (id, art) in [
            (ids::SHIP, "mech_default.glb"),
            (ids::SHIP_SLAB, "mech_slab.glb"),
        ] {
            let asset = manifest.asset(id).unwrap();
            assert_eq!(asset.kind, "model/gltf-binary", "{id}");
            let shipped = std::fs::read(manifest.processed_path(ROOT, id).unwrap()).unwrap();
            let art = std::fs::read(format!(
                "{}/../../design/art/battleship-mech-sd-3d/{art}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            assert!(shipped == art, "{id} differs from design/art");
            assert_eq!(content::sha256_hex(&shipped), asset.hash, "{id}");
            for name in CLIP_NAMES {
                assert!(
                    clip_index(&shipped, name).is_some(),
                    "{id}: no `{name}` clip"
                );
            }
        }
    }

    /// The nine void roster models ship as Art's files, byte for byte
    /// (TAKOAI-182); the clipped roles have every role clip, trash and the
    /// aura none needed.
    #[test]
    fn the_void_roster_ships_as_is() {
        let manifest = ContentManifest::load(format!("{ROOT}/manifest.json")).unwrap();
        for (id, art) in VOID_ROSTER {
            let asset = manifest.asset(id).unwrap();
            assert_eq!(asset.kind, "model/gltf-binary", "{id}");
            let shipped = std::fs::read(manifest.processed_path(ROOT, id).unwrap()).unwrap();
            let art = std::fs::read(format!(
                "{}/../../design/art/void-3d/{art}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            assert!(shipped == art, "{id} differs from design/art");
            assert_eq!(content::sha256_hex(&shipped), asset.hash, "{id}");
            if CLIPPED_ROLES.contains(&id) {
                for name in ROLE_CLIP_NAMES {
                    assert!(
                        clip_index(&shipped, name).is_some(),
                        "{id}: no `{name}` clip"
                    );
                }
            }
        }
    }

    #[test]
    fn mech_choice_maps_to_its_model_and_parses() {
        assert_eq!(Mech::default().model_id(), ids::SHIP);
        assert_eq!(Mech::Slab.model_id(), ids::SHIP_SLAB);
        for m in [Mech::Default, Mech::Slab] {
            assert_eq!(m.next().next(), m);
        }
        let all = ShipMechs::parse("slab").unwrap();
        assert_eq!((all.get(0), all.get(3)), (Mech::Slab, Mech::Slab));
        let list = ShipMechs::parse("default,slab").unwrap();
        assert_eq!(
            (list.get(0), list.get(1), list.get(2)),
            (Mech::Default, Mech::Slab, Mech::Slab)
        );
        assert_eq!(ShipMechs::default().get(2), Mech::Default);
        assert!(ShipMechs::parse("wings").is_none());
    }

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
        // Without an asset server even the shipped models are primitives;
        // with one, everything but the missile and the enemy shot is Art's
        // model (the mechs, TAKOAI-178; the void roster, TAKOAI-182).
        for id in ids::ALL {
            let shipped = id != ids::MISSILE && id != ids::ENEMY_SHOT;
            assert_eq!(art.model(id).is_some(), shipped, "{id}");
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
