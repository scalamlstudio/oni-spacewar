# Mech pipeline (draft)

The first stage inventories the v96 source and renders rest-pose front and back views. It does not yet produce a game-ready model. From the repository root, run:

```sh
nice -n 10 "$HOME/Library/Application Support/Steam/steamapps/common/Blender/Blender.app/Contents/MacOS/Blender" --background --factory-startup --python design/art/pipeline/mech_pipeline.py -- design/art/pipeline/mechs/default.toml "$PWD"
```

The TOML records the source, expected rig, mirror axis, target height, triangle budget, sharp-edge threshold, glow colour, and selected backpack. The latter settings are placeholders for later stages; the audit currently only reads the source, rig and mirror axis. The JSON report lists source mesh objects, materials, vertex groups, bone hierarchy, clips and triangle count. The audit does not prove symmetry or a valid game contract.

## Rigid-part prototype

Run `rigid_parts_draft.py` with the same arguments in place of `mech_pipeline.py`. It reads each part's sources and axis-aligned cut intervals from TOML, caps newly created boundary edges where possible, joins those pieces, and bone-parents them to the extended source rig. Landmarks define the new child bones. The output is explicitly a draft; four inherited source clips are not yet adapted to the new joints, while hit and down are provisional rigid-joint motions, its material and scale settings are not yet applied, and its cuts have not been verified watertight. The prototype renders rest views and three hit/down angles. Build the labeled stress board with `swift design/art/pipeline/pose_board_draft.swift "$PWD/design/art/pipeline"`.

The v3 stress board shows remaining dark waist and knee gaps and conspicuous front joint-cover spheres. The visor and thruster overlays use a standard glTF morph target to reveal a dark lens in down; the draft GLB has two down weight channels, but playback transitions and Bevy import have not been verified. Refine the joint covers and pivots, finish the remaining clips, then implement symmetry/contract checks and the production export before requesting review.
