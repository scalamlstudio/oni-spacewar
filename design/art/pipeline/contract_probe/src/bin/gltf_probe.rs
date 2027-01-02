//! Parser-level check using the glTF crate used by Bevy's glTF loader.
use std::{collections::BTreeMap, env, fs};
use gltf::animation::util::ReadOutputs;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bytes=fs::read(env::args().nth(1).expect("GLB path"))?;
    let asset=gltf::Gltf::from_slice(&bytes)?;
    let blob=asset.blob.as_ref().ok_or("no BIN chunk")?;
    let mut clips=BTreeMap::new();
    for a in asset.animations() {
        let name=a.name().ok_or("unnamed clip")?.to_string();
        let mut weights=BTreeMap::new();
        for c in a.channels() {
            let target=c.target().node().name().unwrap_or("").to_string();
            let reader=c.reader(|buffer| match buffer.source() { gltf::buffer::Source::Bin => Some(blob.as_slice()), _ => None });
            if let Some(ReadOutputs::MorphTargetWeights(data))=reader.read_outputs() {
                let values:Vec<f32>=data.into_f32().collect();
                if values.is_empty() { return Err("empty weights".into()); }
                weights.insert(target,values);
            }
        }
        let expected=if name=="down" {1.0} else {0.0};
        for target in ["Visor","glow_overlay_backpack"] {
            let data=weights.get(target).ok_or("missing glow weight target")?;
            if data.iter().any(|x| (*x-expected).abs()>0.00001) {return Err("unexpected glow weight".into());}
        }
        clips.insert(name,weights.len());
    }
    if clips.len()!=6 {return Err("expected six clips".into());}
    println!("gltf-rs parsed: {} scenes, {} nodes, {} meshes; clip glow channels {:?}",asset.scenes().count(),asset.nodes().count(),asset.meshes().count(),clips);
    println!("Parser-level only: Bevy scene spawning and animation playback not tested.");
    Ok(())
}
