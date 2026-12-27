# Pilot — exploratory 3D v1

TAKOAI-163. Based on `../01-oni-crew-v3.png`: orange tabby, cream muzzle and belly, puffy cheeks, teal flight suit, forehead goggles, dark harness and warm gold fittings. This is a first 3D interpretation for later visual iteration, not a locked art direction.

## Import contract

- `pilot-v1.glb`: one skinned mesh, one reusable `OniCrewRig`, 13 named bones, stock Blender binary glTF export. No runtime mesh edits required.
- Metres, approximately 1.45 m tall including rounded ears. Origin at the centre between the feet on the floor; Blender Z up / −Y forward exports as glTF +Y up / +Z forward. 22,832 triangles.
- Clips named exactly `idle` (2 s), `walk` (1 s), `interact` (2 s), sampled at 24 fps. Idle and walk loop seamlessly. Interact returns to its starting pose; it reaches both paws toward a station and taps. Walk is in place; the client supplies translation.
- Choose one clip at a time. In the source `.blend`, each clip has a named NLA track; solo the desired track when previewing or editing. The builder renders with one active action and muted NLA tracks.
- Material zones `primary` (teal suit), `secondary` (dark harness), `accent` (gold), plus named fur, face and goggle materials. Preserve the Pilot colours.
- Skeleton: `root > hips > chest > head`; left/right `leg > foot`, `arm > hand`, and `tail`. Keep bone names, rest transforms and proportions for future crew variants. Weights intentionally keep rounded garment and fur pieces rigid to their joints; no IK or runtime constraints.

The battle plan §6 explicitly excludes cats and supplies no character clip contract. The issue's feet-pivot and clip requirements are used here; no separate carrier contract existed in the checkout when this asset was built. Carrier integration can select animation clips by name without relying on their export order.

## Rebuild and verify

Run Blender headless with `--background --factory-startup --python-exit-code 1 --python build.py` using the full path to this script. It writes `.blend`, `.glb`, four transparent turnaround stills and the three frame sequences beside the script. Run `preview.py` with Pillow to assemble the turnaround and GIF previews. Run Blender with `--background --factory-startup --python-exit-code 1 --python validate.py` to round-trip the GLB, verify the skin and all three clips, and record measurements in `validation-v1.json` (Blender coordinates, Z up).

All stills and render frames retain true alpha. GIF previews use a dark studio background because GIF has limited transparency. No audio. No cameras or lights are exported in the GLB.
