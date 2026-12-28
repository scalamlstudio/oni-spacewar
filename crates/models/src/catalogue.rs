//! `catalogue.toml`: every battle model and the categories the gallery
//! groups them by. Data only, embedded at compile time; see the file's
//! header for the fields.

use std::sync::OnceLock;

use toml_edit::{Document, Item, Table};

/// The catalogue file, as compiled in.
pub const CATALOGUE_TOML: &str = include_str!("../catalogue.toml");

#[derive(Clone, Debug, PartialEq)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub note: Option<String>,
}

/// Which `design/ART_GUIDELINES.md` § 3D models check a model gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractClass {
    /// The player mech: ~2 × hit radius, skinned, the ship clips.
    Mech,
    /// Rigid, ≤ 1.5 k triangles, 1 material.
    Trash,
    /// ≤ 8 k triangles, the five role clips.
    Role,
    /// The elite aura shell: ≤ 8 k, no clips, unit radius.
    Aura,
}

impl ContractClass {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "mech" => Self::Mech,
            "trash" => Self::Trash,
            "role" => Self::Role,
            "aura" => Self::Aura,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelEntry {
    pub id: String,
    /// The shipped `.glb` under the crate's `assets/`; `None`: placeholder.
    pub file: Option<String>,
    /// Art's source, relative to `design/art/`.
    pub art: Option<String>,
    pub name: String,
    pub category: String,
    pub sub: String,
    /// The sim's hit radius in metres (`None` for projectiles).
    pub hit_radius: Option<f32>,
    pub clips: Vec<String>,
    pub contract: Option<ContractClass>,
    /// Drawn with a per-player tint.
    pub tint: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalogue {
    pub categories: Vec<Category>,
    pub models: Vec<ModelEntry>,
}

/// The compiled-in catalogue, parsed once. Panics if `catalogue.toml` is
/// malformed (the crate's tests parse it, so that never ships).
pub fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(|| Catalogue::parse(CATALOGUE_TOML).expect("catalogue.toml"))
}

impl Catalogue {
    pub fn parse(text: &str) -> Result<Self, String> {
        let doc = Document::parse(text).map_err(|e| e.to_string())?;
        let root = doc.as_item();
        let tables = |key: &str| -> Vec<&Table> {
            root.get(key)
                .and_then(Item::as_array_of_tables)
                .map(|a| a.iter().collect())
                .unwrap_or_default()
        };
        let mut cat = Catalogue::default();
        for t in tables("category") {
            cat.categories.push(Category {
                id: req(t, "id", "category")?,
                name: req(t, "name", "category")?,
                note: opt(t, "note"),
            });
        }
        for t in tables("model") {
            let id = req(t, "id", "model")?;
            let contract = match opt(t, "contract") {
                Some(c) => {
                    Some(ContractClass::parse(&c).ok_or_else(|| format!("{id}: contract `{c}`"))?)
                }
                None => None,
            };
            let hit_radius = t.get("hit_radius").map(|v| {
                v.as_float()
                    .or_else(|| v.as_integer().map(|i| i as f64))
                    .map(|f| f as f32)
                    .ok_or_else(|| format!("{id}: hit_radius is not a number"))
            });
            let clips = match t.get("clips") {
                Some(v) => v
                    .as_array()
                    .ok_or_else(|| format!("{id}: clips is not a list"))?
                    .iter()
                    .map(|c| c.as_str().map(String::from))
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| format!("{id}: a clip is not a string"))?,
                None => Vec::new(),
            };
            cat.models.push(ModelEntry {
                file: opt(t, "file"),
                art: opt(t, "art"),
                name: req(t, "name", &id)?,
                category: req(t, "category", &id)?,
                sub: opt(t, "sub").unwrap_or_default(),
                hit_radius: hit_radius.transpose()?,
                clips,
                contract,
                tint: t.get("tint").and_then(Item::as_bool).unwrap_or(false),
                id,
            });
        }
        cat.validate()?;
        Ok(cat)
    }

    /// Unique IDs, every model in a known category.
    fn validate(&self) -> Result<(), String> {
        for (i, c) in self.categories.iter().enumerate() {
            if self.categories[..i].iter().any(|o| o.id == c.id) {
                return Err(format!("category `{}` twice", c.id));
            }
        }
        for (i, m) in self.models.iter().enumerate() {
            if self.models[..i].iter().any(|o| o.id == m.id) {
                return Err(format!("model `{}` twice", m.id));
            }
            if self.category(&m.category).is_none() {
                return Err(format!("{}: unknown category `{}`", m.id, m.category));
            }
        }
        Ok(())
    }

    pub fn model(&self, id: &str) -> Option<&ModelEntry> {
        self.models.iter().find(|m| m.id == id)
    }

    pub fn category(&self, id: &str) -> Option<&Category> {
        self.categories.iter().find(|c| c.id == id)
    }

    /// The models in category `id`, in catalogue order.
    pub fn in_category<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a ModelEntry> {
        self.models.iter().filter(move |m| m.category == id)
    }
}

fn opt(t: &Table, key: &str) -> Option<String> {
    t.get(key).and_then(Item::as_str).map(String::from)
}

fn req(t: &Table, key: &str, what: &str) -> Result<String, String> {
    opt(t, key).ok_or_else(|| format!("{what}: no `{key}`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_parses_with_its_planned_categories() {
        let c = catalogue();
        for id in [
            "mechs",
            "characters",
            "void.swarm",
            "void.shooters",
            "void.roles",
            "void.priority",
            "void.fish",
            "void.bird",
            "effects",
        ] {
            assert!(c.category(id).is_some(), "{id}");
        }
        // Planned, empty for now.
        for id in ["characters", "void.fish", "void.bird"] {
            assert_eq!(c.in_category(id).count(), 0, "{id}");
        }
        assert_eq!(c.in_category("mechs").count(), 2);
        assert_eq!(c.in_category("void.roles").count(), 4);
    }

    #[test]
    fn bad_catalogues_are_rejected() {
        let model = |extra: &str| {
            format!("[[category]]\nid = \"a\"\nname = \"A\"\n[[model]]\nid = \"m\"\nname = \"M\"\n{extra}")
        };
        assert!(Catalogue::parse(&model("category = \"a\"")).is_ok());
        assert!(Catalogue::parse(&model("category = \"b\""))
            .unwrap_err()
            .contains("unknown category"));
        assert!(
            Catalogue::parse(&model("category = \"a\"\ncontract = \"boss\""))
                .unwrap_err()
                .contains("contract")
        );
        assert!(Catalogue::parse(&model("")).is_err());
    }
}
