# Mech pipeline (draft)

The first stage inventories the v96 source and renders rest-pose front and back views. It does not yet produce a game-ready model. From the repository root, run:

```sh
nice -n 10 "$HOME/Library/Application Support/Steam/steamapps/common/Blender/Blender.app/Contents/MacOS/Blender" --background --factory-startup --python design/art/pipeline/mech_pipeline.py -- design/art/pipeline/mechs/default.toml "$PWD"
```

The TOML records the source, expected rig, mirror axis, target height, triangle budget, sharp-edge threshold, glow colour, and selected backpack. The latter settings are placeholders for later stages; the audit currently only reads the source, rig and mirror axis. The JSON report lists source mesh objects, materials, vertex groups, bone hierarchy, clips and triangle count. The audit does not prove symmetry or a valid game contract.

## Rigid-part prototype

Run `rigid_parts_draft.py` with the same arguments in place of `mech_pipeline.py`. It reads each part's sources and axis-aligned cut intervals from TOML, caps newly created boundary edges where possible, joins those pieces, and bone-parents them to the extended source rig. Landmarks define the new child bones. The output is explicitly a draft; all six clips are provisional motions on the rigid joints, its material and scale settings are not yet applied, and its cuts have not been verified watertight. The prototype renders rest views and three hit/down angles. Build the labeled stress board with `swift design/art/pipeline/pose_board_draft.swift "$PWD/design/art/pipeline"`.

The v6 stress board shows remaining dark waist and knee gaps. The visor and thruster overlays use standard glTF morph targets: down keys both to 1, and the other clips key them to 0. `python3 design/art/pipeline/inspect_draft_glb.py design/art/pipeline/mech-rigid-parts-v6-draft.glb` checks these channels and the named rigid parts and socket, but Bevy playback and the complete game contract have not been verified. Refine the joint covers and pivots, finish the remaining clips, then implement symmetry/contract checks and the production export before requesting review.

`render_five_view_draft.py` and `comparison_board_draft.swift` produce the five-view concept comparison; `render_clip_board_draft.py` and `clip_board_draft.swift` render the six-clip board. The checked-in boards document v4; v5 is the knee-overlap experiment; v6 reverts the overlap because it showed cut-face artifacts.

The project contract can be run on a draft with `cargo run --offline --manifest-path design/art/pipeline/contract_probe/Cargo.toml --bin mech-contract-probe -- design/art/pipeline/mech-rigid-parts-v6-draft.glb`. As of v6 it reports 19,082 triangles and fails on transformed mesh nodes; the `Visor` marker is now present; its reported bounds are approximate because the checker assumes untransformed mesh ancestors. This is a real failure of the current checker, not a pass. Bevy import and animation playback remain untested.

The v7 draft derives a global rig scale from the configured height and hit radius, with a small configurable pivot adjustment. To inspect exported geometry through Blender's glTF importer, run `inspect_roundtrip_draft.py` in headless Blender with the GLB and JSON output path after `--`. The report measures evaluated rest vertices, excludes the importer's non-exported helper collection, and compares paired parts by mirrored nearest vertices. This is not a topology, animated-pose, Bevy or contract test. For v7, the round-trip measures 3.004 m height, 1.786 m maximum radius, and less than 0.000001 m maximum nearest-vertex difference in the tested pairs. The game checker still reports transformed-node failures because it does not apply their hierarchy.

The v8 draft moves the waist and knee covers slightly forward; the stress board still shows seams. `cargo run --offline --manifest-path design/art/pipeline/contract_probe/Cargo.toml --bin gltf_probe -- design/art/pipeline/mech-rigid-parts-v8-draft.glb` checks glTF parsing and the six clips' morph values using the same glTF library used by Bevy. It does not test Bevy asset loading, scene spawning or animation playback.

The v9 joint-cover experiment enlarges the waist and knees. The v9 stress board shows an unacceptable protruding waist cover and remaining knee seams; it is not a production candidate. The project contract still fails transformed mesh nodes (19,082 triangles); its bounds are approximate. Actual Bevy scene and animation playback remain unverified.

The v10 pass restores the smaller waist cover and repositions the knees. The stress board still shows dark waist and knee seams; the five-view board shows differences in the shoulder, chest and backpack shapes. Blender round-trip inspection reports 3.004 m height and 1.786 m maximum rest radius with mirrored pairs within 0.000001 m. The contract still fails: its traversal rejects any unskinned mesh with a non-identity ancestor and therefore does not calculate bounds for this bone-parented hierarchy. The glTF parser sees six clips and both glow channels; this is not Bevy scene or playback verification.

The v11 seam-cap experiment adds small waist and knee covers, but the rendered stress board still shows dark seams. It has 19,586 triangles and the existing contract still reports transformed rigid ancestors. The five-view comparison remains a draft; shoulder, chest and backpack differ from the concept.

A headless Bevy 0.19.1 probe can be run from the repository root with `nice -n 10 cargo run --offline -j 2 --manifest-path design/art/pipeline/bevy_probe/Cargo.toml`. It loads the v11 scene, checks that the torso rotates in hit, then checks that both glow morphs switch to 1 in down and return to 0 when hit resumes. This verifies those transitions on Bevy, not the visual quality or every clip.

The v12 experiment moves the seam caps forward based on measured part bounds. The knee caps protrude as visible bumps and do not close the dark seams; the shoulder, chest and backpack remain unchanged. The contract still fails transformed-ancestor checks (19,586 triangles). The headless Bevy probe now loads all six clips and checks a representative animated bone or flight pose and both glow morphs. This is a limited functional sample, not visual evaluation of every frame.

The v13 experiment adds a shallow tapered chest panel and moves the knee caps higher and flatter. The comparison and stress boards show that the caps still protrude as dark pads and joints still need work; the chest panel is provisional and shoulder/backpack remain unchanged. Structural inspection counts 19,598 indexed triangles and finds the named parts, socket and six glow-channel keys. The project contract and Bevy playback were not rerun on v13; the rigid ancestor layout remains in place and the v12 contract failure is not resolved.
