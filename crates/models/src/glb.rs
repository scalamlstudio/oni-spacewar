//! A small `.glb` (binary glTF 2.0) reader: the JSON and BIN chunks, clip
//! and material names, triangle counts and rest-pose vertex bounds. Enough
//! for the contract checks and the gallery's info panel; Bevy's glTF loader
//! does the real loading.

use serde_json::Value;

pub struct Glb {
    pub json: Value,
    pub bin: Vec<u8>,
}

impl Glb {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.get(0..4) != Some(b"glTF") {
            return Err("not a .glb".into());
        }
        let len = u32_at(bytes, 12).ok_or("truncated header")? as usize;
        if bytes.get(16..20) != Some(b"JSON") {
            return Err("first chunk is not JSON".into());
        }
        let json = serde_json::from_slice(bytes.get(20..20 + len).ok_or("truncated JSON")?)
            .map_err(|e| e.to_string())?;
        let at = 20 + len;
        let bin = match (u32_at(bytes, at), bytes.get(at + 4..at + 8)) {
            (Some(n), Some(b"BIN\0")) => bytes
                .get(at + 8..at + 8 + n as usize)
                .ok_or("truncated BIN")?
                .to_vec(),
            _ => Vec::new(),
        };
        Ok(Self { json, bin })
    }

    /// The `name`s of a top-level array (`animations`, `materials`, ...).
    pub fn names(&self, key: &str) -> Vec<String> {
        self.json[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["name"].as_str().map(String::from))
            .collect()
    }

    /// The float3 positions of accessor `i`.
    pub fn positions(&self, i: usize) -> Vec<[f32; 3]> {
        let a = &self.json["accessors"][i];
        assert_eq!(a["componentType"].as_u64(), Some(5126), "POSITION not f32");
        let view = &self.json["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
            + a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = view["byteStride"].as_u64().unwrap_or(12) as usize;
        (0..a["count"].as_u64().unwrap() as usize)
            .map(|k| {
                let o = start + k * stride;
                let f = |j: usize| {
                    f32::from_le_bytes(self.bin[o + j * 4..o + j * 4 + 4].try_into().unwrap())
                };
                [f(0), f(1), f(2)]
            })
            .collect()
    }

    /// Calls `f(node, world matrix)` for every node of the default scene.
    pub fn walk(&self, mut f: impl FnMut(&Value, &[f32; 16])) {
        let nodes = self.json["nodes"].as_array().cloned().unwrap_or_default();
        let scene = self.json["scene"].as_u64().unwrap_or(0) as usize;
        let mut stack: Vec<(usize, [f32; 16])> = self.json["scenes"][scene]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| n.as_u64())
            .map(|n| (n as usize, IDENTITY))
            .collect();
        while let Some((i, parent)) = stack.pop() {
            let node = &nodes[i];
            let world = mul(&parent, &local(node));
            f(node, &world);
            for c in node
                .get("children")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
            {
                stack.push((c as usize, world));
            }
        }
    }

    /// Every node of the default scene as `(index, parent, world matrix)`,
    /// parents before children.
    pub fn scene_nodes(&self) -> Vec<(usize, Option<usize>, [f32; 16])> {
        let nodes = self.json["nodes"].as_array().cloned().unwrap_or_default();
        let scene = self.json["scene"].as_u64().unwrap_or(0) as usize;
        let mut out = Vec::new();
        let mut stack: Vec<(usize, Option<usize>, [f32; 16])> = self.json["scenes"][scene]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .map(|n| (n as usize, None, IDENTITY))
            .rev()
            .collect();
        while let Some((i, parent, pw)) = stack.pop() {
            let world = mul(&pw, &local(&nodes[i]));
            out.push((i, parent, world));
            for c in nodes[i]
                .get("children")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .rev()
            {
                stack.push((c as usize, Some(i), world));
            }
        }
        out
    }

    /// Accessor `i` as floats, one `Vec` per element (normalized integer
    /// components mapped to 0..1, plain integers as their value). No sparse
    /// accessors.
    pub fn floats(&self, i: usize) -> Vec<Vec<f32>> {
        let a = &self.json["accessors"][i];
        let n = match a["type"].as_str().unwrap_or("SCALAR") {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" | "MAT2" => 4,
            "MAT3" => 9,
            "MAT4" => 16,
            t => panic!("accessor type {t}"),
        };
        let ct = a["componentType"].as_u64().unwrap_or(5126);
        let size = match ct {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            _ => 4,
        };
        let norm = a["normalized"].as_bool().unwrap_or(false);
        let count = a["count"].as_u64().unwrap() as usize;
        let Some(v) = a.get("bufferView").and_then(Value::as_u64) else {
            return vec![vec![0.0; n]; count];
        };
        let view = &self.json["bufferViews"][v as usize];
        let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
            + a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = view["byteStride"].as_u64().unwrap_or((n * size) as u64) as usize;
        (0..count)
            .map(|k| {
                (0..n)
                    .map(|j| {
                        let o = start + k * stride + j * size;
                        let b = &self.bin[o..o + size];
                        match (ct, norm) {
                            (5121, true) => b[0] as f32 / 255.0,
                            (5121, false) => b[0] as f32,
                            (5123, true) => u16::from_le_bytes([b[0], b[1]]) as f32 / 65535.0,
                            (5123, false) => u16::from_le_bytes([b[0], b[1]]) as f32,
                            (5125, _) => u32::from_le_bytes(b.try_into().unwrap()) as f32,
                            (5126, _) => f32::from_le_bytes(b.try_into().unwrap()),
                            (ct, _) => panic!("component type {ct}"),
                        }
                    })
                    .collect()
            })
            .collect()
    }

    /// Triangles drawn by primitive `p` (a triangle list).
    pub fn triangles(&self, p: &Value) -> usize {
        let count = match p.get("indices").and_then(Value::as_u64) {
            Some(i) => self.json["accessors"][i as usize]["count"].as_u64(),
            None => p["attributes"]["POSITION"]
                .as_u64()
                .and_then(|a| self.json["accessors"][a as usize]["count"].as_u64()),
        };
        count.unwrap_or(0) as usize / 3
    }

    pub fn skinned(&self) -> bool {
        self.json
            .get("skins")
            .and_then(Value::as_array)
            .is_some_and(|s| !s.is_empty())
    }
}

/// What the gallery's info panel shows of a model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    /// Rest-pose bounds size, metres.
    pub size: [f32; 3],
    /// Rest-pose bounds centre.
    pub centre: [f32; 3],
    /// Largest vertex distance from the pivot.
    pub radius: f32,
    pub triangles: usize,
    pub materials: Vec<String>,
    pub clips: Vec<String>,
    pub skinned: bool,
}

pub fn stats(g: &Glb) -> Stats {
    let mut b = Bounds::default();
    let mut s = Stats {
        materials: g.names("materials"),
        clips: g.names("animations"),
        skinned: g.skinned(),
        ..Stats::default()
    };
    g.walk(|node, world| {
        let Some(mesh) = node.get("mesh").and_then(Value::as_u64) else {
            return;
        };
        for p in g.json["meshes"][mesh as usize]["primitives"]
            .as_array()
            .into_iter()
            .flatten()
        {
            s.triangles += g.triangles(p);
            let Some(a) = p["attributes"]["POSITION"].as_u64() else {
                continue;
            };
            for v in g.positions(a as usize) {
                let w = apply(world, v);
                b.add(w);
                s.radius = s.radius.max(len(w));
            }
        }
    });
    s.size = std::array::from_fn(|k| b.hi[k] - b.lo[k]);
    s.centre = b.centre();
    s
}

/// Index of the animation called `name` in a `.glb`'s JSON chunk.
pub fn clip_index(glb: &[u8], name: &str) -> Option<usize> {
    let len = u32_at(glb, 12)? as usize;
    if glb.get(16..20)? != b"JSON" {
        return None;
    }
    let json: Value = serde_json::from_slice(glb.get(20..20 + len)?).ok()?;
    json.get("animations")?
        .as_array()?
        .iter()
        .position(|a| a.get("name").and_then(|n| n.as_str()) == Some(name))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

pub(crate) fn f32s(v: &Value) -> Vec<f32> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap() as f32)
        .collect()
}

pub(crate) fn len(p: [f32; 3]) -> f32 {
    (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt()
}

pub const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// A node's local transform as a column-major 4×4 (glTF's `matrix`, or TRS).
pub fn local(node: &Value) -> [f32; 16] {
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

pub fn mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut m = [0.0; 16];
    for c in 0..4 {
        for row in 0..4 {
            m[c * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[c * 4 + k]).sum();
        }
    }
    m
}

pub fn apply(m: &[f32; 16], p: [f32; 3]) -> [f32; 3] {
    let mut o = [0.0; 3];
    for (row, v) in o.iter_mut().enumerate() {
        *v = m[row] * p[0] + m[4 + row] * p[1] + m[8 + row] * p[2] + m[12 + row];
    }
    o
}

#[derive(Default)]
pub(crate) struct Bounds {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    pub any: bool,
}

impl Bounds {
    pub fn add(&mut self, p: [f32; 3]) {
        if !self.any {
            (self.lo, self.hi, self.any) = (p, p, true);
        }
        for (k, v) in p.into_iter().enumerate() {
            self.lo[k] = self.lo[k].min(v);
            self.hi[k] = self.hi[k].max(v);
        }
    }
    pub fn centre(&self) -> [f32; 3] {
        std::array::from_fn(|k| (self.lo[k] + self.hi[k]) * 0.5)
    }
}
