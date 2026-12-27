# 3D Carrier Engineering Plan

_Written by Engineer for TAKOAI-162 (2026-12-27). **Proposed, waiting for
Wei's approval.** This is an engineering plan: how to turn the 2.5D sprite
carrier (design/DESIGN.md § Carrier, Revision 3; design/READINESS.md § Demo
Spec › Carrier; TAKOAI-88/90/91/126) into a 3D carrier with a 3D Pilot and
crew. It makes no gameplay decisions. Where the build needs an answer that
design/ doesn't give yet, the plan names the **smallest reversible default**
it would build with and lists the question in § 8. No code changes come
with this document. The companion plan for the battle is
design/BATTLE_3D_PLAN.md (approved 2026-12-27); its glTF contract (§ 6) is
reused here wherever it fits._

## 0. Summary

- **The carrier's rules don't change; its view does.** `layout.rs` (rooms,
  door slots, the TAKOAI-126 flush-door rule, items, placement rules, front
  strips, reachability, construction sites, refunds, save validation,
  pathing) is already pure data with no Bevy or sprite code in its rules.
  It stays the model. The 3D carrier is a new **view and input layer** over
  the same grid, replacing the sprite code in `carrier.rs`.
- **1 tile = 1 m.** The 36 × 22 tile hull becomes a 36 × 22 m deck. Walls
  stay one tile thick (they already are in the model), 2 m tall.
- **Camera (recommended): one angled follow camera**, perspective, looking
  down at ~55° from the south, the same 3/4 read as today. It pulls back and
  up for Build mode, rotates in 90° steps, and the walls facing it cut down
  to stubs so the player sees inside. Third-person and walk/build switch
  views are the alternatives (§ 1).
- **Save format: no change** for the view, the camera, the Pilot and Build
  mode. Item rotation, if Wei wants it (§ 8 Q3), adds one defaulted field
  (`rot`) in save v7. Existing v1–v6 saves keep loading.
- **Characters** are rigged glTF cats (Pilot first, TAKOAI-163; crew reuse
  the rig), walked by a client-side kinematic controller on the existing
  walkable rectangles and A\* path. No physics engine.
- **Everything stays client-side and outside rollback.** The carrier isn't
  part of the mission simulation, so the determinism rules don't apply to
  it; it may use `f32` and Bevy transforms freely. Battle effects still
  reach the battle only through the ship's `Loadout`.
- **Eight milestones** (§ 6). C1 is "walk the existing carrier in 3D with
  placeholder boxes and use every station"; the carrier keeps working and
  every milestone merges on its own. The 2D carrier is frozen now and
  deleted at C8.

## 1. What the 3D carrier is: the camera

### 1.1 Options

| Option | How it plays | For | Against |
|---|---|---|---|
| **A. Angled follow camera (recommended)** | Perspective camera ~55° down, south of the Pilot, ~12 m away. Follows the Pilot; wheel zooms; Z / C rotate it 90°. Build mode: the same camera eases to ~65° and ~30 m (whole hull) and pans freely | Closest to today's 3/4 view, so click-to-move, hotspots, "walls facing you are low" and the builder UI all carry over. One camera for walking and building: no mode jump. Reads the whole room around the Pilot, so you see where to go and what to build | Characters are seen from above, so their faces read less than in third-person; needs wall cutaway (§ 2.6) |
| B. Third-person over-the-shoulder | Camera behind and above the Pilot, mouse turns it | Most "being there"; best for faces and the cat models | Walls and furniture block the view in 6 × 4 m rooms; click-to-move and building need a second view anyway; mouse-look in a small room is fiddly |
| C. Walk view + build view switch | Third-person (B) for walking; top-down orthographic for Build mode, switched on B | Each mode gets its ideal camera | Two cameras, two input schemes, a jarring cut each time you build; the build view loses the 3D look; double test and tuning work |
| D. Fixed isometric orthographic | Orthographic camera at 35° / 45° yaw, like a classic iso builder | Pixel-stable, very readable grid | Loses depth and the "real 3D" Wei asked for; 45° yaw doesn't match the axis-aligned rooms and the south-facing items |

**Recommendation: A.** It is the smallest change from the approved
Revision 3 view that is still fully 3D, and it makes walking and building
one continuous space. B can be added later as an optional close-up (e.g.
when talking to crew) without changing A.

### 1.2 Camera A in numbers (tuning constants, by name)

| Constant | Default | Was (2D) |
|---|---|---|
| `CAM_PITCH_WALK` | 55° down | 3/4 top-down |
| `CAM_FOV` | 35° vertical (a long lens keeps rooms rectangular) | orthographic |
| `CAM_DIST` | 12 m on entry (about 20 × 11 tiles on screen, as Normal 1.0 today); wheel 6–30 m, smooth, towards the cursor | zoom 0.5–2 |
| `CAM_PITCH_BUILD` | 65°, and `CAM_DIST` 30 m (the whole 36 × 22 m hull fits 1280 × 720, as Overview 0.5) | Overview 0.5 |
| `CAM_YAW` | 0 (looking north, so north is up as today); **Z / C rotate 90°** with a 0.25 s ease | fixed |
| `CAM_FOLLOW` | critically damped follow of the Pilot, ~0.15 s | follow |
| Clamp | the look-at point stays inside the hull + 2 m | hull + 2 tiles |
| Build pan | WASD / arrows, relative to the camera yaw, 18 m/s at 30 m | 600 screen px/s |

- Not Q / E for rotation: E is interact. R is item rotation in Build mode
  (§ 2.3). Z / C is the default; a Settings rebind can come later.
- Yaw only in 90° steps, so "the walls facing the camera" is always one of
  the four sides (§ 2.6) and the grid stays screen-aligned.
- WASD walking is relative to the camera yaw: W is "up the screen".

### 1.3 Light and backdrop

- One directional key light from the top left of the default view (as the
  2D art is lit), soft shadows on; a dim fill; emissive `glow` materials
  for screens and lights; wall lights may add a small point light each
  (capped, e.g. 8 nearest the camera).
- Outside the hull is space: the battle's **galaxy cubemap skybox**
  (TAKOAI-150, BATTLE_3D_PLAN § 5.1) at the carrier's current position,
  built once on entering the Carrier. Default until it's wired: a fixed
  galaxy seed. Today's 2D nebula (`sky.rs`) stays for Title and Result.
- The underside and outer faces of the deck are hull plating, so the rooms
  read as a ship floating in space, as the 2D "space shows through" rule
  intended (TAKOAI-94).

## 2. Building in 3D

### 2.1 The grid

- **Unchanged integer tile grid** from `layout.rs`: hull 36 × 22, tile
  (0,0) north-west, x east, y south. **World mapping:** tile (x, y) covers
  world `x..x+1` on X and `y..y+1` on Z, floor top at Y = 0, Y up. So
  +Z is south, which is the glTF front (+Z, BATTLE_3D_PLAN § 6): an
  unrotated item faces the default camera, exactly like today's S-facing
  sprites.
- `layout.rs` keeps working in its current units (tiles, plus px for
  `use_point`, walkable rects and the path, `TILE = 64`). The 3D view
  converts at one boundary (`carrier3d::to_world(px) = px / 64` metres), so
  no rule or test in `layout.rs` changes in C1–C4. Renaming px to metres
  inside `layout.rs` is a later clean-up, not a dependency.
- **Scale:** 1 tile = 1 m. The Pilot is ~0.9 m tall (0.875 tile today) with
  a 0.19 m collider (12 px). Walls are 2.0 m tall (a 0.1 m cap included);
  doorways are 2 tiles (2 m) wide with a 1.7 m clear opening under a
  lintel. These keep every 2D proportion; furniture is built to cat scale.

### 2.2 Rooms, walls, doorways

- Rooms keep their two sizes (Small 6 × 4 floor, Large 13 × 9, one-tile
  wall ring), costs, build times, "must share a wall", removal rules and
  the **TAKOAI-126 door-slot rule** unchanged: each size has fixed 2-tile
  slots (Small one per side, Large two per side lined up with a Small
  room flush at either corner); a new room must be flush with every room it
  shares a wall with and meet at least one through facing slots; facing
  slots open as doorways; the ghost snaps to the nearest door-matched spot
  within `ROOM_SNAP` = 3 tiles, else "Doors must line up with an existing
  room". The 3D Build mode calls the same `layout` functions; only the
  ghost is drawn in 3D.
- **Walls are composed, not drawn whole**, as today, but from a small 3D
  kit instead of 16 + 38 mask sprites. For every wall tile the client
  places a `wall_post` (the tile's centre column) and one `wall_arm` per
  wall neighbour (from the centre to that edge, rotated 0/90/180/270°):
  every one of the 16 `wall_mask` cases is a post plus 0–4 arms. Where a
  side of the wall tile faces bare hull (`exterior_mask`), a `hull_skin`
  panel goes on that side, so the outer wall reads as ship plating; the 38
  hull-edge tile cases need no art of their own.
- A doorway is a `doorway` piece (frame, threshold, lintel) spanning its
  2 × 1 tiles, rotated to the wall's axis. **Open frame, no door leaf**,
  as Revision 3 says (§ 8 Q6 asks about sliding doors). A room under
  construction keeps its new doorways shut: the doorway draws as wall
  (post + arms) until the room finishes, exactly the existing `TileMap`
  rule.
- Floors: one `floor` tile piece per floor and doorway tile, three variants
  cycling by `x + y` as today.

### 2.3 Items: placing and rotating

- Placement rules stay as written: footprints (1 × 1 … 4 × 4), layers
  (object, floor, wall), "free", "against a wall", "on a wall", front
  strips, doorway clearance, reachability from the Command Console, the
  refusal reasons, buy-once and fixed-count stations, construction sites,
  full refunds, free moves.
- **Rotation (§ 8 Q3).** In 2D items faced S because each facing was a new
  drawing. In 3D a rotation costs no art, so the plan proposes **items
  rotate in 90° steps with R** while placing or moving. The model change:
  - `Item` gains `rot: u8` (0 = S, 1 = W, 2 = N, 3 = E; clockwise seen
    from above), default 0. Footprint `w × d` swaps for 1 / 3.
  - The **front strip** is the row in front of the item's facing side;
    the use point is `USE_POINT_OFFSET` in front of it.
  - **"Against a wall"** means the item's back side (opposite its front)
    touches a wall along its full width, on any of the four sides.
  - **"On a wall"** items hang on any visible wall face, not only north
    ones: every footprint tile is a wall tile with floor on the item's
    front side. In 3D every inner wall face is visible from some camera
    yaw.
  - Wei's starting layout and every existing save have `rot` 0, so they
    look and validate exactly as today.
  - Until Wei decides, C3 ships Build mode with **rotation off** (all
    items `rot` 0, same rules as today); C5 turns it on. Both are
    reversible.
- **Rooms don't rotate** (default). A rotated Small room (4 × 6) would move
  its door slots off the Large room's corner-flush slots, so it would join
  far fewer places. If Wei wants rotated rooms, the slot table needs a
  rotated column; that's a design change to TAKOAI-126, not a view change.

### 2.4 Build mode in 3D

| Step | 3D version |
|---|---|
| Open (B / HUD button) | camera eases to the build pose (§ 1.2), walls go to stubs (§ 2.6), the grid overlay fades in, the ONI-style builder kit opens along the bottom (the existing Bevy UI, unchanged) |
| Mouse tile | a ray from the cursor to the floor plane Y = 0 → tile (wall-layer items: the ray hits the wall face instead) |
| Room ghost | the room's floor, wall posts and arms in the kit's translucent valid / invalid material, snapped as today; doorways it would open marked with floor arrows; the reason / cost line above it |
| Item ghost | the item's model in the translucent valid / invalid material, its footprint outlined on the floor, front-strip chevrons as floor decals, R rotates (C5) |
| Place / Move / Remove / Cancel | unchanged rules and keys; ray-pick against item bounding boxes (footprint × height) for Move and Remove; blockers flash by pulsing their material's emissive |
| Construction site | the model in a blueprint material plus Art's `scaffold` piece around it; the progress bar as a small world-anchored UI bar |
| Grid overlay | one floor decal (shader lines on a plane at Y = 0.005) over the hull, only in Build mode |
| Card icons | rendered at load time from each model (or its placeholder) by a thumbnail camera into a texture, so no extra icon art is needed |

### 2.5 Pathing and use points

- The walkable rectangles (`Carrier::walkable`), `find_path` (A\* on the 8 px
  lattice, string-pulled), use points, crew posts, spawn points and the
  56 px interaction radius are reused as they are, converted to metres at
  the view boundary (8 px = 0.125 m lattice, 56 px = 0.875 m).
- Clicks: a ray from the cursor first hits characters and stations
  (bounding boxes), then the floor plane, giving the same `Hotspot` or floor
  point `clicked_hotspot` gets today. Press-and-hold drag walking is kept.

### 2.6 Seeing inside: walls and ceilings

- **No ceilings** inside. The deck is open to the camera; the hull roof is
  never drawn (you'd only ever see it from outside, and the camera is
  never outside).
- **Cutaway walls (default):** for the current camera yaw, every wall tile
  whose interior face points toward the camera (e.g. at yaw 0, a wall with
  floor north of it, so its face looks south) is drawn with the
  `wall_post_low` / `wall_arm_low` pieces (0.3 m stubs). The far walls stay
  full height, so the room keeps its back walls, screens and lights.
  This is the 3D version of the 2D rule "a wall shows its face only if
  there's floor south of it".
- **Occluder fade:** any other full wall between the camera and the Pilot
  (a ray test against wall tiles' boxes each frame) fades to ~25% with a
  dithered transparency, so the Pilot never disappears behind a corner.
- **Build mode:** every wall is low (walls down), so the whole layout is
  readable; wall-layer items keep their full-height wall behind them as a
  ghost outline so they can still be placed.
- A **walls up / cutaway / down** toggle (key V) is a cheap extra; default
  cutaway (§ 8 Q7).

### 2.7 Save format and existing saves

- C1–C4: **no change**. The 3D view reads `SaveGame.carrier` (v6) as it is.
  Tiles and doorways are still rebuilt from rooms; the Pilot's position is
  still not saved. Any v6 save opens in 3D exactly where its rooms and
  items are, and the 2D carrier can open the same save while both exist.
- C5 (rotation): **save v7**, one field per item, `"rot": 1`, omitted when
  0. v1–v6 load as `rot` 0 through the existing migration chain; the
  validation on load learns the rotated rules; items still sort by
  `(y, x, layer, id)`, so the same layout writes the same bytes. A v7 save
  opened by an older build is refused as "too new" (the existing rule), so
  rotation lands only after the 2D carrier no longer needs to read saves
  (or with the 2D carrier treating `rot` as unknown and ignoring it).
- Carrier colours (TAKOAI-96, Settings › Carrier colours) stay in the
  settings file; in 3D they tint the `floor` and `wall` material slots
  instead of recolouring tile PNGs.

## 3. Characters in 3D

### 3.1 Models

- **Pilot** first: TAKOAI-163 (Art, in progress) delivers a rigged
  Blender model exported to `.glb` with `idle`, `walk` and `interact`. The
  crew cats (Gunner, Engineer, Researcher) reuse the same rig and clip
  names (C7). Until a model is merged, a placeholder (capsule + ears + nose
  marker, crew colour) stands in, through the same content ID.
- Imported as-is (ART_GUIDELINES § Who fixes art): the client never
  re-poses, re-times or offsets a clip to hide a drawing fault. If a clip
  looks wrong, the Engineer reports it to Art; code only fixes what code
  chooses (which clip, playback rate, blend time, placement).

### 3.2 Walk controller (client-only, kinematic)

- **Inputs unchanged:** click or press-and-hold on the floor walks there
  along `find_path`; click a station / crew member walks to its use point
  and uses it; WASD / arrows walk in any direction relative to the camera
  yaw; E uses the nearest hotspot within 0.875 m; Esc pauses.
- **Speed** 2.5 m/s (160 px/s today), accelerating over ~0.08 s, stopping
  over ~0.06 s, so starts and stops don't pop.
- **Facing:** the model turns toward its velocity at up to 720°/s
  (smooth yaw). This replaces the 8-way `Facing`, its hysteresis and the
  W / SW / NW mirroring, which existed only because of the 8 drawn
  directions.
- **Collision with furniture and walls:** the Pilot is a 0.19 m circle on
  the XZ plane. WASD movement is resolved against the walkable rectangles
  (the same rects the pather uses): move, then push out of any non-walkable
  tile with slide along the edge. Objects block (object layer), rugs
  don't, construction sites block, unfinished rooms aren't walkable,
  exactly as the `walkable` rule says. No rigid-body physics, no gravity:
  one deck, Y = 0.
- **Crew don't collide** with the Pilot (they stand on tiles beside their
  post, never in a front strip or doorway), so the Pilot can't get stuck
  on them; the Pilot's path avoids their tiles.

### 3.3 Using stations

| Station | Hotspot | What it opens (unchanged panels) |
|---|---|---|
| Command Console | use point in front of it | `Overlay::Missions` (mission + ship, plus the density tier from BATTLE_3D_PLAN § 4; read-only loadout) → Pilot briefing → launch |
| Berth (one per ship) | use point in front of the pad | `Overlay::Loadout` (main gun, modules; never launches) |
| Upgrade Bench | use point | `Overlay::Workshop` |
| Sample Analyzer | use point | the Codex screen (closes back to the Carrier) |
| Combat Simulator, Salvage Sorter | no hotspot (passive effects), as today | — |
| Crew (Gunner, Engineer, Researcher) | the crew member | `Overlay::Dialogue` with expression portraits |

- On arrival the Pilot turns to face the station (its front side), plays
  `interact` (one-shot, ~0.5 s), and the panel opens at the clip's
  `use` marker or after a fixed `USE_DELAY` (default 0.3 s). Panels are
  the existing Bevy UI; they draw over the 3D scene unchanged.
- Talking: the crew member and the Pilot turn to face each other and play
  `talk`; the 2D expression portraits stay in the dialogue box.
- The Berth shows its ship as a 3D model (`mech.glb` from
  design/art/battleship-mech-3d/ through BATTLE_3D_PLAN § 6's content ID,
  scaled to sit on the 4 × 4 m pad), at the berth's `ship_mount` socket.
  The selected ship's highlight ring becomes a floor decal around the pad.

### 3.4 Animation set

| Who | Clip | Loop | Use |
|---|---|---|---|
| Pilot, crew | `idle` | yes | standing still (with small breathing / ear / tail motion) |
| | `walk` | yes | moving; played at `speed / stride_m` cycles per second |
| | `interact` | no (~0.5 s) | using a station (reach / paw on the console) |
| | `talk` | yes | in dialogue |
| crew | `work` | yes | at their post (Gunner at the console, Engineer at the bench, Researcher at the analyzer) |
| optional, later | `turn_l`, `turn_r`, `sit`, `sleep`, `board` | | idle variety, cat beds, boarding the ship; not needed until asked |

- `walk` is **in place** (no root motion); its stride length per cycle is
  given in metres (§ 5) so the client matches feet to the ground speed.
- Blend: 0.15 s crossfade between `idle` and `walk`; `interact` and
  `talk` blend in over 0.1 s.
- Stations may ship `idle` (screens flicker, fans turn) and `use` (one-shot
  when the Pilot uses it). Both optional.

## 4. What carries over and what is replaced

### 4.1 Carries over unchanged

| Part | Where | Notes |
|---|---|---|
| Layout model and rules | `crates/client/src/layout.rs`: `Carrier`, `Room`, `RoomSize::door_slots`, `TileMap` kinds and masks, `Item`, `CATALOGUE`, `Reason`, `afford`, `validate`, `walkable`, `find_path`, use points, crew posts, starting layout | the source of truth for building; its logic tests return to the default test run in C1 (§ 7) |
| Build-click logic | `carrier.rs`: `apply_build_click`, `ghost` validity (reasons, `new_doorways`), `room_anchor` snapping, `entry_lock`, `pick_entry`, `entry_card`, `back_out`, refund texts | moves into a view-free module (`carrier_logic.rs`) in C1 so the 3D view calls the same code |
| Station logic | `Hotspot`, `hotspots`, `interact_with`, `launch_prep`, `refit`, `switch_gun`, `ship_card*`, `upgrade_preview`, crew lines, Pilot briefing | moves with the above |
| UI panels | `Overlay` (Dialogue, Missions, Loadout, Workshop, Build), `sync_overlay`, `spawn_build_ui`, the builder kit art, Codex, pause, Settings | Bevy UI over the 3D camera; unchanged look |
| Save | `save.rs` v6, migrations, carrier validation and reset-with-refund | v7 only for rotation (C5) |
| Carrier → mission → result loop | `flow.rs`: Command Console → briefing → `MissionRequest` → Loading → Battle (2D, or 3D with `--battle 3d`) → Result → Carrier (`record_mission_return`, spawn at the launched ship's berth) | the Carrier scene now owns a `Camera3d` and despawns it on exit, as the 3D battle does (BATTLE_3D_PLAN § 5.3); Title / Result keep the 2D camera |
| Economy effects | Salvage Sorter, Combat Simulator, Workshop upgrades | unchanged; battle effects only through `Loadout` |

### 4.2 Replaced

| 2D part | 3D replacement |
|---|---|
| `carrier.rs` sprite drawing: `deck`, `Draw`/`Pin`, `item_sprite`, `item_z`/`depth` (y-sorting), `berth_piece`, `docked_ship` sprite, `standing`, `empty_rows`, `site_bar` sprites, `LayoutSprite`/`ItemSprite`, `sync_layout`, `build_grid` sprites, `build_preview` sprite ghosts | `carrier3d.rs`: scene build from `TileMap` + items (kit pieces, models by ID, placeholders), ghosts, decals, cutaway |
| `Camera2d` follow, `clamp_camera`, `zoom_wheel`, `build_mode_camera`, `cursor_world` | Camera A (§ 1.2), ray picking |
| `Facing` (8-way), `pilot_frame`, `animate_pilot`, `step_pilot` stride / grace logic, frame mirroring | kinematic controller + smooth yaw + glTF clip playback (§ 3) |
| Tile art picking: `TileMap::art`, `floor_art`, `hull_wall_id`, `bits` | kit piece selection (post + arms + hull skin, § 2.2) |
| Settings carrier recolour of tile PNGs (`settings::recolour`) | material tint of `floor` / `wall` slots |

### 4.3 Retired at cutover (C8)

Code and content used only by the 2D carrier:

- `crates/client/src/carrier.rs` drawing and walking code (§ 4.2 left
  column); the 2D Carrier plugin and its `--autoplay` Pilot tour and
  stride captures (`11c-stride-*`).
- `layout.rs` art helpers (`art`, `floor_art`, `hull_wall_id`,
  `reachable_hull_keys`, `bits`) and their tests
  `every_reachable_hull_case_has_a_shipped_tile`,
  `random_layouts_resolve_every_hull_wall_to_a_shipped_tile`.
- `carrier::tests::catalogue_art_fits_its_footprint` and the other
  `carrier.rs` sprite tests.
- Content tools: `crates/content/src/bin/carrier_tile_import.rs`,
  `pilot_walk_import.rs`; `crates/content/hull-wall/` and
  `build-hull-wall-extra.py`.
- Content tests: `crates/content/tests/carrier_tiles.rs`,
  `character_frames.rs` (Pilot / crew 8-direction frames), the carrier
  entries of `asset_crop.rs`'s `FULL_BLEED` / `KNOWN_CLIPPED`.
- Shipped assets: `core.carrier.tile.*`, `core.carrier.item.*`,
  `core.carrier.scaffold`, `core.carrier.front_marker`, the Pilot and crew
  walk frames (`core.carrier.pilot.*`), `assets/authoring/` Pilot sheets.
  Kept: builder UI kit art, expression portraits, module cards.
- **Not touched:** `design/art/` (Art's folders, including the 2D carrier
  studies, stay as Art left them).

TAKOAI-161 already takes every 2D-carrier check out of the default test
run; C8 deletes them. The 2D carrier is **frozen from now** (no fixes; it
keeps working until C8).

## 5. The 3D asset contract for the carrier

Extends BATTLE_3D_PLAN § 6. Where they differ (pivots, budgets), this
table wins for carrier and character assets; TAKOAI-163 already follows
"pivot at the feet".

### 5.1 Common rules

| Item | Contract |
|---|---|
| Format | glTF binary `.glb`, one model per file, Blender's stock exporter; Art keeps the `.blend` beside it under `design/art/<folder>/` |
| Units | 1 unit = 1 m; **1 grid tile = 1 m × 1 m** |
| Axes | +Y up; **front faces glTF +Z** (Blender −Y with the stock exporter), as in the battle. At `rot` 0 the front points south, toward the default camera |
| Materials | named slots: `floor`, `wall` (both tinted by Settings › Carrier colours), `trim`, `accent`, `glow` (emissive, for screens and lights), `hull` (outer plating). Any other name is drawn as authored and never tinted |
| Look | painted / toon look consistent with `design/ART_GUIDELINES.md` and the battle models; no text in textures |
| Content IDs | `core.carrier.model.kit.<piece>`, `core.carrier.model.<catalogue key>` (e.g. `core.carrier.model.command_console`), `core.character.model.<name>` (`pilot`, `gunner`, `engineer`, `researcher`). Code refers only to IDs; the content pipeline copies and hashes the `.glb` from Art's folder |
| Placeholder | every ID has a primitive placeholder (box sized to its footprint and height class, category colour, a front marker; characters a capsule), used until the model is merged; a model drops in with no code change |

### 5.2 Structural kit (rooms)

| Piece | Size and pivot | Notes |
|---|---|---|
| `floor_0`, `floor_1`, `floor_2` | 1 × 1 m, top face at Y = 0, pivot at the tile centre | tileable on all four edges in any combination |
| `wall_post` | the centre column of a wall tile, ~0.4 × 0.4 m, 2.0 m tall incl. 0.1 m cap; pivot at the tile centre, Y = 0 | |
| `wall_arm` | from the tile centre to the +Z edge (0.4 m wide, 0.5 m long, 2.0 m tall); pivot at the tile centre | the client rotates it to each wall neighbour; any post + 0–4 arms must read as one continuous wall (seams line up) |
| `wall_post_low`, `wall_arm_low` | as above, 0.3 m tall with a finished top | cutaway (§ 2.6) |
| `wall_fill` | fills the tile corners beside the post / arms so a wall tile is a full 1 m block when seen from above | optional; without it, walls are 0.4 m thick with floor showing beside them |
| `hull_skin` | outer plating for one side of a wall tile, on the +Z face (0.5 m from the centre), full height and a low variant `hull_skin_low` | placed where the side faces bare hull |
| `doorway` | spans 2 × 1 tiles along X, pivot at the centre of the opening on the wall line, Y = 0; 2 m wide frame, ≥ 1.7 m clear, threshold flush with the floor | rotated 90° for doorways in north–south walls |
| `scaffold` | 1 × 1 × 2 m tileable cage | stacked over construction sites |
| `deck_underside` | 1 × 1 m hull plating below the floor | optional; only visible from below at the hull edge |

### 5.3 Items (stations, furniture, decor)

| Item | Contract |
|---|---|
| Pivot | the centre of the footprint, on the floor (Y = 0) |
| Bounds | inside its footprint `w × d` (X ± w/2, Z ± d/2) with ≤ 0.05 m overhang; object items ≤ 1.8 m tall (below the wall top), Berth pad ≤ 0.4 m (the ship stands on it) |
| Against a wall | the back touches Z = −d/2 (flush with the wall face) |
| On a wall | wall-layer items: pivot on the wall face (the footprint's +Z edge) at floor level; depth ≤ 0.15 m off the face; mounted at the height they look right (screens ~1.0–1.6 m) |
| Sockets (empty nodes, exact names) | Berth: `ship_mount` (where the ship stands). Optional on any item: `light_0..3` (a point light the client may add), `screen` (where a live UI texture could go later). **Use points, front strips and crew posts are not sockets**: they come from the layout rules, so the rules and the model can't disagree |
| Animations (optional) | stations: `idle` (loop), `use` (one-shot) |
| Budgets | furniture ≤ 3 k triangles, stations ≤ 8 k, Berth ≤ 6 k (+ the ship), 1–3 materials, unskinned |

### 5.4 Characters

| Item | Contract |
|---|---|
| Pivot | on the floor between the feet (TAKOAI-163) |
| Size | Pilot ~0.9 m tall; footprint inside a 0.38 m circle (the 0.19 m collider) |
| Rig | one cat rig shared by Pilot and crew, so clips can be shared or per character; ≤ 60 bones |
| Clips (exact names) | `idle`, `walk`, `interact`, `talk`; crew also `work`. Optional: `turn_l`, `turn_r`, `sit`, `sleep`, `board`. `walk` in place, looping cleanly |
| Stride | the distance the feet travel per `walk` cycle, in metres, as a glTF extras value `stride_m` on the root node (or written in Art's README for the model). Default if missing: 0.6 m |
| Budget | ≤ 15 k triangles, skinned, ≤ 3 materials |
| Shared with the battle | none needed: the Pilot doesn't appear in the 3D battle. If it does later, the same model is used with the battle's pivot rule handled in code |

## 6. Milestones

Each milestone is one issue and one PR, mergeable and verifiable on its own;
the 2D carrier keeps working until C8. Sizes: **S** ≈ 1 run, **M** ≈ 2–3
runs, **L** ≈ 4+ runs. Every milestone ends with `cargo test`, clippy, fmt
and the TAKOAI-161 default run within its **≤ 30 s** budget (§ 7). The 3D
carrier is picked with `--carrier 3d` and a Settings toggle until C8.

| # | Milestone | Acceptance criteria | Size | Depends on | Engineer | Art |
|---|---|---|---|---|---|---|
| C1 | **Walk the carrier in 3D (placeholders)** | `carrier3d.rs` behind `--carrier 3d`; view-free logic moved to `carrier_logic.rs` (no behaviour change, 2D still works); tile → world mapping; floors, walls (post + arms + hull skin placeholders), doorways and every item as placeholder boxes from the v6 save; Camera A at walk pose with follow, wheel zoom, clamp; skybox (fixed seed); placeholder Pilot and crew at their posts; click / hold / WASD walking on `find_path` and the walkable rects; E / click uses every station and opens the existing panels; launch → battle → result → back at the launched berth; Camera3d owned by the scene; wall cutaway for yaw 0 | M | this plan | all | — |
| C2 | **Camera and visibility polish** | Z / C 90° rotation with ease; WASD relative to yaw; cutaway follows the yaw; occluder fade for walls between camera and Pilot; walls up / cutaway / down toggle; light and shadows tuned; Settings carrier colours tint the materials | S | C1 | all | — |
| C3 | **Build mode in 3D** | B opens it from anywhere; build camera pose, walls down, grid decal; room ghosts with TAKOAI-126 snapping and doorway markers; item ghosts with footprint and front-strip decals; Place / Move / Remove / Cancel with every refusal reason; construction sites (blueprint material + scaffold placeholder + progress bar) resuming after a mission; blockers flash; card icons rendered from models / placeholders; save stays v6 and every build test case from READINESS § Starting layout (Small Room at (14,10), Salvage Sorter, Combat Simulator) works | L | C1 | all | — |
| C4 | **glTF pipeline and the Pilot model** | carrier and character `.glb` as content-pack assets by ID (§ 5.1), placeholder registry shared with the battle's; kit-piece and item model swap with no code change; the TAKOAI-163 Pilot imported as-is with `idle` / `walk` (rate from `stride_m`) / `interact` / `talk` and crossfades; smooth-yaw facing; the Berth shows `mech.glb` at `ship_mount`; an **asset contract check** (content test: file loads, pivot / bounds within the footprint, required clips and sockets present, triangle budget) | M | C1, TAKOAI-163 merged (placeholder Pilot until then) | importer, playback, contract check | Pilot model (TAKOAI-163, already in progress) |
| C5 | **Item rotation** (if Q3 = yes) | R rotates in 90° steps while placing and moving; rotated footprints, front strips, use points, "against a wall" and "on a wall" on all sides; save v7 with `rot` (omitted when 0) and its migration; v1–v6 load unchanged; validation on load covers rotation | M | C3, Q3, and the 2D carrier no longer writing saves (or ignoring `rot`) | all | — |
| C6 | **Carrier room kit and furniture models** | every `core.carrier.model.*` ID (kit pieces § 5.2, 6 stations, 19 furniture / decor) uses Art's model; the contract check passes for all; no per-model code tweak (ART_GUIDELINES § Who fixes art); before / after shots of the starting carrier at four yaws | M (Art) / S (Engineer) | C4; the kit issue filed after this plan is approved | import and review shots only | **owns the kit, stations and furniture** (one or more Art issues; can land piece by piece) |
| C7 | **Crew cats in 3D** | Gunner, Engineer, Researcher use Art's models on the shared rig; `work` at their posts, turn to the Pilot and `talk` in dialogue, follow their station when it moves | S | C4 | hookup | crew models + `work` / `talk` clips |
| C8 | **Cutover** | 3D carrier is the default and only carrier; everything in § 4.3 deleted; `--carrier` flag and Settings toggle removed; ARCHITECTURE.md's carrier sections rewritten for 3D; READINESS / DESIGN carrier view lines updated by design (not by Engineer) | M | C3 accepted, Wei's go-ahead (C5–C7 may land before or after) | all | — |

- Order: C1 → C2 and C3 in parallel → C4 → C5 / C6 / C7 in any order →
  C8. Art's models (C4 Pilot, C6 kit, C7 crew) run in parallel with the
  code; **no code milestone waits on a model**, every one plays with
  placeholders.
- The **carrier room kit Art issue** can be filed as soon as Wei approves
  § 5 (the grid, the wall post + arm kit, sockets and names); it doesn't
  need C1 to land first.

## 7. Tests and the 30 s budget

The default run (TAKOAI-161, ≤ 30 s on Wei's M2 with a warm cache) gets
only fast, pure tests from this work; nothing here launches a window.

| Milestone | Tests in the default run (target time) |
|---|---|
| C1 | `layout.rs` logic tests back in (placement, door slots, reachability, validation, migration, `find_path`; the hull-art fuzz stays out) — measured, kept if < 2 s total, slow ones `#[ignore]`d into the opt-in run; `to_world` mapping; wall piece selection for all 16 masks + exterior sides; cutaway side for each yaw; camera-relative WASD; walkable push-out (< 0.2 s) |
| C2 | yaw rotation maps the cutaway and WASD correctly at all four yaws; occluder ray test on a fixed layout (< 0.1 s) |
| C3 | ray → tile on a fixed camera; `apply_build_click` through the 3D path for the READINESS example edits; ghost reasons; site timers resume (< 0.5 s) |
| C4 | placeholder registry covers every carrier ID; contract check runs on shipped `.glb` files (parse only, no GPU; < 2 s for ~35 small files) |
| C5 | rotation rules per placement kind; v6 → v7 migration; byte-stable save sort (< 0.2 s) |
| C6, C7 | the C4 contract check over the new files (same budget) |
| C8 | deleting the 2D carrier tests frees time |

Screenshots, turntable shots and walking GIFs are **opt-in only**
(`--autoplay --shots DIR`), run when an issue asks for them, never in the
default run or CI.

## 8. Risks and open questions

### Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Walls hide the Pilot or the room in small 6 × 4 m rooms | can't see where you walk or build | cutaway by camera side, occluder fade, walls down in Build mode, long lens (35° FOV) |
| Build picking in perspective is less precise than a 2D grid | wrong tile under the cursor at the screen edges | ray to the floor plane (exact), grid decal, ghost snaps; Build pose looks more steeply down |
| Wall seams between composed post / arm pieces | visible cracks or z-fighting | the kit contract (seams line up at the tile centre and edges), the C6 four-yaw review shots, fixes go to Art |
| Many small meshes (≈ 800 tiles × up to 6 pieces) | draw calls | one mesh + material per piece type, so Bevy batches / instances them; merge static floor into one mesh if needed |
| Scale feel (1 tile = 1 m, 0.9 m cat, 2 m walls) | rooms feel too big or too small | all are named constants plus Art's kit; the model rules are in tiles, so a rescale is a constant change and a kit re-export, not a save change |
| Pilot model timing (TAKOAI-163) | grey capsule for longer | placeholders by content ID; C1–C3 don't need it |
| Two carriers until cutover | double maintenance, save compatibility | 2D frozen now; shared `carrier_logic.rs`; save unchanged until C5 |
| Shared Bevy UI over a 3D camera | UI renders on the wrong camera or twice | one UI camera rule (`IsDefaultUiCamera` on the scene's camera), checked in C1 |
| glTF import differences (axes, scale, clip names) | models face the wrong way or don't animate | contract check in C4 reports the exact field; Art fixes the file |

### Open questions for Wei

Each has the default the plan builds with until answered. None blocks C1.

1. **Camera.** Angled follow camera (A), third-person (B), walk / build
   switch (C) or fixed isometric (D)? _Default: A, § 1.2 numbers._
2. **Camera rotation.** Rotate in 90° steps with Z / C, or keep it fixed
   looking north like today? _Default: 90° steps (C2)._
3. **Item rotation.** Should items rotate (R, 90° steps, front strip and
   "against a wall" on any side)? It needs save v7. _Default: yes, in C5;
   off until then. Rooms don't rotate._
4. **Scale.** 1 tile = 1 m, Pilot ~0.9 m, walls 2 m, doorways 2 m wide?
   _Default: yes._
5. **Wall thickness.** Keep the model's one-tile walls (drawn as a 0.4 m
   wall on the tile centre, or a full 1 m block with `wall_fill`), or move
   to thin walls on tile edges (a model and save change)? _Default: keep
   one-tile walls, 0.4 m drawn, `wall_fill` optional for Art._
6. **Doors.** Open frames as in Revision 3, or sliding doors that open as
   someone approaches (a `doorway` with `open` / `close` clips)? _Default:
   open frames._
7. **Seeing inside.** Cutaway (camera-facing walls low, others full, fade
   anything over the Pilot) with a V toggle for up / down? No ceilings?
   _Default: yes to both._
8. **Space outside the carrier.** The battle's galaxy skybox at the
   carrier's current position, or keep today's nebula? _Default: galaxy
   skybox, fixed seed until the carrier has a galaxy position._
9. **Cutover.** Freeze the 2D carrier now (no fixes) and delete it at C8
   once C3 is accepted? _Default: yes._
10. **Playtesting on placeholders.** Is a placeholder-box carrier fine for
    Wei's playtests of C1–C3 until Art's kit (C6)? _Default: yes._
11. **Crew in 3D.** Crew keep their 2D behaviour (stand at posts, talk) in
    3D, plus a `work` loop? _Default: yes; task assignment stays deferred._
12. **Approve § 5 for Art.** Is the asset contract (kit pieces, pivots,
    sockets, clip names, budgets) good enough to file the carrier room kit
    Art issue? _Default: yes, file it after approval._
