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
//! - **Rigid-part mech** (TAKOAI-193, TAKOAI-210): the shared rig's bones,
//!   one mesh node per [`MECH_PARTS`] name on its own bone (a rigid child
//!   of the bone, or skinned to that one bone at 100%), a `backpack_mount`
//!   empty under the torso / spine / chest bone with the `backpack` under
//!   it; size and pivot over the whole mech in its rest pose (every vertex
//!   through its node chain), +Z front by the backpack behind the torso
//!   (and the `Visor`, if any, on +Z), then materials, clips and triangles
//!   as the single mesh. Chosen when the file has a `backpack_mount` or a
//!   mesh named after a part.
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
    /// Mechs: `"single mesh"` or `"rigid parts"` (empty for void models).
    pub layout: &'static str,
    /// Rigid-part mechs: `(part, bone)` for each part found.
    pub parts: Vec<(String, String)>,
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
        ContractClass::Mech if rigid_layout(&g) => rigid_mech(&g, hit),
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
        layout: "single mesh",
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
    size_and_pivot(&mut r, hit);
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
    materials_clips_triangles(&mut r);
    if !g.skinned() {
        r.failures
            .push(("rigid", "not skinned (ship ≤ 30 k skinned)".into()));
    }
    r
}

/// Size and pivot from `r.size` / `r.centre`: the largest extent ≈ the hit
/// sphere's diameter ±20%, the bounds centre within 20% of the hit radius.
fn size_and_pivot(r: &mut Report, hit: f32) {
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
                    "pivot: bounds centre {axis} = {:.3} m off the origin (≤ {off} m)",
                    r.centre[k]
                ),
            ));
        }
    }
}

/// The four materials, the six ship clips, the triangle budget.
fn materials_clips_triangles(r: &mut Report) {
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
}

// ------------------------------------------------------------- rigid mech

/// The shared rig's bones every mech carries (TAKOAI-178's skeleton). A
/// rigid-part rig may add more (`shin.L`, `forearm.L`, ...).
pub const MECH_BONES: [&str; 7] = ["root", "torso", "head", "arm.L", "arm.R", "leg.L", "leg.R"];

/// The rigid-part mech's parts (TAKOAI-193, TAKOAI-210): one named node
/// each, each on its own bone.
pub const MECH_PARTS: [&str; 15] = [
    "head",
    "torso",
    "waist",
    "upper_arm_L",
    "upper_arm_R",
    "forearm_L",
    "forearm_R",
    "hand_L",
    "hand_R",
    "thigh_L",
    "thigh_R",
    "shin_L",
    "shin_R",
    "foot_L",
    "foot_R",
];

/// The swappable backpack's socket (an empty under the spine / chest bone)
/// and the part under it.
pub const BACKPACK_MOUNT: &str = "backpack_mount";
pub const BACKPACK: &str = "backpack";

/// A skinned part counts as on one bone when every vertex puts at least
/// this much of its weight on that bone.
const FULL_WEIGHT: f32 = 0.99;

fn name(node: &Value) -> &str {
    node["name"].as_str().unwrap_or("")
}

/// A mech is laid out in rigid parts when it has a `backpack_mount` or a
/// mesh node named after a part; otherwise it is the single skinned mesh.
fn rigid_layout(g: &Glb) -> bool {
    g.json["nodes"].as_array().into_iter().flatten().any(|n| {
        name(n) == BACKPACK_MOUNT || (n.get("mesh").is_some() && MECH_PARTS.contains(&name(n)))
    })
}

/// A bone may carry the backpack mount: the torso, or a spine / chest bone.
fn chest_bone(bone: &str) -> bool {
    let b = bone.to_ascii_lowercase();
    b == "torso" || b.contains("spine") || b.contains("chest")
}

/// Which bone a skinned mesh is on, as `(joint slot, bone node)`, if every
/// vertex puts ≥ [`FULL_WEIGHT`] on one and the same joint.
fn single_joint(g: &Glb, prims: &[Value], joints: &[usize]) -> Option<(usize, usize)> {
    let mut single: Option<usize> = None;
    for p in prims {
        let a = &p["attributes"];
        if a.get("JOINTS_1").is_some() {
            return None;
        }
        let (ji, wi) = (a["JOINTS_0"].as_u64()?, a["WEIGHTS_0"].as_u64()?);
        for (js, ws) in g.floats(ji as usize).iter().zip(g.floats(wi as usize)) {
            let sum: f32 = ws.iter().sum();
            let (k, top) =
                ws.iter()
                    .enumerate()
                    .fold((0, 0.0f32), |b, (k, &v)| if v > b.1 { (k, v) } else { b });
            let j = js[k] as usize;
            if sum <= 0.0 || top / sum < FULL_WEIGHT || single.is_some_and(|s| s != j) {
                return None;
            }
            single = Some(j);
        }
    }
    let j = single?;
    Some((j, *joints.get(j)?))
}

/// The rigid-part mech (TAKOAI-210): every mesh sits on one bone (a child
/// of a bone node, or skinned to a single bone at 100%), measured through
/// its node chain in the rest pose.
fn rigid_mech(g: &Glb, hit: f32) -> Report {
    let json = &g.json;
    let nodes = json["nodes"].as_array().unwrap();
    let mats = json["materials"].as_array().cloned().unwrap_or_default();
    let mut r = Report {
        clips: g.names("animations"),
        layout: "rigid parts",
        ..Report::default()
    };
    let scene = g.scene_nodes();
    let mut parent = vec![None; nodes.len()];
    let mut world = vec![glb::IDENTITY; nodes.len()];
    for &(i, p, w) in &scene {
        parent[i] = p;
        world[i] = w;
    }
    // Bones: the skins' joints, and the mesh-less nodes named like the rig's.
    let mut bone = vec![false; nodes.len()];
    for s in json["skins"].as_array().into_iter().flatten() {
        for j in s["joints"].as_array().into_iter().flatten() {
            bone[j.as_u64().unwrap() as usize] = true;
        }
    }
    for &(i, _, _) in &scene {
        if nodes[i].get("mesh").is_none() && MECH_BONES.contains(&name(&nodes[i])) {
            bone[i] = true;
        }
    }
    for want in MECH_BONES {
        if !scene
            .iter()
            .any(|&(i, _, _)| bone[i] && name(&nodes[i]) == want)
        {
            r.failures
                .push(("skeleton", format!("no `{want}` bone (the shared rig)")));
        }
    }
    let bone_above = |mut i: usize| -> Option<usize> {
        while let Some(p) = parent[i] {
            if bone[p] {
                return Some(p);
            }
            i = p;
        }
        None
    };
    let under_mount = |mut i: usize, m: usize| -> bool {
        while let Some(p) = parent[i] {
            if p == m {
                return true;
            }
            i = p;
        }
        false
    };
    let mounts: Vec<usize> = scene
        .iter()
        .map(|&(i, _, _)| i)
        .filter(|&i| name(&nodes[i]) == BACKPACK_MOUNT)
        .collect();

    let mut all = Bounds::default();
    let mut torso = Bounds::default();
    let mut visor = Bounds::default();
    let mut backpack = Bounds::default();
    let mut used = Vec::<String>::new();
    for &(i, _, w) in &scene {
        let node = &nodes[i];
        let Some(mesh) = node.get("mesh").and_then(Value::as_u64) else {
            continue;
        };
        let n = name(node);
        let prims = json["meshes"][mesh as usize]["primitives"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        // The bone the mesh is on, and its rest-pose vertex transform.
        let (on, xf) = match node.get("skin").and_then(Value::as_u64) {
            Some(s) => {
                let skin = &json["skins"][s as usize];
                let joints: Vec<usize> = skin["joints"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|j| j.as_u64().unwrap() as usize)
                    .collect();
                match single_joint(g, &prims, &joints) {
                    // Rest pose: joint world × inverse bind matrix.
                    Some((j, b)) => {
                        let xf = match skin.get("inverseBindMatrices").and_then(Value::as_u64) {
                            Some(ibm) => {
                                let m: [f32; 16] =
                                    g.floats(ibm as usize)[j].clone().try_into().unwrap();
                                glb::mul(&world[b], &m)
                            }
                            None => world[b],
                        };
                        (Some(b), xf)
                    }
                    None => {
                        r.failures.push((
                            "parts",
                            format!("`{n}` is skinned to more than one bone (want one at 100%)"),
                        ));
                        // A skinned mesh ignores its node's transform.
                        (None, glb::IDENTITY)
                    }
                }
            }
            None => {
                let on = bone_above(i);
                if on.is_none() {
                    r.failures
                        .push(("parts", format!("mesh `{n}` is not under a bone")));
                }
                (on, w)
            }
        };
        let mut b = Bounds::default();
        for p in &prims {
            if p.get("mode").and_then(Value::as_u64).unwrap_or(4) != 4 {
                r.failures
                    .push(("triangles", format!("`{n}`: not a triangle list")));
                continue;
            }
            r.triangles += g.triangles(p);
            if let Some(m) = p
                .get("material")
                .and_then(Value::as_u64)
                .and_then(|m| mats.get(m as usize))
                .and_then(|m| m["name"].as_str())
            {
                if !used.iter().any(|u| u == m) {
                    used.push(m.into());
                }
            }
            for v in g.positions(p["attributes"]["POSITION"].as_u64().unwrap() as usize) {
                b.add(glb::apply(&xf, v));
            }
        }
        if b.any {
            for target in [
                Some(&mut all),
                (n == "torso").then_some(&mut torso),
                (n == "Visor").then_some(&mut visor),
                (n == BACKPACK && mounts.iter().any(|&m| under_mount(i, m)))
                    .then_some(&mut backpack),
            ]
            .into_iter()
            .flatten()
            {
                target.add(b.lo);
                target.add(b.hi);
            }
        }
        if MECH_PARTS.contains(&n) {
            let bone_name = on.map(|b| name(&nodes[b]).to_string());
            if let Some(bn) = &bone_name {
                if let Some((other, _)) = r.parts.iter().find(|(_, ob)| ob == bn) {
                    r.failures.push((
                        "parts",
                        format!("`{other}` and `{n}` are both on bone `{bn}` (one part per bone)"),
                    ));
                }
            }
            r.parts
                .push((n.into(), bone_name.unwrap_or_else(|| "—".into())));
        }
    }
    r.materials = used;
    for want in MECH_PARTS {
        match r.parts.iter().filter(|(p, _)| p == want).count() {
            0 => r
                .failures
                .push(("parts", format!("no `{want}` part (a mesh node)"))),
            1 => {}
            k => r
                .failures
                .push(("parts", format!("{k} `{want}` part nodes, want one"))),
        }
    }

    // The backpack mount: one empty under a spine / chest bone, with the
    // `backpack` part under it.
    match mounts[..] {
        [m] => {
            if nodes[m].get("mesh").is_some() {
                r.failures.push((
                    "backpack",
                    format!("`{BACKPACK_MOUNT}` has a mesh (want an empty)"),
                ));
            }
            match bone_above(m).map(|b| name(&nodes[b])) {
                Some(b) if chest_bone(b) => {}
                Some(b) => r.failures.push((
                    "backpack",
                    format!("`{BACKPACK_MOUNT}` is under bone `{b}`, want the spine / chest"),
                )),
                None => r.failures.push((
                    "backpack",
                    format!("`{BACKPACK_MOUNT}` is not under a bone"),
                )),
            }
            if !backpack.any {
                r.failures.push((
                    "backpack",
                    format!("no `{BACKPACK}` mesh under `{BACKPACK_MOUNT}`"),
                ));
            }
        }
        [] => r
            .failures
            .push(("backpack", format!("no `{BACKPACK_MOUNT}` node"))),
        _ => r.failures.push((
            "backpack",
            format!("{} `{BACKPACK_MOUNT}` nodes, want one", mounts.len()),
        )),
    }

    // Size and pivot: the whole mech in its rest pose.
    r.size = std::array::from_fn(|k| all.hi[k] - all.lo[k]);
    r.centre = all.centre();
    size_and_pivot(&mut r, hit);

    // +Z front: the backpack behind the torso; a `Visor`, if any, on +Z.
    r.front = [&visor, &torso]
        .into_iter()
        .find(|b| b.any)
        .map(|b| b.centre()[2]);
    if torso.any && backpack.any {
        let (t, bz) = (torso.centre()[2], backpack.centre()[2]);
        if bz >= t {
            r.failures.push((
                "front",
                format!(
                    "front: backpack at z {bz:.2} not behind the torso (z {t:.2}), want +Z front"
                ),
            ));
        }
    }
    if visor.any {
        let z = visor.centre()[2];
        if z <= 0.0 || (backpack.any && z <= backpack.centre()[2]) {
            r.failures
                .push(("front", format!("front: visor at z {z:.2}, not +Z front")));
        }
    }
    materials_clips_triangles(&mut r);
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
        ..Report::default()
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
