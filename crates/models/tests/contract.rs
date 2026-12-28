//! The shipped models against the catalogue, Art's sources and
//! `design/ART_GUIDELINES.md` § 3D models (moved from `oni-content`'s
//! `mech_contract.rs` / `void_contract.rs` and `oni-client`'s byte-for-byte
//! checks, TAKOAI-191). Run with `--nocapture` for the contract table.
//!
//! A contract failure is an Art fix (§ Who fixes art), never compensated
//! in code. Failures found at import are listed in [`KNOWN`]: the test
//! fails on any new failure, and on a listed one that no longer fails (an
//! Art fix was imported: drop it from the list).

use oni_models::{catalogue, contract, glb, ids, ContractClass};

/// Contract failures found when the models were imported, as
/// `(model ID, check)`. TAKOAI-182 found four (lancer pivot, spitter
/// materials, bloater and brood size); Art fixed them in TAKOAI-183 and
/// TAKOAI-184 imported the fixes. Art's `7e7c67a` (TAKOAI-188) moved the
/// Lancer's head forward, so the list is empty and every model must pass.
const KNOWN: [(&str, &str); 0] = [];

fn shipped() -> impl Iterator<Item = (&'static oni_models::ModelEntry, Vec<u8>)> {
    catalogue().models.iter().filter_map(|m| {
        let file = m.file.as_ref()?;
        let path = oni_models::asset_dir().join(file);
        Some((
            m,
            std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
        ))
    })
}

#[test]
fn shipped_models_meet_the_3d_model_contract() {
    let mut found = Vec::new();
    println!("| model | class | hit r | bounding r | size x×y×z | centre | front z | tris | materials | clips | result |");
    println!("|---|---|---:|---:|---|---|---:|---:|---:|---|---|");
    for (m, bytes) in shipped() {
        let (Some(class), Some(hit)) = (m.contract, m.hit_radius) else {
            continue;
        };
        let r = contract::check(&bytes, class, hit);
        println!(
            "| {} | {class:?} | {hit} | {:.2} | {:.2}×{:.2}×{:.2} | ({:.2}, {:.2}, {:.2}) | {} | {} | {} | {} | {} |",
            m.name,
            r.radius,
            r.size[0],
            r.size[1],
            r.size[2],
            r.centre[0],
            r.centre[1],
            r.centre[2],
            r.front.map_or("n/a".into(), |z| format!("{z:.2}")),
            r.triangles,
            r.materials.len(),
            if r.clips.is_empty() { "—".into() } else { r.clips.join(" ") },
            r.summary(),
        );
        for (check, detail) in r.failures {
            found.push((m.id.as_str(), check, detail));
        }
    }
    let new: Vec<_> = found
        .iter()
        .filter(|(n, c, _)| !KNOWN.contains(&(*n, *c)))
        .collect();
    let fixed: Vec<_> = KNOWN
        .iter()
        .filter(|(n, c)| !found.iter().any(|(fname, fc, _)| fname == n && fc == c))
        .collect();
    assert!(
        new.is_empty(),
        "new contract failures (Art fixes): {new:#?}"
    );
    assert!(fixed.is_empty(), "fixed by Art, drop from KNOWN: {fixed:?}");
}

/// Every shipped model is Art's file, byte for byte (TAKOAI-178,
/// TAKOAI-182: imported as-is; `content-pipeline` copies them).
#[test]
fn shipped_models_are_arts_files_as_is() {
    for (m, bytes) in shipped() {
        let art = m
            .art
            .as_ref()
            .unwrap_or_else(|| panic!("{}: no `art`", m.id));
        let path = oni_models::art_dir().join(art);
        let src = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(
            bytes == src,
            "{} differs from design/art/{art}: run content-pipeline",
            m.id
        );
    }
}

/// The catalogue's clip lists are the files' (so the gallery's list and the
/// docs can't drift), and the classes carry the clips the game plays.
#[test]
fn catalogue_clips_match_the_files() {
    for (m, bytes) in shipped() {
        let g = glb::Glb::parse(&bytes).unwrap();
        assert_eq!(g.names("animations"), m.clips, "{}", m.id);
        let want: &[&str] = match m.contract {
            Some(ContractClass::Mech) => &oni_models::CLIP_NAMES,
            Some(ContractClass::Role) => &oni_models::ROLE_CLIP_NAMES,
            _ => &[],
        };
        for name in want {
            assert!(
                glb::clip_index(&bytes, name).is_some(),
                "{}: no `{name}` clip",
                m.id
            );
        }
    }
}

/// The game's IDs are exactly the catalogue's, and every shipped `.glb` in
/// `assets/` is catalogued (no stray files).
#[test]
fn game_ids_and_files_match_the_catalogue() {
    let mut cat: Vec<&str> = catalogue().models.iter().map(|m| m.id.as_str()).collect();
    let mut game = ids::ALL.to_vec();
    cat.sort();
    game.sort();
    assert_eq!(cat, game);
    let mut files: Vec<String> = std::fs::read_dir(oni_models::asset_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with(".glb"))
        .collect();
    let mut listed: Vec<String> = catalogue()
        .models
        .iter()
        .filter_map(|m| m.file.clone())
        .collect();
    files.sort();
    listed.sort();
    assert_eq!(files, listed);
    // Everything but the two projectiles ships Art's model.
    for id in ids::ALL {
        let placeholder_only = id == ids::MISSILE || id == ids::ENEMY_SHOT;
        assert_eq!(oni_models::shipped(id).is_none(), placeholder_only, "{id}");
        assert_eq!(oni_models::read(id).is_some(), !placeholder_only, "{id}");
    }
    assert_eq!(
        oni_models::asset_path(ids::SHIP).as_deref(),
        Some("models://mech.glb")
    );
}
