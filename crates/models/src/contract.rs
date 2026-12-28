//! The shipped models against `design/ART_GUIDELINES.md` § 3D models
//! (battle). Moved from `oni-content`'s tests (TAKOAI-178 mechs,
//! TAKOAI-182 void roster) so the tests and the gallery share one check.
//!
//! A failure is an Art fix (§ Who fixes art): never compensate for it in
//! code.
//!
//! - **Mech** (TAKOAI-178): reads the JSON only. Every node above a mesh is
//!   untransformed, so accessor bounds are the rest pose; the largest extent
//!   is 2 × hit radius ±20%, the pivot within 20% of the hit radius, the
//!   `Visor` on +Z and the `Thruster*`s behind it, the four materials, the
//!   six ship clips, ≤ 30 k triangles, skinned.
//! - **Void** (TAKOAI-182): every vertex through its node chain; the
//!   bounding sphere about the pivot is the hit radius ±20%, the pivot
//!   within 20%, the `head` (else `glow`) on +Z, trash ≤ 1.5 k triangles,
//!   rigid, 1 material; roles and the aura ≤ 8 k; material names from the
//!   contract's four; roles carry the five role clips.

use serde_json::Value;

use crate::catalogue::ContractClass;
use crate::glb::{self, Bounds, Glb};

pub const TOLERANCE: f32 = 0.2;
pub const MATERIALS: [&str; 4] = ["primary", "secondary", "accent", "glow"];
pub const MECH_MAX_TRIANGLES: usize = 30_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub size: [f32; 3],
    pub centre: [f32; 3],
    /// Bounding radius about the pivot (void models; 0 for mechs).
    pub radius: f32,
    /// The front marker's z (`Visor`, `head` or `glow`), if any.
    pub front: Option<f32>,
    pub triangles: usize,
    pub materials: Vec<String>,
    pub clips: Vec<String>,
    /// `(check, detail)`.
    pub failures: Vec<(&'static str, String)>,
}

impl Report {
    pub fn pass(&self) -> bool {
        self.failures.is_empty()
    }

    /// The failures joined, or `PASS`.
    pub fn summary(&self) -> String {
        if self.pass() {
            "PASS".into()
        } else {
            let d: Vec<&str> = self.failures.iter().map(|(_, d)| d.as_str()).collect();
            d.join("; ")
        }
    }
}

/// Checks a `.glb` as `class` with the sim's hit radius `hit`. Malformed
/// files are a failure, not a panic.
pub fn check(bytes: &[u8], class: ContractClass, hit: f32) -> Report {
    let g = match Glb::parse(bytes) {
        Ok(g) => g,
        Err(e) => {
            return Report {
                failures: vec![("glb", e)],
                ..Report::default()
            }
        }
    };
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match class {
        ContractClass::Mech => mech(&g, hit),
        _ => void(&g, hit, class),
    }));
    run.unwrap_or_else(|_| Report {
        failures: vec![("glb", "malformed glTF (reader panicked)".into())],
        ..Report::default()
    })
}

// ------------------------------------------------------------------ mech

/// A node has no transform of its own (identity TRS, no matrix).
fn identity(node: &Value) -> bool {
    let near = |key: &str, want: &[f32]| {
        node.get(key).is_none_or(|v| {
            glb::f32s(v)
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

/// Rest-pose bounds of a mesh (accessor min/max).
fn mesh_bounds(json: &Value, mesh: usize) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in json["meshes"][mesh]["primitives"].as_array().unwrap() {
        let a = &json["accessors"][p["attributes"]["POSITION"].as_u64().unwrap() as usize];
        let (min, max) = (glb::f32s(&a["min"]), glb::f32s(&a["max"]));
        for i in 0..3 {
            lo[i] = lo[i].min(min[i]);
            hi[i] = hi[i].max(max[i]);
        }
    }
    (lo, hi)
}

fn mech(g: &Glb, hit: f32) -> Report {
    let json = &g.json;
    let mut r = Report {
        materials: g.names("materials"),
        clips: g.names("animations"),
        ..Report::default()
    };
    let nodes = json["nodes"].as_array().unwrap();
    let scene = json["scene"].as_u64().unwrap_or(0) as usize;
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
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
                r.failures.push((
                    "pivot",
                    format!("mesh node `{name}` is transformed; bounds are approximate"),
                ));
            }
            let (a, b) = mesh_bounds(json, mesh);
            for k in 0..3 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
            let z = (a[2] + b[2]) * 0.5;
            if name == "Visor" {
                r.front = Some(z);
            } else if name.starts_with("Thruster") {
                rear.push(z);
            }
            for p in json["meshes"][mesh]["primitives"].as_array().unwrap() {
                if p.get("mode").and_then(Value::as_u64).unwrap_or(4) != 4 {
                    r.failures
                        .push(("triangles", format!("`{name}`: not a triangle list")));
                    continue;
                }
                r.triangles += g.triangles(p);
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
    // Size: the largest extent ≈ the hit sphere's diameter ±20%.
    let want = hit * 2.0;
    let extent = r.size.iter().copied().fold(0.0, f32::max);
    if (extent - want).abs() > want * TOLERANCE {
        r.failures.push((
            "size",
            format!(
                "size {extent:.2} m, want {want} m ±{:.0}%",
                TOLERANCE * 100.0
            ),
        ));
    }
    let off = hit * TOLERANCE;
    for (k, axis) in ["x", "y", "z"].iter().enumerate() {
        if r.centre[k].abs() > off {
            r.failures.push((
                "pivot",
                format!(
                    "pivot: bounds centre {axis} = {:.2} m off the origin (≤ {off} m)",
                    r.centre[k]
                ),
            ));
        }
    }
    // +Z front: the face (visor) is on +Z, the thrusters behind on -Z.
    match r.front {
        Some(z) if z > 0.0 && rear.iter().all(|&t| t < z) => {}
        Some(z) => r
            .failures
            .push(("front", format!("front: visor at z {z:.2}, not +Z front"))),
        None => r
            .failures
            .push(("front", "front: no `Visor` node to check +Z by".into())),
    }
    if rear.iter().any(|&t| t >= 0.0) {
        r.failures.push((
            "front",
            "front: a thruster is not on the -Z (rear) side".into(),
        ));
    }
    for want in MATERIALS {
        if !r.materials.iter().any(|m| m == want) {
            r.failures
                .push(("materials", format!("no `{want}` material")));
        }
    }
    for want in crate::CLIP_NAMES {
        if !r.clips.iter().any(|c| c == want) {
            r.failures.push(("clips", format!("no `{want}` clip")));
        }
    }
    if r.triangles > MECH_MAX_TRIANGLES {
        r.failures.push((
            "triangles",
            format!("{} triangles > {MECH_MAX_TRIANGLES}", r.triangles),
        ));
    }
    if !g.skinned() {
        r.failures
            .push(("rigid", "not skinned (ship ≤ 30 k skinned)".into()));
    }
    r
}

// ------------------------------------------------------------------ void

fn void(g: &Glb, hit: f32, class: ContractClass) -> Report {
    let json = &g.json;
    let mats = json["materials"].as_array().cloned().unwrap_or_default();
    let mut all = Bounds::default();
    let mut head = Bounds::default();
    let mut glow = Bounds::default();
    let mut radius = 0.0f32;
    let mut triangles = 0;
    g.walk(|node, world| {
        let name = node["name"].as_str().unwrap_or("");
        let Some(mesh) = node.get("mesh").and_then(Value::as_u64) else {
            return;
        };
        for p in json["meshes"][mesh as usize]["primitives"]
            .as_array()
            .unwrap()
        {
            let pos = g.positions(p["attributes"]["POSITION"].as_u64().unwrap() as usize);
            let is_glow = p
                .get("material")
                .and_then(Value::as_u64)
                .and_then(|m| mats.get(m as usize))
                .and_then(|m| m["name"].as_str())
                == Some("glow");
            for &v in &pos {
                let w = glb::apply(world, v);
                all.add(w);
                radius = radius.max(glb::len(w));
                if name == "head" {
                    head.add(w);
                }
                if is_glow {
                    glow.add(w);
                }
            }
            triangles += match p.get("indices").and_then(Value::as_u64) {
                Some(i) => json["accessors"][i as usize]["count"].as_u64().unwrap() as usize,
                None => pos.len(),
            } / 3;
        }
    });
    let mut r = Report {
        radius,
        size: std::array::from_fn(|k| all.hi[k] - all.lo[k]),
        centre: all.centre(),
        front: [&head, &glow]
            .into_iter()
            .find(|b| b.any)
            .map(|b| b.centre()[2]),
        triangles,
        materials: g.names("materials"),
        clips: g.names("animations"),
        failures: Vec::new(),
    };
    if (radius - hit).abs() > hit * TOLERANCE {
        r.failures.push((
            "size",
            format!(
                "bounding radius {radius:.2} m, want {hit} m ±{:.0}% ({:+.0}%)",
                TOLERANCE * 100.0,
                (radius / hit - 1.0) * 100.0
            ),
        ));
    }
    let off = hit * TOLERANCE;
    for (k, axis) in ["x", "y", "z"].iter().enumerate() {
        if r.centre[k].abs() > off {
            r.failures.push((
                "pivot",
                format!(
                    "bounds centre {axis} = {:.2} m off the origin (≤ {off:.2} m)",
                    r.centre[k]
                ),
            ));
        }
    }
    if class != ContractClass::Aura {
        if let Some(z) = r.front.filter(|&z| z <= 0.0) {
            r.failures
                .push(("front", format!("head / glow at z {z:.2}, not +Z front")));
        }
    }
    let (max_tris, one_material) = match class {
        ContractClass::Trash => (1_500, true),
        _ => (8_000, false),
    };
    if triangles > max_tris {
        r.failures
            .push(("triangles", format!("{triangles} triangles > {max_tris}")));
    }
    if one_material && r.materials.len() != 1 {
        r.failures.push((
            "materials",
            format!("{} materials, trash has 1", r.materials.len()),
        ));
    }
    if let Some(bad) = r
        .materials
        .iter()
        .find(|m| !MATERIALS.contains(&m.as_str()))
    {
        r.failures.push((
            "material names",
            format!("material `{bad}` not in {MATERIALS:?}"),
        ));
    }
    if class == ContractClass::Trash && g.skinned() {
        r.failures.push(("rigid", "trash is skinned".into()));
    }
    if class == ContractClass::Role {
        for want in crate::ROLE_CLIP_NAMES {
            if !r.clips.iter().any(|c| c == want) {
                r.failures.push(("clips", format!("no `{want}` clip")));
            }
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_malformed_file_fails_without_panicking() {
        let r = check(b"not a glb at all", ContractClass::Role, 1.0);
        assert!(!r.pass());
        assert_eq!(r.failures[0].0, "glb");
    }
}
