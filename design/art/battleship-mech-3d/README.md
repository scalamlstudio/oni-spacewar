These are exploratory grayscale mech studies, not a locked art direction.

- `mech.blend` contains the shared rig and all three shoulder sets. In the Outliner, show one set of objects named `Rounded`, `Layer`, or `Shield` and hide the other two in the viewport and render. All parts are rigidly weighted to the same armature.
- `mech.glb`, `mech-layered.glb`, and `mech-shield.glb` are the rounded, layered, and shield alternatives respectively. Each carries `idle`, `walk`, `fly`, `dash`, `fire`, `hit`, and `down` exploratory clips and the `primary`, `secondary`, `accent`, and `glow` materials. The exported scene origin is centered on the battle hit sphere; the editable Blender source retains its feet-based sprite framing. Separate files avoid showing all shoulder variants at once in viewers without visibility controls.
- Each direction sheet reads left to right: idle, contact, passing, opposite contact, opposite passing. Direction names describe the direction the mech faces on screen. Individual transparent renders are in `renders/`. The magenta sheet background is a solid cutout key.
- `shoulder-turnaround-v1.png`: columns are rounded, layered, shield; rows are front, three-quarter, back.
- Rebuild with Blender 5.3.1: run `blender --background --factory-startup --python build.py`, then `blender --background mech.blend --python render.py`, then `blender --background --factory-startup --python sheets.py` from this directory. Scripts resolve outputs relative to themselves.

The geometry and shading are intentionally simple for direction finding. The four-frame walk is a slow in-place cycle; it is not a final production animation.
