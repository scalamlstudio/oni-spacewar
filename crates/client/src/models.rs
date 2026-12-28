//! 3D battle models by stable content ID (design/BATTLE_3D_PLAN.md § 6).
//!
//! The models, their catalogue, the contract checks and the placeholder
//! registry live in the `oni-models` crate (`crates/models`, TAKOAI-191);
//! the game asks it for a model **by ID only**. When the catalogue ships
//! that ID (a `.glb` under `crates/models/assets/`, copied from Art's
//! `design/art/` by `content-pipeline`), it is loaded with Bevy's glTF
//! loader **as-is** from the `models://` asset source; otherwise the
//! placeholder registry gives the primitive the battle drew before Art's
//! model, so a model drops in with no code change.
//!
//! The only transform the client applies to a shipped model is the § 6
//! contract's: the model's front is glTF +Z and the sim's forward is -Z, so
//! it is turned half a turn about +Y ([`MODEL_FACING`]). Scale, pivot,
//! pose and materials are Art's (ART_GUIDELINES § Who fixes art); a model
//! that doesn't meet the contract is reported to Art, never corrected here.

use std::collections::HashMap;

use bevy::prelude::*;

pub use oni_models::glb::clip_index;
pub use oni_models::placeholder::{placeholder, MODEL_FACING, PLAYER_TINTS};
pub use oni_models::{ids, CLIP_NAMES, IDLE_CLIP, ROLE_CLIP_NAMES};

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
    /// The look for `id`: the shipped model (`oni_models::shipped`), else
    /// its placeholder. Without an asset server (tests) every ID is a
    /// placeholder.
    pub fn look(
        &mut self,
        id: &'static str,
        server: Option<&AssetServer>,
        meshes: &mut Assets<Mesh>,
        mats: &mut Assets<StandardMaterial>,
        graphs: &mut Assets<AnimationGraph>,
    ) -> Look {
        if let Some(look) = self.0.get(id) {
            return look.clone();
        }
        let shipped = server.zip(oni_models::asset_path(id).zip(oni_models::read(id)));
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
                Look::Primitive {
                    mesh: meshes.add(p.mesh()),
                    material: mats.add(p.material_for(id)),
                    facing: p.facing(),
                }
            }
        };
        self.0.insert(id, look.clone());
        look
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The models themselves (contract, byte-for-byte vs design/art, clips,
    // placeholders) are tested in `oni-models` (TAKOAI-191).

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
    fn unshipped_ids_fall_back_to_primitives() {
        let mut models = Models::default();
        let (mut meshes, mut mats, mut graphs) = (
            Assets::<Mesh>::default(),
            Assets::<StandardMaterial>::default(),
            Assets::<AnimationGraph>::default(),
        );
        for id in ids::ALL {
            let look = models.look(id, None, &mut meshes, &mut mats, &mut graphs);
            assert!(matches!(look, Look::Primitive { .. }), "{id}");
        }
        // With an asset server everything but the missile and the enemy
        // shot is Art's model (the mechs, TAKOAI-178; the void roster,
        // TAKOAI-182), loaded from `models://`.
        for id in ids::ALL {
            let shipped = id != ids::MISSILE && id != ids::ENEMY_SHOT;
            assert_eq!(oni_models::asset_path(id).is_some(), shipped, "{id}");
        }
    }

    /// The mech's player label is the catalogue's display name.
    #[test]
    fn mech_labels_match_the_catalogue() {
        for m in [Mech::Default, Mech::Slab] {
            let entry = oni_models::catalogue().model(m.model_id()).unwrap();
            assert_eq!(entry.name, m.label());
        }
    }
}
