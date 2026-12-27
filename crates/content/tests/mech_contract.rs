//! The shipped battle mechs against `design/ART_GUIDELINES.md` § 3D models
//! (battle), for the ship (TAKOAI-178). Reads the `.glb` JSON chunk only.
//!
//! A failure here is an Art fix (§ Who fixes art): never compensate for it
//! in code.

use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
const MECHS: [&str; 2] = ["core.battle.model.mech", "core.battle.model.mech_slab"];

/// The ship's hit sphere is ~1.5 m, so the model is ~3 m across.
const SIZE_M: f32 = 3.0;
/// ±20% (ART_GUIDELINES: "fits the sim's hit sphere within ±20%").
const SIZE_TOLERANCE: f32 = 0.2;
/// The pivot is the hit sphere's centre: the rest-pose bounds' centre may
/// sit at most 20% of the 1.5 m hit radius off the origin on each axis.
const PIVOT_TOLERANCE_M: f32 = 0.3;
const MATERIALS: [&str; 4] = ["primary", "secondary", "accent", "glow"];
const CLIPS: [&str; 6] = ["idle", "fly", "dash", "fire", "hit", "down"];
const MAX_TRIANGLES: usize = 30_000;

fn glb_json(bytes: &[u8]) -> Value {
    assert_eq!(&bytes[0..4], b"glTF", "not a .glb");
    let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    assert_eq!(&bytes[16..20], b"JSON");
    serde_json::from_slice(&bytes[20..20 + len]).unwrap()
}

fn f32s(v: &Value) -> Vec<f32> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap() as f32)
        .collect()
}

/// A node has no transform of its own (identity TRS, no matrix).
fn identity(node: &Value) -> bool {
    let near = |key: &str, want: &[f32]| {
        node.get(key).is_none_or(|v| {
            f32s(v)
                .iter()
                .zip(want)
                .all(|(a, b)| (a.abs() - b).abs() < 1e-4)
        })
    };
    node.get("matrix").is_none()
        && near("translation", &[0.0; 3])
        && near("rotation", &[0.0, 0.0, 0.0, 1.0])
        && near("scale", &[1.0; 3])
}

/// Rest-pose bounds of a node's mesh (accessor min/max).
fn mesh_bounds(json: &Value, mesh: usize) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in json["meshes"][mesh]["primitives"].as_array().unwrap() {
        let a = &json["accessors"][p["attributes"]["POSITION"].as_u64().unwrap() as usize];
        let (min, max) = (f32s(&a["min"]), f32s(&a["max"]));
        for i in 0..3 {
            lo[i] = lo[i].min(min[i]);
            hi[i] = hi[i].max(max[i]);
        }
    }
    (lo, hi)
}

#[derive(Default, Debug)]
struct Report {
    size: [f32; 3],
    centre: [f32; 3],
    triangles: usize,
    failures: Vec<String>,
}

fn check(bytes: &[u8]) -> Report {
    let json = glb_json(bytes);
    let mut r = Report::default();
    let nodes = json["nodes"].as_array().unwrap();
    let scene = json["scene"].as_u64().unwrap_or(0) as usize;

    // Walk the scene: every node above or carrying a mesh must have no
    // transform of its own, so accessor bounds are the rest pose in model
    // space (skinned meshes are bound in the rig's space).
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    let mut front = None;
    let mut rear = Vec::new();
    let mut stack: Vec<(usize, bool)> = json["scenes"][scene]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n.as_u64().unwrap() as usize, true))
        .collect();
    while let Some((i, clean)) = stack.pop() {
        let node = &nodes[i];
        let clean = clean && identity(node);
        if let Some(mesh) = node.get("mesh").and_then(Value::as_u64) {
            let mesh = mesh as usize;
            let name = node["name"].as_str().unwrap_or("");
            // A skinned mesh ignores its node's transform (glTF 2.0 § 3.7.3).
            if !clean && node.get("skin").is_none() {
                r.failures.push(format!(
                    "mesh node `{name}` is transformed; bounds are approximate"
                ));
            }
            let (a, b) = mesh_bounds(&json, mesh);
            for k in 0..3 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
            let z = (a[2] + b[2]) * 0.5;
            if name == "Visor" {
                front = Some(z);
            } else if name.starts_with("Thruster") {
                rear.push(z);
            }
            for p in json["meshes"][mesh]["primitives"].as_array().unwrap() {
                if p.get("mode").and_then(Value::as_u64).unwrap_or(4) != 4 {
                    r.failures.push(format!("`{name}`: not a triangle list"));
                    continue;
                }
                let count = match p.get("indices").and_then(Value::as_u64) {
                    Some(i) => json["accessors"][i as usize]["count"].as_u64().unwrap(),
                    None => json["accessors"]
                        [p["attributes"]["POSITION"].as_u64().unwrap() as usize]["count"]
                        .as_u64()
                        .unwrap(),
                };
                r.triangles += count as usize / 3;
            }
        }
        for c in node
            .get("children")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            stack.push((c.as_u64().unwrap() as usize, clean));
        }
    }

    for k in 0..3 {
        r.size[k] = hi[k] - lo[k];
        r.centre[k] = (hi[k] + lo[k]) * 0.5;
    }
    // Size: the largest extent ≈ 3 m ±20%.
    let extent = r.size.iter().copied().fold(0.0, f32::max);
    if (extent - SIZE_M).abs() > SIZE_M * SIZE_TOLERANCE {
        r.failures.push(format!(
            "size {extent:.2} m, want {SIZE_M} m ±{:.0}%",
            SIZE_TOLERANCE * 100.0
        ));
    }
    // Pivot at the hit-sphere centre.
    for (k, axis) in ["x", "y", "z"].iter().enumerate() {
        if r.centre[k].abs() > PIVOT_TOLERANCE_M {
            r.failures.push(format!(
                "pivot: bounds centre {axis} = {:.2} m off the origin (≤ {PIVOT_TOLERANCE_M} m)",
                r.centre[k]
            ));
        }
    }
    // +Z front: the face (visor) is on +Z, the thrusters behind on -Z.
    match front {
        Some(z) if z > 0.0 && rear.iter().all(|&t| t < z) => {}
        Some(z) => r
            .failures
            .push(format!("front: visor at z {z:.2}, not +Z front")),
        None => r
            .failures
            .push("front: no `Visor` node to check +Z by".into()),
    }
    if rear.iter().any(|&t| t >= 0.0) {
        r.failures
            .push("front: a thruster is not on the -Z (rear) side".into());
    }
    let materials: Vec<&str> = json["materials"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["name"].as_str())
        .collect();
    for want in MATERIALS {
        if !materials.contains(&want) {
            r.failures.push(format!("no `{want}` material"));
        }
    }
    let clips: Vec<&str> = json["animations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["name"].as_str())
        .collect();
    for want in CLIPS {
        if !clips.contains(&want) {
            r.failures.push(format!("no `{want}` clip"));
        }
    }
    if r.triangles > MAX_TRIANGLES {
        r.failures
            .push(format!("{} triangles > {MAX_TRIANGLES}", r.triangles));
    }
    if json
        .get("skins")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
    {
        r.failures.push("not skinned (ship ≤ 30 k skinned)".into());
    }
    r
}

#[test]
fn shipped_mechs_meet_the_3d_model_contract() {
    let manifest = content::ContentManifest::load(format!("{ROOT}/manifest.json")).unwrap();
    let mut failed = Vec::new();
    for id in MECHS {
        let path = manifest.processed_path(ROOT, id).unwrap();
        let r = check(&std::fs::read(&path).unwrap());
        println!(
            "{id}: size {:.2} × {:.2} × {:.2} m, centre ({:.2}, {:.2}, {:.2}), {} triangles, {}",
            r.size[0],
            r.size[1],
            r.size[2],
            r.centre[0],
            r.centre[1],
            r.centre[2],
            r.triangles,
            if r.failures.is_empty() {
                "PASS".into()
            } else {
                r.failures.join("; ")
            }
        );
        if !r.failures.is_empty() {
            failed.push(format!("{id}: {}", r.failures.join("; ")));
        }
    }
    assert!(
        failed.is_empty(),
        "contract failures (Art fixes): {failed:#?}"
    );
}
