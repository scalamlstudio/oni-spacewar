# Art Guidelines

These rules are binding for every future Art and Engineer issue that creates,
imports or displays Oni Spacewar art.

## Who fixes art

Wei's rule (2026-12-06, after the TAKOAI-79 ears, TAKOAI-130 legs and
TAKOAI-138 SE/SW walk): **a problem in the art is fixed by Art, never by
engineering.** This applies when planning work, when splitting issues and
when someone is blocked.

- **Name the owner by what is wrong, not by who is free.** If the fault is
  in the drawn pixels (a pose, a leg, an ear, proportions, two frames that
  look alike), the fix is a redrawn source sheet from Art. If it is in code
  (which row or frame plays, mirroring, timing, placement the code
  computes), the fix is the Engineer's.
- **Engineering does not patch art.** No scripts that build, assemble or
  repaint frames; no reusing, swapping or mirroring frames to hide a bad
  one; no per-frame offsets, scales or playback tricks to mask a drawing
  fault. The Engineer may diagnose, import Art's merged sheet as-is
  (§ Animation frames) and fix real code bugs.
- **When Art is blocked, unblock Art.** A failed commit or push, missing
  access, an image generator that can't get the pose, or missing
  references are blockers to remove. The work stays with Art. If Art
  can't produce it at all, Wei chooses what happens next. It never moves
  to engineering quietly.
- **Every issue that touches visuals says who does what.** It names the
  Art part (drawings) and the Engineer part (import, code), and for
  diagnosis issues it lists both possible verdicts. A fix issue goes to
  whoever owns the faulty part.

## Characters

Characters must come from the concept crew in
`design/art/concept-art/01-oni-crew-v3.png` and match that sheet:

- Pilot: orange cat with goggles and a teal suit.
- Engineer: black cat with a hard hat.
- Researcher: cream cat with glasses.
- Gunner: grey tabby with a red band.

Do not invent new cat faces, use generic stand-ins, or substitute silhouettes
that read as different characters.

**Scale (carrier).** A carrier tile is 64 world px (128 px at 2×). The Pilot
and every crew member are about **56 px tall in game, 112 px at 2×**
(TAKOAI-94; was 70 / 140), and their footprint is no wider than 0.6 tile, so a
character fits on one tile. Draw stations and furniture against that height
(reference heights: design/READINESS.md § Carrier › Art spec).

**No hull plating.** The carrier has no bare-hull tiles: anywhere that isn't a
room's floor, wall or doorway shows the shared space sky, and the rooms' outer
walls are the ship's edge.

## Rendering Style

Finished demo assets use painted detail at the level of
`assets/source/core/battle/ship/kite.png`,
`assets/source/core/battle/ship/bulwark.png` and
`design/art/ships/03-mission-combat-v3.png`: soft shading and highlights,
panel lines and material detail, glows, and a dark outline whose weight varies
with the form.

Do not use flat single-colour fills with uniform thick outlines. This replaces
the earlier TAKOAI-51 direction of bold outlines, flat vibrant colour and no
gradients.

## Text

Do not paint text into image assets. No titles, logos, labels, numbers or UI
words belong in the pixels. Leave calm space where needed and let the game lay
out text in the UI. Icons and non-word glyphs are allowed.

## Scene Backdrops

Title, Result and later full-screen scene art must not paint the space sky.
The shared runtime nebula shader owns the sky, so scene art should contain only
subjects, interiors, frames, foreground debris and local glows on transparent
pixels where space shows through.

## Cropping

Every sprite or frame must keep the whole subject inside its canvas with a
transparent margin. Ears, tails, antennas and other protrusions must not be
clipped, flattened or patched back on.

Before shipping a sprite or frame, check its alpha bounding box. Directional
character frames must keep a consistent head shape across facings, especially
when comparing north with south.

## Animation frames

Every frame of a character, idle and animation alike, is one whole drawing
(TAKOAI-79 ears, TAKOAI-130 legs). When a pose looks wrong, fix the source
art by redrawing or regenerating the whole frame. Never fix it in the import
step.

- **No compositing.** Do not cut a frame into regions and paste new parts
  onto it: no new legs or feet under a kept body, no heads or ears from
  another frame or direction, no polygon or ellipse body parts, no erasing
  and repainting. An import script may only cut frames from a sheet, remove
  the background, scale them and place them on the canvas.
- **One scale per sheet.** Draw an animation's frames together, with the idle
  pose, on one sheet, and scale the whole sheet by one factor. Do not fit
  each frame to a target height, since that changes the body ratio whenever
  a pose's outline changes.
- **Keep the proportions.** New poses keep the character's established head,
  body and leg ratio. Walk cycles alternate: each leg takes its turn in front
  in every facing, diagonals included.
- **Arms counter the legs.** Only one hand is forward at a time, opposite
  to the leg on its side, and hands stay at or below belly height. On a
  round body seen from the side, the far arm is hidden behind the body and
  is not drawn.
- **Keep the source.** Commit the generated or painted sheet and its exact
  prompt next to it (`assets/authoring/`), together with the importer that
  turns it into runtime frames, so it can be redrawn and re-imported.

## 3D models (battle)

The glTF contract for 3D battle models (design/BATTLE_3D_PLAN.md § 6,
agreed by Art in TAKOAI-164). The client imports each `.glb` byte for byte
through the content pipeline as `core.battle.model.<name>` and changes
nothing in it but the two transforms below; a model that breaks the
contract goes back to Art (§ Who fixes art).

| item | contract |
|---|---|
| format | glTF binary `.glb`, one model per file, Blender's stock exporter |
| scale | 1 unit = 1 m; the model fits the sim's hit sphere within ±20% (table below) |
| orientation | +Y up; the model's front faces glTF +Z (Blender's front, −Y, with the stock exporter); the client turns it half a turn to face its flight direction |
| pivot | the centre of the hit sphere (not the feet), so position = sim position |
| materials | the names `primary`, `secondary`, `accent`, `glow` (glow is emissive, for bloom); grayscale mechs: the client tints `primary` per player |
| animation clip names | ship: `idle`, `fly`, `dash`, `fire`, `hit`, `down`; elites / roles: `idle`, `move`, `windup`, `attack`, `death`; trash: none required (rigid) |
| budgets | trash ≤ 1.5 k triangles, unskinned, 1 material; roles and elites ≤ 8 k; Guardian ≤ 40 k; ship ≤ 30 k, skinned (single mesh) or rigid parts (below) |

### Rigid-part mechs (TAKOAI-193, TAKOAI-210)

A mech may be built from separate rigid parts instead of one skinned
mesh; the checker supports both and picks the rigid-part rules when the
file has a `backpack_mount` node or a mesh node named after a part. A
rigid-part mech must be laid out like this:

| item | rule |
|---|---|
| skeleton | the shared rig's bones by name: `root`, `torso`, `head`, `arm.L`, `arm.R`, `leg.L`, `leg.R`; more bones are fine (`forearm.L`, `hand.L`, `shin.L`, `foot.L`, ...). A bone is a skin joint, or a mesh-less node with one of those names |
| parts | exactly one mesh node named `head`, `torso`, `waist`, `upper_arm_L`, `upper_arm_R`, `forearm_L`, `forearm_R`, `hand_L`, `hand_R`, `thigh_L`, `thigh_R`, `shin_L`, `shin_R`, `foot_L`, `foot_R` |
| one part per bone | each part is on its own bone, and no two parts share one: either a rigid child (at any depth) of the bone node, with its own transforms, or skinned to that single bone at 100% weight. Its bone is the nearest bone above it |
| other meshes | extra meshes (joint covers, overlays, the `Visor`) are fine, but every mesh must be on a bone (under a bone node, or skinned to one bone) |
| backpack | one empty named `backpack_mount` under the `torso` (or a spine / chest) bone, with the `backpack` mesh under it; the socket keeps its own transform so backpacks swap |
| size, pivot | measured on the whole mech in its rest pose (world-space bounds of every part through its node chain): largest extent 3 m ±20%, bounds centre within 0.3 m of the origin on each axis (20% of the 1.5 m hit radius) |
| front | +Z: the backpack's centre behind the torso's; a `Visor` mesh, if present, on +Z |
| materials | `primary`, `secondary`, `accent`, `glow`, used by the parts (extra materials are fine) |
| clips, budget | the six ship clips; ≤ 30 k triangles in total |

Check a file before handing it over (from the repository root, with the
shared build cache):

```sh
export CARGO_TARGET_DIR=/Users/chenwei/.cache/oni-spacewar-target
ONI_MECH_GLB=design/art/pipeline/mech-rigid-parts-v29-draft.glb \
  cargo test -p oni-models mech_contract -- --nocapture
```

`ONI_MECH_GLB` takes one path or several separated by `:`. The output lists
each file's layout, size, centre, front, triangles, materials, which bone
each part is on, and every failure; the test fails if a listed file fails.
Without `ONI_MECH_GLB` it checks the shipped mechs and the synthetic
fixture only.

Hit radius per model (the sim's normal, non-elite radius; the model's
bounding sphere about the pivot must be within ±20% of it, checked by
`crates/content/tests/void_contract.rs`). Trash (Swarmer) and shooters
(Spitter) have exactly 1 material.

| model | class | hit radius (±20%) | approx. size |
|---|---|---:|---|
| ship (mech) | ship | ~1.5 m | ~3 m |
| Swarmer | trash, 1 material | 1.3 m | ~2.6 m |
| Spitter | shooter, 1 material | 1.3 m | ~2.6 m |
| Lancer | role | 1.6 m | ~3.2 m |
| Bloater | role | 2.1 m | ~4.2 m |
| Brood | role | 2.6 m | ~5.2 m |
| Warden | role | 2.0 m | ~4 m |
| Hunter | role | 3.5 m | ~7 m |
| Warden (gold ring) | role | 8.0 m | ~16 m |
| elite | its role's radius × `ELITE_SIZE_PCT` (140%) | its role's radius × 1.4 | its role's size × 1.4 |
| Guardian | boss | to be set in M6 | ~30–40 m |

How the client plays the ship clips (TAKOAI-167): `down` from hull 0 (held
on its last pose); otherwise `hit` on damage, `dash` on a dash, `fire` on a
missile batch or burst, each played once (a higher one in that order
interrupts a lower one); then `fly` while moving and `idle` when still.
Clips crossfade over 0.15 s. Clip timing and poses are played as authored.
