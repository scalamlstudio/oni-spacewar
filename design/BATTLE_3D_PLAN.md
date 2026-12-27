# 3D Battle Engineering Plan

_Written by Engineer for TAKOAI-151 (2026-12-27); **approved (Wei,
2026-12-27)** with all 11 default decisions in § 8 accepted (see § 8,
"Decisions"). M1 is TAKOAI-153. This is an engineering plan: how to turn the throwaway
`crates/proto_flight` prototype (TAKOAI-146/147/148) into the real,
deterministic, rollback-netcoded core battle. It makes no gameplay decisions.
Where the build needs a gameplay answer that design/ hasn't given yet, the
plan names the **smallest reversible default** it would build with and lists
the question in § 8. Gameplay direction is design/BATTLE.md § 3D space-flight
battle (TAKOAI-149); open gameplay questions are in design/OPEN_QUESTIONS.md
§ 3D space-flight battle. No code changes come with this document._

## 0. Summary

- The 3D battle is rebuilt **inside `sim` and `client`** under the existing
  determinism rules. Nothing from `proto_flight` is copied; its tuning
  numbers and feel are the spec. The prototype is deleted at cutover.
- **Numbers stay integer fixed-point**, extended to 3D (`FxVec3`, metres in
  Q10). Directions come from integer aim angles and a finer committed sine
  table; homing, cones and splash need no other trig.
- The 3D sim lives **beside** the 2D one (`sim::space`) until cutover, so the
  game stays playable and every milestone can merge on its own. The client
  picks the battle with a flag first, then by default, then the 2D battle is
  removed.
- **Performance budget:** one sim step at 500 enemies, 4 players all firing,
  must take **≤ 1 ms p99 on Wei's M2**, so an 8-frame rollback re-simulation
  fits in half a 60 Hz frame. A deterministic uniform-grid broad phase and
  an ID-sorted enemy list make that reachable; a headless sim benchmark
  gates it.
- **Ten milestones** (§ 7). M1 is "3D sim + one enemy type + missiles and
  burst, under SyncTest with 4 players". Art's first 3D models can drop in
  from M3 on; nothing blocks on Art until the cutover polish.

## 1. Simulation: from 2D to 3D

### 1.1 What the sim has to do

Per tick, for up to 4 ships and up to 500 alive enemies:

- fly each ship: WASD + up/down relative to its aim, dash, a soft mission
  boundary (§ 1.6);
- launch **missile batches** (24 per batch, 2 batches/s while held) with the
  prototype's spread targeting (fewest inbound first, priority targets
  first, then nearest the crosshair; skip targets already covered), home
  them, hit, and **splash**;
- fire the **radial burst** (sphere, damage + push, cooldown);
- move enemies (chase / hold-and-orbit / role behaviours), enemy shots,
  contact damage;
- spawn from the fissure front and the flanks at the mission's density;
- kills, loot, mission goal, win/lose.

### 1.2 Number representation: integer fixed-point in 3D (recommended)

Options considered:

| Option | For | Against |
|---|---|---|
| **A. Integer fixed-point `FxVec3` (i32, Q10 metres), i64 intermediates** | Same model as today's sim (`fixed.rs`, `trig.rs`, `collision.rs`), so every existing rule, test and the determinism gate apply unchanged. Bit-identical on every platform and compiler by construction. | Need care with overflow and rounding; no glam convenience. |
| B. `f32` with only IEEE basic ops (+ − × ÷ √) and `libm` for anything else | Familiar maths; Rust doesn't fuse FMA on its own. | Easy to break by accident (one `glam` SIMD path, one `sin`, one `normalize` via `rsqrt`); the whole sim would need auditing on every PR; a second rule set beside the 2D sim. |
| C. `fixed` crate (I32F32 etc.) | Ready-made types. | New dependency for what `fixed.rs` already does; same care needed. |

**Recommendation: A.** Concretely:

- **Units:** metres. `SUB_M = 1024` sub-units per metre (≈ 1 mm), so a
  position is `i32` and the world can span ±2 000 km; the mission
  boundary (§ 1.6) keeps every coordinate within ±4 km = ±2²² sub-units, so
  a squared distance is < 2⁴⁶ and a dot product never overflows `i64`.
  Velocities are sub-units per tick (the prototype's fastest missile,
  190 m/s, is 3 243 per tick).
- **Lengths** via `i64::isqrt` (as today). **Normalising** uses the
  existing `scale_to` idea in 3D.
- **Comparisons without square roots:** range and splash tests compare
  squared distances; the lock cone tests `dot(d, fwd) > 0 &&
  dot² ≥ cos²(cone) · |d|²` in `i128`, with `cos(cone)` a Q16 constant.
- **Aim angles:** each ship's aim is `yaw: u16` (a full turn = 65 536) and
  `pitch: i16` (clamped to ±83°, the prototype's ±1.45 rad). The forward,
  right and up vectors come from a **finer committed sine table** (a
  4 096-entry quarter wave, generated offline like today's 257-entry one,
  with integer linear interpolation to the 65 536 steps). The existing
  `trig` keeps working for the 2D sim until it is removed.
- **Steering and homing need no trig:** `v += (desired − v) · k / 256` with
  `desired = (target − pos).scale_to(speed)`, exactly the prototype's
  `lerp` but in integers. Missile and enemy facing is derived from velocity
  in the client, never stored.
- **Random directions** (spawn scatter, the prototype's `rng.unit()`):
  rejection-sampled integer points in a cube, from `SimRng`. Deterministic
  and uniform enough for scatter.
- The choice and its limits go into ARCHITECTURE.md § Determinism choices
  when M1 lands.

### 1.3 State layout and iteration order

- New module `sim::space` with `SpaceState` (the whole rolled-back 3D world),
  plain-data entities in `Vec`s, `step(&inputs)` as a fixed list of phases,
  the same shape as `SimState` (ARCHITECTURE.md § Simulation structure).
- **Enemies stay sorted by ID.** IDs come from one counter and `retain`
  keeps order, so `enemies` is always ascending by ID; a missile's target
  is an **enemy ID** (not an index, not a Bevy `Entity`) found by binary
  search. No `HashMap` in the sim (the prototype used one for inbound
  counts; the sim counts inbound missiles into a scratch `Vec` indexed like
  `enemies`).
- **Shared with the 2D sim:** `SimRng`, `module.rs` (`Modules`,
  `SkillParams`), `mission.rs` (`MissionKind`, `MissionOutcome`,
  loot totals), `event.rs` (events get 3D positions), `Loadout` /
  `ShipSheet` (hull, speed, damage % from Workshop and modules).
- **Never one battleship.** Ships are a `Vec` by player handle; enemies
  target the nearest living ship; missile spread counts every player's
  inbound missiles, so two players don't both overkill the same trash; the
  mission fails only when every ship is down; spawns come from fissures and
  from around *all* ships.

### 1.4 Collision and spatial queries

The 2D sim checks pairs brute-force. At 500 enemies, ~400 live missiles and
4 ships, that is ~200 k missile×enemy tests per tick, ×9 with an 8-frame
rollback. So:

- **Uniform grid broad phase**, rebuilt from scratch each step (scratch, not
  state: it's derived, so it never needs rollback and can't go stale).
  Cell size 16 m. Build `Vec<(cell_key, enemy_index)>`, sort it (keys +
  index make it a total order, so the sort is deterministic), and answer
  queries by scanning the 27 neighbour cells in fixed order, then sorting
  the candidates by index before applying effects.
- **Queries:** missile proximity to its own target (direct lookup, no
  grid), splash sphere, burst sphere, enemy shot vs ship (few ships: brute
  force), contact (enemy vs ship: grid around each ship), the lock cone
  (scan enemies in range; cone test from § 1.2), nearest-N for flank
  spawns.
- **Swept tests** for fast shots: the prototype's `seg_dist` in integers
  (closest point on the segment, squared distance), so a 190 m/s missile
  can't tunnel through a 1.3 m enemy.
- **No enemy-enemy separation for trash** (the prototype had none and the
  swarm reads fine); big enemies (Warden-size, Guardian) keep a separation
  pass against each other only.

### 1.5 Missiles, splash, burst

- **Batches:** `INPUT_FIRE` held + batch cooldown ≤ 0 → pick up to
  `MISSILES_PER_BATCH` targets with the prototype's `pick_batch` rules
  (ported as integer code with its three unit tests), launch them in the
  same fan around the nose. The cooldown starts only when something
  launched (prototype behaviour).
- **Lock cone apex:** the prototype measured the cone from the camera,
  which is client-only. The sim measures it from a **virtual eye**
  `CAM_BACK` metres behind and `CAM_UP` above the ship along its aim (sim
  constants equal to the client camera offset), so the feel carries over
  without the sim ever reading the camera.
- **Homing:** fixed turn rate per tick toward the target's current
  position; target dead → the missile flies straight until `life` runs out
  (prototype behaviour).
- **Hit → splash:** a direct hit and a splash sphere both resolve in the
  same phase; trash and shooters die from any hit (`one_hit`), tougher
  enemies take damage. All impacts of a tick are collected first, then
  applied in (impact order, enemy ID) order, so the result can't depend on
  which missile was processed first.
- **Burst:** sphere `BURST_RADIUS`, damage by role, push along the offset,
  cooldown in ticks. The prototype's 4 gyroscope rings are client FX from a
  `BurstFired` event.

### 1.6 Bounds and recycling

- The prototype despawned enemies 1 400 m from *the* player. The sim
  instead **recycles** an enemy that is farther than `RECYCLE_RANGE` from
  every living ship back into a fissure (no kill, no loot; `Recalled`
  event, as the Guardian already does), so the alive count stays what the
  density says.
- **Mission boundary:** a sphere around the mission origin (default 3 km
  radius). A ship past it is steered back (a soft wall, shown by the
  client). This keeps fixed-point ranges bounded (§ 1.2) and the fight near
  its fissures.

### 1.7 Input

`NetInput` grows (one GGRS input type for both battles until cutover):

| field | today | added |
|---|---|---|
| `buttons: u16` | WASD, fire, skills 1–4 | up, down, dash, burst (fits in the free bits) |
| `target_x/y: i32` | 2D cursor | unused in 3D; removed at cutover |
| `aim_yaw: u16`, `aim_pitch: i16` | — | absolute aim angles |

- **Absolute aim, not mouse deltas.** The client integrates mouse motion and
  sends where the ship looks. GGRS prediction repeats the last input, so a
  predicted frame keeps looking the same way instead of spinning, and a
  dropped frame can't lose a turn.
- Dash and burst are edge-triggered in the sim from `prev_buttons` (the
  rule skills already use, ARCHITECTURE.md § Simulation structure), so a
  held key fires once.
- **Aim latency:** with `input_delay = 2` the sim sees the aim 33 ms late.
  The local camera, crosshair, lock-cone ring and the local ship's model
  rotation are drawn from the **local, undelayed** aim (all client-only),
  so mouse look feels immediate; the sim's targeting uses the delayed aim,
  identical on every peer. The mismatch is two frames of turn; if it shows
  in playtests, the fix is `input_delay` 1 for local-only play.

### 1.8 Per-frame cost of re-simulation

Rough budget per sim step, 500 enemies, 4 ships firing (≈ 400 missiles,
≈ 150 enemy shots), M2:

| phase | work | estimate |
|---|---|---|
| grid build + sort | 500 entries | ~15 µs |
| enemy movement + AI | 500 × integer steering | ~40 µs |
| targeting (4 ships × 2 batches/s) | cone scan of 500, ≤ 1 tick in 30 per ship | ~10 µs amortised |
| missiles: home + hit | 400 × target lookup + swept test | ~30 µs |
| splash / burst / contact | grid queries | ~30 µs |
| enemy shots | 150 × 4 ships | ~5 µs |
| kills, loot, events, spawns | | ~30 µs |
| **step total** | | **~0.2 ms** (5× headroom under the 1 ms gate) |
| GGRS save (clone) | ~100 KB of plain `Vec`s | ~20 µs |
| GGRS checksum (`Hash` of the state) | per confirmed frame | ~50 µs |

Worst case per rendered frame: rollback of `max_prediction = 8` frames →
9 steps + 9 saves ≈ 2–3 ms at the estimate, ≤ 10 ms at the gate. The
estimates are guesses until M1's benchmark measures them:

- **`sim` benchmark (M1):** a headless binary steps a scripted 4-player
  mission at 100 / 300 / 500 enemies and prints p50 / p99 / max step time
  and state size. Milestones that add sim work re-run it; a p99 over 1 ms
  blocks the merge.
- If it's over budget: shrink the state that's cloned (missiles as compact
  structs), skip FX-only events, coarser homing (re-aim every 2nd tick,
  deterministic by `(id + frame) % 2`), or cap missiles per ship in flight.

### 1.9 What the prototype did that won't survive rollback

| Prototype | Why it breaks rollback | Real version |
|---|---|---|
| `time.delta_secs()` everywhere, `dt.min(0.05)` | wall-clock; differs per peer and per frame | fixed 60 Hz ticks; every timer in ticks |
| `f32` + `atan2`, `acos`, `sin`, `cos`, `exp`, `normalize`, `Quat::from_euler` | platform-dependent results, drift | integer maths (§ 1.2); quaternions only in the client |
| Targeting from the **camera** `Transform` (lerp-smoothed) | camera is client-only and frame-rate dependent | virtual eye from sim state (§ 1.5) |
| Bevy entities + `Query` order; `Commands` spawn/despawn deferred to later in the frame | order not part of state; deferral makes timing frame-dependent | `Vec`s in `SpaceState`, immediate, ID-sorted |
| Missile target is a Bevy `Entity`; `HashMap` for inbound counts | not stable across peers / rollback | enemy ID + binary search; scratch `Vec` |
| `Single<Player>`, one global `Combat` resource (`batch_cd`, `burst_cd`, kills) | one player only | per-ship fields; mission-wide totals in `Mission` |
| Enemies despawned 1 400 m from the one player | one player; changes counts arbitrarily | recycle against every ship (§ 1.6) |
| Spawner tops up a fixed `--count`, live-switchable with 1/2/3 | no mission structure; a mid-mission UI change | density from the launch config (§ 4) |
| Hunter / Warden respawn timers, player can't die (`downs`), HP regen | gameplay placeholders | mission goals and the existing down / fail rule (§ 8 Q8) |
| Booms, burst rings, hit flashes spawned inside gameplay systems | rendering inside the simulation | sim emits events; `client` FX dedupe by `(frame, key)` (already built for 2D) |
| `Rng` as an ECS resource, float ranges | not in rolled-back state | `SimRng` inside `SpaceState` |
| `rem_euclid` on float yaw, mouse delta applied to yaw/pitch | delta inputs drift under prediction | absolute integer aim angles in the input (§ 1.7) |

## 2. What carries over and what is replaced

| Part | Today (2D) | In 3D | Notes |
|---|---|---|---|
| **Enemy roles** | Swarmer, Spitter, Lancer, Bloater, Brood, Warden, Guardian | **Kept as the roster**, re-implemented in 3D: Swarmer = prototype trash (one-hit rusher), Spitter = prototype shooter (one-hit, holds range and orbits), Lancer (3D charge line), Bloater (burst sphere), Brood (releases Swarmers), Warden (shields allies in a sphere, tethers drawn in 3D) | The prototype's **Hunter** (fast, leading bursts) and **gold-ring Warden** (holds the fissure line, shotgun spread) are not in the 2D roster; see § 8 Q6. Default: they arrive as two new roles in M5, and the 2D Warden's shield behaviour moves to them only if Wei says so. |
| **Enemy AI** | per-role phases in `enemy_behaviour` | same phase structure; chase / hold-and-orbit from the prototype, in integers | telegraphs stay sim state the client reads |
| **Elites + affixes** | one affix, name seed, `ELITE_*` scaling | kept as data; affixes re-done in 3D: Swift, Volatile (sphere), Warding (sphere), Blinking (mark beside the ship in 3D), Splitting, Scorching (burning spheres along its path), Chilling | names, loot multipliers, hit-stop unchanged |
| **Guardian boss** | rings with gaps, summons, phase-2 charge | kept as an entity and phase machine; **ring attacks need a 3D shape** (a disc of shots you fly over/under, or a sphere shell with gap cones) | design question § 8 Q7; default: a sphere shell with two gap cones, from the same `Boss::in_gap` idea |
| **Mission types** | Elimination (kill target, 10 now), Guardian Hunt | `Mission` gets a **goal** (`MissionGoal`) shown on the HUD; Guardian Hunt carries over as "destroy the Guardian" | one-hit trash makes a 10-kill target last a second; default first goal is "destroy the priority targets (N)" (§ 8 Q4) |
| **Loot drops** | per-kill pickups, magnet, elite beams | elite / priority / Guardian loot stays **pickups** (3D magnet to the nearest ship, beams kept); **trash credits go straight to the mission tally** with a small client sparkle, no pickup entity | 500 kills a mission would be 500 pickups; module drop chances in BATTLE.md § Rarity and drops assume tens of kills (§ 8 Q9) |
| **Modules (TAKOAI-120/122/123)** | five sockets; Engine → Q, Extra → W, Main gun → basic attack, Armor, Targeting | **Main gun → missiles** (Chain: splash chains; Incendiary: burn; Splinter: kill launches splinter missiles; Rail: fewer, piercing missiles); **Extra → burst** (Bulwark's Implosion / Echo / Repulsor map 1:1; Kite's Flechettes / Focus Barrel / Wide Sweep need a Kite burst shape); **Engine → dash** (Kite's Ion Wake / Twin Burn / Long Burn map 1:1; Bulwark's Bastion modules need a Bulwark Shift action); **Armor** unchanged; **Targeting → lock cone** (Long Lens: range, Close Tracker: rate, Priority Lock: more missiles to priority targets) | `SkillParams` keeps turning modules into numbers; the mapping itself is design (§ 8 Q2, OPEN_QUESTIONS "Components and skills on missiles and burst") |
| **Main gun choice** (semi-auto / heavy) | `MainGun` in the loadout | **retired**: the missiles are the gun | `SaveGame::equipment.main_gun` stays readable and ignored (§ 8 Q3) |
| **Workshop upgrades** | hull +25%, damage +25%, speed +15% per level | unchanged through `ShipSheet`: hull, missile + burst damage, flight speed | |
| **Combat Simulator** | −15% skill 1/2 cooldowns | −15% burst and dash cooldowns | same `tuning::trained` rule |
| **HUD** | sprites, `Text2d`, gizmos (render.rs) | new 3D HUD: crosshair, lock-cone ring, hull / shield bar, burst + dash cooldowns, goal tracker, boss bar, banners, damage numbers projected to screen; plus § 3's readability layer | the prototype's gizmo HUD is the reference layout |
| **Battle FX / audio** | `fx.rs`, `audio.rs` from events | same event pipeline and dedupe; Art's 2D FX strips play as camera-facing billboards until 3D FX exist | imported as-is (ART_GUIDELINES § Who fixes art) |
| **Result screen** | reads `MissionOutcome` | unchanged; one new line for the goal | |
| **Save format** | v6 | **no change needed** through M8; at cutover only if a field is added (density progress, § 4) — then v7 with a defaulted field, like every earlier migration | equipment, modules, upgrades, wallet unchanged |
| **Netcode** | GGRS + matchbox, SyncTest, p2p soak | unchanged; SyncTest and the soak run against `SpaceState` | the determinism gate gets a `--battle 3d` run |

## 3. Readability systems

All of these are **client-only** (`Update`, outside rollback); they read
`SpaceState` and never write it. Only the spawn direction is sim.

| System | Where | How |
|---|---|---|
| **Fissure-direction spawning** | sim (spawner) | Each mission has 1–2 fissures as 3D points. `FRONT_SHARE` (prototype: 85%) of spawns come out of a fissure, scattered inside `FISSURE_SPREAD`; the rest flank: a point `FLANK_RANGE` from a living ship, picked by the sim RNG. Both are density-profile fields (§ 4), so early missions can be almost all-front. The fissure itself is a 3D object in the client at the sim's position, with its own pointer. |
| **Priority markers** | client | `Enemy::priority()` (elite, Guardian, goal target) decides it; **each priority type has its own symbol and colour** (brackets, diamond, double chevron), drawn in screen space over the model, never scaled away by distance. Locked targets get the cyan diamond. |
| **Distance-sized pointers** | client | Off-screen enemies get an arrow on the screen edge, sized by distance (closer = bigger). Priority targets always get one (own style + HP bar). Trash pointers are capped to the **nearest N** (prototype 20); the nearest-N set is sorted by `(distance, id)` so it doesn't flicker on ties. |
| **Elite HP bars** | client | Always on (TAKOAI-148's choice) above every elite and priority target, and on their pointer. Sim provides `hp` / `max_hp`. |
| **Edge glow for dense threats** | client | The prototype's suggestion, new: bin every off-screen threat into ~24 sectors around the screen edge, weight each by `1 / distance²` (trash) or a fixed boost (shooters winding up), and draw a soft red gradient whose strength per sector is that sum (one UI material, one draw). It replaces per-trash arrows beyond the nearest N, or all trash arrows if it reads better; a setting picks. |

The edge glow and the nearest-N cap are tuning constants Wei can ask for
by name, like the prototype's.

## 4. Enemy density curve

- A **`DensityProfile`** is part of the launch config and of `SpaceState`
  (so identical on every peer and rolled back): `max_alive`, spawn rate
  (enemies/s), pack size range, `FRONT_SHARE`, `FLANK_RANGE`, share of
  shooters, elite share, number of priority targets, ramp-in time.
- **Within a mission** the director ramps `max_alive` from a fraction up to
  the profile's value over the ramp-in time, then holds; packs come in
  pulses (the 2D director's pack pulse) so the stream has rhythm.
- **Across missions** the profile is picked by a **density tier** 1–5.
  Placeholder numbers, to be replaced by design (OPEN_QUESTIONS "Early-game
  density curve"):

| tier | max alive | priority targets | elites | meant for |
|---|---:|---:|---|---|
| 1 | 30 | 1 | none | first missions |
| 2 | 80 | 1 | rare | early |
| 3 | 150 | 1–2 | some | early-mid |
| 4 | 300 | 2 | regular | mid-late (prototype default) |
| 5 | 500 | 2 | regular | late (prototype max) |

- **Where the tier comes from** is open (§ 8 Q5): story progress, Threat
  (TAKOAI-124, not built), the star system, or a mix. Default: the Command
  Console shows a tier picker (like the mission picker) and the save
  remembers the last choice; the source can change later without touching
  the sim.
- **Multiplayer:** default `max_alive` × (1 + 0.25 × (players − 1)),
  capped at 500, so 4 players at tier 5 stay inside the performance budget
  (§ 8 Q5).
- **Cost scales with `max_alive`**, so tier 1 is far cheaper than the gate;
  the benchmark (§ 1.8) runs at tier 5 × 4 players, the worst case.

## 5. Integration points

### 5.1 Galaxy and skybox (TAKOAI-150)

- TAKOAI-150 builds the galaxy (seed + position → stars) and a cubemap
  skybox, first inside `proto_flight`. The real battle takes it unchanged:
  `MissionConfig` gains `galaxy_seed` and `position` (client-side data,
  **not** sim input; the sky never affects gameplay, so it doesn't need to
  match bit for bit, though it will).
- The cubemap is built on the **transition screen** (budget < 1 s on M2)
  and set as the battle camera's `Skybox`. The 2D `sky.rs` nebula stays for
  the Carrier, Title and Result.
- The void fissure and any nearby sun or planet are real 3D objects; Art's
  mood for them comes from TAKOAI-152.

### 5.2 Mission load on the transition screen

`loading.rs` already loads the battle's images, then enters Battle. It gets
stages, each a slice of the progress bar:

1. glTF models for the mission's roster and the ship (by content ID,
   § 6), placeholders for anything missing;
2. galaxy stars + cubemap;
3. `SpaceState` creation from the `MissionConfig` (seed, loadouts, kind,
   goal, density, fissure positions);
4. **shader warm-up:** spawn one of each material off-screen for one frame,
   so the first missile, explosion or elite doesn't hitch on a pipeline
   compile;
5. then Battle. An error goes to the existing "Back to Carrier" path.

### 5.3 Carrier → mission → result loop

Unchanged in shape: Command Console (mission, ship, and the new tier) →
briefing → `MissionRequest` → Loading → **Battle (3D)** → Result → Carrier
(`record_mission_return`). The battle scene owns a `Camera3d` and despawns
it on exit; the Carrier keeps its 2D camera. Until cutover, `--battle 3d`
(and a Settings toggle for Wei's playtests) picks the 3D battle; the 2D one
stays the default.

## 6. The 3D asset pipeline

- **Loading:** `.glb` files become content-pack assets with stable IDs
  (`core.battle.model.<name>`), through the existing content pipeline (it
  copies and hashes the file; glTF isn't zstd-bundled until patching needs
  it). The client loads them with Bevy's glTF loader from the processed
  path the manifest names; code refers only to IDs.
- **Placeholders:** a registry maps every model ID to a primitive (the
  prototype's cones, spheres, rings, flat colours) used whenever the ID has
  no shipped model, so every milestone plays without Art and a model drops
  in with no code change. `mech.glb` from `design/art/battleship-mech-3d/`
  is imported as the first ship model (M3).
- **Rendering 500 enemies:** one mesh + one material per role, so Bevy's
  automatic batching instances them (the prototype held ~240–320 fps at 500
  on the M2). Trash is unskinned; any motion is a rigid animation or a
  shader wobble.
- **What Art delivers** (agreed in TAKOAI-164; now in
  design/ART_GUIDELINES.md § 3D models (battle)):

| item | contract (proposed) |
|---|---|
| format | glTF binary `.glb`, one model per file, Blender's stock exporter |
| scale | 1 unit = 1 m; the model fits the sim's hit sphere within ±20% (table below) |
| orientation | +Y up; the model's front faces glTF +Z (Blender's front, −Y, with the stock exporter); the client turns it to face its flight direction |
| pivot | the centre of the hit sphere (not the feet), so position = sim position |
| materials | the existing names `primary`, `secondary`, `accent`, `glow` (glow is emissive, for bloom); grayscale mechs tinted by the client per player |
| animation clip names | ship: `idle`, `fly`, `dash`, `fire`, `hit`, `down`; elites / roles: `idle`, `move`, `windup`, `attack`, `death`; trash: none required (rigid) |
| budgets | trash ≤ 1.5 k triangles, unskinned, 1 material; roles and elites ≤ 8 k; Guardian ≤ 40 k; ship ≤ 30 k skinned |

| model | hit radius (prototype) | approx. size |
|---|---:|---|
| ship (mech, `MECH_SCALE` 0.5) | ~1.5 m | ~3 m |
| trash / Swarmer, shooter / Spitter | 1.3 m | ~2.6 m |
| elite (any role) | 2.2 m | ~4.4 m |
| Hunter | 3.5 m | ~7 m |
| Warden (gold ring) | 8 m | ~16 m |
| Guardian | to be set in M6 | ~30–40 m |

- Characters (the Oni cats) and the Carrier are out of this plan: the
  Carrier stays 2.5D sprites until its own issue.

## 7. Milestones

Each milestone is one issue and one PR, mergeable and verifiable on its own;
the 2D battle keeps working until M10. Sizes: **S** ≈ 1 run, **M** ≈ 2–3
runs, **L** ≈ 4+ runs. Every milestone that touches the sim ends with:
`cargo test`, clippy, fmt, **SyncTest `--battle 3d --players 4` with 0
mismatches** and the `--inject-desync` negative control caught.

| # | Milestone | Acceptance criteria | Size | Depends on | Engineer | Art |
|---|---|---|---|---|---|---|
| M1 | **3D sim core + one enemy + missiles and burst under rollback** | `sim::space` with `FxVec3`, finer trig table, `SpaceState`, ship flight (WASD, up/down, absolute aim, dash, boundary), Swarmer-trash (chase, contact damage, one-hit), front + flank spawner at a fixed count, missile batches with spread targeting + splash, burst, grid broad phase, kills; `NetInput` extended; `--battle 3d` client scene with placeholder primitives, chase camera, crosshair and lock-cone ring; SyncTest 4 players 2 min 0 mismatches; **sim benchmark** p99 ≤ 1 ms at 500 enemies / 4 players; determinism gate runs the 3D battle too | L | this plan | all | — |
| M2 | **Playable loop** | Spitter-shooter + enemy shots; hull, shield, down; mission fail when every ship is down; `MissionGoal` with the first goal type (§ 8 Q4); Guardian-free "Elimination 3D"; Command Console → Loading → 3D battle → Result → Carrier with the Settings / flag toggle; events → existing FX dedupe; p2p 2-peer run 0 desyncs | M | M1, Q4 default | all | — |
| M3 | **Readability + HUD + models by content ID** | priority markers, distance-sized pointers capped to nearest N, always-on HP bars (on-screen + pointer), fissure pointer, edge glow (+ setting), hull / cooldown / goal HUD, damage numbers, burst rings and splash FX, FX strips as billboards; `.glb` assets in the content pipeline with stable IDs, placeholder registry, `mech.glb` imported as the ship | M | M2 | all code | review the in-game look of `mech.glb`; no new deliverable |
| M4 | **Density curve + scale proof** | `DensityProfile`, tiers 1–5 (placeholder table), in-mission ramp + pulses, recycling, tier picker at the Command Console; multiplayer scaling; benchmark at tier 5 × 4 players within budget; `ci/p2p-soak.sh` 4 peers 5 min at tier 5, 0 desyncs | M | M2 | all | — |
| M5 | **Roles + elites in 3D** | Lancer, Bloater, Brood, Warden in 3D with their telegraphs; Hunter and gold-ring Warden from the prototype if Q6 keeps them; elites with all seven affixes in 3D; priority-target rules; SyncTest fleet exercises every role and affix | L | M3, Q6 | all code | 3D models for each role + elite aura (glTF to § 6 contract) — can land any time after M3; placeholders until then |
| M6 | **Guardian Hunt in 3D** | Guardian with phase 1/2 and the 3D ring shape from Q7, charge, summons, boss bar, banners, death loot burst + outro; Guardian Hunt as a goal | M | M5, Q7 | all code | Guardian model with `windup` / `attack` / phase-2 pose clips |
| M7 | **Build: modules, Workshop, loot in 3D** | modules mapped onto missiles / burst / dash / lock cone per Q2; Workshop upgrades and Combat Simulator applied; hull identity per Q1; trash credits tally + elite / priority pickups with magnet and beams; module drops per Q9; Berth card shows the 3D effects; escrow on failure unchanged | L | M5, Q1, Q2, Q9 | all code | loot / pickup models or billboards, rarity beams (2D studies already exist under `design/art/loot`) |
| M8 | **Galaxy skybox + loading** | TAKOAI-150's cubemap built on the transition screen from the mission's galaxy seed + position; loading stages (§ 5.2) with shader warm-up; no first-shot hitch in a 300-enemy capture | S | M2, TAKOAI-150 | all | sky mood from TAKOAI-152 (already in progress) |
| M9 | **Art pass** | every role, elite, Guardian, ship and pickup uses Art's model; animation clips driven from sim state (`windup`, `dash`, `down`, ...); no per-model code tweaks (ART_GUIDELINES § Who fixes art) | M | M5–M7 | importing + clip hookup | **owns all models and animations** |
| M10 | **Cutover** | 3D battle is the default and only battle; 2D `SimState`, 2D render / HUD code and `target_x/y` removed; `crates/proto_flight` deleted; save migration if any field changed; ARCHITECTURE.md rewritten for the 3D battle; determinism gate and soak only on 3D | M | M7, Wei's go-ahead | all | — |

M8 can run any time after M2 (in parallel with M3–M7). Art's model work
(M5–M9 Art column) runs in parallel with the code from M3 on; no code
milestone waits on a model.

## 8. Risks and open questions

### Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Rollback cost at 500 enemies × 4 players with ~400 missiles | stutter in multiplayer | grid broad phase, ID-sorted `Vec`s, the M1 benchmark gate, tier-5 soak in M4; fallbacks in § 1.8 |
| Fixed-point overflow or rounding in 3D | desync or wrong physics far from origin | mission boundary keeps coordinates < 2²²; `i64`/`i128` intermediates; unit tests at the boundary; SyncTest catches the rest |
| Aim latency from `input_delay` | mouse look feels sluggish | camera and crosshair from local aim (§ 1.7); tune `input_delay` |
| Mispredicted missiles under rollback (a peer's batch appears late) | missiles pop in or vanish | normal GGRS behaviour; events deduped; at 2 batches/s the window is small |
| Readability in 3D with 4 players and 500 enemies | can't tell where danger is | § 3 systems, nearest-N cap, edge glow, all tunable by name; playtest each milestone |
| 3D model budget and timing | grey boxes for a long time | placeholders by content ID (§ 6); models land per role, independently |
| Shader compile hitches on first use | a freeze on the first missile / explosion | warm-up on the transition screen (§ 5.2) |
| Design built for 2D (dodging pillar, Guardian gaps, kill targets, per-kill loot) | systems that don't fit 3D | § 2 marks each; questions below |
| Motion sickness / disorientation in free flight | players drop out | pitch clamp, no roll (prototype), camera lag tuning; corridor option (Q10) |
| Running two battles until cutover | double maintenance | 2D frozen (bug fixes only) from M1; cutover as soon as M7 is accepted |

### Decisions

Wei approved the plan on 2026-12-27 and **accepted all 11 defaults below
as decisions**: 1 shared prototype kit until M7; 2 the § 2 module mapping
in M7; 3 the main gun choice retired (saved value kept, ignored); 4 first
goal "Destroy the priority targets (N)", Guardian Hunt = "Destroy the
Guardian"; 5 tier 1–5 picker, placeholder table, +25% per extra player,
capped at 500; 6 Hunter and gold-ring Warden as two new roles in M5; 7
Guardian ring = sphere shell with two gap cones; 8 the 2D down rule; 9
trash credits as a tally, pickups for elites / priority / Guardian, chaff
module chance 0 until design gives a 3D table; 10 free flight inside the
boundary, no corridor; 11 the order as written, **2D battle frozen from M1**
(bug fixes only, it keeps working) and removed at M10 once M7 is accepted.
The original questions and defaults stay below for the record.

### Open questions for Wei (answered: all defaults accepted)

Each has the default the plan builds with until answered. None blocks M1.

1. **Hull identity.** Do Kite and Bulwark share one kit (missiles, burst,
   dash) and differ by stats and modules, or does each keep its own skills
   (Kite: Afterburn dash + a forward Scatter blast on right mouse;
   Bulwark: Bastion shield on Shift + Shockwave as its burst)? The second
   matches the existing Q/W modules 1:1. _Default: shared prototype kit
   until M7._
2. **Modules onto missiles / burst / dash** (OPEN_QUESTIONS "Components and
   skills on missiles and burst"). § 2 proposes a mapping. _Default: that
   mapping in M7._
3. **Retire the semi-auto / heavy main gun choice?** _Default: retired;
   the saved choice is kept and ignored._
4. **First 3D mission goal** (OPEN_QUESTIONS "Mission goal types").
   _Default: "Destroy the priority targets (N)" with trash as pressure; N
   from the density tier (1–2). Guardian Hunt = "Destroy the Guardian"._
5. **Density source and multiplayer scaling** (OPEN_QUESTIONS "Early-game
   density curve"). _Default: a tier 1–5 picker at the Command Console,
   placeholder table in § 4, +25% per extra player, capped at 500._
6. **The prototype's Hunter and gold-ring Warden:** new roles beside the
   existing roster, or folded into it? _Default: two new roles in M5; the
   2D Warden keeps its shield behaviour._
7. **Guardian's ring attack in 3D:** a disc you fly over/under, or a sphere
   shell with gap cones? _Default: sphere shell with two gap cones._
8. **Ship down:** keep the 2D rule (hull 0 = down for the rest of the
   mission; fail when every ship is down) or the prototype's free respawn?
   _Default: the 2D rule._
9. **Loot at high density:** trash credits as a tally instead of pickups,
   and module drop chances per kill rebalanced for hundreds of kills?
   _Default: tally for trash, pickups for elites / priority / Guardian;
   chaff module chance set to 0 until design gives a 3D table._
10. **Free flight or corridor?** The prototype's captures read better in
    corridor mode, but Wei's sessions used free flight. _Default: free
    flight inside the mission boundary; corridor not built._
11. **Approve the order and the cutover point:** 2D frozen from M1, removed
    at M10 once M7 is accepted?
