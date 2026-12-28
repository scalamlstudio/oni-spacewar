//! The shipped void roster (Art's TAKOAI-176 `.glb`s) against
//! `design/ART_GUIDELINES.md` § 3D models (battle) (TAKOAI-182).
//!
//! Reads each `.glb`'s JSON and binary chunks, puts every vertex through
//! its node chain (the roster's meshes sit under transformed nodes, unlike
//! the mechs') and checks, per model:
//!
//! - **size**: the bounding sphere about the pivot (largest vertex distance
//!   from the origin) is the sim's hit radius for that role ±20%;
//! - **pivot**: the rest-pose bounds' centre is at most 20% of the hit
//!   radius off the origin on each axis (the mechs' rule);
//! - **front**: the `head` node's (else the `glow` material's) bounds
//!   centre is on +Z; models with neither are not checked here;
//! - **budget**: trash ≤ 1.5 k triangles, unskinned, 1 material; roles,
//!   elites and the aura ≤ 8 k; material names from the contract's four;
//! - **clips**: roles have `idle`, `move`, `windup`, `attack`, `death`.
//!
//! A failure is an Art fix (§ Who fixes art), never compensated in code.
//! Failures found at import are listed in [`KNOWN`]: the test fails on any
//! new failure, and on a listed one that no longer fails (an Art fix was
//! imported: drop it from the list).

use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");

#[derive(Clone, Copy, PartialEq)]
enum Class {
    /// Rigid, ≤ 1.5 k, 1 material, no clips required.
    Trash,
    /// ≤ 8 k, the five role clips.
    Role,
    /// The elite aura shell: ≤ 8 k, no clips, drawn at unit radius and
    /// scaled by the client to each elite.
    Aura,
}

/// (model, hit radius in m (the sim's normal one, `SpaceEnemyKind::radius`
/// and `roles::*_RADIUS`), class).
const ROSTER: [(&str, f32, Class); 9] = [
    ("swarmer", 1.3, Class::Trash),
    ("spitter", 1.3, Class::Trash),
    ("lancer", 1.6, Class::Role),
    ("bloater", 2.1, Class::Role),
    ("brood", 2.6, Class::Role),
    ("warden", 2.0, Class::Role),
    ("hunter", 3.5, Class::Role),
    ("gold_warden", 8.0, Class::Role),
    ("elite_aura", 1.0, Class::Aura),
];

/// Contract failures found when the models were imported, as
/// `(model, check)`. Each is Art's to fix. TAKOAI-182 found four (lancer
/// pivot, spitter materials, bloater and brood size); Art fixed them in
/// TAKOAI-183 and TAKOAI-184 imported the fixes. Re-centring the Lancer
/// put its `head` mesh just behind the origin (z −0.08), failing the front
/// check. Art's `27ee3c8` (imported by TAKOAI-186) moved the `head` node's
/// origin to z +0.02 but shifted its vertices back, so the mesh is still
/// centred at z −0.08 and the check still fails: back to Art.
const KNOWN: [(&str, &str); 1] = [("lancer", "front")];

const TOLERANCE: f32 = 0.2;
const NAMES: [&str; 4] = ["primary", "secondary", "accent", "glow"];
const ROLE_CLIPS: [&str; 5] = ["idle", "move", "windup", "attack", "death"];

struct Glb {
    json: Value,
    bin: Vec<u8>,
}

fn glb(bytes: &[u8]) -> Glb {
    assert_eq!(&bytes[0..4], b"glTF", "not a .glb");
    let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    assert_eq!(&bytes[16..20], b"JSON");
    let json = serde_json::from_slice(&bytes[20..20 + len]).unwrap();
    let at = 20 + len;
    let bin = if bytes.len() >= at + 8 && &bytes[at + 4..at + 8] == b"BIN\0" {
        let n = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        bytes[at + 8..at + 8 + n].to_vec()
    } else {
        Vec::new()
    };
    Glb { json, bin }
}

fn f32s(v: &Value) -> Vec<f32> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap() as f32)
        .collect()
}

/// A node's local transform as a column-major 4×4 (glTF's `matrix`, or TRS).
fn local(node: &Value) -> [f32; 16] {
    if let Some(m) = node.get("matrix") {
        return f32s(m).try_into().unwrap();
    }
    let t = node.get("translation").map_or(vec![0.0; 3], f32s);
    let q = node.get("rotation").map_or(vec![0.0, 0.0, 0.0, 1.0], f32s);
    let s = node.get("scale").map_or(vec![1.0; 3], f32s);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + z * w),
            2.0 * (x * z - y * w),
        ],
        [
            2.0 * (x * y - z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + x * w),
        ],
        [
            2.0 * (x * z + y * w),
            2.0 * (y * z - x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    let mut m = [0.0; 16];
    for c in 0..3 {
        for row in 0..3 {
            m[c * 4 + row] = r[c][row] * s[c];
        }
    }
    m[12] = t[0];
    m[13] = t[1];
    m[14] = t[2];
    m[15] = 1.0;
    m
}

fn mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut m = [0.0; 16];
    for c in 0..4 {
        for row in 0..4 {
            m[c * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[c * 4 + k]).sum();
        }
    }
    m
}

fn apply(m: &[f32; 16], p: [f32; 3]) -> [f32; 3] {
    let mut o = [0.0; 3];
    for (row, v) in o.iter_mut().enumerate() {
        *v = m[row] * p[0] + m[4 + row] * p[1] + m[8 + row] * p[2] + m[12 + row];
    }
    o
}

/// The float3 positions of accessor `i`.
fn positions(g: &Glb, i: usize) -> Vec<[f32; 3]> {
    let a = &g.json["accessors"][i];
    assert_eq!(a["componentType"].as_u64(), Some(5126), "POSITION not f32");
    let view = &g.json["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
    let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
        + a["byteOffset"].as_u64().unwrap_or(0) as usize;
    let stride = view["byteStride"].as_u64().unwrap_or(12) as usize;
    (0..a["count"].as_u64().unwrap() as usize)
        .map(|k| {
            let o = start + k * stride;
            let f =
                |j: usize| f32::from_le_bytes(g.bin[o + j * 4..o + j * 4 + 4].try_into().unwrap());
            [f(0), f(1), f(2)]
        })
        .collect()
}

#[derive(Default)]
struct Bounds {
    lo: [f32; 3],
    hi: [f32; 3],
    any: bool,
}

impl Bounds {
    fn add(&mut self, p: [f32; 3]) {
        if !self.any {
            (self.lo, self.hi, self.any) = (p, p, true);
        }
        for (k, v) in p.into_iter().enumerate() {
            self.lo[k] = self.lo[k].min(v);
            self.hi[k] = self.hi[k].max(v);
        }
    }
    fn centre(&self) -> [f32; 3] {
        std::array::from_fn(|k| (self.lo[k] + self.hi[k]) * 0.5)
    }
}

struct Report {
    radius: f32,
    size: [f32; 3],
    centre: [f32; 3],
    front: Option<f32>,
    triangles: usize,
    materials: Vec<String>,
    clips: Vec<String>,
    /// `(check, detail)`.
    failures: Vec<(&'static str, String)>,
}

fn check(bytes: &[u8], hit: f32, class: Class) -> Report {
    let g = glb(bytes);
    let json = &g.json;
    let nodes = json["nodes"].as_array().unwrap();
    let mats = json["materials"].as_array().cloned().unwrap_or_default();
    let scene = json["scene"].as_u64().unwrap_or(0) as usize;
    let mut all = Bounds::default();
    let mut head = Bounds::default();
    let mut glow = Bounds::default();
    let mut radius = 0.0f32;
    let mut triangles = 0;
    let identity: [f32; 16] = std::array::from_fn(|i| if i % 5 == 0 { 1.0 } else { 0.0 });
    let mut stack: Vec<(usize, [f32; 16])> = json["scenes"][scene]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n.as_u64().unwrap() as usize, identity))
        .collect();
    while let Some((i, parent)) = stack.pop() {
        let node = &nodes[i];
        let world = mul(&parent, &local(node));
        let name = node["name"].as_str().unwrap_or("");
        if let Some(mesh) = node.get("mesh").and_then(Value::as_u64) {
            for p in json["meshes"][mesh as usize]["primitives"]
                .as_array()
                .unwrap()
            {
                let pos = positions(&g, p["attributes"]["POSITION"].as_u64().unwrap() as usize);
                let is_glow = p
                    .get("material")
                    .and_then(Value::as_u64)
                    .and_then(|m| mats.get(m as usize))
                    .and_then(|m| m["name"].as_str())
                    == Some("glow");
                for &v in &pos {
                    let w = apply(&world, v);
                    all.add(w);
                    radius = radius.max((w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt());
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
        }
        for c in node
            .get("children")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            stack.push((c.as_u64().unwrap() as usize, world));
        }
    }
    let names = |key: &str| -> Vec<String> {
        json[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["name"].as_str().map(String::from))
            .collect()
    };
    let mut r = Report {
        radius,
        size: std::array::from_fn(|k| all.hi[k] - all.lo[k]),
        centre: all.centre(),
        front: [&head, &glow]
            .into_iter()
            .find(|b| b.any)
            .map(|b| b.centre()[2]),
        triangles,
        materials: names("materials"),
        clips: names("animations"),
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
    if class != Class::Aura {
        if let Some(z) = r.front.filter(|&z| z <= 0.0) {
            r.failures
                .push(("front", format!("head / glow at z {z:.2}, not +Z front")));
        }
    }
    let (max_tris, one_material) = match class {
        Class::Trash => (1_500, true),
        Class::Role | Class::Aura => (8_000, false),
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
    if let Some(bad) = r.materials.iter().find(|m| !NAMES.contains(&m.as_str())) {
        r.failures.push((
            "material names",
            format!("material `{bad}` not in {NAMES:?}"),
        ));
    }
    if class == Class::Trash
        && json
            .get("skins")
            .and_then(Value::as_array)
            .is_some_and(|s| !s.is_empty())
    {
        r.failures.push(("rigid", "trash is skinned".into()));
    }
    if class == Class::Role {
        for want in ROLE_CLIPS {
            if !r.clips.iter().any(|c| c == want) {
                r.failures.push(("clips", format!("no `{want}` clip")));
            }
        }
    }
    r
}

/// Prints the contract table (`--nocapture`) and fails on any change from
/// [`KNOWN`].
#[test]
fn the_void_roster_meets_the_3d_model_contract() {
    let manifest = content::ContentManifest::load(format!("{ROOT}/manifest.json")).unwrap();
    let mut found = Vec::new();
    println!("| model | hit r | bounding r | size x×y×z | centre | front z | tris | materials | clips | result |");
    println!("|---|---:|---:|---|---|---:|---:|---:|---|---|");
    for (name, hit, class) in ROSTER {
        let id = format!("core.battle.model.{name}");
        let path = manifest.processed_path(ROOT, &id).unwrap();
        let r = check(&std::fs::read(&path).unwrap(), hit, class);
        println!(
            "| {name} | {hit} | {:.2} ({:+.0}%) | {:.2}×{:.2}×{:.2} | ({:.2}, {:.2}, {:.2}) | {} | {} | {} | {} | {} |",
            r.radius,
            (r.radius / hit - 1.0) * 100.0,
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
            if r.failures.is_empty() {
                "PASS".into()
            } else {
                r.failures.iter().map(|(_, d)| d.as_str()).collect::<Vec<_>>().join("; ")
            }
        );
        for (check, detail) in r.failures {
            found.push((name, check, detail));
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
