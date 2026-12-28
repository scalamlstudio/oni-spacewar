//! The battle 3D models (TAKOAI-191), apart from the game.
//!
//! This crate owns:
//!
//! - the shipped `.glb` files under `assets/` (Art's files from
//!   `design/art/`, copied byte for byte by `content-pipeline`);
//! - [`catalogue`]: `catalogue.toml`, one entry per model (content ID,
//!   file, display name, category, hit radius, clips, contract class);
//! - [`glb`]: a small `.glb` reader (clips, materials, triangles, bounds);
//! - [`contract`]: the `design/ART_GUIDELINES.md` § 3D models checks;
//! - with the `bevy` feature (default): [`placeholder`], the primitives
//!   drawn for IDs that don't ship a model yet, the per-player tints, the
//!   `models://` asset source, and the `gallery` binary.
//!
//! The game (`oni-client`) asks for models **by ID only**: [`shipped`] says
//! whether an ID has a model and [`asset_path`] where Bevy loads it from.

pub mod catalogue;
pub mod contract;
pub mod glb;
#[cfg(feature = "bevy")]
pub mod placeholder;

use std::path::PathBuf;

pub use catalogue::{catalogue, Catalogue, Category, ContractClass, ModelEntry};

/// Every model ID the 3D battle asks for (each is in `catalogue.toml`).
pub mod ids {
    /// The battleship's default mech (Art's
    /// `design/art/battleship-mech-sd-3d/mech_default.glb`, TAKOAI-178).
    pub const SHIP: &str = "core.battle.model.mech";
    /// The alternative mech with the slab shield
    /// (`design/art/battleship-mech-sd-3d/mech_slab.glb`), picked per player.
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

/// The clip a shipped model loops while nothing else drives it.
pub const IDLE_CLIP: &str = "idle";
/// The ship's clips (design/BATTLE_3D_PLAN.md § 6).
pub const CLIP_NAMES: [&str; 6] = ["idle", "fly", "dash", "fire", "hit", "down"];
/// The role and elite clips (§ 6). Trash is rigid.
pub const ROLE_CLIP_NAMES: [&str; 5] = ["idle", "move", "windup", "attack", "death"];

/// The Bevy asset source the shipped models load from (`models://<file>`).
pub const ASSET_SOURCE: &str = "models";

/// This crate's directory (`crates/models`).
pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Where the shipped `.glb`s are: `$ONI_MODELS_DIR` if set, else this
/// crate's `assets/` (the source tree; there is no packaged build yet).
pub fn asset_dir() -> PathBuf {
    std::env::var_os("ONI_MODELS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate_dir().join("assets"))
}

/// The repo's `design/art/` (Art's sources).
pub fn art_dir() -> PathBuf {
    crate_dir().join("../../design/art")
}

/// The catalogue entry for `id`, if it ships a `.glb`.
pub fn shipped(id: &str) -> Option<&'static ModelEntry> {
    catalogue().model(id).filter(|m| m.file.is_some())
}

/// The asset path Bevy loads `id` from (`models://mech.glb`), if shipped.
pub fn asset_path(id: &str) -> Option<String> {
    shipped(id).map(|m| format!("{ASSET_SOURCE}://{}", m.file.as_deref().unwrap_or_default()))
}

/// The shipped `.glb` bytes for `id`, or `None` if it isn't shipped or the
/// file can't be read.
pub fn read(id: &str) -> Option<Vec<u8>> {
    let file = shipped(id)?.file.as_deref()?;
    std::fs::read(asset_dir().join(file)).ok()
}
