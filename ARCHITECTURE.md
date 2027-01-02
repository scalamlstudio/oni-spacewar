# Architecture

_Code structure only — see `design/CONCEPT.md` and `design/DESIGN.md` for what the game is/plays like._

The game is a Rust/Bevy Cargo workspace. The earlier LÖVE2D/Lua prototype
(`src/`, `love.sh`) and the TAKOAI-18 netcode spike (`spike/bevy-netcode/`)
were removed in TAKOAI-24; both remain in git history (the spike's final state
is commit `b92126c`, its results are recorded on TAKOAI-18).

| path | what | status |
|---|---|---|
| `Cargo.toml`, `crates/` | Rust/Bevy workspace | foundation (TAKOAI-26) + Elimination mission (TAKOAI-41) |
| `assets/` | source and shipped content packs | modular content-patch foundation (TAKOAI-30) |
| `.github/workflows/`, `ci/` | CI and checks: `ci/check.sh` (the default run, ≤ 30 s), `ci/full-check.sh` (opt-in), determinism gate, local P2P soak script | see `TESTING.md`, § Verifying determinism, § Netcode |
| `design/` | design docs, art guidelines and concept art | source of truth for gameplay and art direction |
| `crates/proto_flight/` | THROWAWAY 3D space-flight battle prototype (TAKOAI-146) | isolated experiment; see § Prototypes |
| `crates/galaxy/` | procedural universe (20 galaxies × 40 systems, TAKOAI-155/196) + galaxy (TAKOAI-150) + `Atlas` query API and stable `SystemId`s (TAKOAI-196) + generated `System` records (TAKOAI-197) + the player's `StarChart` (TAKOAI-200) + zoom-in images and their cache (TAKOAI-199) + per-mission skybox build | see § Procedural galaxy |

## Rust workspace

```
Cargo.toml            workspace; exact version pins live in [workspace.dependencies]
crates/
  sim/                package `oni-sim`, lib `sim` — deterministic mission simulation, NO Bevy
    src/lib.rs          crate docs + determinism rules
    src/state.rs        SimState (all rolled-back state), step() and its phases
    src/event.rs        SimEvent: hits, kills, ship damage, Bloater bursts, shots, skills, pickups, mission end (last step only; client feedback)
    src/entity.rs       plain-data entities: Ship (+ ShipKind, Loadout, ShipSheet, ShipStats), Enemy (+ EnemyKind: Swarmer, Spitter, Lancer, Bloater, Brood, Warden, Guardian; Elite + Affix, elite_name; Boss + BossAttack cycles), Blast, Patch, Projectile, Pickup, Fissure
    src/module.rs       ship modules (TAKOAI-122): Socket, Module (the catalogue: socket, hull, unique, stable id, name, description), Modules (what is in each socket, `validated` per hull), SkillParams (what the fitted modules change, as numbers)
    src/mission.rs      mission bookkeeping: MissionKind (Elimination / Guardian Hunt), spawn-director (pack pulse) timer, roles introduced, kills and kill target (`kill_target_for`), MissionStage (Kills → Guardian → Outro), loot totals, MissionStatus/MissionOutcome
    src/tuning.rs       Demo Spec numbers (design/READINESS.md) + unit conversion (px/s -> sub-px/tick)
    src/collision.rs    integer circle overlap + separation
    src/fixed.rs        fixed-point: SUB (1 px = 256), FxVec2 (+ scale_to), mul_q16
    src/trig.rs         integer sin/cos from a committed Q16 table (from the spike)
    src/rng.rs          SimRng, seeded xorshift64* (part of SimState)
    src/input.rs        NetInput: u16 buttons (WASD, fire, skills 1/2/3/4; 3D: up/down, dash, burst) + cursor (2D) + absolute aim yaw/pitch (3D), exchanged per tick
    src/space/          the 3D battle sim (design/BATTLE_3D_PLAN.md, M1–M5), beside the 2D one until cutover; see § 3D battle simulation
      mod.rs              SpaceState (all rolled-back 3D state), step() phases, ships / the roster (SpaceEnemyKind: Swarmer, Spitter, Lancer, Bloater, Brood, Warden, Hunter, GoldWarden) / missiles / enemy shots / burst / density director with role + elite packs, SpaceMission + goal, pick_batch targeting, scripted_inputs
      roles.rs            M5 roles + elites: role / affix tuning, SpaceElite, Blast, ScorchPatch, Birth; Lancer charge, Brood release, Warden / Warding shields, affix steps, blasts + burning spheres, death effects, the roster fleet
      density.rs          M4 density curve: DensityProfile (cap, ramp, spawn rate, pack size, front share, flank range, shooter / elite share, priority targets), TIER_PROFILES 1–5, multiplayer scaling, Director state
      fx3.rs              FxVec3 (i32 sub-units, SUB_M = 1024 per metre), unit helpers (m, dm, mps, rate256), integer swept test
      trig3.rs            finer integer sin/cos: committed 4 096-entry Q16 quarter wave, 65 536 steps per turn
      grid.rs             uniform-grid broad phase (16 m cells), rebuilt every step, deterministic queries
      tests.rs            determinism / replay, targeting, splash, burst, contact, recycle, flight + boundary tests
    src/bin/space_bench.rs  headless 3D sim benchmark at tiers 1 / 3 / 5 and a fixed 500 × 1 / 4 players (p50/p99/max step, save + hash cost); `--gate` fails over 1 ms p99
  proto_flight/       THROWAWAY binary (TAKOAI-146), not part of the game; see § Prototypes
    src/sky.rs          galaxy skybox: builds the cubemap at the player's position in a galaxy (uploaded via `oni-starmap`); G = position, J = galaxy, B = background stars
    src/fissure.rs      3D void fissure (TAKOAI-154/160): ribbon sheets under one scaled tear node, expanding rings, mood params, haze/debris, orbit camera
    shaders/            fissure.wgsl (ragged rim, seam, portal cubemap), fissure_lens.wgsl (screen-space bending)
    fissure.params      example params file for Art (`--fissure-params`, T reloads)
  galaxy/             package `oni-galaxy`, lib `galaxy` — procedural universe + galaxies + atlas + system records + star chart + zoom-in images (TAKOAI-150/155/196/197/199/200), NO Bevy; see § Procedural galaxy
    src/universe.rs     universe layer: cosmic web (nodes, filaments), GalaxyId / GalaxyRecord, satellites, face-on looks, outside views
    src/presets.rs      GalaxyType (barred/unbarred spiral, S0, E, Irr, dE, dIrr) → GalaxyParams ranges
    src/mood.rs         per-galaxy sky moods (TAKOAI-152 palettes)
    src/notable.rs      40 notable star systems per galaxy, picked from the generated population
    src/atlas.rs        Atlas: SystemId, lazy per-galaxy systems, designations, home, search / nearest / visible_from / sky, system(id) records
    src/system.rs       System records (TAKOAI-197): physics, planets, belts, stations, traits, names; per-group RNG streams; validate()
    src/chart.rs        StarChart (TAKOAI-200, plan G4): the player's current system, observation levels, visited, links; generated starter links; validate / normalize; byte-stable serde
    src/wormhole.rs     the wormhole network (TAKOAI-205, plan G8): can_open / open with Refusal (already linked, not observed, out of range, can't afford), reach per engine tier, cost, route (Dijkstra: hops, then millparsecs, then SystemId sequence), travel
    src/model.rs        star kinds (spectral mix, magnitudes, temperatures), GalaxyParams (tuning), density model, dust, clumps
    src/catalog.rs      per-sector star generation, StarId / Star / Lore, clusters, box and sky queries
    src/sky.rs          skybox build: notable systems with halos, background stars, diffuse glow, other galaxies by LOD (point / glow + stylised points / full with the neighbour's systems, TAKOAI-198), mood → cubemap; panorama export
    src/map.rs          top-down galaxy map (with notable systems) and universe map renders
    src/rng.rs          splitmix64 hash + RNG, Poisson
    src/bin/galaxy_tool.rs  universe map / galaxy map / sky panorama / systems CSV / build-time bench
    tests/galaxy_tests/     one test binary: distribution, universe, atlas (golden ids), system (golden records, validity, rules), chart (levels, links, byte-stable JSON)
    tests/distribution.rs   same seed, seamless sectors, spectral mix, radial + vertical profiles, band
    tests/universe.rs       determinism, type mix, clustering (Clark–Evans, ξ), N notable systems following the density, sky scene
    tests/galaxy_tests/lod.rs  far-galaxy LOD rule, stylised points, near-galaxy systems, a 64² sky from a system (TAKOAI-198)
  starmap/            package `oni-starmap`, lib `starmap` — star system views in Bevy (TAKOAI-198, plan G3); presentation only; see § Battle sky
    src/lib.rs          atlas() / home() / home_chart() / by_designation, build_sky (cube + f16 pack + sun, any thread), MissionSky (request → AsyncComputeTaskPool task → ready), StarmapPlugin (attaches Skybox + sun to the SkyCamera, turns the SunLight)
    src/sky.rs          cubemap upload (moved from proto_flight): TO_GALAXY, SKY_BRIGHTNESS, sky_params, pack_faces / cube_image, galactic ↔ world directions
    src/sun.rs          the system's star as the sun: Sun (direction per SystemId, colour, stylised disc size), disc + glow billboard that follow the camera, SkyCamera / SunLight markers
    tests/starmap.rs    64² build, sun rules over the home galaxy, request → attach in a headless app; full-size timing (#[ignore])
    src/viewer.rs       star_viewer's data side (TAKOAI-202, plan G6): attribute lines tagged with the observation level that reveals them (system_lines / galaxy_lines / visible), sidebar Filters → galaxy::Filter, scratch StarChart file (save_chart / load_chart), GalaxyMap / UniverseMap (centre images with dots and rings, pick a dot from a pixel)
    src/telescope.rs    the telescope's rules (TAKOAI-203, plan G7): Target, range_cap / can_observe / observe (one level per Observe, range caps, only up), sky_objects (visible_from + systems of galaxies at level 2), filtered (filters never match below the revealing level), label_text per level, View (yaw/pitch/FOV → px, as Bevy's camera), pick (system within PICK_RADIUS_PX, else galaxy ellipse), labels (brightest first, no overlaps, limit follows zoom)
    src/telescope_view.rs  TelescopePlugin: OpenTelescope / CloseTelescope / TelescopeCommand / TelescopeObserved messages, TelescopeChart, its own sky + UI cameras (order 100/101, layer 29), modal input (PreUpdate, then clears keyboard/mouse), sky build or MissionSky reuse, observe timer + progress ring, side panel, filter bar, zoom-in pop-out
    src/bin/star_viewer.rs  the star viewer tool: galaxies + filtered systems sidebar, Universe / Galaxy / Zoom centre, Sky = the telescope on the scratch chart, attribute panel with level 0–3 and reveal-all, scratch chart bar, --offscreen still, --telescope-board; see TESTING.md § Star viewer
    tests/viewer.rs     level reveal (no leaks, levels only add), filters against the records, chart file round trip, map picking (small maps, ~0.2 s)
    tests/telescope.rs  projection round trip, pick at a fixed camera (system, galaxy ellipse, filtered out), declutter (no overlaps, brightest and pinned first), limit follows zoom, range caps and level rules, filter leaks (~0.1 s)
  content/            package `oni-content`, lib `content` — content manifests, stable IDs, patch diffing
    src/lib.rs          manifest types, hash validation, stable-ID resolution, manifest diff
    tests/asset_crop.rs crop check: no opaque pixel of a cut-out under assets/source/core/ touches its canvas edge
    tests/character_frames.rs  8-direction frame contract (canvas, feet baseline, visible height, margin) + processed == source
    tests/carrier_tiles.rs     Revision 3 carrier art: batch A IDs resolve, tiles are one cell, mask-picked walls join seamlessly
    (the 3D model contract tests moved to `crates/models`, TAKOAI-191)
    src/bin/content_pipeline.rs        source -> processed asset + zstd bundle + manifest; copies Art's 3D models into crates/models (from its catalogue)
    src/bin/content_manifest_diff.rs   compare manifests and list packs/assets a patch needs
    src/cutouts.rs                     background keying, sheet slicing, single-sprite crop, row-of-items cutout (extract_row_items, or at given columns: extract_row_items_at), resize
    src/bin/sprite_sheet_cutouts.rs    expression sheets -> portraits
    src/bin/demo_art_import.rs         design/art/demo (+ demo-v2 battle art and backdrops, Art's battle feedback strips incl. the Spitter wind-up and aim line) -> battle / title / result / icon / fx sources
    src/bin/enemy_art_import.rs        design/art/enemies (TAKOAI-114 Lancer / Bloater / Brood / Warden / Fissure Guardian and elite affix / effect source sheets) -> battle/enemy, battle/pose, battle/fx, battle/elite sources
    src/bin/carrier_tile_import.rs     design/art/carrier-furniture catalogues (batches A/B, patches, hull edge, berth floor) -> carrier/tile, carrier/item, carrier/berth, scaffold, front marker sources
    hull-wall/build-hull-wall-extra.py every reachable hull-edge case Art's catalogue lacks, drawn by Art's generator -> hull-wall/extra-v1/ (PNGs + catalogue)
  models/             package `oni-models` — the battle 3D models, apart from the game (TAKOAI-191); see § Models crate
    catalogue.toml      one entry per model: content ID, file, Art source, display name, category, sub-category, hit radius, clips, contract class, tint; the categories (data only)
    assets/*.glb        the shipped models: Art's files from design/art/, byte for byte (content-pipeline copies them)
    src/lib.rs          model IDs (`ids`), clip names, asset dir / `models://` path / bytes by ID (`shipped`, `asset_path`, `read`)
    src/catalogue.rs    catalogue.toml parser (toml_edit) + validation; compiled in (`catalogue()`)
    src/glb.rs          small .glb reader: JSON/BIN chunks, clip index, node transforms / scene worlds, positions, typed accessors, triangles, `stats`
    src/contract.rs     ART_GUIDELINES § 3D models checks (mech: single mesh or rigid parts; void trash / role / aura) -> Report (shared by the tests and the gallery)
    src/placeholder.rs  feature `bevy`: placeholder registry (primitive per ID), MODEL_FACING, PLAYER_TINTS + `tinted`, `models://` asset source
    src/bin/gallery.rs  feature `bevy`: the model gallery (categories sidebar, turntable, clips, info panel, tint, line-up, `--offscreen` still)
    tests/contract.rs   contract (with KNOWN), byte-for-byte vs design/art, catalogue clips vs files, game IDs / files vs catalogue
    tests/mech_contract.rs  mech contract on both layouts: synthetic rigid-part glTF built in code (pass + failure cases), Art's drafts via ONI_MECH_GLB
  client/             package `oni-client`, bin `oni-spacewar` — everything else
    src/main.rs         CLI (synctest / p2p modes), app + GGRS session setup, ICE (STUN/TURN) config
    src/art.rs          ContentImages: shipped images and fonts by stable content ID (manifest -> processed file), cached; linear sampler + CPU mip chain
    src/flow.rs         first-playable scene state machine, Title / Result UI, --autoplay QA driver: Title → Carrier → Loading → Battle → Result
    src/loading.rs      mission transition screen (GameScreen::Loading): mission name, progress bar, a tip; loads the battle's images and (3D, stage 2) builds the system's sky off-thread, then Battle; error + Back to Carrier
    src/telescope.rs    F8 debug key (Title / Carrier) opens starmap's telescope at the save's current system; observations, tunnels (and their cost) and travel are written into the save and stored (TAKOAI-203, TAKOAI-205); EngineTier (--engine-tier)
    src/tips.rs         TIPS (transition-screen tip list) + TipDeck (random pick, no back-to-back repeat)
    src/layout.rs       carrier interior Revision 3 rules, no Bevy, no clock: rooms (Small / Large shells) → derived tiles, walls, doorways + clearance; item catalogue; construction sites (`tick(ms)`); can_place_room / can_remove_room / can_place / can_move / can_remove with the spec's reasons; reachability, crew posts, walkable rects, validation, refunds; click-to-move pathing (A*)
    src/carrier.rs      Carrier scene (Revision 3): draws the rooms' tiles and the items by layer, construction sites with progress bars, click-to-move / hold-to-drag + 8-direction WASD walking, crew at their posts, stations as hotspots, berths with their ships (Berth → that ship's loadout; Command Console → mission screen → briefing → launch), camera / zoom, Workshop upgrades panel, Build mode (B: Rooms / Stations / Furniture / Decor, Move, Remove; builder UI kit), clickable panels
    src/workshop.rs     Workshop rules: upgrade costs / levels / buy(), and Build mode's wallet side: build_room / build_item (pay up front) / remove_room / remove_item (full refund)
    src/save.rs         versioned JSON save data in the OS data directory (override: ONI_SAVE_DIR) + migration
    src/modules.rs      ship-module inventory outside missions (TAKOAI-122): ModuleItem, Fitted (item per socket in `save::Equipment`), starter set, fit / choices / normalize, `sim_modules` for launch
    src/settings.rs     player settings (settings.json beside the save, not in it), the Settings screen and gear button, carrier floor / wall colour presets + contrast check, CarrierPalette (recoloured tile images)
    src/codex.rs        the Codex (from the Sample Analyzer station, or Settings): content browser built from `core.codex` (assets/source/core/codex.json) — category tabs, scrolling thumbnail grid, detail panel; stats read from the catalogue / sim tuning; `discovered` hook
    src/mission.rs      typed client mission config/result handoff into `sim::SimState`; reward rules (survives_failure)
    src/rollback.rs     SimWorld resource, rollback/checksum registration, GgrsSchedule (+ hands each step's events to fx::BattleEvents); SpaceWorld + SpaceRollbackPlugin for the 3D battle (events to fx::SpaceEvents)
    src/space.rs        3D battle client (`--battle 3d`, M1–M3): mouse-look / keyboard / bot / `--autopilot` → NetInput with absolute aim, the autoplay pilot, the 3D view built while a SpaceWorld exists (models by content ID via `models`, the ship's mech per player (`models::ShipMechs`; placeholder cone + nose marker when no model ships) with its clips driven from ship state (`next_ship_clip`: down / hit / dash / fire one-shots, else fly / idle, crossfaded) and per-player `primary` tint, shots, fissure, chase camera at the sim's virtual eye (`--chase M` moves it for captures, negative = front view), gizmo crosshair + lock-cone ring + lock diamonds, end banners, FX from fx::SpaceEvents: Art's strips as camera-facing billboards, splash spheres, burst rings; `--shots` capture from `--shots-from S`, `--hit-spheres` debug overlay, `--reckless` capture pilot that goes down; view-only capture knobs (TAKOAI-169): `--cam-yaw DEG` orbits the chase camera about the ship, `--frame-all` frames every ship, `--clean` hides enemies / shots / FX / HUD, `--clip-tour` plays fly / dash / fire / hit / down at half speed with a held last pose and a clip label (`clip_tour_at`); `--fps` (TAKOAI-171) shows an FPS / frame-time counter for real-time captures)
    src/space_roles.rs  3D role telegraphs + elite labels (M5): Lancer charge line, Bloater blast sphere, Brood pulse, Warden shield sphere + tethers, Warding shimmer, Blink mark, burning spheres, chill ring (world-space gizmos); elite name + affix labels
    src/space_hud.rs    3D battle readability + HUD (M3, plan § 3): per-type priority markers (Hunter brackets, gold-ring Warden double chevron, elite crown), distance-sized off-screen pointers (trash capped to the nearest N by `(distance, id)`), always-on HP bars on screen and on pointers, fissure pointer, edge glow (24 sectors, 1/d² + wind-up boost; Settings picks glow vs arrows), goal line + hull / missile / burst / dash bars, damage numbers; every size and cap a named const
    src/models.rs       3D models by stable content ID (`core.battle.model.<name>`, plan § 6), asked of `oni_models` by ID only: shipped `.glb` loaded from `models://` with Bevy's glTF loader as-is, else `oni_models`' placeholder primitive; Mech / ShipMechs (per-player mech pick)
    src/fx.rs           battle hit / kill feedback from sim events: EventLog<E> (dedupe by frame + key; BattleEvents for 2D, SpaceEvents for 3D), hit flash, Art's spark / burst / impact strips and the role death / Bloater explosion key poses, damage numbers, screen shake, render-only hit-stop, full-screen flash (Guardian phase change / death)
    src/audio.rs        placeholder CC0 battle sound: effects from sim events (2D `SimEvent`s and, via SpaceAudioPlugin, 3D `SpaceEvent`s), looping battle music for either battle, volumes from settings
    src/input.rs        mouse + keyboard / bot → NetInput (ReadInputs)
    src/net.rs          matchbox ↔ ggrs socket adapter + latency/loss emulator (from the spike)
    src/stats.rs        rollback / frame-time / desync measurement + report (from the spike)
    src/pacing.rs       frame-pacing profiler (windowed): main / render / swapchain-acquire split + OS-stall probe
    src/render.rs       battle sprites keyed by stable content IDs + gizmo FX, enemy poses (`enemy_pose`), Spitter wind-up telegraph (glow frame + stretched aim line, read from the sim's `Enemy::windup` / `aim`), role telegraphs (Lancer charge line, Bloater warning ring, Warden tether + shield), elites (aura, name / affix label + icons, Warding shimmer, Blink mark, burning patches, loot beam, chilled ship tint), Fissure Guardian (phase poses, ring flash + slot preview, charge line, boss bar, banners), fissure pointers, camera follow, battle HUD (Update, outside rollback)
    src/zoom.rs         mouse-wheel zoom for the local camera (Carrier and battle): 0.5×–2× target, eased, about the cursor; follow offset kept on screen; picking maths (`world_at`)
    src/sky.rs          procedural nebula sky: SkyMaterial (Material2d, `sky.wgsl`) on a quad that follows the camera; one sky behind every scene
```

Dependency direction is one-way for gameplay: `client → sim`, while content
tooling is a sibling crate used only by the client and tools. `client →
models` for the 3D models; `content → models` without its `bevy` feature
(catalogue only), so the content crate stays Bevy-free. `sim` depends only
on `serde`, so it cannot reach assets, the engine, the clock, the renderer or
the network. `client → starmap → galaxy` for the battle sky (view only;
`sim` uses neither).

## Modular content packs

Shipped game content lives under `assets/` and is split into independently
versioned packs. Source art and design exploration remain in `design/art/`,
with binding art rules in `design/ART_GUIDELINES.md`; that tree is never loaded
directly by the game and is not rewritten by the content pipeline. When art is
ready to ship, an import step copies or exports it into
`assets/source/<pack>/...`, then the pipeline writes processed files and
compressed bundles under `assets/packs/<pack>/...`.

```
assets/
  manifest.json                 versioned manifest for every shipped pack
  authoring/...                 generated source sheets + prompts the importers cut (not shipped)
  reference/...                 third-party reference art with its SOURCE and LICENSE (never shipped, never copied)
  source/
    core/...                    editable pack inputs tracked in git
  packs/
    core/
      processed/...             files the client can load by stable asset ID
      bundles/...               compressed patch/download payloads
```

`crates/content` owns the manifest schema and stable-ID lookup. Code must refer
to content as IDs such as `core.ui.hud_status`, not as source or processed file
paths. The first shipped asset is the HUD status text:

```
assets/source/core/ui/hud_status.txt
  -> assets/packs/core/processed/ui/hud_status.txt
  -> assets/packs/core/bundles/ui/hud_status.txt.zst
  -> assets/manifest.json asset id core.ui.hud_status
```

The client loads that processed asset through `ContentManifest::load_text()` and
shows it in the HUD. This proves the path is manifest-driven without putting
asset IO inside rollback.

### Manifest and stable IDs

`assets/manifest.json` is schema-versioned and lists:

- each pack id, semantic-ish pack version, `gameplay_affecting` flag and pack
  content hash;
- each asset's stable ID, kind, source path, processed path, compressed payload
  path, per-asset content hash and `gameplay_affecting` flag;
- the sim/content compatibility version that peers can compare before a
  mission starts.

The pack hash is derived from stable IDs, asset hashes, processed paths,
compressed paths and gameplay-affecting flags. It is not derived from local
filesystem metadata, so two peers with identical content bytes produce the same
manifest identity regardless of checkout path.

### Patch model

Content-only patches update `assets/manifest.json` plus only changed compressed
pack payloads/chunks. `content-manifest-diff OLD NEW` compares two manifests and
prints the packs and stable asset IDs a patch needs, for example:

```sh
cargo run --bin content-manifest-diff -- old_manifest.json assets/manifest.json
```

Code patches ship a new binary and may also ship content packs. A mission lobby
must reject peers unless all players have the same sim binary/protocol version
and the same hashes for every gameplay-affecting pack or asset. Cosmetic-only
packs can differ outside a mission if the client has fallbacks, but any asset or
data table that changes simulation inputs, timing, hitboxes, tuning, spawn
tables, level collision, enemy behaviour or ability rules is
`gameplay_affecting = true` and must match exactly for every peer in the same
rollback session.

`crates/sim` still does not read assets from disk at runtime. If future gameplay
data is content-authored, the client will validate matching manifest hashes in
the lobby and pass a deterministic, already-parsed data value into `SimState`
construction. That value then becomes rolled-back/checksummed state like any
other gameplay input.

### Compression and build-time processing

The target shipped formats are:

- GPU textures: KTX2/Basis Universal, so texture transcodes happen for the
  player's GPU format instead of shipping raw PNGs. Trade-off: slower/offline
  build processing and occasional quality tuning, but much smaller installs and
  less VRAM/upload cost.
- Audio: Ogg Vorbis or Opus for music/voice/ambience, with short latency-critical
  SFX allowed as processed WAV only when profiling shows the decode cost is not
  worth it. Trade-off: compressed audio saves install/update size but adds
  decode work and looping metadata must be tested.
- Pack payloads: zstd-compressed bundles/chunks under `assets/packs/*/bundles`.
  Trade-off: zstd is CPU-cheap and patches well, but the client needs a bundle
  index before random access to large packs.
- Bevy asset processing: use Bevy's asset processor/import settings for
  build-time conversion once the art volume justifies it. The checked-in
  `content-pipeline` is deliberately small: it copies every PNG under
  `assets/source/core/` (stable ID from its path, e.g.
  `battle/ship/kite.png` -> `core.battle.ship.kite`), every TTF font the
  same way (`fonts/russo_one.ttf` -> `core.fonts.russo_one`, kind
  `font/ttf`, licence text next to it), every JSON data file the same way
  (`codex.json` -> `core.codex`, kind `application/json`), every Ogg
  Vorbis sound the same way (`audio/sfx/hit.ogg` -> `core.audio.sfx.hit`,
  kind `audio/ogg`; sources and licences in `audio/CREDITS.md`) plus the
  HUD text, and writes the zstd bundles and manifest. Images ship as PNG for now.
  3D models are not in the content pack since TAKOAI-191: they live in the
  `oni-models` crate (§ Models crate), and the pipeline copies each
  catalogued model's Art source into it.

### Models crate (`crates/models`, TAKOAI-191)

The battle 3D models live apart from the game. `crates/models/catalogue.toml`
lists every model (content ID `core.battle.model.<name>`, `.glb` file, Art
source under `design/art/`, display name, category, sub-category, the sim's
hit radius, clips, contract class, per-player tint) and the categories the
gallery groups them by, in order. It is data only: a model or category is
added there with no code (TESTING.md § Model gallery). Categories today:
Mechs (Default, Slab shield), Characters (planned, TAKOAI-163), Void: swarm
(Swarmer), Void: shooters (Spitter), Void: roles (Lancer, Bloater, Brood,
Warden), Void: priority / bosses (Hunter, Gold-ring Warden), Void: fish-like
and Void: bird-like (planned), Effects (Elite aura), Projectiles (Missile,
Enemy shot: placeholders, no model yet).

- **Files.** The shipped `.glb`s are `crates/models/assets/<file>`, Art's
  files byte for byte. `content-pipeline` copies them from `design/art/`
  (the catalogue's `art`); there is no other copy (the old
  `assets/source/core/battle/model/` and `assets/packs/.../battle/model/`
  are gone, and the manifest has no model entries). The mechs come from
  `design/art/battleship-mech-sd-3d/` (`mech_default.glb` as
  `core.battle.model.mech`, `mech_slab.glb` as `core.battle.model.mech_slab`,
  TAKOAI-178), the void roster from `design/art/void-3d/` (TAKOAI-182).
- **Loading.** The client asks by ID only: `oni_models::asset_path(id)`
  (`models://mech.glb`) and `read(id)` (bytes, for the clip indices).
  `models://` is a Bevy asset source registered before `AssetPlugin`
  (`placeholder::register_asset_source`), rooted at `oni_models::asset_dir()`:
  `$ONI_MODELS_DIR` if set, else the crate's `assets/` (compile-time path;
  there is no packaged build yet). An ID with no `file` (or no asset server,
  in tests) gets its placeholder primitive (`placeholder::placeholder`), so
  a model drops in with no code change.
- **Transform.** The only transform the client applies is the § 6 contract's
  half turn from glTF +Z front to the sim's -Z forward (`MODEL_FACING`),
  plus the per-player tint of a mech's `primary` material
  (`PLAYER_TINTS`, `tinted`). Each player's mech (`models::Mech`: Settings ›
  Battle › Mech, or `--mech default|slab[,...]`, which wins) travels in the
  launch config (`mission::ShipLoadout::mech`) and reaches the view as
  `models::ShipMechs` by player handle; cosmetic, the sim never sees it.
- **Contract** (`oni_models::contract`, tested in `tests/contract.rs`; was
  `content/tests/mech_contract.rs` and `void_contract.rs`). Mech: largest
  extent 2 × hit radius (3 m) ±20%, pivot at the bounds centre within 20% of
  the hit radius, +Z front by the visor and thrusters, the four materials,
  the six ship clips, ≤ 30 k triangles, skinned. A **rigid-part mech**
  (TAKOAI-210; picked when the file has a `backpack_mount` or a mesh named
  after a part) instead needs the shared rig's bones (`root`, `torso`,
  `head`, `arm.L/R`, `leg.L/R`; more allowed), one mesh node per part in
  `MECH_PARTS`, each on its own bone (the nearest bone ancestor, or skinned
  to one joint at ≥ 99%), every mesh on a bone, one `backpack_mount` empty
  under a torso / spine / chest bone with a `backpack` mesh under it; size
  and pivot from every vertex through its node chain in the rest pose
  (single-bone skins: joint world × inverse bind), +Z front by the backpack
  behind the torso (and a `Visor`, if any, on +Z), the four materials used
  by the primitives, clips and triangles as above.
  `tests/mech_contract.rs` checks a synthetic rigid-part glTF built in code
  and, for Art, any file in `ONI_MECH_GLB`
  (`cargo test -p oni-models mech_contract -- --nocapture`). Void: every vertex through
  its node chain; bounding radius about the pivot = hit radius ±20%, bounds
  centre within 20%, `head` (else `glow`) on +Z, trash ≤ 1.5 k triangles /
  1 material / rigid, roles and the aura ≤ 8 k, material names from the
  four, the five role clips. `cargo test -p oni-models -- --nocapture` prints
  the table; failures found at import go in `KNOWN` (Art fixes) and the
  test fails on a new failure or a listed one that no longer fails. `KNOWN`
  is empty (TAKOAI-188): all eleven models pass. A failure goes to Art,
  never into code. The same tests check every shipped file against its
  `design/art/` source byte for byte, the catalogue's clip lists against
  the files, and the game's `ids::ALL` and the `assets/` files against the
  catalogue.
- **Features.** `bevy` (default) adds the placeholder registry, the asset
  source and the `gallery` binary; without it the crate is the catalogue,
  `.glb` reader and contract only, which `content-pipeline` uses. The
  workspace dependency turns default features off; the client asks for
  `bevy`.
- **Gallery.** `cargo run -p oni-models --bin gallery` (TESTING.md § Model
  gallery): no game, no sim; reads the catalogue and the files at startup.

Run the current pipeline after editing pack source files:

```sh
cargo run --bin content-pipeline -- .
```

The pipeline writes processed assets, `.zst` payloads and a validated manifest.
Generated shipped assets are committed because this repo currently has no
external asset CDN; later release automation can upload the bundle directory and
leave only source plus manifest in git if install size becomes a problem.

### Expression portrait cutouts

Expression sprite sheets from `design/art/expressions/*-expression-sheet-v1.png`
are imported with a deterministic Rust tool:

```sh
cargo run --bin sprite-sheet-cutouts -- .
cargo run --bin sprite-sheet-cutouts -- . \
  --extra-sheet-suffix normal-serious-v1 \
  --extra-expressions normal,serious
cargo run --bin content-pipeline -- .
```

The cutout tool samples the flat sheet background from the image border, removes
only border-connected background pixels with a soft alpha edge, finds connected
foreground regions, splits touching poses on the lowest-density vertical seam,
reattaches small floating expression marks to the nearest pose, drops the text
label row, and writes normalized transparent PNGs to
`assets/source/core/portraits/<character>/<expression>.png`. Each character's
nine expressions share a fixed canvas and baseline anchor so swapping portraits
does not jitter.

The expected sheet format is one row of nine poses in this order: Angry, Happy,
Sleepy, Confused, Shocked, Excited, Sad, Surprised, Shy. Sheets need a flat
solid background connected to the border, clear gaps between poses, and no text
labels in the pose area; labels below the ground line are ignored during import.
Additional expression sheets can be imported with `--extra-sheet-suffix` and a
comma-separated `--extra-expressions` list. Extra sheets are extracted with the
same per-character canvas and baseline computed from that character's default
nine-pose sheet. Extra poses that exceed that target layout are scaled down to
fit the established character canvas and baseline; the tool still fails if the
detected pose count differs from the provided expression count.

### Demo art import

The First Playable art set (`design/art/demo/*-v1.png`, with the restyled
battle art from `design/art/demo-v2/` replacing the Swarmer, Spitter, Spitter
shot and loot icons under the same stable IDs, plus the void fissure, and
transparent text-free scene art from `design/art/demo-v3/`) is imported
with:

```sh
cargo run --release --bin demo-art-import -- .
cargo run --release --bin content-pipeline -- .
```

`demo-art-import` keys out each image's flat background (art that already
has a transparent background is only cropped), cuts the icon sheet (5 icons) with the same
sheet slicer as the portraits, scales everything down to its in-game size
(single sprites get a `SPRITE_MARGIN` transparent border after scaling, so
nothing touches the canvas edge) and writes `assets/source/core/{battle,carrier,title,ui/icon}/...`. Restyled
pieces from `design/art/demo-v2/` are rows in its `SPRITES` table. (The
Revision 1 carrier's rooms, doors, corridors, hull floor and build slot were
retired with their `CARRIER_2_5D` rows in TAKOAI-91; the carrier's art now
comes from `carrier-tile-import`, below.) The scene backdrops (`BACKDROPS`) are the transparent demo-v3 title
key art and Result backdrop (`core.title.key_art`, `core.result.backdrop`),
shipped at 2000 × 1160 so they stay crisp up to that window size while the
runtime nebula shader shows through. They follow `design/ART_GUIDELINES.md`:
no painted sky, no in-image text, concept crew only when characters appear, and
composition that leaves calm areas for UI text. The
import also writes `target/demo-art-contact-sheet.png` for a visual check. The
file names and target sizes are tables at the top of the tool; a new art file
means a new table row.

### Enemy role art import

Art's TAKOAI-114 enemy sheets (`design/art/enemies/*-source-v1.png`, see its
`README-v1.md`) are one row of loose key poses on white, not animation
strips. `enemy-art-import` cuts them by what they show, never by equal
widths (`cutouts::extract_row_items`): it keys out the white border
background and every enclosed white patch of at least 6000 px (ring
interiors) while keeping smaller enclosed white (highlights), splits the row
at the widest runs of empty columns, and when two items overlap in columns
(the Lancer's dash smear running into its charge line) splits that group
around its two largest pieces, giving loose particles to the nearer one.
Each item is centred on the README's padded canvas (bodies and effects
256², charge line 512 × 64, tether 256 × 32):

```sh
cargo run --release --bin enemy-art-import -- .
cargo run --release --bin content-pipeline -- .
```

Resting bodies go to `battle/enemy/` (each has a Codex entry); the other
poses (Lancer wind-up / dash, Bloater swelling, Brood wind-up) to
`battle/pose/`; rings, lines, tether, shield, explosion and death bursts to
`battle/fx/`. The Brood's standalone sac is skipped (the client throbs the
wind-up pose instead). The elite sheets (TAKOAI-117) go to `battle/elite/`:
the seven affix icons on 64² canvases, the first ("plain") of Art's three
aura options as the elite ring (the other two stay in `design/` until one
is picked), the burning patch and the teleport mark. The Fissure Guardian
(TAKOAI-118) gives `battle/enemy/fissure_guardian` (phase 1) and
`battle/pose/fissure_guardian_phase2` on 512² canvases, the ring flash
(256²), its charge line (512 × 64) and its 512² death burst. Its sheet is
the one the empty-column split gets wrong (the hollow ring flash has gaps
between its arcs, and its left spike reaches under phase 2's paw), so it is
listed in the tool's `SPLIT_AT` with the source columns to cut at
(`cutouts::extract_row_items_at`: each piece goes to the item its bounding
box's centre falls in). A review contact sheet goes to `$CARGO_TARGET_DIR/enemy-art-contact-sheet.png`.

### Carrier Revision 3 art import

Art batches A (TAKOAI-89) and B (TAKOAI-92) for the room-and-item carrier
are imported with:

```sh
cargo run --release --bin carrier-tile-import -- .
cargo run --release --bin content-pipeline -- .
```

`carrier-tile-import` reads the catalogues in its `CATALOGUES` table, in
order: Art's `design/art/carrier-furniture/batch-a-import-v3.json` and
`batch-b-import-v1.json` (selected file, stable ID, destination, size,
alpha bounds; batch B adds footprint, headroom, anchor, layer and
placement); patch catalogues (`orientation-import-patch-v2.json`,
TAKOAI-99), whose rows each redraw a row an earlier catalogue has (same
ID and canvas, a footprint row keeps footprint, headroom, anchor and
layer; anything else is an error) and replace it; and the hull-edge
catalogues (`outer-wall-import-v1.json`, TAKOAI-101, and the generated
`crates/content/hull-wall/extra-v1/catalogue.json`, rows under
`tiles`). It checks each row (the ID decides the destination, the path
the pipeline derives it from; a catalogue `source` that disagrees is
reported and overridden, as Art's hull rows put their tiles in a
`hull_wall/` folder their IDs don't have; size and alpha bounds must match the file, the
alpha bounds counting the pixels above each batch's own threshold: any
alpha for A, the patches and the hull tiles, above 0.02 for B as Art's inspector does; a batch B canvas
must be its footprint's width × 128, and 96 px tall for a wall piece or
depth × 128 plus a multiple-of-32 headroom otherwise, anchored bottom
centre) and copies the file unchanged: the art is already transparent and
authored at 2×. It ships
`core.carrier.tile.floor.<0..2>`, `core.carrier.tile.wall.<nesw>` (16
masks, digits in n-e-s-w order), `core.carrier.tile.doorway.<ns|ew>`,
`core.carrier.item.<id>` for all 25 catalogue entries (six stations, 19
furniture and decor pieces), `core.carrier.scaffold`,
`core.carrier.front_marker` and the 38 hull-edge walls
`core.carrier.tile.hull_wall_<nesw>_x<n e s w ne se sw nw>`. Nothing is
drawn outside the rooms: space shows through (TAKOAI-94). A new Art batch
or patch means a new catalogue file and a new `CATALOGUES` row there.

**Hull-edge tiles (TAKOAI-101, TAKOAI-102).** Art ships the 17 starter
cases; a player-built layout reaches 38. `build-hull-wall-extra.py`
(Python 3 + Pillow) runs Art's deterministic `build-outer-wall-v1.py` on a
scratch copy of its folder (design/art/ is never written), enumerates the
reachable keys (every set of Small and Large rooms round a wall tile that
overlap only on walls, doorways included: a superset of valid layouts)
and renders the 21 missing ones with Art's `render()` into
`crates/content/hull-wall/extra-v1/`. `layout::reachable_hull_keys` (test
only) enumerates the same from the Rust side, and
`every_reachable_hull_case_has_a_shipped_tile` requires the shipped set to
equal it, so a new room size or doorway rule fails until the tiles are
regenerated; `random_layouts_resolve_every_hull_wall_to_a_shipped_tile`
fuzzes real `can_place_room` layouts on top. Every item draws as its art, bottom centre at
the middle of its footprint's front edge, at 1 world px per 2 art px;
there is no placeholder. `carrier::tests::catalogue_art_fits_its_footprint`
checks every `layout::CATALOGUE` entry against its shipped canvas, so a
new catalogue entry needs its art in the same change.

`layout::TileMap::art(tile)` is the one place that picks a tile's image
(`TileMap::floor_art` the floor drawn on or under it), and
`carrier::deck` the one place that turns them into sprites, so a later
recolour (TAKOAI-96) hooks in there:
walls by `wall_mask` (wall neighbours only; a doorway ends a wall, so the
wall beside it shows its end trim and jamb); a wall with space round it
(`exterior_mask`: n e s w ne se sw nw outside every room, a diagonal
cleared when a cardinal beside it is set) by both masks as its hull-edge
tile, which replaces the inner wall and has the floor in it, so
`floor_art` is `None` there and `deck` draws that tile alone; floors cycling the three
variants by `x + y`, doorways by axis (`ew` in a north–south wall), hull
none. `crates/content/tests/carrier_tiles.rs` checks that any two
mask-picked walls that join share their edge pixels (cap always, face when
both show one), apart from the rim of an outer edge one of them exposes at
a corner, so a run of wall tiles draws as one wall.

**Crop check.** `crates/content/tests/asset_crop.rs` (part of `cargo test`)
loads every PNG under `assets/source/core/` and fails if a pixel with
alpha > 8 touches the canvas edge (design/ART_GUIDELINES.md § Cropping).
Art allowed to touch its canvas edge is listed by path in `FULL_BLEED`: the
transparent title and Result scene art, the Revision 3 floor / wall / doorway tiles and scaffold,
and the builder UI's 9-slice panels, module cards and grid overlay. Real
clipped cut-outs waiting for an art fix go in `KNOWN_CLIPPED`, which fails
once the asset is fixed so the entry is removed.

**Character frame contract.** `crates/content/tests/character_frames.rs`
finds every `<character>.<dir>.<frame>` image in the manifest (`<dir>` one of
the 8 compass directions, at least 3 facings) and checks, per character, that
all frames share one canvas size, the feet (lowest row with alpha > 8) sit
within 2 px of the median baseline, the visible height is within 4 % of the
median (so the head is the same size facing away as facing the camera) and
nothing touches the canvas edge. The client relies on this: `standing()`
in `carrier.rs` sizes and anchors a character once, from its S idle frame,
and `animate_pilot` only swaps the image and `flip_x`. Frames waiting for an
art fix go in `KNOWN_BAD`, which fails once they pass. The same file checks
that every shipped PNG's processed copy and manifest hash match its source,
so a source edit without a `content-pipeline` re-run fails instead of
shipping the old art. `.github/workflows/content.yml` runs `oni-content`'s
tests on any `assets/**` or `crates/content/**` change.

**Sampling.** `ContentImages` loads images with `ImageSampler::linear()`
(linear min / mag / mip) and appends a full mip chain built on the CPU
(2×2 box filter on premultiplied alpha, so the black RGB of transparent
pixels doesn't darken edges). Painted sprites are drawn 2–3× smaller than
their canvas on a 1× display (the Pilot's 192 px canvas is ~72 px at
Carrier zoom 1, ~36 px at 0.5); without mips that skips texels and outlines
shimmer while walking. Level 0 stays first in `Image::data`, so CPU readers
of the full-size pixels (e.g. `empty_rows`) are unaffected.

### How the sim plugs into rollback

- The whole simulation is one value, `sim::SimState`. The client wraps it in the
  `SimWorld` resource and registers it with bevy_ggrs by clone (save/load) and
  by `Hash` (checksum). Any new gameplay state must be a field of `SimState` (or
  something it owns), which makes it rolled back and checksummed automatically.
- One system in `GgrsSchedule` collects `PlayerInputs` in handle order and calls
  `SimState::step(&inputs)`. Nothing else mutates `SimWorld`.
- Rendering, HUD, input reading and stats run in normal Bevy schedules and only
  read `SimWorld`.
- Multiplayer is the default shape: `SimState::ships` holds one ship per player
  handle (1..=4, `MAX_PLAYERS`); single-player is `num_players = 1`.
- The first-playable single-player flow launches missions through
  `client::mission::MissionConfig`, which carries a list of ship loadouts even
  when that list currently has one entry, plus the mission's
  `mission_type` (`sim::MissionKind`: Elimination or Guardian Hunt, picked
  at the Command Console and kept in `SaveGame::mission_kind`;
  `--mission elimination|guardian-hunt` sets it for `--autoplay`, synctest
  and p2p) and `kill_target` (normal play takes
  `sim::mission::kill_target_for(seed)`: `KILL_TARGET_FIXED` = `Some(10)`
  for now, Wei 2026-12-05; set it to `None` and the seeded
  `rolled_kill_target` in `KILL_TARGET_MIN..=KILL_TARGET_MAX` = 1..=50
  comes back, on its own `SimRng` stream so the mission's RNG sequence is
  untouched; `AUTOPLAY_KILL_TARGET` = 10 under `--autoplay`, or
  `--kill-target N`; the run's override is the `flow::KillTarget` resource,
  `None` = the seed's). `SimState::with_loadouts` starts an Elimination with
  the seed's value and `launch_sim` applies the config's with
  `SimState::with_kill_target`, which caps it at 50 (later Threat levels go
  through it too), and `SimState::with_kind`; both live in `Mission`, so they are
  rolled back, hashed and identical on every peer, and the sim, HUD and Result
  screen all read it from there. The demo battle path steps the same
  `SimWorld` resource at a fixed rate without opening a network session; the
  `synctest` and `p2p` modes still use `RollbackPlugin` and GGRS.
- **Carrier interior, Revision 3 core** (`layout.rs`, TAKOAI-90;
  design/READINESS.md § Carrier). Pure client data, no Bevy and no clock.
  `layout::Carrier` (the save's `carrier`) is `rooms` (size + north-west wall
  anchor, `starter`, `build_left_ms`) and `items` (catalogue `ItemId` +
  north-west footprint anchor, `ship` for berths, `starter`,
  `build_left_ms`), kept sorted (`normalize`). Nothing else is stored:
  `TileMap::new` derives hull / wall / floor / doorway tiles from the rooms
  (`TileMap::art` names each one's content ID, § Carrier Revision 3 art import),
  the doorways (`doorways_between`), their clearance tiles, and which
  doorways are open (both rooms finished). Doorways come from fixed **door
  slots** (TAKOAI-126): `RoomSize::door_slots` puts one 2-tile slot in the
  middle of each Small wall and two per Large wall, lined up with a Small
  room flush against either corner. Two rooms are *joined* (`contact`) when
  one's shared wall lies wholly on the other's and at least one slot of
  each sits on the same tiles; every facing slot pair opens, and slots that
  face nothing stay wall. A new room must be joined to at least one room
  and offset from none (`room_fits`, reason "Doors must line up with an
  existing room"); `snap_room` finds the nearest joined anchor within
  `ROOM_SNAP` (3) tiles, which Build mode's room ghost and click use
  (`carrier::room_anchor`). Old saves keep offset rooms: an offset pair
  still gets the pre-TAKOAI-126 doorway (one, mid-stretch, ≥ 2 facing floor
  tiles), so the layout stays connected and validates. `CATALOGUE` holds every item's footprint, layer (object /
  floor / wall), placement (free / against a wall / on a wall), category,
  count rule, cost and `build_seconds`; everything faces S. The checks
  (`can_place_room`, `can_remove_room`, `can_place`, `can_move`,
  `can_remove`) return a `Reason` whose `Display` is the spec's text; each
  applies the edit to a clone and re-checks reachability (4-neighbour flood
  from the Command Console's front strip over walkable tiles: floor of a
  finished room or an open doorway, no object) and, for rooms, room-graph
  connectivity. Edits (`place_room`, `place`, `move_item`, ...) don't check
  and return the new index after re-sorting. `tick(ms)` advances every
  construction site. `walkable()` merges walkable tiles into rectangles for
  the same `find_path` / `walk` / `can_stand` pathing; `crew_post` and
  `Item::use_point` place crew and use points. `validate()` is the load-time
  check; `refund()` is what a reset gives back. The pathing lives here too.
  Floats appear only in the
  pixel helpers; the rules are integer tile math (this is client code, not
  `sim`).
- **The Carrier scene** (`carrier.rs`, TAKOAI-91; design/READINESS.md
  § Carrier). Plain Bevy in `Update`, gated on `GameScreen::Carrier`; it
  owns no sim state and draws the save's `layout::Carrier`; grid y grows
  south and the scene flips it (`carrier::world` / `grid`). **Drawing:**
  `deck(carrier)` lists the sprites back to front: every room tile gets its
  floor (`TileMap::floor_art`), and every wall and doorway tile its
  `TileMap::art` on top of that floor, so wall art that leaves floor
  showing drops in unchanged; a doorway that is still shut (one of its
  rooms under construction) is dimmed; rooms being built get the scaffold
  over every tile. A berth is part of the floor (TAKOAI-107): one
  `core.carrier.berth.<piece>` tile per footprint cell (`berth_piece`:
  corners, edges, fill) and the 2×2 ring `core.carrier.berth.marking`
  centred on it, on `Z_BERTH` over the deck floor and under walls, rugs,
  objects and characters, never y-sorted. Items follow by layer: rugs and wall-mounted pieces on
  fixed layers over the floor and walls, objects y-sorted with the
  characters by their front edge (`depth`); each item's art is pinned at
  its bottom centre, the middle of its footprint's front edge. Sites are
  drawn in the blueprint tint with a progress bar (`SiteBar`,
  `update_site_bars`). Hull tiles draw nothing: space (the shared sky)
  shows there. `sync_layout` respawns the deck when the layout's *shape*
  changes (`drawn_shape`: a site counts as a site however long it has
  left, so ticking timers don't redraw every frame; a site finishing does),
  and recomputes the walkable rects (`Carrier::walkable`) and hotspots.
  **Construction timers:** `run_sites` advances `Carrier::tick` by whole
  ms of frame time while the Carrier is open and unpaused (client code, so
  frame time is fine) and saves when a site finishes.
  **Scene:** `hotspots` gives the crew at their posts (`Carrier::crew_post`,
  recomputed after every edit, so crew follow their station) and every
  finished station's use point: the Upgrade Bench (Workshop upgrades), the
  Sample Analyzer (the Codex, `Hotspot::SampleAnalyzer`, TAKOAI-129), the
  Command Console (the mission screen, `Hotspot::CommandConsole`,
  TAKOAI-134) and one per berth (`Hotspot::Berth(ship)`, from the berth's
  `ship`). `use_hotspot` is what E or
  an arrived click does: `interact_with` for the Carrier's panels, and the
  Sample Analyzer opens the Codex (`CodexScreen::open_from_station`). The Pilot
  spawns at the Command Console's use point, or after a mission at the
  launched ship's berth (`spawn_point`). **Walking** is unchanged from
  Revision 1 (TAKOAI-60/87), now over the tile rectangles: `find_path`
  runs A* over an 8 px lattice of standable points and string-pulls the
  route (`clear_line`); `carrier::click_to_move` turns a left click into a
  `WalkOrder` (`order_walk`: the floor point, or the `APPROACH` spot in
  front of a clicked ship / crew member / station with the hotspot to use
  on arrival); `carrier_input` follows it (`follow`, through `walk`) and
  interacts on arrival when in reach. Hold-to-move reads the button through
  `input::MovePress` like the battle: a press on the floor starts a
  `PilotDrag` that re-paths to the cursor every `DRAG_REPATH` px and stops
  inside `DRAG_DEAD_ZONE` (`drag_step`); presses over UI nodes are ignored.
  WASD cancels the order. The destination is drawn with the battle's move
  marker. Characters are scaled by their visible pixels (`standing`) to
  `CHARACTER_H` = 56 px (0.875 tile) on a 24 px footprint
  (`layout::PILOT_RADIUS`, capped at `MAX_FOOTPRINT_TILES` = 0.6 tile) and
  anchored at their visible feet. The Pilot faces 8 directions
  (`Facing::of`; S, SE, E, NE, N drawn, SW, W, NW mirrored, `Facing::art`;
  standing keeps the last facing's idle frame, `pilot_frame`). Every panel
  part carries a `Click` component that `carrier_input` reads alongside the
  keys. The camera follows the Pilot, clamped to 2 tiles past the hull
  (`clamp_camera`); the wheel zooms 0.5×–2× about the cursor
  (`crate::zoom`). Deck labels sit on a dark backing (`label`), so they
  read over any floor art. Pure helpers (`deck`, `hotspots`,
  `nearest_hotspot`, `clicked_hotspot`, `spawn_point`, `interact_with`,
  `ship_at`, `apply_build_click`, `ghost`, `entry_card`, `crew_lines`,
  `ship_card`, `upgrade_preview`) hold the rules and are unit tested.
- **Build mode** (`Overlay::Build`, § Building). **B** or the HUD's Build
  button opens it from anywhere aboard (B or Esc with nothing picked
  closes it); the Upgrade Bench has no Build tab any more. The camera goes
  to Overview (`OVERVIEW`, 0.5) and WASD pans it; the wheel still zooms,
  and the cursor tile is picked through the camera (`track_build_cursor`),
  so ghosts and clicks work at every zoom. The screen (`spawn_build_ui`,
  the builder kit) is the category bar (`BuildCategory`: Rooms, Stations,
  Furniture, Decor, then the Move and Remove tools), the flyout of cards
  (`BuildCategory::entries`, catalogue order; an item card shows its
  sprite, a room card its outline at scale; name, cost chip, build time;
  greyed with the reason, `entry_lock`: fixed-count stations, a buy-once
  station already on board, the price) and the detail panel (`entry_card`:
  size, placement rule, effect, cost, build time, lock, last feedback,
  Back). 1–9 pick cards. The panels carry `Interaction`, so deck clicks
  ignore the mouse over them. `ghost` is what shows at the cursor: a room's
  wall-and-floor outline anchored so the mouse is its middle floor tile
  (`Room::anchor_for`), with the doorways it would open marked; an item's
  sprite with its footprint centred on the mouse (`item_anchor`) and its
  front strip marked with the front-marker chevrons; tinted with the kit's
  valid / invalid swatch, with one line over it: the cost and build time
  or the `layout::Reason`. Items that block a new doorway flash. A left
  click runs `apply_build_click`: Place pays and starts a construction
  site (`workshop::build_room` / `build_item`; the entry stays picked, a
  buy-once station goes back to the flyout), Move lifts a finished item
  (hidden while held; its own tiles count as free) and puts it down free
  and instant (a berth carries its ship), Remove takes an item, a site or
  an empty room for a full refund (`workshop::remove_item` /
  `remove_room`); every change saves. Right click / Esc puts a held item
  back or drops the pick (`back_out`). `build_grid` shows the kit's grid
  overlay on every hull tile while Build mode is open.
- **Station effects.** Combat Simulator: once finished, `mission::upgrade_ids`
  adds `combat_simulator_1` to the mission's upgrade IDs, which
  `upgrade_levels` maps to `sim::Upgrades::training` (the sim is untouched);
  `ShipSheet::new` applies × 85 / 100 (integer) to the skill 1 / 2 cooldowns
  (`tuning::trained`), the ship keeps them in `ShipStats`, and the launch
  card / Workshop preview read the same sheet. The determinism gate's
  fleet gives handles 2–3 `training`. Salvage Sorter: once finished,
  `SaveGame::salvage_bonus` (+25% of what a successful mission kept,
  rounded down) is added in `record_mission_return` and shown as its own
  Result line ("Salvage Sorter +45 cr +1 VC"). A site has no effect yet.
- **Berths.** One `berth` item per battleship (§ Dock and berths); each
  stores its ship, so berths can move. It stays a catalogue item (saves,
  placement, Move, hotspots unchanged); only its drawing is floor tiles
  (above). Its item image `core.carrier.item.berth` (Build ghost, icon,
  Codex) is those tiles assembled flat by `carrier-tile-import`; the
  berth keeps its own teal, not the floor colour setting. `docked_ship` draws the ship's
  battle sprite on the pad, nose north, its longest side
  `ShipInfo::berth_len` (`DockedShip`). The ship is the interaction: E at
  the berth's use point or a click on the ship opens that ship's
  **loadout screen** (`Overlay::Loadout`, TAKOAI-134): its stats and skills
  (from the fitted modules), the main gun switch (G), and the **module
  sockets** (TAKOAI-122): W / S or a click opens a socket, and its list
  shows stock plus every owned design that fits, each with its effect;
  A / D or a click fits one (saved at once; an item on the other ship
  moves over). Icons are placeholder swatches per socket until Art's
  (TAKOAI-121). A Berth never launches and never changes the
  selected ship. **Missions launch from the Command Console**
  (`Overlay::Missions`): the mission (M / click), the battleship (1 / 2,
  A / D, click) with its loadout read-only, then Launch prep
  (`launch_prep`) saves both as `selected_battleship` / `mission_kind` and
  plays the Pilot's briefing for that mission; its last line writes a
  `mission::MissionRequest`. The selected ship gets a highlight ring and
  "Selected" in its berth's label; the other is dimmed. The flow enters the
  transition screen, then Battle, where `config_from_save` builds the
  `MissionConfig`.
- **Equipment is per ship** (`SaveGame::equipment`, ship ID →
  `save::Equipment`, TAKOAI-134): `main_gun` and `modules`
  (`modules::Fitted`, the item ID in each socket; empty = stock). `config_from_save` copies the selected
  ship's equipment into its `ShipLoadout`, and `sim_loadouts` turns that
  into `sim::Loadout`, so equipment reaches the sim only as launch input
  and every peer flies the same ship. Saves from before per-ship equipment
  carry one `main_gun`; `save::migrate` gives it to every ship without its
  own entry (the old field stays, so older builds can still read the
  save; the save version is unchanged since the change only adds a
  defaulted field).
- **Ship modules outside missions** (`modules.rs`, save v6, TAKOAI-122).
  `SaveGame::module_items` holds every item the player owns (stable item
  ID from `next_module_id` + the design's stable ID `sim::Module::id`);
  an item is in at most one socket on one ship (`modules::fit` takes it
  out of any other first, checks socket and hull). `config_from_save`
  resolves the selected ship's fitted items to a `sim::Modules`
  (`modules::sim_modules`, wrong hull / socket played as stock) in its
  `ShipLoadout`, so modules reach the sim only through `sim::Loadout`.
  Until drops exist (TAKOAI-123) a new game and every pre-v6 save get the
  starter set (each hull-specific design once, each shared design twice);
  `modules::normalize` runs on load and drops bad references.
- **Ship numbers have one source.** `sim::ShipSheet::new(loadout)` gives a
  battleship's stats after upgrades in human units; `ShipStats` (what the
  battle uses) is derived from it, and the Dock card and Workshop preview
  read the same sheet with the save's upgrade levels, so what the player
  reads is what the battle does.
- **Workshop** (`workshop.rs` rules, `carrier.rs` panel): buying spends the
  cost, inserts `<upgrade>_<level>` into `SaveGame::purchased_upgrades` and
  saves. That ID list is the only thing the battle sees: `config_from_save`
  copies it into the `MissionConfig`, `mission::upgrade_levels` maps it to
  `sim::Upgrades` in the `Loadout`, so upgrades change the sim only through
  its deterministic launch input (identical on every peer).
- **Result scene** (`flow.rs`): banner, kills, mission time (sim ticks),
  collected / bonus / kept / Salvage Sorter / lost loot and the wallet before →
  after.
  Continue goes to the Carrier, whose `enter_carrier` books the result into
  the save (`record_mission_return`) and stores it.
- **Mission transition screen** (`loading.rs`, TAKOAI-103): Launch goes
  Carrier → `GameScreen::Loading` → Battle (`flow::transition`; nothing
  else reaches Battle). The screen shows the mission name, a progress bar
  and one tip, and decodes every image the battle draws
  (`render::battle_image_ids`) through `ContentImages`, one per frame. It
  enters Battle the frame they are all in `Assets<Image>`, with no minimum
  time; a missing or broken image stops on an error with Back to Carrier
  (button or Enter). UI and assets only: the `SimWorld` is still created on
  entering Battle. The demo is offline; networked missions will need every
  peer to report its load done before Battle (no ready handshake exists
  yet; synctest / p2p runs don't use the flow). `--autoplay` passes through
  it and shoots `NNb-loading-M.png`.
- **Tips only on the transition screen** (TAKOAI-98): `tips::TIPS` is the
  list (the retired tutorial hints, reworded); `tips::TipDeck` picks one at
  random per transition, never the last one (UI RNG seeded from the clock,
  not the sim's). Neither the Carrier nor the Battle spawns a tip box
  (`flow::tests::no_scene_spawns_a_tip_box`).
- Battle visuals are sprites drawn by stable content ID
  (`core.battle.ship.kite`, `core.battle.enemy.void_swarmer`,
  `core.battle.fx.spit`, loot as `core.ui.icon.*`, ... in `render::ids`)
  from a reused pool of sprite entities, sized from the sim hit radius
  (longest side ≈ 1.2× the hit-circle diameter, `render::SPRITE_SCALE`, so
  what you see is what gets hit). The battle camera zooms out to
  `render::BATTLE_ZOOM` (1.265 ≈ √1.6, i.e. 1.6× the visible area) while a
  battle world exists, and the mouse wheel zooms 0.5×–2× on top of that
  about the cursor (`crate::zoom`, reset each battle; there is no arena
  edge, so the clamp keeps our ship on screen). Local camera only, never
  sim, rollback or network state. HUD text is UI and keeps its screen size;
  move targets go through `Camera::viewport_to_world_2d`, so they land
  under the cursor at any zoom.
  Ship facing is visual-only client state (from the move target / dash).
  Player bolts are a generated soft glow tinted per player; shields, the
  Shockwave ring, hull bars and the move marker stay gizmo effects. The
  Title shows the transparent `core.title.key_art` over the shared nebula
  shader, with the game name drawn over it by
  the game (`flow::title_logo`: "ONI SPACEWAR" in `core.fonts.russo_one`
  in the art's empty upper right, a dark 8-copy outline and a drop shadow,
  sized in window-height units like the art so it fits from 1000 × 580 to
  2000 × 1160; the images themselves carry no text), the Result screen a
  lightly dimmed transparent `core.result.backdrop` (the bridge window over
  the shared nebula shader), and the Workshop rows, Dock berths and Carrier
  wallet show icons / ship art.
- **Fissures and the spawn director** (`state.rs`, numbers in `tuning.rs`):
  `SimState::fissures` is placed once in `with_loadouts` from the seeded RNG
  (rejection sampling: on a ring `FISSURE_RING_MIN..=MAX` px around the
  origin, at a table-trig angle, outside the starting view given by
  `INITIAL_VIEW_HALF_*`, apart from each other). There is no arena edge
  (TAKOAI-58): nothing clamps positions; shots end by `ttl`. `direct_spawns` runs first
  each tick: one enemy per `spawn_interval(t)` on a random fissure's ring,
  Spitter with `spitter_pct(t)`, both integer ramps of the mission tick,
  held while `MAX_LIVE_ENEMIES` are alive. Spitters strafe around their
  target inside their range band (`Enemy::orbit`, picked at spawn). The sim's starting-view size mirrors the client's default window
  at `BATTLE_ZOOM` (`DEFAULT_WINDOW`); a client test keeps them equal. The
  off-screen fissure arrows (`render::fissure_pointers`, one per fissure,
  violet-magenta with a teal inner edge to match the v2 fissure art;
  `render::clear_of` slides one along its edge off the HUD text's corner)
  and the nebula sky (`sky.rs`) are client-only.
- **Nebula sky** (`sky.rs` + `sky.wgsl`, TAKOAI-58). One `SkyMaterial`
  (`Material2d`, shader embedded with `embedded_asset!`) on a unit quad that
  `follow_view` (PostUpdate) moves and scales to cover the camera's view
  each frame, passing the camera centre (parallax) and elapsed time
  (nebula drift, twinkle) as a uniform. One entity, always visible, so every
  scene shares the same live sky and a new scene gets it with no code
  (TAKOAI-83): behind the battle, around the Carrier's rooms, and the Title key art
  and Result backdrop (UI images with a transparent sky, drawn over it; the
  menu screens never move the camera, so there the sky only drifts and
  twinkles, with no parallax). `content/tests/scene_sky.rs` keeps those two
  images' skies transparent (Title corners, Result window panes at alpha 0).
  Added by `RenderPlugin`, so headless runs
  never build it. Floats and wall-clock time are fine here: it is purely
  visual and never reads or writes sim state.
- `oni-spacewar --autoplay [--ship kite|bulwark] [--missions N] [--continue]
  [--abandon] [--shots DIR] [--kill-target N]` is a QA mode for the whole
  demo loop; its battles end at 10 kills unless `--kill-target` says otherwise: New Game
  (or Continue the existing save), fly N battles (default 1) with a scripted
  pilot (input only, like a player). The first Carrier visit shows Build
  mode's room ghost snapping (`11b-build-mode-room-snap`) and refused
  (`11b-build-mode-room-no-doors`), the flyouts and walks the Pilot in all 8 directions. Between missions
  it builds the spec's example edits when it can afford them: a Small
  Room at (14,10) (mouse tile (17,12)), waits for it, then the Salvage
  Sorter at (19,11) with a few Art batch B pieces around it
  (`flow::EXAMPLE_FURNISHING`: sofa, wall screen, rug, cat tree), and
  waits again; else it buys the first affordable
  Workshop upgrade. Then it click-to-moves to the ship's berth (shot
  `13a-berth-loadout`), closes the loadout and click-to-moves to the
  Command Console, picks the run's mission and ship (`13-mission-select`),
  runs the briefing (`14-briefing`) and launches; return to the Carrier after the last
  one, quit to the Title, reload the save from disk and Continue (a restart
  inside the same process), then quit (saving). `--abandon` quits the last mission from the pause menu 20 s in;
  `--shots` saves a screenshot of every scene (including the Settings
  screen over the first Title and over the last Carrier visit, then on that
  visit the Pilot click-to-moves to the Sample Analyzer: the Codex it opens
  (`92-carrier-codex-station`) and the Carrier after closing it
  (`92b-carrier-codex-closed`); the
  pause menu over that visit and, with `--abandon`, over the last battle,
  each also at `flow::SMALL_WINDOW`: `flow::pause_shots`). Use a scratch `ONI_SAVE_DIR`.
  The acceptance loop is `--missions 2` followed by `--continue --missions 0`.
  On macOS, wrap it in `caffeinate -d`: if the display sleeps the window stops
  presenting and screenshots come out black. For the same reason (a fully
  covered window presents nothing), autoplay activates its window once
  winit has created it (`bring_window_to_front`). It is never always-on-top
  (Wei's rule, TAKOAI-177); 3D captures use `--offscreen` instead (below).
- **Settings** (`settings.rs`, TAKOAI-96) are per player and per machine:
  `settings.json` (own `version`, now 1; missing fields take defaults,
  newer versions are refused and the defaults used) next to the save, so
  `ONI_SAVE_DIR` moves both. Not part of `SaveGame` and never read by
  `sim`, so they cannot affect a battle or sync. Stored on every change.
  The Settings screen (`SettingsScreen`) opens from the gear button
  (top right on the Title, beside Build in the Carrier HUD), Esc on the
  Title, and the Carrier pause menu's Settings (S). The pause menu
  (`flow::sync_pause_menu`, TAKOAI-127) is one centred panel: "Paused",
  then a button per action labelled with its hotkey (Resume [R],
  Settings [S], Quit to Title [T], Quit Game [Q], and in Battle Quit
  Mission [M]); Esc or Close shuts it
  (Esc is used up there, `settings_keys` runs before
  `flow::toggle_pause_menu`). On the Carrier it holds `PauseMenu::open`
  with the menu hidden, so the scene stays paused and every carrier system
  that checks the pause leaves it alone; closing returns to the pause
  menu if it came from there. The panel is rebuilt from sections on each
  change; the first is Display › Carrier colours: floor and wall rows of
  6 presets plus Reset to default, the chosen pair's WCAG contrast, and a
  warning (never a block) below `MIN_CONTRAST` (3:1). Defaults: Slate
  floor `#3A4350`, Steel walls `#A3B1C0`; the presets include Art's v3
  Office floor and Navy wall. **Recolour:** the floor, wall and doorway
  tiles (`settings::recolourable`, `core.carrier.tile.*`) are drawn from
  `CarrierPalette`'s copies of the shipped images: `recolour_pixel` keeps
  Art's cyan light line, and moves every other pixel by its per-channel
  offset from Art's floor (`FLOOR_REF`, seams) or wall (`WALL_REF`, trim)
  colour, whichever is nearer in luma, onto the chosen colour (Art's own
  pair reproduces the shipped pixels). The hull-edge tiles are drawn in
  exactly Art's v3 floor, wall, trim and cyan, so the same per-pixel
  family split recolours their inside floor with the floor colour and the
  shell with the wall colour; no mask image is needed
  (`hull_tiles_recolour_their_floor_and_shell_apart`). A change rewrites those images in
  place (`apply_palette`), so the deck updates live without a redraw.
  Stations, scaffold, marker and characters keep their art.
- **Codex** (`codex.rs`, TAKOAI-100): a full-screen view (`CodexScreen`,
  `GlobalZIndex` above the Settings panel, `FocusPolicy::Block`) with two
  ways in. The Sample Analyzer on the Carrier (TAKOAI-129, prompt
  "[Click / E] Codex") opens it over the deck: `open_from_station` holds
  the Carrier's pause itself (`PauseMenu::hold`; the pause menu stays
  hidden and its hotkeys inert while the Codex is open), and Esc / Close
  (`CodexScreen::leave`) releases it, back on the Carrier. Settings › Open
  Codex opens it over Settings, and Esc / Close returns there; closing
  Settings closes it. `codex_keys` runs before `settings_keys` and
  `toggle_pause_menu` and uses the Esc up. Its content is data, not UI code: the shipped `core.codex` JSON
  (`assets/source/core/codex.json`) declares the tabs (`categories`, in
  order) and the entries (`id`, `category`, `image` content ID, `name`,
  `description`, `placeholder`). `CodexData::sections` groups entries into
  tabs, adds a tab for any undeclared category after the declared ones and
  drops empty ones, so new content appears by adding its image and an
  entry. A missing image draws a "No art yet" box. Stats beside an entry
  are only those already in the data (`codex::stats`): footprint /
  placement / cost / effect from `layout::CATALOGUE`, HP and speed from
  `sim::tuning`, hull / speed from `sim::ShipSheet`, a crew
  member's post. `codex::discovered` is the single unlock hook (all true
  for now). Tests require an entry, with name, description and shipped
  art, for every enemy / ship / carrier item image in the manifest, every
  catalogue item (same name) and every crew member. Wheel scrolls the
  grid (`ScrollPosition`; the held pause stops the carrier zoom), arrows
  move the selection and keep it in view, Tab / Shift+Tab switch tabs.
- Save data is client-only JSON with an explicit schema version (now 5). It
  stores credits, resources, purchased upgrades, selected battleship,
  missions played and won, the last result and the carrier
  (`carrier`: Revision 3 rooms and items), and is never read by `sim`; the
  client converts it into a deterministic mission config before launch.
  A new game (`SaveGame::default`) starts with `save::STARTING_RESOURCES`,
  currently the test-build values (`TEST_BUILD_STARTING_RESOURCES`: 10,000
  credits, 1,000 Void Crystal, TAKOAI-97); pointing it at
  `RELEASE_STARTING_RESOURCES` (nothing) restores the Demo Spec start.
  `save::from_json` loads any supported version: up to v4 the `carrier`
  field is a Revision 1 layout, so it is taken out of the JSON and handed to
  `save::migrate`, which refunds every player-built room and corridor in it
  at Revision 1's prices (`save::rev1`, the only code left that reads a
  Revision 1 layout; a v3 Dock's corridors that v4 made starting pieces
  count as refunded), and sets the starting carrier; newer versions are refused. `migrate`
  then validates the carrier (`Carrier::validate`: known IDs, rooms inside
  the hull and overlapping only on walls, every starter room, the station
  counts and one berth per ship, connected to the Command Console's room,
  every item's placement rule, layer, doorway clearance and front strip,
  every front strip reachable); a broken one resets to the starting layout
  and refunds every non-starter room and item (unknown IDs nothing), with a
  warning. Early v5 builds also stored a transitional `carrier_rev1` (the
  Revision 1 layout their scene ran on): it is dropped on load and what the
  player built in it is refunded the same way. Saves from before
  TAKOAI-98 also carry `tutorial_seen` and `carrier_refit` (the retired
  hint box's state): serde ignores them on load and the next write drops
  them. Saved on New Game, every return to the Carrier, every
  Workshop purchase, every place, move and remove, a construction site
  finishing, Launch, and Quit.

### Simulation structure

The gameplay in `sim` is the First Playable's Elimination mission
(design/READINESS.md § Demo Spec): twin-stick battleships (Kite or
Bulwark, from a per-player `Loadout` with Workshop upgrade levels and a
main gun, design/BATTLE.md B8) with a cursor-aimed main gun that fires only
when the player shoots and two skills on 1/2, packs of void monsters (Swarmers,
Spitters and, from TAKOAI-116, Lancers, Bloaters, Broods and Wardens)
spawned continuously from 1–2 void fissures in open space (no arena edge), loot pickups, and a win (the kill target) /
lose (every ship destroyed) result; plus the Guardian Hunt mission
(`MissionKind::GuardianHunt`, TAKOAI-133), where the Fissure Guardian
(TAKOAI-118) is the whole fight and its death wins. The structure is what new gameplay should
follow:

- **Entities are plain data** (`entity.rs`), one `Vec` per kind inside
  `SimState`. Removal uses `retain`, so order stays stable. No Bevy entities or
  components in the simulation.
- **`step()` is a fixed list of phases** (`state.rs`): spawn director → apply
  inputs (WASD thrust, aim, heavy charge, skills 1/2) → move ships → main
  guns (semi-auto shots / heavy release) → enemy
  behaviour (chase / strafe in range band, contact damage, shots, Lancer
  dash, Bloater fuse, Brood release, Warden positioning, the Guardian's
  attack cycle) → elite affixes
  (Warding pulse, Blinking mark / landing, Scorching patches) → move
  projectiles → hits (+ main-gun module effects: Chain, Incendiary,
  Splinter) → separation → Bloater bursts → burning patches → ship modules
  (timers and Recovery Rig repairs, Reactive Plating bursts, Echo pulses,
  Ion Wake trails, burns) → kills + loot drops (a dying Bloater or Volatile elite leaves a `Blast`,
  a Splitting elite its copies) → pickups → win/lose check. Each
  phase is a method over whole collections, so the order of effects is
  explicit and identical on every peer. New mechanics add a phase (or a new
  module with one) rather than hooking into Bevy schedules. Once the mission
  has ended the world is frozen and only `frame` advances.
- **Never one battleship.** Ships stay in their `Vec` slot when destroyed
  (`hull <= 0`), enemies target the nearest *living* ship (spawns come from the
  fissures, not from any one ship), loot totals are mission-wide, and the mission
  fails only when every ship is down. Synctest/p2p runs give even handles
  Kite and odd handles Bulwark, and handles 1–2 the heavy gun (the rest
  the semi-auto), so both ships and both guns are always exercised.
- **Numbers live in `tuning.rs`** in human units (px, px/s, seconds) and are
  converted at use (`px_per_tick`, `ticks`). They come from the Demo Spec;
  values the spec doesn't give (bolt speed, dash duration, pickup drift
  speed, ...) are marked "engine default" there. Deliberate departures from
  the spec are commented where they're set (the mission success bonus is
  100 cr + 3 VC instead of 50 + 2 so one win buys an upgrade; TAKOAI-42).
- **Input** (`NetInput`) is a `u16` button bitmask (WASD, fire, skills
  1/2/3/4; 3/4 reserved) plus the cursor in world pixels (TAKOAI-131,
  design/BATTLE.md B8). WASD sets `Ship::thrust` (each axis −1..1; the ship
  moves at its speed along the normalised direction, diagonals included,
  and stops when no key is held); the cursor is `Ship::aim`, where the main
  gun and the skills point. Nothing fires without input.
- **Main guns** (`MainGun` in `Loadout`, chosen at each ship's Berth and
  saved in that ship's `SaveGame::equipment`; either ship carries either gun, the ship decides
  only its skills). `ShipSheet` takes the gun's damage / interval / range
  (`SEMI_*`, `HEAVY_*` in `tuning.rs`), not the ship's. Semi-auto: fire
  held fires a bolt every `basic_interval`. Heavy: fire held charges
  `Ship::charge` up to `HEAVY_CHARGE_TICKS` (held indefinitely; the ship
  moves at 60% while `charge > 0`, applied from the first held tick because
  charging updates in `apply_inputs`, before movement); release fires with
  `charge_pct` (30..100%, integer) of damage, radius and knock-back, then
  the gun recovers for `basic_interval`. A full charge sets
  `Projectile::pierce`: it hits every enemy it overlaps once (their IDs in
  `Projectile::pierced`, rolled back with the shot) until its range ends.
  The client's charge ring and HUD read `Ship::charge`; they never feed back.
- **Ship modules** (`module.rs`, TAKOAI-122, design/BATTLE.md § Ship
  modules). Five sockets per ship (engine → skill 1, extra equipment →
  skill 2, main-gun mod → the basic attack of either gun, armor,
  targeting); empty is stock, which plays exactly like before. The side
  gun and Priority Lock are not built (side guns deferred by Wei; the gun
  is cursor-aimed since B8). `SkillParams::new(kind, modules)` turns the
  fitted modules into plain numbers (multipliers in integer %, rounded to
  nearest; skill shapes; flags), which `ShipSheet` applies after Workshop
  upgrades (Training Room after module cooldowns) and which `ShipStats`
  carries as `skills`, so the Berth card and the battle read one source.
  Over-time state is plain data in the rolled-back state: `Ship::mods`
  (`ShipModState`: Twin Burn charges, Overcharge bank, Echo timer, Reactive
  burst flag, Recovery Rig accumulator, Ablative / Bulkhead timers),
  `Enemy::burns`, `SimState::trails` (Ion Wake points) and
  `Projectile::pierce_limit` / `primary`. `Ship::take_damage` applies
  Bulkhead immunity → Ablative → shield (Overcharge / Reactive) → hull
  (Bulkhead save). Secondary damage never triggers modules again; ties
  for "nearest" resolve by entity ID; each secondary hit gets a fresh ID
  as its event `source`. Integer math only, like the rest of the sim. The
  SyncTest fleet (`test_modules` in `main.rs`) fits every gameplay module
  on some ship, so the determinism gate covers them.
- Inputs are *levels* (key held = bit set);
  the sim latches each ship's previous buttons (`Ship::prev_buttons`, rolled
  back with the rest of the state) and fires a skill only on the tick its bit
  goes 0 → 1, so a held key fires once and a press during the cooldown is
  spent (TAKOAI-50). Chosen over an edge bit sent by the client because a
  level input survives GGRS prediction (which repeats the last input) and
  dropped/duplicated frames without double-firing; movement and the gun
  stay level-triggered (the heavy fires on the tick fire is no longer held
  while charged, so prediction repeating "held" only delays the shot).
- **Mission result.** `SimState::outcome()` returns a `sim::MissionOutcome`
  (success, kills, loot collected, success bonus) once the mission
  ends. Which loot the player keeps is client policy: `client::mission`
  applies each reward's `survives_failure` flag (all off in the demo) and
  turns it into the `MissionResult` the Result scene shows and the save
  records. Quit Mission from the pause menu is `MissionOutcome::Abandoned`
  and counts as failed. The client maps the save's battleship ID (`kite` /
  `bulwark`) and purchased upgrade IDs (`hull_plating_<n>`,
  `weapon_tuning_<n>`, `thruster_tuning_<n>`; highest level wins) into the
  sim `Loadout`.
- **Stable entity IDs and events** (TAKOAI-112). Every enemy, shot and
  pickup gets an `id` from `SimState::next_id` when it is created (one
  counter, from 1; ships are identified by handle). `SimState::events`
  lists what the last `step` did (`event.rs`: `Hit` with enemy, ship,
  attack, shot and amount; `Killed`; `ShipDamaged` with hull lost;
  `Fired`; `SkillUsed`; `Collected`; `MissionEnded`) and is cleared at
  the start of each step. Both are ordinary rolled-back, hashed state;
  events never feed back into the sim. Whoever steps the sim
  (`rollback::step_sim`, `flow::step_demo_battle`) passes the world to
  `fx::BattleEvents::record` right after each step, which keeps each
  `(frame, SimEvent::key())` once, so a re-simulated frame doesn't flash,
  burst or play a sound twice; `fresh()` is read in `Update` and emptied
  in `Last`. The one gameplay change of that step is in the sim too: a
  bolt / Scatter bolt hit knocks the enemy `BOLT_KNOCKBACK` /
  `SCATTER_KNOCKBACK` px along the shot's flight.
- **Battle feedback is client-only** (`fx.rs`, `audio.rs`, both
  `Update`). Hit enemies draw over-bright toward white for `FLASH_SECS`
  (`render::hit_tint`, keyed by enemy ID). Art's one-row 256 px strips
  (`core.battle.fx.*`, imported unchanged by `demo-art-import`'s `STRIPS`)
  play once as atlas sprites, the last frame fading: a spark per hit
  (Scatter impact for Scatter bolts), a death burst per kill, a ship spark
  when a ship is hit, and the Shockwave impact centred on the Bulwark at
  the Shockwave's reach. Damage numbers are `Text2d` in Russo One with
  Art's colours (normal, big for Shockwave or ≥ 10, pink `-N` for hull our
  ship lost, blue when the shield took it all), capped at 60. Screen
  shake is trauma (our ship hit, our Shockwave / Scatter) added on top of
  the follow camera. `HitStop` freezes the battle sprites only while the
  sim runs on; `fx::hit_stop_secs` gives it to elite kills only (bosses
  later). Sounds play from the same events, each with a
  minimum gap so volleys don't stack; the battle track loops while a
  battle runs. Settings (`settings.json`, `battle` and `audio` sections):
  damage numbers and shake on / off, mute, master / effects / music
  volume; the battle's pause menu opens Settings with S.
- **Enemy roles** (TAKOAI-116, design/BATTLE.md § Enemy roles). Every
  telegraph is sim state the client only reads: `Enemy::windup` counts
  down a Spitter's shot, a Lancer's charge (the dash velocity is locked in
  `Enemy::aim` when it starts; `Enemy::dash` then counts the dash ticks and
  `struck` the ships already hit), a Brood's release and an armed Bloater's
  fuse (`struck` marks it armed). A dead Bloater becomes a `Blast` in
  `SimState::blasts` with the fuse it had left (or the full second when
  shot), so killing it never cancels the burst; `update_blasts` runs
  before `kill_and_drop`, so blast kills drop loot and chain into more
  Bloaters the same tick. Warden shielding is derived, not stored:
  `state::warden_of(enemies, i)` (the lowest-index living Warden in range)
  is used by every damage source in the sim (`damage_to`) and by the
  client's tethers, so the two can't disagree. The spawn director unlocks
  each role at a share of the mission's kill target (`ROLES`,
  `*_UNLOCK_PCT`), guarantees the first pack after an unlock brings it
  (`Mission::introduced`), then mixes role packs in at `ROLE_PACK_PCT`.
  Before the first unlock it draws exactly the RNG it did before, so
  pre-role tests and seeds are unchanged. `--autoplay` shoots
  `15d-battle-<role>` the first time each role's warning is on screen.
- **Elite packs** (TAKOAI-117, design/BATTLE.md #6 and § Elite affixes).
  An elite is an ordinary `Enemy` with `elite: Some(Elite)`: the affixes
  as a bitmask over `Affix` (one today, `ELITE_AFFIXES`; room for a second
  at higher Threat), a name seed drawn from the sim RNG (`elite_name` turns
  it into "Hexfang the Hollow" on every peer alike) and the affix timers.
  `Enemy::radius()` / `speed()` / `max_hp()` fold in the elite size, Swift
  and `ELITE_HP_MULT`, and every sim phase uses them. The spawn director
  promotes a pack's first enemy (its role enemy or Spitter, else a Swarmer)
  once kills reach `ELITE_UNLOCK_PCT` of the target: always the first pack
  after that, then `ELITE_PACK_PCT` of packs (`Mission::elites`). Like the
  roles, nothing is drawn from the RNG before the unlock. Affixes:
  Swift (speed), Volatile (a Bloater `Blast` on death), Warding (every
  `WARDING_INTERVAL` sets `Enemy::ward` on itself and allies in range,
  which `damage_to` halves like a Warden, not stacking), Blinking (marks
  `Elite::mark` beside the nearest ship, lands there `BLINK_MARK` later),
  Splitting (two normal copies on death, through the same `spawn_ring` as a
  Brood's release), Scorching (`Patch`es in `SimState::patches`; a ship in
  any patch takes `SCORCH_DAMAGE` once per `SCORCH_TICK`) and Chilling
  (contact, dash or shots, via `Projectile::chill`, set `Ship::chill`,
  which slows its walk; Afterburn is unaffected). `Affix::fits` keeps
  Volatile off Bloaters and Blinking off Broods and Wardens. An elite kill
  drops `ELITE_CREDITS_MULT`× credits and `ELITE_CRYSTALS` Void Crystal as
  pickups with `elite: true`; `Killed` carries `elite`. The client gives an
  elite kill a `ELITE_HIT_STOP` render-only freeze, a death burst
  `ELITE_BURST_SCALE`× bigger, shake and the rare-drop sound, and draws a
  light beam over elite loot. Names and affixes are `Text2d` labels
  (`render::elite_labels`) that follow each elite. `--autoplay` shoots
  `15e-battle-elite`, `-elite-blink` and `-elite-loot` the first time each
  is on screen.
- **Two missions** (decision B5, Wei 2026-12-05, TAKOAI-133):
  `Mission::kind` (`MissionKind`) is set at launch (`SimState::with_kind`)
  and is part of the rolled-back state. An **Elimination** stays in
  `MissionStage::Kills`; `check_end` ends it with Success on the tick the
  kills reach `Mission::kill_target` (pickups still out are collected) and
  never brings out the Guardian. A **Guardian Hunt** has no packs
  (`direct_spawns` returns at once) and ignores the kill target.
- **Fissure Guardian** (TAKOAI-118, design/BATTLE.md #7, Guardian Hunt).
  `Mission::stage` (`MissionStage`) runs Kills (the quiet wait) → Guardian →
  Outro. When `check_end` sees frame `GUARDIAN_HUNT_EMERGE` (3 s),
  `spawn_guardian` draws anything still out back into the fissures
  (`SimEvent::Recalled`: no kill, no loot; their shots go too), puts the
  Guardian on the fissure nearest a living ship and records its ID and
  frame (`Mission::guardian`, `guardian_frame`). Its own summons are the
  only adds. The Guardian is an ordinary
  `Enemy` of `EnemyKind::Guardian` with `boss: Some(Boss)` (max HP scaled by
  ship count, phase, attack cycle step, the attack being wound up, the
  ring's gap angle, the phase-2 frame), so hits, Warden shields, Bloater
  bursts and kills all work on it unchanged; only knock-back, Shockwave
  push and separation leave it where it is. Its behaviour (in
  `enemy_behaviour`) reuses the Lancer's fields: `cooldown` until the next
  wind-up, `windup` for the wind-up (the client draws every warning from
  it), `aim` / `dash` / `struck` for the phase-2 charge. Each phase cycles
  a fixed list (`BOSS_CYCLE_P1`: Ring, Ring, Summon; `BOSS_CYCLE_P2`: Ring,
  Charge, Ring, Summon). A ring fires `n` table-trig directions from a gap
  angle drawn from the sim RNG when its wind-up starts, skipping the
  `Boss::in_gap` slots (two opposite gaps); the client draws its preview
  from the same function. At half HP it enters phase 2 (`GuardianEnraged`,
  a `GUARDIAN_ROAR` pause; it never becomes invulnerable). Its death drops
  a ring of `elite` pickups (the loot burst), clears the field and starts
  the outro (`Mission::outro`), which pulls every pickup to the nearest ship;
  success comes when it runs out. The client (`render.rs`) draws the
  Guardian from Art's two phase poses, the ring flash with faint shots in
  every slot of the coming ring, its charge line and a throb before a
  summon, a boss bar with its name bottom centre (`render::boss_bar`), banners
  for its arrival, phase change and death (`render::banner_text`), dims the
  quiet fissures and points the edge arrow at it. `fx.rs` gives its phase
  change and death a full-screen flash (`ScreenFlash`), heavy shake, and
  the death a `GUARDIAN_HIT_STOP` freeze and Art's 512 px burst
  (`FxArt::cell`). The `--autoplay` pilot fights it as a player would
  (`flow::guardian_pilot`: into the nearer gap through a ring, sideways off
  a charge line) and shoots `15f-battle-guardian`, `-ring`, `-enraged`,
  `-charge` and `-kill`.
- **Collision** is integer circle overlap; pairs are checked brute-force in
  `Vec` order, which is fine at current entity counts. A deterministic broad
  phase can be added when counts grow.

### Determinism choices

- **Fixed-point integers, no floats in the simulation.** Positions and
  velocities are `i32` sub-pixels (`SUB = 256`). Aiming at a point rescales
  the integer delta vector (`FxVec2::scale_to`); angle-based directions come from the
  committed Q16 sine table in `sim::trig` (fissure placement, Scatter, spawn
  rings, the Fissure Guardian's shot rings); lengths use `i64::isqrt`. This is
  bit-identical across platforms and compilers without depending on libm or FMA
  behaviour. Floats appear only in the client when converting a sim position to
  a `Transform`.
- **Fixed timestep, inputs only.** `step()` takes no time argument; bevy_ggrs
  runs it at `RollbackFrameRate(60)`. The sim never reads wall-clock time, frame
  delta, or unseeded randomness. `SimRng` is seeded from `SimParams::seed`
  (splitmix64-mixed) and lives inside `SimState`.
- **Stable order.** Ships are a `Vec` indexed by player handle; future entity
  collections should also be `Vec`s (or other ordered containers) inside
  `SimState`, not Bevy entities, so their order is part of the state.
- `SimState::checksum()` is an FNV-1a hash of the state for tests/logs; GGRS's
  own desync checksum comes from bevy_ggrs hashing `SimWorld`.
- **3D (`sim::space`): the same integer model, extended.** Positions are
  `i32` sub-units, `SUB_M = 1024` per metre (≈ 1 mm); velocities per tick,
  timers in ticks. The soft mission boundary (3 km, hard clamp 3.5 km) keeps
  coordinates under ±2²², so squared lengths and dot products fit `i64`; the
  lock-cone test (`dot² ≥ cos²(20°)·|d|²`, cos² as a Q16 constant) widens to
  `i128`. Aim is `yaw: u16` (65 536 per turn) and `pitch: i16` (clamped to
  ±83°) taken **absolute** from the input; forward / right / up come from
  `space::trig3`, a committed 4 096-entry Q16 quarter-wave table with integer
  linear interpolation. Homing and steering are `v += (desired − v)·k/256`
  with `desired = delta.scale_to(speed)`: no trig. Random directions are
  rejection-sampled integer points from `SimRng`. Missile and enemy facing is
  derived from velocity in the client and never stored. No `HashMap` in the
  sim, no floats, no wall clock (the benchmark binary times from outside).

### 3D battle simulation (`sim::space`, M1–M5)

The 3D battle (design/BATTLE_3D_PLAN.md, approved 2026-12-27) is rebuilt in
`sim::space` beside the 2D sim, which is **frozen** (bug fixes only, decision
11) and stays the default until cutover (M10). M1 (TAKOAI-153) is the sim
core: ship flight, the Swarmer, missile batches with splash, the radial burst,
the spawner at a fixed count. M2 (TAKOAI-156) makes it a playable mission:
shooters and enemy shots, ship down / mission fail, the first goal, and the
Carrier loop. M4 (TAKOAI-166) replaces the fixed count with the density
curve: tiers 1–5, an in-mission ramp, pack pulses and multiplayer scaling.

- **State.** `SpaceState` holds everything gameplay reads: `params`
  (players, seed, the `DensityProfile`), `frame`,
  `rng: SimRng`, `ships` (by handle), `enemies` (ascending ID: one counter,
  `retain` keeps order), `missiles` (launch order; target = enemy **ID**,
  binary-searched), enemy `shots` (ascending ID), `fissures`, totals, the
  `mission` (goal, priority targets destroyed, status, end frame), the
  density `director` (spawn credit, next pack size, pulses) and the last
  step's `events`. `Scratch` (grid, inbound counts, query
  buffers) is derived each step: it clones empty and is ignored by `Hash` /
  `PartialEq`, so it is never rolled back or checksummed.
- **Step phases.** ships (absolute aim from input, WASD + up/down relative to
  the aim, dash edge-triggered, soft boundary; a down ship drifts to a stop)
  → enemies (nearest living ship, ties to the lower handle; steer by role
  with the prototype's integer `lerp`; ram = contact damage + trash dies,
  priority targets do touch damage per tick; farther than `RECYCLE_RANGE`
  from every ship = recalled to a fissure; then the role's gun) → enemy shots
  (straight, swept test against every living ship in (shot ID, handle) order;
  dash i-frames ignore the damage) → grid rebuild → weapons per ship in
  handle order (burst sphere, then the missile batch) → missiles (home, swept
  hit test, then every impact of the tick applied in (missile order, enemy
  index) order: direct damage + splash) → drop the dead → density director
  → mission end. Once the mission has ended the world is frozen and only `frame`
  advances (the 2D rule).
- **Roster (M2, M5).** `Swarmer` (trash: rushes, rams, one hit), `Spitter`
  (the prototype's shooter: holds 75 m and orbits, a 45 m/s shot every 3–5 s
  inside 170 m, one hit), the four 2D roles (M5, `roles`, below) and the two
  **goal roles** from the prototype (plan § 8 Q6: two new roles, the 2D
  Warden keeps its shield): `Hunter` (fast, orbits at 60 m, bursts of 4
  leading shots) and `GoldWarden` (the gold ring: holds the line 130 m from
  the ship toward the fissure, a 24-pellet spread). Goal roles take damage
  instead of dying in one hit (Hunter 80 HP, gold-ring Warden 450 HP in
  prototype units), don't count against the density cap and are never
  elites (`SpaceEnemyKind::goal_target`).
- **Roles (M5, `space::roles`).** The 2D roles re-done in 3D, numbers
  converted (~0.13 m per 2D px, hull ×10), every one a named const:
  **Lancer** (60 HP) closes in, and inside 120 m locks a direction
  (`aim`) and brakes for `LANCER_WINDUP` (0.7 s, the charge line), then
  dashes 160 m in 0.4 s, a swept test hitting each ship once per dash
  (`dash_hits`), then recovers 2.5 s. **Bloater** (60 HP, slow) dies into a
  `Blast`: a 12 m sphere on a 1 s fuse that then hurts every ship (140) and
  enemy (300: trash and roles die) inside, so blasts chain; touching a ship
  sets it off (no kill credit); blast kills are credited to whoever killed
  the Bloater. **Brood** (120 HP) holds 60 m out from the nearest fissure on
  the ship's side; every 6 s (first 3 s) its sac pulses 1 s (`windup`), then
  it releases 3 Swarmers, as many as the trash cap has room for. **Warden**
  (90 HP) holds-and-orbits at 90 m and shields every non-Warden ally inside
  16 m. Shields are recomputed every step after the grid (`shield_phase`,
  `shield_by` = the shielder's ID, lowest first): a shielded enemy takes
  half damage rounded up and is no longer one-hit (a shielded Swarmer
  survives a splash, not a direct hit). `SpaceEnemy::radius` is per enemy
  (elites are bigger); roles are bigger than `GRID_RADIUS`, so they are
  tested from `Scratch::big` like the goal roles.
- **Elites (M5).** `DensityProfile::elite_pct` is the percent of **packs**
  led by an elite (the 2D elite pack: the pack's role enemy, else its first
  Spitter, else its first enemy), `role_pct` the percent of packs that
  bring one role enemy (evenly among the tier's `roles`: tier 1 Lancer +
  Bloater, tier 2 + Warden, tier 3+ all four; 15 / 25 / 35 / 50 / 50%).
  An elite (`SpaceEnemy::elite: Option<SpaceElite>`) has ×4 HP (trash
  kinds from 15, the prototype's 6 HP elite), 140% radius, a name seed
  (`sim::elite_name`) and `elite_affixes` affixes (tier 5: 2, else 1)
  rolled without replacement from those that fit (`affix_fits`: the 2D
  rules, no affixes on goal roles). Swift +40% speed; Volatile a Bloater
  blast on death; Warding every 5 s shields itself and allies within 20 m
  for 2 s; Blinking marks a spot 3 m off the ship's surface (within 90 m)
  and lands there 0.5 s later, every 5 s; Splitting leaves 2 normal copies
  (as `births`, added after the dead are dropped, so indices stay valid
  inside a step); Scorching drops a burning sphere (`ScorchPatch`, 3.4 m,
  3 s) every 0.5 s, and a ship inside any takes 20 every 0.5 s; Chilling
  hits (contact, dash, its shots' `chill` flag) slow the ship's flight to
  60% for 1.5 s (`SpaceShip::chill`). Elites count against the trash cap.
  **Priority-target rules:** `SpaceEnemy::priority()` = goal role or elite
  decides markers, pointers, HP bars and the batch's first pick among
  equals; only goal roles count toward the goal. New phases: `shield_phase`
  after the grid, `hazards_phase` (blasts, burning spheres) after the
  missiles, `births_phase` after the dead are dropped. Blasts and burning
  spheres take IDs from the enemy counter. **Roster fleet**
  (`DensityProfile::fleet`, on in `fixed(n)`, so in every `--enemies N`
  run and the SyncTest gate, and `--fleet` for captures): one of each role
  and one elite per affix 150 m ahead at the start, so a 10 s SyncTest
  exercises every role and affix.
- **Down / fail / goal (plan § 8 Q4, Q8).** `SpaceShip::down()` is hull ≤ 0,
  for the rest of the mission: no flight, no weapons, not chased or targeted.
  The mission fails when every ship is down. The goal is `SpaceGoal::
  DestroyPriority { total }` ("Destroy the priority targets N"): the targets
  wait at the fissure from frame 0 (Hunter, Warden, Hunter, ...) and the
  mission succeeds when all are destroyed (success wins a same-tick tie).
  `SpaceParams::tier(players, seed, tier)` builds a mission from a density
  tier (the tier's priority-target count is the goal);
  `SpaceParams::mission(players, seed)` is `DEFAULT_TIER` (4: 300 trash, 23%
  Spitters, 2 priority targets); `priority_targets: 0` is a sandbox with no
  win (tests, `--no-goal`).
- **Density curve (M4, plan § 4).** `space::density::DensityProfile` is part
  of `SpaceParams` (so of the launch config and the rolled-back state, the
  same on every peer): `max_alive`, `ramp_start_pct` + `ramp_ticks`,
  `spawn_rate` (trash/s), `pack_size` range, `front_share`, `flank_range`,
  `shooter_pct`, `elite_pct`, `elite_affixes`, `role_pct`, `roles` (M5),
  `fleet` and `priority_targets`. `TIER_PROFILES` is the plan's placeholder table, every
  number a named field:

  | tier | max alive | ramp | spawn rate | pack | Spitters | elites | priority |
  |---:|---:|---:|---:|---:|---:|---:|---:|
  | 1 | 30 | 30 s | 4/s | 3–6 | 10% | 0% | 1 |
  | 2 | 80 | 40 s | 8/s | 4–8 | 15% | 2% | 1 |
  | 3 | 150 | 45 s | 15/s | 6–12 | 20% | 5% | 1 |
  | 4 | 300 | 60 s | 30/s | 10–20 | 23% | 10% | 2 |
  | 5 | 500 | 60 s | 50/s | 12–24 | 23% | 10% | 2 |

  Every tier: the cap starts at `RAMP_START_PCT` (25%) of `max_alive`,
  85% of packs come out of the fissure (`FRONT_SHARE`), the rest flank a
  random living ship 250–350 m out (`FLANK_RANGE`), spread 3–25 m around
  one centre. `for_players(n)` scales `max_alive` and `spawn_rate` by
  1 + 0.25 × (n − 1), `max_alive` capped at `MAX_ALIVE_CAP` (500).
  **Director** (the spawn phase, `Director` in the state): spawn credit
  (1/60 of an enemy) grows by `spawn_rate` a tick, capped at one pack; when
  it covers the next pack (rolled in `pack_size`) and the ramped cap
  (`cap_at(frame)`) has room, the pack is released at once from one place
  (as much as fits, at most `SPAWN_BUDGET`) and the credit restarts: pulses,
  not a trickle. Far trash is still recycled in the enemy phase.
  `DensityProfile::fixed(n)` is M1–M3's spawner (no ramp, refilled at
  `SPAWN_BUDGET` a tick, tier 4's mix) for `--enemies N`, the determinism
  gate's 500-enemy run and tests.
- **Events.** `SpaceEvent::key()` identifies an event within its frame
  (`(kind, id, id)`, like `SimEvent::key`), so the client's `fx::EventLog`
  dedupes re-simulated frames for both battles.
- **Targeting.** The lock cone (20°, 420 m) is measured from a **virtual
  eye** `CAM_BACK` behind / `CAM_UP` above the ship along its aim, the chase
  camera's offset, so the sim never reads the camera. `pick_batch` is the
  prototype's: fewest inbound first, priority first among equals, then
  nearest the crosshair, then lowest index; covered targets are skipped. The
  inbound counts include every player's missiles, so two ships don't
  overkill the same trash. The batch cooldown starts only when something
  launched.
- **Broad phase.** `grid::Grid` is `(cell key, enemy index)` pairs sorted as
  a total order; a query scans the covering cells and returns indices sorted
  ascending. Splash and burst use it for grid-sized enemies (radius ≤
  `GRID_RADIUS`, the Swarmer's); the few big ones (priority targets) are
  listed per step in `Scratch::big` and tested one by one after the grid
  candidates, so a Warden's 8 m radius doesn't widen every splash query.
  Nearest-ship, enemy shots and the lock cone scan linearly (≤ 4 ships; the
  cone only on firing ticks).
- **Defaults (reversible).** One fissure 450 m ahead; density tier 4 unless
  `--tier N` or Settings › Battle › 3D density tier picks another (the
  Command Console picker comes with the carrier redesign, TAKOAI-162); hit
  points are tenths of the prototype's; the priority targets don't respawn.
- **Client.** In the demo flow, `--battle 3d` or Settings › Battle › 3D
  battle (playtest) makes `flow::enter_battle` insert a `SpaceWorld` built by
  `mission::launch_space` from the same `MissionConfig` (one ship per
  loadout, the seed, `density_tier`: `--tier N`, else Settings › Battle ›
  3D density tier, via `flow::density_tier`) instead of a `SimWorld`; `flow::step_demo_space` steps
  it at 60 Hz with the local input (or `space::autopilot` under
  `--autoplay`, `--passive-last` to fail the last mission) and moves to the
  Result `RESULT_DELAY` frames after the end, with
  `mission::result_from_space` (goal line, success bonus only: 3D loot is
  M7). Under synctest / p2p `--battle 3d` registers `SpaceWorld` +
  `SpaceRollbackPlugin` instead of the 2D pair (`--tier N` or
  `--enemies N`, `--no-goal` for runs that must not end early) and reads
  input with
  `space::read_space_inputs`. Either way `space::SpaceViewPlugin` draws it:
  it builds its scene (a `Camera3d` that is also the UI camera, lights,
  fissures, HUD) the first frame a `SpaceWorld` exists, switches the 2D
  camera off, and tears it all down (2D camera back on, cursor freed) once
  the world is removed. The local camera, crosshair and ship rotation use
  the local undelayed aim (plan § 1.7); mouse look pauses with the pause
  menu. The run report adds a `3d mission` line (status, goal, kills, ships
  down).
- **Roles and elites in the client (M5).** Every kind has its model ID
  (`core.battle.model.<swarmer|spitter|lancer|bloater|brood|warden|hunter|gold_warden>`,
  the shield Warden is `warden`, the gold ring `gold_warden`), drawn as
  Art's TAKOAI-176 model since TAKOAI-182 (the distinct placeholder
  primitives stay in `models::placeholder` for unshipped IDs). Every
  instance of a role shares that model's mesh and material handles, so
  Bevy batches each (mesh, material) pair across all enemies; nothing is
  cloned per enemy. Models fly along their velocity (the placeholders'
  spins only apply to primitives). The clipped roles (Lancer, Bloater,
  Brood, Warden, Hunter, gold ring) play `idle` / `move` / `windup` /
  `attack` / `death` from sim state in `space::animate_roles`
  (`next_role_clip`, `RoleCue`): `windup` while `windup > 0` (Lancer charge
  line, Brood pulse) or a Blinking mark is up, `attack` once at the
  telegraph's end, during a Lancer dash and on each `ShotFired`, then
  `move` above 2 m/s, else `idle`; 0.15 s crossfades. A killed role
  model (a `Killed` event) stays as a corpse (`Pool::corpses`, `Dying`)
  playing `death`, despawned when it ends (≤ 3 s) or at once if a rollback
  brings the enemy back; a recalled one just goes. It is view only, read
  from the rolled-back state and deduplicated events. Swarmer and Spitter
  are rigid. An elite is drawn at its sim radius (140%) with a child
  `core.battle.model.elite_aura`: Art's unit-radius shell scaled by code to
  `AURA_SCALE` × the hit radius (§ 6 allows scaling the aura, never the
  creature). `space_roles` draws the telegraphs as
  world-space gizmos from sim state (charge line from `aim` while
  `windup`, blast sphere swelling with `Blast::progress_256`, Brood pulse,
  Warden range sphere + tether to every `shield_by` ally, Warding shimmer,
  Blink mark, burning spheres, chill ring) and the nearest 6 on-screen
  elites' name + affix labels. `space_hud` marks elites with a crown
  (goal roles keep brackets / double chevron), colours role pointers apart
  from trash, and counts role wind-ups in the edge glow; the goal line
  lists goal roles only. Captures: `--shots-every N` / `--shots-secs S`
  (default 4 / 10) let `--shots` write every tick for a 60 fps MP4.
- **Offscreen capture (TAKOAI-177).** `synctest --battle 3d --offscreen
  --shots DIR` builds the app without `WinitPlugin` (a `ScheduleRunnerPlugin`
  loop at 60 updates/s, the clock pinned to one tick per update, audio at
  `Volume::SILENT`), so no window, no app activation and no focus change: it
  works with the screen locked. The primary `Window` entity still exists,
  unbacked, at `OFFSCREEN_SIZE` (1280×720), so the HUD systems that read the
  window's size keep working; the battle camera gets
  `RenderTarget::Image(space::OffscreenTarget)` (plus `ShadowLodOrigin`, since
  no camera renders to a window) and `capture` takes `Screenshot::image` of
  it instead of the window. `capture` runs `CAPTURE_DRAIN_UPDATES` more
  updates after its last shot so in-flight readbacks are saved.
  `ci/capture-3d.sh OUT.mp4 [flags]` runs it and encodes the PNGs with
  ffmpeg (H.264, 60 fps) under `caffeinate -i -s` (see § Verifying
  determinism for why).
- **Readability, HUD, models (M3).** `space_hud` draws the plan § 3 layer
  from the sim's state, never writing it: markers and pointers are gizmos on
  a plane just in front of the camera (screen "height units"), so they keep
  their size at any distance. Edge glow is drawn as layered wide gizmo lines
  per sector (`GlowGizmos`), not a UI material: a cheap stand-in until a
  shader is worth it. Settings › Battle › 3D off-screen trash picks
  nearest arrows + glow (default), glow only, or nearest arrows only. Models
  come from `models::Models` by ID; every unshipped ID falls back to the
  prototype's primitive, so Art's models drop in with no code change.
  A model's clips named in `models::CLIP_NAMES` go into one animation
  graph; the ship's clip is picked each frame from its sim state and this
  frame's `SpaceEvent`s (`space::next_ship_clip`, TAKOAI-167) and played
  through `AnimationTransitions` (0.15 s crossfade). A shipped ship model
  must be centred on the hit sphere (the ship's transform is the sim
  position with no offset); its materials are used as exported and the
  battle camera's bloom on HDR (`Bloom::NATURAL` with
  `space::BLOOM_INTENSITY` = 0.3, TAKOAI-174) makes emissive parts glow. While
  none ships (TAKOAI-171), the placeholder ship is the player-tinted
  glowing cone (tip = forward) with a glowing white nose marker on the tip
  and a plain neutral-grey dorsal fin on top (`SHIP_NOSE_R`, `SHIP_FIN`):
  facing and up read from any angle, and the fin shows the scene light's
  colour on a neutral surface. Lighting: a white directional light
  (4000 lx), white ambient (250) and, per fissure, a violet point light
  (`FISSURE_LIGHT_LUMENS` 1e9 lm, `FISSURE_LIGHT_RANGE` 300 m, TAKOAI-174;
  it was 5e9 / 1500 m and tinted fissure-facing surfaces violet across the
  whole battlefield, TAKOAI-171), so the violet only shows near the fissure.
  Camera: vertical FOV 55° (`space::FOV`, client-only; the sim's virtual
  eye `CAM_BACK` / `CAM_UP` is unchanged and the lock-cone ring is
  projected from `FOV`, so it still matches the sim's cone). 3D
  sound: `audio::SpaceAudioPlugin` maps `SpaceEvent`s to the existing
  effects (no mixing or positional audio yet). With the 3D battle on, the
  Command Console's mission line and the Pilot's briefing say "Destroy the
  priority targets" (every 3D mission has that goal until M6; the count is
  the picked tier's).
- **Benchmark.** `cargo run --release -p oni-sim --bin space_bench` prints
  p50 / p99 / max step time at tiers 1 / 3 / 5 and a fixed 500 (tier 0 in
  the table) × 1 / 4 players, 600 ticks per row after 600 warm-up ticks
  (~0.5 s in all), with the ramp skipped (the held phase), scripted pilots
  holding fire into the front, the tier's Spitters and priority targets
  shooting (ships and priority targets made unkillable so the mission never
  ends). The scripted pilots kill faster than tier 5's pulses refill (~360
  alive on average), so the fixed-500 row keeps the true worst case;
  `--gate` fails if either 4-player p99 is over 1 ms (`ci/full-check.sh`).
  M4: worst p99 84 µs; M5 (roles, elites, fleet in the fixed rows): 106 µs.
  Re-run it in every milestone that adds sim work.

### Verifying determinism

```sh
cargo test                                                          # sim unit tests
cargo run --release -- synctest --headless --minutes 2 --players 4  # expect 0 mismatches
cargo run --release -- synctest --headless --minutes 1 --inject-desync  # negative control: must fail
```

`ci/determinism-gate.sh` runs these checks. It fails on any SyncTest
mismatch, on a run that doesn't reach its frame limit, and if the
`--inject-desync` negative control is *not* caught (non-zero exit plus a
reported mismatch), so the checker can't pass vacuously. Its full form (the
default knobs: 2D and 3D battles, 4 players, 2 sim-minutes, 500 enemies in 3D)
runs in `ci/full-check.sh` on request. The default run (`ci/check.sh`, which
`.github/workflows/determinism.yml` calls on every PR touching `crates/sim`,
`crates/client` or the Cargo manifests/lock) runs it 3D-only for 10
sim-seconds on the debug binary, as two SyncTests (TAKOAI-208): density
tier 5 with the roster fleet and no goal (`MAIN_3D="--tier 5 --no-goal
--fleet"`; the negative control uses the same flags), and tier 1 with its
goal, which reaches Success at frame ~175 (`TIERS_3D=1`, `TIER_FLAGS_3D=""`).
The fixed 500-enemy load runs only in the full form. The 2D battle is frozen
until M10. See `TESTING.md`.

Stalls (TAKOAI-177). bevy_ggrs only `warn!`s a GGRS error that is not a
checksum mismatch; the session then stops advancing and a headless SyncTest
(which has no other way to end) would spin forever. `stats::check_finished`
therefore fails a SyncTest after `SYNCTEST_STALL_UPDATES` (600) updates
without a new sim frame ("SYNCTEST STALLED"), and every step of
`ci/check.sh` and every run in `ci/determinism-gate.sh` has a hard wall-clock
timeout (`ci/timeout.sh`'s `with_timeout`, perl, kills the process group).
The 17-minute stall seen in M5 was not the sim: with the screen locked and
the display off, the Mac sleeps and runs only in short maintenance DarkWakes,
freezing every process in between. The ci scripts hold a `caffeinate -i -s`
power assertion for their whole run (`stay_awake`); `-i` alone does not stop
the drop back from a DarkWake.

## Netcode

Peers connect through a matchbox signaling server (WebSocket), then talk
directly over WebRTC data channels in a full mesh (1–4 players). GGRS
exchanges inputs over one unreliable channel; `net.rs` adapts it to ggrs 0.13
and can emulate latency/loss on outgoing packets.

```sh
cargo install matchbox_server --version 0.14.0 --locked   # listens on 0.0.0.0:3536
# every peer, same --players / --seed / --room:
cargo run --release -- p2p --players 3 --room 'ws://HOST:3536/oni?next=3'
```

`--room` names the server and the room; `next=N` starts the match once N peers
have joined. Handles are assigned by sorted peer id, so every peer agrees.
Other flags: `--bot`, `--headless`, `--minutes M`, `--input-delay`,
`--max-prediction`, `--desync-interval`, and the emulator's `--delay-ms`,
`--jitter-ms`, `--loss` (applied to each peer's outgoing packets, so the added
RTT is `2 × delay`). A p2p run exits non-zero if any desync was detected or the
signaling server can't be reached.

### Internet play: signaling, STUN, TURN

- **Signaling** must be reachable by every peer: run `matchbox_server` on a
  public host and use `ws://host:3536/...`, or `wss://` behind a TLS proxy
  (matchbox's native client supports TLS).
- **STUN** lets peers behind ordinary NATs find their public address. By
  default matchbox uses Google's public STUN servers. `--ice URL` (repeatable)
  replaces them; `--ice none` disables ICE servers (LAN / same machine only).
- **TURN** relays traffic when a direct path is impossible (symmetric NAT,
  strict firewalls). Pass `--ice turn:host:3478` (plus any STUN URLs) and put
  the credentials in `ONI_ICE_USERNAME` / `ONI_ICE_CREDENTIAL`. They are read
  from the environment so they never land in the repo, shell history or
  process list. matchbox 0.14 accepts a single ICE server entry, so one
  username/credential applies to all URLs (STUN ignores them).
- matchbox 0.14 has no "relay only" switch, so a TURN server can only be
  verified from two networks where a direct path really fails.

### Soak test

`ci/p2p-soak.sh` runs N headless bot peers plus a signaling server on one
machine: 4 peers, 5 minutes, 50 ms ± 5 one-way and 2% loss by default (`PEERS`,
`MINUTES`, `NET` override). It passes when every peer reaches the frame limit
with 0 desyncs. `NEGATIVE=1` makes peer 1 inject a desync and passes only if
every peer catches it. `EXTRA="--battle 3d"` soaks the 3D battle instead.
It takes real time, so CI doesn't run it. `ci/full-check.sh` runs the M4
soak: 4 peers, 5 minutes, `--battle 3d --tier 5 --no-goal` (`SOAK=0` skips
it).

### Frame pacing

Windowed synctest/p2p runs append a frame-pacing section to the run report
(`pacing.rs`; the demo flow has no run report and skips it).
Bevy renders pipelined (the main app updates frame N while the render thread
draws N-1), so each frame over 20 ms is attributed to the main update, render
prepare, swapchain acquire (`get_current_texture`, which blocks on vsync and
the compositor), or render graph + submit. A probe thread sleeping 1 ms in a
loop flags OS scheduler stalls, so a hitch caused by the machine can be told
apart from one caused by our code. `--frame-latency N` sets the swapchain's
`desired_maximum_frame_latency` for experiments.

Findings (TAKOAI-23, Apple M2, 60 Hz, same machine as the spike): main update p99
≈ 2.5–3.5 ms and sim + rollback p99 ≈ 1–2 ms, so the netcode and sim are not
the cause. Hitches are almost all late swapchain acquires, i.e. the macOS
compositor handing back a drawable after the vblank. Many coincide with
scheduler stalls on a loaded machine (load average 15–20 on 8 cores during most
runs), and two P2P peers in separate processes hitch at the same sim frames,
which only a system-wide cause can do. The rare long render-prepare spans land
in a different render stage each time, which also points to preemption rather
than one slow system. `--no-vsync` removes nearly all of them;
`--frame-latency 3` on Metal lets frames run uncapped and is not a fix.
Nothing needs fixing on the game side at current content. Re-measure on an
idle machine and with real content before optimising.

### Populated mission starts (TAKOAI-130, landed by TAKOAI-134)

`place_scattered` uses a separate seed-derived RNG stream and integer
geometry (the sim's `cos_q16` / `sin_q16` tables, no float trig) to place
3–5 groups (2–3 Swarmers, sometimes a Spitter) 480–1000 px from the origin,
with at least 280 px between group centres. Groups wait (`Enemy::dormant`)
until a ship comes within 320 px, a member takes damage, or a hit / kill
alerts neighbours within 160 px (`SimState::wake_dormant`, after
`kill_and_drop`). `dormant` is part of `Enemy`, so it is rolled back with
the rest of `SimState`; entities keep their `Vec` order. Fissure placement
and the director's RNG stream are unchanged. Elimination only: a Guardian
Hunt clears them in `with_kind` (the Guardian recalls everything anyway),
and the kill target is still `kill_target_for(seed)` (10 for now).

### Pilot walk animation (TAKOAI-130, TAKOAI-134, TAKOAI-136)

The Pilot frames are whole drawings (`design/ART_GUIDELINES.md`
§ Animation frames): each facing comes from one generated five-cell sheet in
`assets/authoring/`, and `pilot_walk_import` only keys out the background,
cuts, scales the whole sheet once and places each frame at the row-181
baseline. W, SW and NW mirror E, SE and NE. The SE and NE sheets were
redrawn per cell from the E stride (TAKOAI-135/136); see
`assets/authoring/README.md`.

Wei's Playtest #2b stutter had three causes, all client-side:

1. **Art** (on `master` until this landed): `pilot.e.walk_1` sat 18 source px
   left of its siblings, so E and the mirrored W hitched every cycle, and
   the old frames had boots pasted under a cut body. The TAKOAI-130 redraw
   fixes both; the frame contract test checks horizontal drift.
2. **Cadence**: a new frame every 12 px made the four-frame cycle 48 px,
   0.3 s at 160 px/s, about twice a natural walk. Compared with the CC0
   8-frame reference in `assets/reference/walk-8dir-ordinary-bumblebee/`
   (contact, down, passing, up per step; ~1 px bob), our four drawn frames
   are its key poses (contact, passing, opposite contact, opposite
   passing), so `STRIDE` is 24 px: a 96 px, 0.6 s cycle.
3. **Snapping**: any frame without movement reset `walked` and drew idle,
   so a waypoint or drag retarget flashed idle and restarted the cycle; and
   the 8-way facing came straight from the movement angle, so a path near a
   diagonal flipped the art between two facings. `step_pilot` now keeps the
   phase through turns and through stops shorter than `STOP_GRACE`
   (0.1 s); a real start begins on walk_1. `Facing::turned` keeps the
   current facing until the movement is `FACING_HYSTERESIS` (~10°) past the
   octant boundary.

Four drawn frames stay: the reference's extra four are in-betweens, and new
whole drawings need the art pipeline. If the walk still reads choppy, the
next step is 8 drawn frames per facing (a new generated sheet per facing).
`--autoplay --shots DIR --clip` captures all eight strides in the real
window (`11c-stride-<dir>-*`).

## Procedural galaxy

`crates/galaxy` (TAKOAI-150) generates our own galaxy with a Milky-Way-like
star distribution from one `u64` seed, and builds the skybox for a mission
from the player's galactic position. It has no Bevy dependency. The first
user is `proto_flight` (`src/sky.rs`).

**Model** (`model.rs`, units pc, galactocentric, +z = north galactic pole).
Field stars are split into ten kinds (O, B, A, F, G, K, M dwarfs, giants,
supergiants, white dwarfs). Each kind's density is the sum of:
an exponential thin disk (radial `exp(-R/L)` with a logistic outer edge,
vertical `exp(-|z|/h)` with a per-kind scale height: young kinds sit lower),
modulated by logarithmic spiral arms (`((1+cos φ)/2)^k`, normalised to mean
1 per radius, so the arms move stars without changing the totals; young kinds
have high arm contrast); a thick disk; a triaxial exponential bulge/bar; a
cored power-law halo. Old components (thick disk, bulge, halo) carry no O/B/A
or supergiants, the bulge has twice the giants. Normalisation is solved at
start-up: the field density at `sun` is `local_density`, the mix there is the
target mix (the arm phase is chosen so `sun` sits at mean arm density), and
the thick disk and bulge are their stated fractions of the integrated counts.
A dust layer gives extinction along any line (`exp` disk, arm-enhanced).

**Generation** (`catalog.rs`). Each kind has its own cube grid
(`KindInfo::sector_pc`: 10 pc for M dwarfs, 500 pc for supergiants). A
sector's candidates are `Poisson(bound × volume)`, `bound` an upper bound of
the kind's density in the sector (every component falls off with R, |z| and r,
so evaluate at the box's closest point); candidate `i` sits uniformly in the
sector and is kept with probability `density/bound`. This samples the density
exactly, so sector edges are seamless and a star's existence never depends on
where a query starts. Clusters / OB associations are a separate grid
(`CLUSTER_GRID`): centres follow the young disk, members are Gaussian around
the centre, grouped by kind in index ranges so a distant cluster only
generates its bright kinds. `StarId { grid, sector, index }` is stable and
`Galaxy::star(id)` regenerates the record. `Lore` holds empty slots (name,
faction, threat, resources) for later travel designs.
Box queries (`stars_in_box`, TAKOAI-196) test each candidate's position
against the box before its density test, skip clusters whose reach (4 radii)
misses the box before theirs, and draw a member's coordinates axis by axis,
stopping at the first one outside; a batch of queries can share a
`ClusterCache` of whole cluster sectors. All of this gives exactly the stars
of the plain filter (checked bit for bit against the old code), only faster.

**Sky build** (`sky.rs`, at mission load, outside any rollback schedule).
1. `visible_stars`: per kind, only sectors within the distance where the
   kind's brightest star reaches `mag_limit` (cheap distance and magnitude
   tests before the density test, extinction last); work is split into
   (grid, x-slab) tasks on a thread pool and sorted by (magnitude, id), so
   the result does not depend on the thread count.
2. Glow: rays on a 48² grid per face (including the edges, so faces meet)
   integrate the luminosity density of stars *fainter* than the drawn limit
   at each distance (per-kind luminosity tables), plus an H II haze from the
   young-star density, dimmed and reddened by the dust in front; bilinearly
   upsampled.
3. The brightest `background_stars` are splatted as energy-conserving Gaussians
   (into every face their footprint touches). Texels store radiance, so stars
   + glow = the model's total starlight (since TAKOAI-155: minus undrawn
   stars brighter than `glow_floor_mag`).
Pixel values are V flux (1 = a magnitude-0 star) per face-centre texel times
`exposure`. Colours are placeholders from the spectral class until Art sets
the sky's look. proto_flight packs the faces to `Rgba16Float` and shows them
with Bevy's `Skybox`; galactic (x, y, z) maps to world (x, z, −y).

**Determinism choice.** All generation maths is `f64` with `libm` (`exp`,
`log`, `cos`, `atan2`, `pow`, `sqrt`, ...), never the platform's `f64`
methods; hashing and the RNG are integer splitmix64. IEEE `f64` add/mul/div
are exact-rounded and Rust does not contract to FMA, so the same seed and
position give bit-identical stars on every machine (multiplayer only needs to
send seed + position). The galaxy is not in the rollback state: it is static
per mission and only drives presentation; if mission rules ever read star
data, they read it at mission setup from these deterministic functions.

**Tuning constants** (`GalaxyParams::default()`, `KINDS`, `SkyParams::default()`):

| constant | value | reference |
|---|---|---|
| `sun` | (8200, 0, 20) pc | Sun-like position |
| `local_density` | 0.1 stars/pc³ | solar neighbourhood |
| `thin_scale_length` / per-kind `scale_height` | 2600 pc / 300 pc (O 50, B 90, A 150, F 230, supergiants 60) | thin disk |
| `thick_scale_length` / `thick_scale_height` / `thick_fraction` | 2000 pc / 900 pc / 10 % of disk stars | thick disk |
| `disk_edge` / `disk_edge_width` | 15 000 / 800 pc | disk truncation |
| `bulge_fraction` / `bar_axes` / `bar_angle_deg` | 20 % / (900, 350, 280) pc / 27° | bulge/bar |
| `halo_local_fraction` / `halo_core` / `halo_power` | 0.5 % / 1000 pc / 3.5 | stellar halo |
| `arms` / `arm_pitch_deg` / `arm_sharpness` / `arm_fade` | 4 / 12° / 6 / 2.5–4 kpc | spiral arms |
| per-kind `arm_amp` | O 0.95, B 0.9, A 0.6, F 0.35, others 0.2 | young stars trace arms |
| main-sequence mix (`MS_TARGET`) | M 76, K 12, G 7.6, F 3, A 0.6, B 0.13, O 0.00003 % | TAKOAI-150 |
| `WD_SHARE` / `GIANT_SHARE` / `SUPERGIANT_SHARE` | 6 % / 0.2 % / 0.0001 % of field stars | |
| `binary_fraction` | 0.5 | |
| `dust_av_per_kpc` / `dust_scale_height` / `dust_scale_length` / `dust_arm_amp` | 1.0 mag / 100 pc / 3200 pc / 0.5 | extinction |
| `cluster_local_density` / `cluster_scale_height` / `association_fraction` | 1e-6 /pc³ / 70 pc / 15 % | clusters, OB associations |
| `SkyParams`: `face_res`, `mag_limit` | 1024, 7.5 | sky build (TAKOAI-150 drew 40 000 stars; the count is now `background_stars`, see below) |
| `SkyParams`: `exposure`, `glow_gain`, `nebula_gain` | 40, 2, 0.6 | placeholder look (Art) |

### Universe, galaxy types, notable systems, moods (TAKOAI-155)

**Universe** (`universe.rs`, units pc, universe frame). `Universe::new(seed,
UniverseParams)` builds 20 galaxies (TAKOAI-196; 100 before) in a small
cosmic web: 4 nodes (groups and rich clusters, minimum spacing 2.5 Mpc in an
8 Mpc cube, lognormal richness) joined by filaments (each node to its 2
nearest; 4–5 filaments). Major galaxies
(55 %) sit Gaussian around a node, along a filament (transverse σ 200 kpc) or
in the field; their type follows the morphology–density relation (ellipticals
and lenticulars in rich node cores, spirals and irregulars on filaments). The
other 45 % are dwarf satellites of the majors (host ∝ mass, 30–300 kpc). Each
galaxy has a stable `GalaxyId` (index), a `GalaxyRecord` (type, position,
orientation axes, size scale, radius, star count, own seed, `MoodId`,
environment, `GalaxyParams`, empty `GalaxyLore` slots). Galaxy 0 is home: the
TAKOAI-150 Milky-Way preset with the universe seed as its galaxy seed, so
universe seed 1 reproduces the TAKOAI-150 galaxy exactly. With 5 seeds the
Clark–Evans ratio (mean nearest-neighbour distance / uniform) is 0.33–0.46
and ξ(<0.5 Mpc) is 11–51: still clearly clustered. **Every type at least
once:** 20 galaxies can miss a type by chance (seed 1 drew no elliptical), so
for each missing major type the best-placed galaxy of a type that occurs more
than once takes it (early types: the richest node core; others: filaments and
field), and the same for dE / dIrr among the dwarfs (dE near old or close
hosts); the record is redrawn from its own RNG stream, home never changes.
Seed 1: 7 SB, 1 S, 1 S0, 1 E, 1 Irr, 7 dE, 2 dIrr.

**Galaxy types** (`presets.rs`). One parameterised model; a type draws its
`GalaxyParams` from ranges with the galaxy's RNG: size scale `s` on every
length, mass via `total_stars` (∝ s² with scatter; the model rescales every
component and the cluster and dust densities to it), arms (count, pitch,
sharpness; 0 for S0/E), bar or round bulge, `bulge_fraction` (0.97 for
ellipticals), `young_factor` (0 = no O/B/A/supergiants or clusters, > 1 =
star-bursting), `height_scale` (puffier dwarfs and irregulars), `extent`
(where glow rays stop and maps end) and, for irregulars, star-forming
`clumps` (lopsided Gaussian boosts of the young population). Ellipticals and
lenticulars have no young stars at all. `GalaxyParams::default()` is unchanged
(all new fields neutral), so the TAKOAI-150 galaxy and its tests are
bit-identical.

**Notable systems** (`notable.rs`). `Galaxy::notable_systems(NOTABLE_COUNT)`
picks 40 real generated stars per galaxy (TAKOAI-196; 100 before):
positions are drawn exactly ∝
`Σ density × mean_flux^0.35 × arm_factor(0.8)` (rejection over a cell grid
with the per-kind density bounds), then one star in a small box around the
point (≈ 40 neighbours) is chosen ∝ `luminosity^0.3`. Result: they follow the
bulge and the arms (mean arm profile 3 at disk positions), G/K/M stay the
majority with F/A/giants over-represented, ellipticals have no O/B. Each
carries its `StarId` and the `Lore` slots. Deterministic: every sample has
its own RNG stream, neighbourhoods are gathered on all cores (dev build:
5–50 ms per galaxy, all 20 galaxies ≈ 0.35 s; done once per galaxy).
The sampling grid's cell bounds are also split over the cores.

**Sky from inside a galaxy** (`Galaxy::build_sky_scene(obs, params, Scene)`):
1. background stars: the brightest `background_stars` (tuning constant,
   default 500; presets 0 / 500 / 2000), gathered from m 4.5 down in 1-mag
   steps only as deep as needed;
2. diffuse glow as before, holding the light of every star fainter than the
   faintest drawn one but never brighter than `glow_floor_mag` 6.5 (brighter
   undrawn stars would grey the whole sky); the mood tints the starlight
   (band colour, haze blend) and colours the H II haze;
3. other galaxies: each galaxy's face-on look (96² radiance grid, computed
   once per universe) is projected as an oblate disk (apparent axis ratio
   `√(cos²i + q0² sin²i)`) at its true direction, size and surface
   brightness, dimmed and reddened by the host's dust in that direction;
   sub-1.5-pixel galaxies are points with their total flux;
4. notable systems: core + halo + wide glow Gaussians; apparent magnitudes
   past `notable_soft_mag` are compressed and capped at `notable_faint_mag`
   so all of them read as glowing systems, brighter ones bigger;
5. the mood's background floor.
`build_sky(obs, p)` is the same with an empty scene and the raw mood.

**Moods** (`mood.rs`): `MOODS` = natural, void violet, pearl teal from
`design/art/space-sky/palette-rules-v1.md` (background, band, two haze
colours, haze strength, nebula and exposure multipliers). Home is natural;
other galaxies pick one from their RNG. Art adds more and tunes them.

Universe tuning constants (`UniverseParams::default()`, `notable.rs`, `SkyParams::default()`):

| constant | value | meaning |
|---|---|---|
| `galaxies` / `dwarf_share` | 20 / 45 % (11 majors, 9 dwarfs) | galaxy count; dwarf satellites (TAKOAI-196: 100 before) |
| `box_pc` / `nodes` / `node_spacing` | 8 Mpc / 4 / 2.5 Mpc | node placement (TAKOAI-196: 12 / 7 / 3 before) |
| `richness_sigma` / `node_radius` | 0.6 / 350 kpc × richness^⅓ | node size |
| `filament_links` / `filament_width` | 2 / 200 kpc | filaments |
| `node_share` / `filament_share` | 55 % / 37 % of majors (rest field) | environments |
| `satellite_range` | 30–300 kpc × √scale | dwarf distances |
| type mix by environment | rich core E 45 S0 30 SB 10 S 10 Irr 5; group 15/20/30/25/10; filament+field 5/10/40/30/15 % | morphology–density |
| `NOTABLE_COUNT` / `NOTABLE_LIGHT_POWER` / `NOTABLE_ARM_BOOST` / `NOTABLE_LUM_BIAS` / `NOTABLE_NEIGHBOURS` | 40 / 0.35 / 0.8 / 0.3 / 40 | notable systems (TAKOAI-196: 100 before); 20 × 40 = **800 travel targets** |
| `background_stars` (`BACKGROUND_STARS`) / `BACKGROUND_PRESETS` | 500 / 0, 500, 2000 | resolved background stars |
| `gather_mag_start` / `mag_limit` / `glow_floor_mag` | 4.5 / 7.5 / 6.5 | gather depth, glow floor |
| `notable_soft_mag` / `notable_compress` / `notable_faint_mag` / `notable_gain` | 1.5 / 0.1 / 2.5 / 1 | notable brightness (look) |
| `notable_halo_px` / `notable_halo_share` / `notable_glow_scale` / `notable_glow_share` | 3 px / 30 % / 5× / 15 % | notable halo (look) |
| `galaxies_gain` / `background_gain` | 3 / 0.15 | other galaxies, mood floor (look) |
| `CLUMP_CLUSTER_AMP` | 0.3 | clump contrast of clusters (field young stars use `arm_amp`) |

Tools: `cargo run -p oni-galaxy --release --bin galaxy_tool -- universe OUT.png`
(universe map + galaxy table), `-- map OUT.png --galaxy G` (top-down map with
notable systems), `-- sky OUT.png --galaxy G --pos P --bg N` (panorama; P 0–2
named, 3+ notable systems), `-- sky-at OUT.png X Y Z --galaxy G`, `-- bench`
(build times per background setting and galaxy type), `-- systems OUT.csv
[--galaxy G]` (every attribute of every system record, TAKOAI-197; `-` =
stdout), `-- system` / `zoom-galaxy` / `zoom-board` (zoom-in images,
TAKOAI-199, below). Tests:
every `oni-galaxy` test is in one binary (`tests/galaxy_tests/`: `distribution`,
`universe`, `atlas`, `system`, `zoom`) so they run side by side and share one computed atlas;
all of them together take ≤ 1 s wall in the dev build (TAKOAI-196, TESTING.md),
including every galaxy's notable systems, the golden id test and the records
of all 800 systems (0.72–0.75 s, TAKOAI-197).
`cargo test -p oni-galaxy --release -- --nocapture` prints the histograms and
the universe statistics (part of `ci/full-check.sh`). The default run uses the
dev profile, where `oni-galaxy` and `libm` are built with `opt-level = 3`.

### Atlas and stable system ids (TAKOAI-196, star system plan G1)

`atlas.rs` is the query API the game, tools and the later telescope use
(`design/STAR_SYSTEM_PLAN.md` § 1.3). A **system** is one of a galaxy's
notable stars, `SystemId { galaxy: GalaxyId, star: StarId }` (`Ord`, `Hash`,
serde: saves store it). `Atlas::new(seed)` / `Atlas::shared()`
(`UNIVERSE_SEED` = 1, one universe for every player, plan D3) holds the
universe and, per galaxy, its systems in a `OnceLock`: `systems(g)` computes
one galaxy on first use, `warm(&[g])` / `warm_all()` compute many on all
cores (≈ 0.35 s for the whole universe in the dev build). Queries:
`star`, `rank`, `designation` (`G{galaxy:02}-{rank:03}`, a label only) and
`by_designation`, `home()` (the home galaxy's system nearest the Sun-like
position, plan § 4.1), `position` / `distance` (universe frame; same galaxy =
galactic distance), `search(&Filter)` (galaxies, spectral classes, kinds,
binary, designation substring; G2 record filters: faction, threat range,
minimum fissure activity, has planets / belts / stations, resource; player-state
filters on the `StarChart` come with the telescope, G7), `nearest(from, n, max_pc, Scope::Galaxy | Universe)`,
`galaxies_near`, `visible_from(at)` (the host's other systems with the
magnitudes the sky draws, plus every other galaxy: what a telescope can pick)
and `sky(at, &SkyParams)` (the cubemap from the system; its own star is left
out by `min_star_distance`). Every result is sorted by a stable key
(`SystemId`, `GalaxyId`, or distance then id), so nothing depends on thread
or hash order. **Stability:** `GENERATOR_VERSION` = 1; the golden test
(`tests/galaxy_tests/atlas.rs`) pins the galaxy-record hash, the hash of every
galaxy's system ids in designation order and the home system's `StarId`. A
generator change that moves them must bump the version, add a save migration
(nearest system in the same galaxy, plan § 2.4) and update the golden values.

### System records (TAKOAI-197, star system plan G2)

`Atlas::system(id) -> Option<System>` generates the full record of a system
from the universe seed and its `SystemId` (`system.rs`, plan § 2). Nothing is
cached or stored: the save will keep only ids. A record is `designation`,
an optional generated `name`, the `Star`, and:

- **`Physics`**: mass and radius (main sequence: `M = L_V^(1/3.5)` clamped to
  the kind's mass range, `R = M^0.8`; giants / supergiants: seeded mass,
  `R` from Stefan–Boltzmann; white dwarfs: 0.5–1 M☉, `R ∝ M^-1/3`),
  bolometric luminosity `R² (T/5772)⁴`, age (cluster members: the cluster's
  age; field stars: uniform up to min(12 Gyr, `10 Gyr × M^-2.5`),
  ellipticals skew old), [Fe/H] (galaxy-type mean − 0.3 dex per galaxy
  radius + scatter), the companion when `binary` (mass ratio 0.1–1,
  separation log-uniform 0.1–1000 AU), habitable zone `sqrt(L / [1.1, 0.53])`
  AU and snow line `2.7 sqrt(L)` AU.
- **`Bodies`**: planets (Poisson count by kind, orbits geometric from an
  inner edge ∝ `sqrt(L)`, pushed past a companion's unstable zone
  `[0.3, 3.5] × separation`; class from the orbit: lava inside 0.4 × the HZ
  edge, temperate in the HZ only around stars < 10 000 K and ≥ 1 Gyr old,
  rocky otherwise inside the snow line, gas / ice giants and ice worlds
  beyond it, a few hot giants), 0–2 belts (past the last rocky planet, past
  the outermost planet; debris in young systems) and 0–3 stations (only with a
  faction, fewer as threat rises).
- **`Traits`**: fissure activity 0–3 (more near the bulge and in hazardous
  galaxies), threat 0–5 (home galaxy: `log2(1 + d/2 kpc)` from home, max 3;
  other galaxies: 1 + their seeded hazard; + elliptical cores, irregulars,
  fissures, ±1 jitter), faction (nearest of 3 seeded regions per galaxy, one
  of 6 placeholder `FactionId`s; none at threat ≥ 4) and resources
  (`core.resource.*` content ids with richness 1–3 from the bodies, plus
  stellar plasma around O/B/supergiants, degenerate matter at white dwarfs,
  void crystal at fissure activity ≥ 2).

Each value group draws from its own stream, `hash(universe seed, galaxy seed,
StarId, system::stream::*)`, so changing one rule never reshuffles another.
`libm` maths only. `System::validate()` checks every invariant (orbits
ordered and outside the star and the unstable zone, classes where the rules
put them, HZ inside the snow line and around 1 Earth flux, belts clear of
planets and of each other, stations only with a faction, ranges). All
tuning constants are at the top of `system.rs`. **Stability:**
`SYSTEM_RULES_VERSION` = 1; `tests/galaxy_tests/system.rs` pins a golden
hash of all 800 records. A rule change bumps it; it needs no save migration
(saves store ids, `GENERATOR_VERSION` covers those). Authored names (by
designation) and the per-system mission mapping come later (plan § 2.2, G9).

### Battle sky from the mission's system (TAKOAI-198, star system plan G3)

Every 3D mission flies in a star system (`design/STAR_SYSTEM_PLAN.md` § 5.1,
D11) and shows that system's sky. `MissionConfig.system: SystemId` is the
save's star chart's `current` system (G4, below; a new game: the home system
`starmap::home()`, `G00-019`), or `--system G04-000` for one run (demo flow
and SyncTest / p2p; SyncTest / p2p have no save, so home). It is view only: no sim
input, not in the rollback state; every peer builds its own sky.

* **Build.** `starmap::MissionSky::request(system)` spawns `build_sky` on
  Bevy's `AsyncComputeTaskPool`: `Atlas::sky` (the cube, 1024² faces), the
  f16 pack and the sun, all off the main thread; `poll_sky` adds the finished
  `Image` to `Assets` and logs the timings. A request for the system that is
  already built or building is a no-op. The demo flow requests it on entering
  Loading (stage 2, in parallel with the images; the bar's last quarter,
  "Charting the sky of G00-019..."), and Battle waits for it; a failed build
  never blocks the mission (logged; the plain `ClearColor` stays). SyncTest /
  p2p `--battle 3d` request it at start-up (no loading screen) and the sky
  appears when ready (~0.2 s). One `Atlas` per run (`starmap::atlas()`).
  Measured on the M-series laptop, release, 1024²: 90–190 ms per sky
  (TAKOAI-198 report); the opt-in `full_size_build_timing` test checks < 1 s.
* **Attach.** `StarmapPlugin` (added by `SpaceViewPlugin`) inserts the
  `Skybox` on the camera marked `SkyCamera` (the battle's `MainCam`), spawns
  the sun and sets the `SunLight` (the battle's `DirectionalLight`) to the
  star's direction and colour. The sun entities follow the camera (no
  parallax, like the skybox) and despawn when the camera goes.
* **Sun.** The observer is `BATTLE_STAR_OFFSET_AU` (3 AU) from the star, so
  the cube is built at the star's position and the star itself is left out
  (`min_star_distance`). Its direction is a pure function of the `SystemId`
  (seeded azimuth, elevation in `SUN_ELEVATION_DEG`, so ships are always lit
  from above); colour = the star's placeholder colour, brightest channel 1.
  Drawn as an unlit emissive disc plus an additive glow billboard with a
  procedural radial texture (placeholder until Art tunes it). The light keeps
  the battle's 4 000 lx in every system.
* **Far-galaxy LOD** (plan § 5.2, `galaxy::galaxy_lod`, in `oni-galaxy`):
  from a galaxy's apparent radius in cubemap pixels and its distance. Within
  `LOD_FULL_PC` → **full**: glow + its real notable systems
  (`Atlas::neighbours`, moved into the host frame, drawn like the host's);
  else below `LOD_POINT_PX` → **point**; else **glow** + `lod_stars(r_px)`
  stylised bright points, sampled ∝ the face-on brightness with the galaxy's
  seed (`lod_points`; not real stars, not pickable, D10). In today's
  universe G12 (dE, 32 kpc from G08) and G13 (40 kpc from G04) see a full
  neighbour.
* **Maths.** The LOD and the cube are `libm` like the rest of `oni-galaxy`.
  The sun direction and size use `f32`/`f64` std trig: presentation only,
  outside rollback, allowed by the determinism rules.

| constant | default | where | meaning |
|---|---|---|---|
| `LOD_POINT_PX` | 1.5 px | galaxy `sky.rs` | below: a galaxy is one point |
| `LOD_STARS_MIN_PX` / `LOD_STARS_FULL_PX` / `LOD_MAX_STARS` | 4 / 64 px / 20 | galaxy `sky.rs` | stylised points on a far galaxy, 0 → 20 with apparent size |
| `LOD_STAR_SHARE` | 0.02 | galaxy `sky.rs` | light of each stylised point, share of the galaxy's |
| `LOD_FULL_PC` | 50 kpc | galaxy `sky.rs` | closer galaxies draw their notable systems |
| `BATTLE_STAR_OFFSET_AU` | 3 AU | starmap `sun.rs` | observer offset from the system's star |
| `SKY_FACE_RES` | 1024 | starmap `lib.rs` | battle cube face size |
| `SUN_ELEVATION_DEG` | 15–45° | starmap `sun.rs` | the sun's elevation over the battle plane |
| `SUN_ANG_RADIUS_DEG` / `_CLAMP` | 1.2° / ×0.7–3 | starmap `sun.rs` | disc size for a Sun-sized star, × R^¼ |
| `SUN_DISC_EMISSIVE` / `SUN_GLOW_EMISSIVE` / `SUN_GLOW_SCALE` | 25 / 3 / 14 | starmap `sun.rs` | disc and glow brightness, glow size in disc radii |
| `SUN_DISTANCE` / `SUN_ILLUMINANCE` | 5 000 m / 4 000 lx | starmap `sun.rs` | sun placement from the camera, the light |

### Star chart and save v7 (TAKOAI-200, star system plan G4)

`galaxy::StarChart` (`chart.rs`, plan § 2.4) is everything the player did in
the universe; everything generated stays out of it. Fields: `universe_seed`,
`generator` (the `GENERATOR_VERSION` it was made with), `current` (where the
carrier is), `observed: BTreeMap<SystemId, u8>` and `galaxies_observed:
BTreeMap<GalaxyId, u8>` (levels 1–3, 0 never stored; `observe` only raises),
`visited: BTreeSet<SystemId>` and `links: BTreeSet<Link>` (the player's
tunnels, `Link { a, b }` with `a < b`; G8 adds the rules that open them).
The **starter links** (D7: home to its `STARTER_LINKS` = 2 nearest systems
in the home galaxy) are generated by `starter_links(&atlas)`, never stored;
`chart.all_links(&atlas)` is both. `StarChart::at_home` starts a player at
`Atlas::home()`, visited and surveyed; `arrive(s)` moves `current` there and
marks it visited and level 3 (plan § 4.3). The maps keyed by an id serialise
as sorted `[id, level]` pairs (JSON keys must be strings), so a chart always
writes the same bytes whatever order it was built in.

`SaveGame::star_chart` (save **v7**, `#[serde(default)]` → `home_chart()`).
`save::migrate` gives every v1–v6 save a new chart at home, then normalises
the chart and checks it against the run's atlas (`StarChart::validate`: same
universe seed and generator, every id a system / galaxy). A chart that fails
resets to home with a warning (nothing to keep yet; a generator bump will
come with a real migration, plan § 2.4). `config_from_save` sets
`MissionConfig.system = star_chart.current`; `mission::mission_system(flag,
save)` is the one rule (flag, else chart, else home) for the loading
screen's sky and the launch. The dev flag `--chart-current G04-000` calls
`save::set_chart_current` before the app starts: it arrives there in the
saved chart (a new game is stored if there is no save) and the run flies
there. `--system` stays a one-run override and is never saved.

### Star viewer (TAKOAI-202, star system plan G6)

`cargo run -p oni-starmap --bin star_viewer`: a tool like the model gallery
that browses the universe without the game (usage in `TESTING.md`). The Bevy
binary is thin; what it shows comes from `starmap::viewer`, tested headless:

- **Attributes per level.** `system_lines` / `galaxy_lines` list every
  attribute once, each tagged with the level that reveals it (plan § 3.2
  table; `DEV_LEVEL` = raw generator values no player level shows). The
  level buttons filter them; reveal-all shows all, the hidden ones muted and
  tagged `[L2]` / `[dev]`. The Zoom mode draws the zoom-in image at the same
  level (reveal-all: 3).
- **Maps.** Galaxy mode is `Galaxy::render_map` (720², 0.75 × extent, built
  once per galaxy) with the systems drawn on top (filtered-out ones dim) and
  rings on the selection (white) and the chart's current system (green).
  Universe mode is `Universe::render_map`; its projection is now public
  (`galaxy::map::UniverseProjection`, same pixels) so the viewer can ring
  and pick galaxies.
- **Sky** opens the telescope (G7, below) at the selected system on the
  scratch chart; Esc returns to the viewer. Observations land in the scratch
  chart (S saves it). `--telescope-board OUT.png` renders four scripted
  telescope stills offscreen and stitches them 2×2.
- **Scratch chart.** A `galaxy::StarChart` (G4) of its own, in a JSON file
  (`save_chart` / `load_chart`; default
  `~/Library/Caches/oni-spacewar/star_viewer_chart.json`, or `--chart FILE`),
  never the game's save. "Set current" is `arrive` (visited, level 3); a
  file that fails `StarChart::validate` is refused. "Chart's" sets the level
  buttons to the chart's observation of the selection. Tunnel editing and
  routes (G8) get the bar's free space.

### Telescope (TAKOAI-203, star system plan G7)

`starmap::telescope` holds the rules (no app, tested headless) and
`starmap::telescope_view::TelescopePlugin` the view.

- **Opening.** Any screen sends `OpenTelescope { at, focus }`; Esc or
  `CloseTelescope` closes it. It spawns its own `Camera3d` (the sky, order
  100, viewport left of the panel and below the bar) and `Camera2d` (its UI,
  order 101) on render layer 29, so nothing of the opener's 3D scene shows
  through, and a UI root at `GlobalZIndex(i32::MAX - 16)` that blocks the
  opener's buttons. **Modal input:** its input system runs in `PreUpdate`
  after UI focus, reads what it needs (its own held-key set from
  `KeyboardInput` messages), then `reset_all`s the keyboard and mouse and
  zeroes the mouse motion / scroll, so the opener's `Update` systems see
  nothing while it is open; no opener needs a run condition
  (`telescope_closed` exists for ones that want it). Tools that render
  offscreen set `TelescopeTarget`.
- **Chart.** It reads and observes into `TelescopeChart`; the opener copies
  its chart in before opening and applies each `TelescopeObserved { target,
  level }` to its own save. It never touches the save itself.
- **Sky.** The battle's cubemap of `at` (`build_sky` at `SKY_FACE_RES`,
  off-thread), or the `MissionSky` image when that is the same system and
  size. No sun: the observer is at the star.
- **Looking.** Drag or WASD / arrows turn (rate follows the FOV), the wheel
  zooms the vertical FOV between `TELESCOPE_MAX_FOV_DEG` (90°) and
  `TELESCOPE_MIN_FOV_DEG` (2°). `View` is the camera as pure maths
  (`Quat::from_euler(YXZ, yaw, pitch, 0)`, vertical FOV, Bevy's projection);
  `project` / `ray` are exact inverses (tested).
- **Targets and picking.** `sky_objects` = `Atlas::visible_from` (the same
  lists the sky draws) plus the notable systems of every galaxy the chart
  has at level ≥ 2 (their directions through the universe frame into the
  host's frame, magnitudes without extinction). A click (press and release
  within 4 px) picks the nearest shown system within `PICK_RADIUS_PX`
  (12 px, ties to the lower id), else the smallest galaxy whose projected
  ellipse (axes floored at 12 px) contains the cursor. Hover shows a ring.
- **Labels.** The selection and the hover first, then brightest first (ties
  by target), skipping any box that overlaps one already placed or leaves
  the sky area. Limits: systems brighter than `LABEL_MAG_WIDE_SYSTEM` (23)
  and galaxies brighter than `LABEL_MAG_WIDE_GALAXY` (8) at 90°, both
  `LABEL_MAG_PER_ZOOM` (5) magnitudes fainter per ×10 of zoom. Two limits
  because the notable systems seen from inside a disk are mag ~19–60 (dust)
  and the galaxies ~1–13. Text per level: designation (0), + class / type
  (1), name at 3. With a filter on, every match is labelled.
- **Filter bar.** The viewer's `Filters` over `Atlas::search` for the host
  and resolved galaxies; a filter only matches systems observed to the level
  that reveals its attribute (faction, bodies: 2; threat, fissures,
  resources: 3), so it never leaks unobserved values.
- **Observing.** `OBSERVE_SECONDS` (3 s, real time: UI, not simulation) with
  a progress ring; then `observe` raises the target by one level. Range caps
  (`range_cap`): level 3 within `OBSERVE_FULL_PC` (10 kpc since G8: 28 of
  the home galaxy's 39 other systems from home; 3 kpc reached 1) in the same
  galaxy, 2 across it and for other galaxies and their systems within
  `OBSERVE_NEIGHBOUR_PC` (1 Mpc), 1 beyond; the galaxy you are in is not a
  target. A system in another galaxy needs that galaxy at level 2 first.
  Levels only go up (`StarChart::observe`), visiting sets 3 (`arrive`).
- **Side panel.** The viewer's attribute lines at the target's level,
  Observe (or why not), Zoom-in (the G5 image at the current level, cached
  per key), Deselect, and the Wormholes block (G8, below).
- **Where it opens.** `star_viewer` (Sky) and the client's F8 debug key on
  the Title and Carrier screens (`crates/client/src/telescope.rs`, plan
  § 8 D12), which writes observations into the save and stores it. Not in
  battle. The carrier redesign decides its real place.
- **Maths.** Presentation only: `f32` / `std` trigonometry is fine here
  (nothing reaches the simulation).
- **Look.** Placeholder rings, labels and panel; Art designs the telescope
  UI afterwards.

### Wormholes and travel (TAKOAI-205, star system plan G8)

`galaxy::wormhole` holds the rules (pure, no Bevy, tested in
`tests/galaxy_tests/wormhole.rs`); every UI shows the same `Refusal::text`.

- **Graph.** `StarChart::all_links`: the generated starter links (home to
  its 2 nearest systems) plus the chart's tunnels, `Link { a < b }`, two-way.
- **Opening** (`can_open(atlas, chart, a, b, tier, funds) -> Result<Cost,
  Refusal>`, `open` also stores the link). Checked in this order: already
  linked (a starter link counts); `b` below level 2 (or, in another galaxy,
  its galaxy below level 2); out of the tier's reach (`reach`: 1 = 5 kpc
  (2 kpc in the plan; raised in TAKOAI-207: home then reaches 3 systems at
  tier 1, its 2 starter links and one new tunnel target, G00-033),
  2 = 10 kpc same galaxy; 3 = the whole galaxy and galaxies within 1 Mpc,
  centre to centre; 4 = anywhere); can't afford. `funds` is an argument
  because the chart holds no money. `cost(d)` = `TUNNEL_COST_BASE` (100 cr)
  × (1 + log10(1 + d / 100 pc)) credits and 5 × the same factor void
  crystal, rounded up, × 4 between galaxies (placeholders).
- **Engine tier.** Everyone is `DEFAULT_ENGINE_TIER` (1); the client's
  `--engine-tier N` and the viewer's Tier button raise it (dev).
- **Route** (`route(atlas, chart, from, to)`): Dijkstra keyed by (hops, total
  length in whole millparsecs, the path's `SystemId` sequence), all exact
  integers / ids, so every machine gets the same route.
- **Travel** (`travel(atlas, chart, to)`): free along the links
  (placeholder); `arrive` at every stop (visited, level 3), the last is
  `current`. The mission config reads `star_chart.current`, so the next
  mission's sky (and its galaxy's mood) follow with no extra code.
- **Telescope.** Wormholes block in the side panel: Plot route (rings on the
  stops), Open tunnel (cost, or the refusal), Travel (after a route is
  plotted). Only from the carrier's system (`chart.current`). The opener
  sets `TelescopeWallet { funds, tier }`; `TelescopeTunnelOpened` and
  `TelescopeTraveled` tell it what to store. Travel fades to black
  (`JUMP_FADE_SECONDS`), travels, reopens at the destination and fades in
  (placeholder; Art designs the jump).
- **Client.** `crates/client/src/telescope.rs` fills the wallet from the
  save's credits and `void_crystal`, stores new tunnels (and takes their
  cost) and travels the save's chart. The telescope only opens on Title and
  Carrier, so travel is between missions.
- **Star viewer.** The Galaxy map draws the network (`GalaxyMap::
  draw_network`: starter links grey, tunnels blue, route green, a pink ring
  where a tunnel leaves the galaxy); the bottom bar opens and removes
  tunnels, picks the route planner's start, plots, travels and cycles the
  tier, on the scratch chart. `--network-board OUT.png` renders six
  scripted stills offscreen (tier 2) and stitches them 2×3.
- **Maths.** `libm::log10` / `ceil` / `round` for the cost and the route
  weights; not mission simulation, but as deterministic.

### Missions per system (TAKOAI-207, star system plan G9)

`galaxy::missions` (pure, no Bevy; re-exported by `starmap`) decides what
the Command Console offers where the carrier is.

- **`missions_at(&System, &StarChart, mission_count) -> Vec<MissionOffer>`**,
  seeded by the chart's universe seed, the system id and the mission count
  (integer `hash`). Placeholder mapping (plan § 4.4): `tier =
  threat.clamp(1, 5)` (the 3D density tier); `fissures = fissure_activity`;
  Elimination always, plus a Guardian Hunt at fissure activity 2+;
  `offered_by = faction` (no effect yet); `salvage` = one of the system's
  resources, picked with a chance proportional to its richness (the bias
  the loot tables will read; nothing reads it yet). Threat 0 and no
  fissures is **quiet**: no offers.
- **Home exception.** Home (G00-019) is quiet by that rule, so
  `offers(atlas, chart, count)` (the current system's offers) adds
  `HOME_PATROL`, a tier-1 Elimination, when the quiet system is home, so a
  new game can fly (placeholder).
- **Client.** `mission::offers` / `chosen_offer` (the offer of the saved
  mission kind, else the first). `config_from_save` takes the offer's tier;
  at launch `flow::launch_tier`: `--tier N`, else the offer's tier, else the
  Settings tier, else `DEFAULT_TIER`. `sim` is unchanged, as is
  `MissionRequest` (the offer is recomputed from the save: current system +
  mission count). The Console (`carrier::spawn_missions_panel`) shows the
  system line, one card per offer (goal and `offer_line`), or the quiet
  text and no Launch prep. Only offered kinds can be picked or launched.
  Direct launches (`--battle 3d`, autoplay's `--mission`) still fly what
  they are told.
- **Still.** `oni-spacewar --console-board OUT.png`
  (`crates/client/src/console_board.rs`) renders the panel offscreen at
  home, the nearest Guardian Hunt system and a quiet system, stacked.

### Zoom-in images (TAKOAI-199, star system plan G5)

`zoom.rs` draws the close-up the telescope pops out (plan § 3.3) on the CPU
into a square RGBA8 `ZoomImage` (default `ZOOM_RES` = 512 px) that any screen uploads as an `Image`. No
Bevy, `libm` maths, no clock, so the pixels are identical everywhere
(presentation only, never mission simulation).

- **System orrery** (`render_system` / `render_system_record`): the star disc
  in its spectral colour with a corona glow, sized on a log scale from its
  radius; the companion on its (dashed) orbit; planet orbits as thin
  ellipses squashed by `ORBIT_TILT` (0.5), AU mapped to pixels on a log
  scale between the innermost and outermost thing shown; planets as
  limb-darkened discs by class (log size in Earth radii, a ring ellipse when
  ringed); belts as three dotted ellipses; stations as squares by role
  (spread by the golden angle: the record has no station phase); the
  habitable-zone band and the dashed snow line; the designation (and the
  name at level 3) and the class in a 5×7 bitmap font.
- **Galaxy close-up** (`render_galaxy`): the existing face-on map
  (`Galaxy::render_map_with`: bulge, bar, arms, dust, H II haze, clusters)
  over 0.75 × the galaxy's extent, with its notable systems as dots in their
  spectral colours. `render_map_with` now gathers the clusters on all cores
  (same pixels; 650 → 160 ms for the home galaxy at 512²). The player's
  position and tunnels join it with the chart and wormholes (G4, G8).
- **Observation levels** (plan § 3.2): a render at level L reads only what
  L reveals. Systems: 0 a white dot and the designation; 1 the spectral
  colour, class and a grey companion beside the star; 2 the star's size,
  the coloured companion, the habitable zone, the snow line and one "?"
  silhouette per planet, belt and station in a row (counts only: no orbits
  leak); 3 everything on its orbit and the name. Galaxies: below 2 a blurred
  smudge (rendered at 1/8 size and upscaled; type label at 1), from 2 the
  detail image with the notable systems, the name at 3. A test changes the
  hidden fields and checks the pixels don't move.
- **Placeholder look**: flat colours and thin lines (constants and
  `planet_color` / `belt_color` / `station_color` at the top of `zoom.rs`).
  Art designs the final style in its own issue; `ZOOM_STYLE_VERSION` (1)
  is bumped with every look change.
- **Cache** (`ZoomCache`): an in-memory LRU (`ZOOM_CACHE` = 32 images) keyed
  by `ZoomKey { target: System(id) | Galaxy(g), level, size }`, plus an
  optional PNG folder (`default_disk_dir()`: `$ONI_CACHE_DIR/zoom`, else the
  platform cache folder + `oni-spacewar/zoom`). File names carry the key and
  `ZOOM_STYLE_VERSION`, `SYSTEM_RULES_VERSION` and `GENERATOR_VERSION`, so a
  stale file is never read; files are written to a temporary name and
  renamed. Either cache can be deleted at any time.
- **Cost** (release, M-series laptop): a 512² orrery 1–1.5 ms including the
  record; a 512² galaxy close-up 160 ms for the home galaxy, 5–200 ms for
  the others (the cluster pass scales with the galaxy's extent).

Tools: `galaxy_tool system OUT.png --system G00-017 [--level N] [--size S]`,
`galaxy_tool zoom-galaxy OUT.png --galaxy G [--level N] [--size S]` and
`galaxy_tool zoom-board OUT.png [--size S]` (the review board: an F/G/K, M,
O/B/A and giant system at level 3, one system at levels 0–3 and the home
galaxy). Tests (`tests/galaxy_tests/zoom.rs`): golden hashes of 4 systems at
level 3 and one at levels 0–2 plus galaxy 3's close-up, all at 128²; level
hiding; the LRU, the disk round trip and the file names.

## Prototypes

`crates/proto_flight` (TAKOAI-146) is a throwaway Bevy binary that tests a 3D
space-flight battle with 100–500 enemies (Archwing / Ace Combat style flight,
homing missile volleys with impact splash, multi-ring radial burst, off-screen
arrows, free vs corridor mode; round 2 controls from TAKOAI-147: hold left =
homing missiles, each picking its own target; right click = burst; round 3
from TAKOAI-148: the missiles leave in 24-missile batches twice a second,
trash and shooters die from any hit, and elites / priority targets carry
health bars on-screen and on their off-screen pointers). Tuning constants sit together at the top of `src/main.rs`. It shares no code with `sim`, `client` or netcode, and it breaks the
determinism rules on purpose (frame delta, `f32` trig, no rollback). Nothing in
the game may depend on it. Delete the crate once the battle direction is
decided; if 3D flight is chosen, the real version gets rebuilt inside `sim`
and `client` under the rules above. 3D flight was chosen (TAKOAI-149); the
rebuild plan, milestones and the prototype parts that can't survive
rollback are in `design/BATTLE_3D_PLAN.md` (TAKOAI-151, approved by Wei on
2026-12-27). M1 (TAKOAI-153) landed the sim core in `sim::space`; the
prototype stays as the feel reference until cutover (M10) deletes it.

Run: `cargo run -p proto_flight --release` (`--help` lists the bench,
autopilot and capture flags). Its sky is the procedural galaxy skybox
(TAKOAI-150/155, § Procedural galaxy): G cycles positions in the current
galaxy (scaled inner disk, Sun-like, above the disk, then the first three
notable systems), J jumps to the next galaxy, B cycles the background star
count (0 / 500 / 2000); `--galaxy-seed N` (universe seed), `--galaxy N`,
`--galaxy-pos X,Y,Z` choose the start, `--sky-shots DIR` saves three galaxies
with different moods plus the home view at each background setting and exits. It loads `design/art/battleship-mech-3d/mech.glb`
straight from the repo for the player (`--capsule` to skip it).

The void fissure (TAKOAI-154, `src/fissure.rs`) is a real 3D object, not a
billboard. Four twisted, cupped ribbon sheets with jagged spines are built as a
procedural mesh. `shaders/fissure.wgsl` (a custom `Material`, unlit) cuts a
crawling ragged lip, paints the pearly rim and the coloured seam, and fills the
sheet with a second small "void" cubemap looked up by view direction. That
lookup is the portal: from any angle the inside shows another sky, with no
stencil pass. `shaders/fissure_lens.wgsl` bends space. It reads Bevy's
`view_transmission_texture`, so it renders in the transmissive pass with depth
writes off. It redraws the scene behind a lumpy shell around the tear and
behind wider "halo" copies of each sheet, with a screen-space offset that falls
to zero at its borders. Additive glow billboards, a far glow that fades in past
`far_start`, and sparks and rocks drifting into the tear make up the haze and
debris. Every colour and intensity is a `FissureParams` field. Three moods
(`pearl` default, `violet`, `natural`) start from
`design/art/space-sky/palette-rules-v1.md`. `--fissure-params FILE` overrides
keys (`crates/proto_flight/fissure.params` is a complete example,
`--fissure-dump MOOD` prints one), T reloads the file, M cycles moods, F hides
the fissure, O orbits the camera around it and `--no-fissure` drops it for FPS
comparisons. `--fissure-shots DIR` saves orbit stills (front, three-quarter,
side, edge-on, end-on, back, 2 km) and three stills from inside the enemy
stream at 300 enemies, then exits. Shaders load by path from the repo root (the
asset root), like the mech.

Scale and rings (TAKOAI-160). The sheets are authored at their old world size
(`TEAR_LEN` 300 m; measured sheet bounds 192 × 297 × 95 m). Every central
layer (sheets, halo sheets, lens shell, haze, far glow, debris and sparks) is a
child of one `TearNode` with uniform scale `TEAR_SCALE = 3 · ROBOT_H /
TEAR_LEN`. That keeps the proportions and the shaders unchanged: the noise is
in UV space and the lens offset is in screen space. `ROBOT_H` = 1.32 m is the
player mech's height (`mech.glb` mesh bounds y 0.04..2.68, times `MECH_SCALE`
0.5), so the tear is about 3.9 m tip to tip. The seam light stays on the
unscaled root, with intensity × `TEAR_SCALE`² and range × `TEAR_SCALE`. The
expanding rings are also children of the root and are not scaled. A small pool of
slots (`ceil(ring_life / ring_interval) + 1`) is pre-aged so the effect starts
in its steady state. A new ring is born every `ring_interval` into the oldest
slot, with a uniformly random plane. `ring_shape` gives the ring's diameter (ease-out from
`RING_START_D` = the tear's length to `RING_MAX_D` = 100 m, a third of the
old 300 m tear, per Wei's playtest),
its stroke width (linear taper `ring_width` → `ring_end_width`) and its
opacity (a short smoothstep fade-in, then (1 − t)^1.3 to zero at full size).
Each ring is two unlit additive tori, a thin accent core and a wider,
dimmer rim-coloured edge. Their positions are rewritten every frame, since a
scaled transform would scale the stroke with the diameter. Rings use the
fissure's own seeded RNG and the frame `Time` like the rest of this
prototype's rendering. The `ring_*` keys are in the params file. The `yellow`
and `pink` moods load Art's `design/art/space-sky/fissure-{yellow,pink}-v1.params`
as delivered (`include_str!`). `--fissure-motion DIR` sets a fixed 1/15 s time
step and saves `close/` frames (13 m, with the mech beside the tear at the same
depth, 8 s real time) and `wide/` frames (190 m, 32 s saved as a 4×
timelapse covering a whole ring life), with a caption instead of the HUD.
Ring defaults after the playtest: `ring_life` 30 s, `ring_interval` 8 s
(the first pass was 3 s / 0.8 s to 300 m, about 30× faster in mean growth
speed). Pass each folder to `--make-gif`. The enemy spawn offsets around the
fissure (main.rs) are gameplay prototyping and keep their old radii.
