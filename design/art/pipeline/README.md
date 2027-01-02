# Mech pipeline (draft)

The first stage inventories the v96 source and renders rest-pose front and back views. It does not yet produce a game-ready model. From the repository root, run:

```sh
nice -n 10 "$HOME/Library/Application Support/Steam/steamapps/common/Blender/Blender.app/Contents/MacOS/Blender" --background --factory-startup --python design/art/pipeline/mech_pipeline.py -- design/art/pipeline/mechs/default.toml "$PWD"
```

The TOML records the source, expected rig, mirror axis, target height, triangle budget, sharp-edge threshold, glow colour, and selected backpack. The latter settings are placeholders for later stages; the audit currently only reads the source, rig and mirror axis. The JSON report lists source mesh objects, materials, vertex groups, bone hierarchy, clips and triangle count. The audit does not prove symmetry or a valid game contract.
