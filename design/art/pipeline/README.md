# Mech pipeline (draft)

The first stage inventories the v96 source and renders rest-pose front and back views. It does not yet produce a game-ready model. From the repository root, run:

```sh
nice -n 10 "$HOME/Library/Application Support/Steam/steamapps/common/Blender/Blender.app/Contents/MacOS/Blender" --background --factory-startup --python design/art/pipeline/mech_pipeline.py -- design/art/pipeline/mechs/default.toml "$PWD"
```

The TOML records the source, expected rig, mirror axis, target height, triangle budget, sharp-edge threshold, glow colour, and selected backpack. The latter settings are placeholders for later stages; the audit currently only reads the source, rig and mirror axis. The JSON report lists source mesh objects, materials, vertex groups, bone hierarchy, clips and triangle count. The audit does not prove symmetry or a valid game contract.

## Rigid-part prototype

Run `rigid_parts_draft.py` with the same arguments in place of `mech_pipeline.py`. It reads each part's sources and axis-aligned cut intervals from TOML, caps newly created boundary edges where possible, joins those pieces, and bone-parents them to the extended source rig. Landmarks define the new child bones. The output is explicitly a draft; four inherited source clips are not yet adapted to the new joints, while hit and down are provisional rigid-joint motions, its material and scale settings are not yet applied, and its cuts have not been verified watertight. The prototype renders rest views and three hit/down angles. Build the labeled stress board with `swift design/art/pipeline/pose_board_draft.swift "$PWD/design/art/pipeline"`.

The v4 stress board shows remaining dark waist and knee gaps. The visor and thruster overlays use standard glTF morph targets: down keys both to 1, and the other clips key them to 0. `python3 design/art/pipeline/inspect_draft_glb.py design/art/pipeline/mech-rigid-parts-v4-draft.glb` checks these channels and the named rigid parts and socket, but Bevy playback and the complete game contract have not been verified. Refine the joint covers and pivots, finish the remaining clips, then implement symmetry/contract checks and the production export before requesting review.

`render_five_view_draft.py` and `comparison_board_draft.swift` produce the five-view concept comparison; `render_clip_board_draft.py` and `clip_board_draft.swift` render the six-clip board. The checked-in boards document v4; v5 is the knee-overlap experiment and still shows cut-face artifacts.

The project contract can be run on a draft with `cargo run --offline --manifest-path design/art/pipeline/contract_probe/Cargo.toml -- design/art/pipeline/mech-rigid-parts-v5-draft.glb`. As of v5 it reports 19,218 triangles and fails on transformed mesh nodes and a missing `Visor` marker; its reported bounds are approximate because the checker assumes untransformed mesh ancestors. This is a real failure of the current checker, not a pass. Bevy import and animation playback remain untested.
