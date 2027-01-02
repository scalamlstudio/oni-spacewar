//! The mech contract (`oni_models::contract`, ART_GUIDELINES § 3D models →
//! rigid-part mechs, TAKOAI-210) on both layouts: the shipped single-mesh
//! mechs, a synthetic rigid-part mech built here, and (for Art) any `.glb`
//! named in `ONI_MECH_GLB`:
//!
//! ```sh
//! ONI_MECH_GLB=design/art/pipeline/mech-rigid-parts-v29-draft.glb \
//!   cargo test -p oni-models mech_contract -- --nocapture
//! ```
//!
//! Every test here is named `mech_contract_*` so that filter runs them all.

use oni_models::contract::{self, Report};
use oni_models::{catalogue, ContractClass};
use serde_json::{json, Value};

const HIT: f32 = 1.5;

fn table_row(name: &str, r: &Report) {
    println!(
        "| {name} | {} | {:.2}×{:.2}×{:.2} | ({:.2}, {:.2}, {:.2}) | {} | {} | {} | {} |",
        r.layout,
        r.size[0],
        r.size[1],
        r.size[2],
        r.centre[0],
        r.centre[1],
        r.centre[2],
        r.front.map_or("n/a".into(), |z| format!("{z:.2}")),
        r.triangles,
        r.materials.join(" "),
        r.summary(),
    );
    if !r.parts.is_empty() {
        let p: Vec<String> = r.parts.iter().map(|(p, b)| format!("{p}→{b}")).collect();
        println!("|  | parts | {} |", p.join(", "));
    }
}

fn header() {
    println!("| model | layout | size x×y×z | centre | front z | tris | materials | result |");
    println!("|---|---|---|---|---:|---:|---|---|");
}

/// The files in `ONI_MECH_GLB` (`:`-separated; relative to the repo root or
/// the current directory) are checked as mechs and must pass; the shipped
/// mechs are listed alongside for comparison.
#[test]
fn mech_contract_art_files() {
    header();
    for m in catalogue().models.iter() {
        if m.contract != Some(ContractClass::Mech) {
            continue;
        }
        let Some(file) = &m.file else { continue };
        let bytes = std::fs::read(oni_models::asset_dir().join(file)).unwrap();
        let r = contract::check(&bytes, ContractClass::Mech, m.hit_radius.unwrap_or(HIT));
        table_row(&m.name, &r);
        assert_eq!(r.layout, "single mesh", "{}", m.id);
    }
    let Ok(list) = std::env::var("ONI_MECH_GLB") else {
        return;
    };
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut failed = Vec::new();
    for f in list.split(':').filter(|f| !f.is_empty()) {
        let path = [std::path::PathBuf::from(f), root.join(f)]
            .into_iter()
            .find(|p| p.exists())
            .unwrap_or_else(|| panic!("ONI_MECH_GLB: no file `{f}`"));
        let r = contract::check(&std::fs::read(&path).unwrap(), ContractClass::Mech, HIT);
        table_row(f, &r);
        for (check, detail) in &r.failures {
            println!("  FAIL {check}: {detail}");
        }
        if !r.pass() {
            failed.push(f.to_string());
        }
    }
    assert!(failed.is_empty(), "mech contract failures: {failed:?}");
}

// ------------------------------------------------------ synthetic fixture

/// A tiny rigid-part mech: the shared rig plus forearm / hand / shin / foot
/// bones, one box per part parented to its bone (with the nodes' own
/// transforms), a `backpack_mount` on the torso bone, four materials and
/// the six clips (names only). ~3 m tall, pivot at the centre, +Z front.
struct Fixture {
    json: Value,
    bin: Vec<u8>,
}

impl Fixture {
    fn new() -> Self {
        let mut f = Fixture {
            json: json!({
                "asset": {"version": "2.0"},
                "scene": 0,
                "scenes": [{"nodes": []}],
                "nodes": [],
                "meshes": [],
                "accessors": [],
                "bufferViews": [],
                "buffers": [{"byteLength": 0}],
                "materials": contract::MATERIALS.iter().map(|m| json!({"name": m})).collect::<Vec<_>>(),
                "animations": oni_models::CLIP_NAMES.iter()
                    .map(|c| json!({"name": c, "channels": [], "samplers": []}))
                    .collect::<Vec<_>>(),
            }),
            bin: Vec::new(),
        };
        let rig = f.node("MechRig", json!({}), None);
        let root = f.node("root", json!({}), Some(rig));
        let torso = f.node("torso", json!({"translation": [0.0, 0.2, 0.0]}), Some(root));
        let head = f.node("head", json!({"translation": [0.0, 0.9, 0.0]}), Some(torso));
        let mut joints = vec![root, torso, head];
        f.part("torso", torso, [0.0, 0.3, 0.0], [0.5, 0.4, 0.35], 0);
        f.part("head", head, [0.0, 0.1, 0.0], [0.3, 0.3, 0.3], 1);
        f.part("Visor", head, [0.0, 0.1, 0.3], [0.2, 0.05, 0.02], 3);
        f.part("waist", root, [0.0, 0.0, 0.0], [0.35, 0.15, 0.3], 1);
        for (side, x) in [("L", 1.0f32), ("R", -1.0)] {
            let arm = f.node(
                &format!("arm.{side}"),
                json!({"translation": [0.7 * x, 0.6, 0.0]}),
                Some(torso),
            );
            let fore = f.node(
                &format!("forearm.{side}"),
                json!({"translation": [0.2 * x, -0.3, 0.0]}),
                Some(arm),
            );
            let hand = f.node(
                &format!("hand.{side}"),
                json!({"translation": [0.0, -0.3, 0.0]}),
                Some(fore),
            );
            let leg = f.node(
                &format!("leg.{side}"),
                json!({"translation": [0.3 * x, -0.2, 0.0]}),
                Some(root),
            );
            let shin = f.node(
                &format!("shin.{side}"),
                json!({"translation": [0.0, -0.5, 0.0]}),
                Some(leg),
            );
            let foot = f.node(
                &format!("foot.{side}"),
                json!({"translation": [0.0, -0.6, 0.0]}),
                Some(shin),
            );
            joints.extend([arm, fore, hand, leg, shin, foot]);
            f.part(
                &format!("upper_arm_{side}"),
                arm,
                [0.0, -0.1, 0.0],
                [0.15, 0.2, 0.15],
                0,
            );
            f.part(
                &format!("forearm_{side}"),
                fore,
                [0.0, -0.1, 0.0],
                [0.12, 0.15, 0.12],
                0,
            );
            // A quarter turn about Y on a square box: the transform is applied.
            let h = f.part(
                &format!("hand_{side}"),
                hand,
                [0.0, -0.1, 0.0],
                [0.1, 0.1, 0.1],
                2,
            );
            f.json["nodes"][h]["rotation"] = json!([0.0, 0.70710677, 0.0, 0.70710677]);
            f.part(
                &format!("thigh_{side}"),
                leg,
                [0.0, -0.25, 0.0],
                [0.15, 0.25, 0.15],
                0,
            );
            f.part(
                &format!("shin_{side}"),
                shin,
                [0.0, -0.3, 0.0],
                [0.13, 0.3, 0.13],
                0,
            );
            f.part(
                &format!("foot_{side}"),
                foot,
                [0.0, 0.0, 0.05],
                [0.15, 0.2, 0.25],
                1,
            );
        }
        let mount = f.node(
            contract::BACKPACK_MOUNT,
            json!({"translation": [0.0, 0.3, -0.45]}),
            Some(torso),
        );
        f.part(
            contract::BACKPACK,
            mount,
            [0.0, 0.0, -0.1],
            [0.35, 0.35, 0.15],
            0,
        );
        f.json["skins"] = json!([{"name": "MechRig", "joints": joints}]);
        f.json["scenes"][0]["nodes"] = json!([rig]);
        f
    }

    fn node(&mut self, name: &str, mut extra: Value, parent: Option<usize>) -> usize {
        let nodes = self.json["nodes"].as_array_mut().unwrap();
        extra["name"] = json!(name);
        nodes.push(extra);
        let i = nodes.len() - 1;
        if let Some(p) = parent {
            let n = &mut nodes[p];
            if n.get("children").is_none() {
                n["children"] = json!([]);
            }
            n["children"].as_array_mut().unwrap().push(json!(i));
        }
        i
    }

    fn view(&mut self, bytes: &[u8]) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let v = self.json["bufferViews"].as_array_mut().unwrap();
        v.push(json!({"buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len()}));
        self.bin.extend_from_slice(bytes);
        v.len() - 1
    }

    fn accessor(&mut self, a: Value) -> usize {
        let v = self.json["accessors"].as_array_mut().unwrap();
        v.push(a);
        v.len() - 1
    }

    /// A box mesh centred on `c` with half-extents `h`, as
    /// `(POSITION, indices)` accessors.
    fn boxes(&mut self, verts: &[[f32; 3]]) -> (usize, usize) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        let mut bytes = Vec::new();
        for v in verts {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
                bytes.extend_from_slice(&v[k].to_le_bytes());
            }
        }
        let pv = self.view(&bytes);
        let pos = self.accessor(json!({"bufferView": pv, "componentType": 5126, "count": verts.len(), "type": "VEC3", "min": lo, "max": hi}));
        // 12 triangles over the 8 corners (winding is not checked).
        let idx: [u16; 36] = [
            0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6,
            4, 1, 5, 7, 1, 7, 3,
        ];
        let ib: Vec<u8> = idx.iter().flat_map(|i| i.to_le_bytes()).collect();
        let iv = self.view(&ib);
        let ind = self.accessor(
            json!({"bufferView": iv, "componentType": 5123, "count": 36, "type": "SCALAR"}),
        );
        (pos, ind)
    }

    fn corners(c: [f32; 3], h: [f32; 3]) -> Vec<[f32; 3]> {
        (0..8)
            .map(|k| {
                let s = |b: usize, i: usize| {
                    if k >> b & 1 == 1 {
                        c[i] + h[i]
                    } else {
                        c[i] - h[i]
                    }
                };
                [s(2, 0), s(1, 1), s(0, 2)]
            })
            .collect()
    }

    /// A box part node under `parent`, translated to `c`.
    fn part(&mut self, name: &str, parent: usize, c: [f32; 3], h: [f32; 3], mat: usize) -> usize {
        let (pos, ind) = self.boxes(&Self::corners([0.0; 3], h));
        let meshes = self.json["meshes"].as_array_mut().unwrap();
        meshes.push(json!({"name": name, "primitives": [{"attributes": {"POSITION": pos}, "indices": ind, "material": mat}]}));
        let mesh = meshes.len() - 1;
        self.node(name, json!({"mesh": mesh, "translation": c}), Some(parent))
    }

    fn find(&self, name: &str, mesh: bool) -> usize {
        self.json["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .position(|n| n["name"] == name && n.get("mesh").is_some() == mesh)
            .unwrap_or_else(|| panic!("no node `{name}`"))
    }

    /// Moves node `i` under `to`.
    fn reparent(&mut self, i: usize, to: usize) {
        for n in self.json["nodes"].as_array_mut().unwrap() {
            if let Some(c) = n.get_mut("children").and_then(Value::as_array_mut) {
                c.retain(|c| c != i);
            }
        }
        let n = &mut self.json["nodes"][to];
        if n.get("children").is_none() {
            n["children"] = json!([]);
        }
        n["children"].as_array_mut().unwrap().push(json!(i));
    }

    /// Replaces the `torso` part with a mesh skinned to the torso bone at
    /// 100% (weights as normalized u8), vertices in bind (world) space.
    fn skin_torso(&mut self) {
        let part = self.find("torso", true);
        let bone = self.find("torso", false);
        // Torso bone world = (0, 0.2, 0); the part sat at +0.3 under it.
        let verts = Self::corners([0.0, 0.5, 0.0], [0.5, 0.4, 0.35]);
        let (pos, ind) = self.boxes(&verts);
        let jv = self.view(&[1, 0, 0, 0].repeat(8));
        let joints = self
            .accessor(json!({"bufferView": jv, "componentType": 5121, "count": 8, "type": "VEC4"}));
        let wv = self.view(&[255, 0, 0, 0].repeat(8));
        let weights = self.accessor(json!({"bufferView": wv, "componentType": 5121, "normalized": true, "count": 8, "type": "VEC4"}));
        // Joint 0 (root) at the origin, joint 1 (torso) at y 0.2.
        let ibm: [f32; 32] = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, //
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -0.2, 0.0, 1.0,
        ];
        let ib: Vec<u8> = ibm.iter().flat_map(|x| x.to_le_bytes()).collect();
        let iv = self.view(&ib);
        let ibm_acc = self
            .accessor(json!({"bufferView": iv, "componentType": 5126, "count": 2, "type": "MAT4"}));
        let meshes = self.json["meshes"].as_array_mut().unwrap();
        meshes.push(json!({"name": "torso", "primitives": [{"attributes": {"POSITION": pos, "JOINTS_0": joints, "WEIGHTS_0": weights}, "indices": ind, "material": 0}]}));
        let mesh = meshes.len() - 1;
        let root = self.find("root", false);
        let skins = self.json["skins"].as_array_mut().unwrap();
        skins.push(json!({"joints": [root, bone], "inverseBindMatrices": ibm_acc}));
        let skin = self.json["skins"].as_array().unwrap().len() - 1;
        // A skinned mesh's own node transform is ignored (glTF § 3.7.3).
        self.json["nodes"][part] =
            json!({"name": "torso", "mesh": mesh, "skin": skin, "translation": [5.0, 5.0, 5.0]});
    }

    fn glb(&self) -> Vec<u8> {
        let mut json = self.json.clone();
        let mut bin = self.bin.clone();
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        json["buffers"][0]["byteLength"] = json!(bin.len());
        let mut js = serde_json::to_vec(&json).unwrap();
        while !js.len().is_multiple_of(4) {
            js.push(b' ');
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&((12 + 8 + js.len() + 8 + bin.len()) as u32).to_le_bytes());
        out.extend_from_slice(&(js.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&js);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        out
    }

    fn check(&self) -> Report {
        contract::check(&self.glb(), ContractClass::Mech, HIT)
    }
}

fn checks(r: &Report) -> Vec<&'static str> {
    r.failures.iter().map(|(c, _)| *c).collect()
}

#[test]
fn mech_contract_rigid_fixture_passes() {
    let r = Fixture::new().check();
    header();
    table_row("fixture", &r);
    assert!(r.pass(), "{}", r.summary());
    assert_eq!(r.layout, "rigid parts");
    assert_eq!(r.parts.len(), contract::MECH_PARTS.len());
    assert!(r.parts.contains(&("hand_L".into(), "hand.L".into())));
    assert!(r.parts.contains(&("waist".into(), "root".into())));
    // Whole mech, rest pose: 3.0 m tall, centred, backpack reaching -0.7.
    assert!((r.size[1] - 3.0).abs() < 1e-4, "{:?}", r.size);
    assert!((r.centre[2] - (-0.175)).abs() < 1e-4, "{:?}", r.centre);
    assert_eq!(r.triangles, 17 * 12);
}

#[test]
fn mech_contract_rigid_fixture_with_a_single_bone_skinned_part_passes() {
    let mut f = Fixture::new();
    f.skin_torso();
    let r = f.check();
    assert!(r.pass(), "{}", r.summary());
    assert!(r.parts.contains(&("torso".into(), "torso".into())));
    assert!((r.size[1] - 3.0).abs() < 1e-4, "{:?}", r.size);
}

#[test]
fn mech_contract_rigid_fixture_failures() {
    // No backpack mount (and the backpack left on the torso bone).
    let mut f = Fixture::new();
    let m = f.find(contract::BACKPACK_MOUNT, false);
    f.json["nodes"][m]["name"] = json!("pack");
    assert_eq!(checks(&f.check()), ["backpack"], "{}", f.check().summary());

    // The mount on a leg bone.
    let mut f = Fixture::new();
    let (m, leg) = (
        f.find(contract::BACKPACK_MOUNT, false),
        f.find("leg.L", false),
    );
    f.reparent(m, leg);
    assert!(checks(&f.check()).contains(&"backpack"));

    // Two parts on one bone (the forearm on the upper arm's bone).
    let mut f = Fixture::new();
    let (p, arm) = (f.find("forearm_L", true), f.find("arm.L", false));
    f.reparent(p, arm);
    let r = f.check();
    assert!(
        r.summary().contains("both on bone `arm.L`"),
        "{}",
        r.summary()
    );

    // A missing part, and a mesh outside the skeleton.
    let mut f = Fixture::new();
    let (p, rig) = (f.find("shin_R", true), f.find("MechRig", false));
    f.reparent(p, rig);
    let r = f.check();
    assert!(
        r.summary().contains("`shin_R` is not under a bone"),
        "{}",
        r.summary()
    );
    let mut f = Fixture::new();
    let p = f.find("hand_R", true);
    f.json["nodes"][p]["name"] = json!("glove_R");
    assert_eq!(checks(&f.check()), ["parts"]);

    // Backpack in front (the mech faces -Z): front fails.
    let mut f = Fixture::new();
    let m = f.find(contract::BACKPACK_MOUNT, false);
    f.json["nodes"][m]["translation"] = json!([0.0, 0.3, 0.6]);
    assert!(checks(&f.check()).contains(&"front"));

    // Twice the size through the rig root's scale: size fails.
    let mut f = Fixture::new();
    let rig = f.find("MechRig", false);
    f.json["nodes"][rig]["scale"] = json!([2.0, 2.0, 2.0]);
    assert!(checks(&f.check()).contains(&"size"));

    // A missing clip and material.
    let mut f = Fixture::new();
    f.json["animations"].as_array_mut().unwrap().pop();
    f.json["materials"][2]["name"] = json!("paint");
    let c = checks(&f.check());
    assert!(c.contains(&"clips") && c.contains(&"materials"), "{c:?}");
}
