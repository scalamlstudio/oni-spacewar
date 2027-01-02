# Star System Module Engineering Plan

_Written by Engineer for TAKOAI-195 (2027-01-01). **Awaiting Wei's
approval.** This is an engineering plan for the "star system module": the
part of the game that owns the universe, the attributes of every star system,
telescope observation and zoom-in views, the wormhole network and travel, and
the battle sky. It builds on `crates/galaxy` (`oni-galaxy`, TAKOAI-150/155).
It makes no gameplay decisions. Where the build needs a gameplay answer that
design/ hasn't given yet, the plan names the **smallest reversible default**
it would build with and lists the question in § 8. No code changes come with
this document._

_**Update (TAKOAI-196, 2027-01-01, Wei):** the universe is smaller: 20
galaxies × 40 notable systems = **800 travel targets** (was 100 × 100 ≈
10 000), so every galaxy and star-system check runs in the default check
within **1 s** (measured 0.70–0.77 s). The numbers below are updated to
match. G1 (the `Atlas` and stable `SystemId`s) is built; see ARCHITECTURE.md
§ Procedural galaxy. G2 (the `System` records, TAKOAI-197) is built; its
tuning table is the constants at the top of `crates/galaxy/src/system.rs`,
summarised in ARCHITECTURE.md § System records._

## 0. Summary

- **Two crates.** `oni-galaxy` stays the data crate with no Bevy. It grows the
  system records, the query API (the **`Atlas`**), observation rules, the
  wormhole graph, pathfinding and the zoom-in image renders. A new Bevy crate,
  **`oni-starmap`**, holds the telescope view, the zoom-in view, the wormhole
  overlay and the **`star_viewer`** tool. `oni-client` uses both. `sim`
  uses neither: a mission only receives numbers derived from a system.
- **A system is one of the 40 notable stars of a galaxy**, addressed by
  `SystemId { galaxy: GalaxyId, star: StarId }`. 20 galaxies × 40 systems =
  800 travel targets. The other stars in a galaxy are scenery.
- **Everything about a system is generated** from the universe seed and its
  `SystemId`: star physics, planets, belts, stations, faction, threat,
  resources, fissure activity and name. Nothing generated is stored. **The
  save stores only what the player did** (the `StarChart`): observation
  levels, visited systems, wormhole links and the current system.
- **Telescope:** a self-contained view any screen can open. You look around
  the sky of your current system, zoom the field of view, and pick systems
  and galaxies from lists the atlas already has (no pixel picking). Each
  observation raises the target's level from 0 (a dot) to 3 (surveyed) and
  reveals more attributes.
- **Zoom-in images** are rendered on the CPU from the generated data: an
  orrery-style close-up of a system and a detailed face-on render of a galaxy.
  They are cached and can be dumped headless by the tools. Art owns their
  style.
- **Wormholes:** the player opens tunnels between systems, within a galaxy or
  between galaxies, limited by range per engine tier and paid with placeholder
  costs. Travel happens between missions along the tunnels (Dijkstra,
  deterministic tie-breaks). Arriving changes the sky, the mood and the
  missions on offer.
- **Battle sky:** each mission builds its skybox from its system on the
  loading screen, off the main thread, in < 1 s. The system's own star becomes
  the battle's sun and light. Far galaxies get Wei's TAKOAI-155 LOD: a few
  bright stars plus their glow shape, with thresholds in the tuning table.
- **Nine milestones** (§ 7). Before any player-facing UI, the first three give
  the atlas, the system records and the real battle sky. Art joins at the
  zoom-in style (G5), the telescope look (G7) and the wormhole visuals (G8).

## 1. Module boundary

### 1.1 Options

| Option | What it is | For | Against |
|---|---|---|---|
| A. Grow `oni-galaxy` with a `bevy` feature | one crate, rendering behind a feature flag | one place for everything | a feature flag turns on Bevy for every user in the workspace (Cargo unifies features); the galaxy tests would compile Bevy; the 30 s check gets slower |
| **B. Data crate + Bevy crate (recommended)** | `oni-galaxy` (no Bevy) + new `oni-starmap` (Bevy) | data, rules and images are testable headless in milliseconds; tools and the client share one Bevy view; the sim can never reach Bevy or the clock through it | one more crate to keep in line |
| C. Put the telescope in `oni-client` | views live with the game screens | no new crate | the viewer tool would have to depend on the whole client; the carrier redesign (TAKOAI-162) would drag the telescope along with it |

**Default: B.** It is the same split the repo already uses for `oni-models`
(data + contract, with a Bevy `gallery` bin).

### 1.2 What goes where

**`oni-galaxy` (lib `galaxy`, no Bevy, `libm` maths, deterministic):**

| Module | Today | Adds |
|---|---|---|
| `model`, `catalog`, `presets`, `universe`, `notable`, `mood`, `sky`, `map`, `rng` | TAKOAI-150/155 | `sky`: far-galaxy LOD (§ 5.2), cone-limited detail patch (G9) |
| `atlas` | — | `Atlas`: the universe + lazily computed notable systems per galaxy + the query API (§ 1.3) |
| `system` | — | `System`: generated physics, bodies and gameplay attributes of one system (§ 2) |
| `names` | — | deterministic catalogue designations and generated names; authored overrides by content ID |
| `observe` | — | observation levels and what each level reveals (§ 3.2) |
| `chart` | — | `StarChart`: player state, serde, stored in the save (§ 2.4) |
| `wormhole` | — | tunnel rules, link validation, the graph and pathfinding (§ 4) |
| `zoom` | — | CPU zoom-in images of a system and of a galaxy (§ 3.3) |

`oni-galaxy` gains a `serde` dependency (already a workspace dependency) for
`SystemId` and `StarChart`. It never reads the clock; the only threads are
the existing deterministic worker pools.

**`oni-starmap` (lib `starmap`, Bevy pinned to the workspace version):**

- `StarmapPlugin`: the `AtlasRes` resource (one `Atlas` built on a background
  task at start-up), the sky cubemap upload (moved out of
  `proto_flight/src/sky.rs`), the image cache for zoom-ins.
- `TelescopePlugin` (§ 3.1), `ZoomViewPlugin` (§ 3.3), `NetworkOverlayPlugin`
  (the wormhole map, § 4).
- `bin/star_viewer.rs` (§ 6).

**`oni-client`** depends on both: `loading.rs` builds the mission sky from the
mission's system, `save.rs` stores the `StarChart`, and a screen opens the
telescope with one event. **`sim`** depends on neither.

### 1.3 Public API (the `Atlas`)

```rust
pub struct SystemId { pub galaxy: GalaxyId, pub star: StarId }   // Ord, Hash, serde

impl Atlas {
    pub fn new(universe_seed: u64) -> Atlas;                  // universe (~3 ms; face-on looks ~35 ms on first use)
    pub fn universe(&self) -> &Universe;
    pub fn galaxy(&self, g: GalaxyId) -> &GalaxyRecord;
    pub fn systems(&self, g: GalaxyId) -> &[Star];            // the notables, computed once (5–50 ms; all 20 ≈ 0.35 s)
    pub fn system(&self, id: SystemId) -> Option<System>;      // full generated record (§ 2)
    pub fn home(&self) -> SystemId;                            // the start system (§ 4.1)

    pub fn search(&self, f: &Filter, chart: Option<&StarChart>) -> Vec<SystemId>;
    pub fn nearest(&self, from: SystemId, n: usize, max_pc: Option<f64>, scope: Scope) -> Vec<(SystemId, f64)>;
    pub fn galaxies_near(&self, g: GalaxyId, n: usize) -> Vec<(GalaxyId, f64)>;
    pub fn visible_from(&self, at: SystemId) -> SkyView;      // what the telescope can pick
    pub fn sky(&self, at: SystemId, p: &SkyParams) -> SkyCube; // the battle / telescope cubemap
    pub fn distance(&self, a: SystemId, b: SystemId) -> f64;   // pc, universe frame
}
```

- `Filter`: galaxy set, spectral classes, kinds, faction, threat range,
  has stations / planets / belts, resource, fissure activity, name substring,
  minimum observation level, visited. Filters on player state need the chart;
  the rest are generated.
- `Scope`: `Galaxy` (same galaxy) or `Universe`. A universe-wide query
  computes every galaxy first (≈ 0.35 s the first time, TAKOAI-196);
  `Atlas::warm(galaxies)` / `warm_all()` do that ahead of time on all cores.
- `SkyView { systems: Vec<Visible>, galaxies: Vec<Distant> }`: the same lists
  the sky build draws, so labels and picking always match the picture.
- Every list is sorted by a stable key (`SystemId` or `GalaxyId`), so results
  never depend on thread count or hash order.

### 1.4 Who uses it, and how

- **Game (`oni-client`):** one `Atlas` per run, built at start-up on a
  background task. The current system comes from the save's chart. Mission
  load asks `atlas.sky(system)`. The mission board asks
  `galaxy::missions_at(&system, &chart)` (§ 4.4) and turns the offers into the
  existing `MissionRequest`.
- **Multiplayer missions:** every peer builds the same `Atlas` from the same
  universe seed (§ 8 D3). The host sends the mission's `SystemId` in the
  mission config; the sky is cosmetic and each peer builds its own. Gameplay
  numbers derived from the system (tier, density, kind) are computed once at
  setup from deterministic functions and go in as sim inputs, as they do
  today.
- **Tools:** `galaxy_tool` (headless CLI, PNG and CSV) grows `system`,
  `systems`, `zoom` and `route` subcommands; `star_viewer` (Bevy) is the
  interactive browser with `--offscreen` stills like the model gallery.

## 2. Star system data model

### 2.1 The record

```rust
pub struct System {
    pub id: SystemId,
    pub designation: String,       // catalogue label, always known: "G00-417" style (§ 2.3)
    pub name: Option<String>,      // generated or authored name (revealed at level 3)
    pub star: Star,                // existing: pos, kind, spectral, abs_mag, luminosity, temperature, colour, binary, cluster
    pub physics: Physics,
    pub bodies: Bodies,
    pub traits: Traits,
}
pub struct Physics {
    pub mass_sun: f64, pub radius_sun: f64, pub age_myr: f64,
    pub metallicity: f64,              // [Fe/H], from galaxy type and radius
    pub companion: Option<Companion>,  // when `star.binary`: spectral, mass, separation AU
    pub habitable_au: [f64; 2],        // from luminosity (libm::sqrt)
}
pub struct Bodies { pub planets: Vec<Planet>, pub belts: Vec<Belt>, pub stations: Vec<Station> }
pub struct Planet { pub orbit_au: f64, pub class: PlanetClass, pub radius_earth: f64,
                    pub rings: bool, pub moons: u8, pub phase: f64 }
pub struct Belt { pub inner_au: f64, pub outer_au: f64, pub kind: BeltKind }  // rocky / icy / debris
pub struct Station { pub orbit_au: f64, pub role: StationRole, pub faction: FactionId }
pub struct Traits {
    pub faction: Option<FactionId>,  // placeholder ids until factions are designed (TAKOAI-6)
    pub threat: u8,                  // 0–5
    pub fissure_activity: u8,        // 0 none … 3 heavy
    pub resources: Vec<(ResourceId, u8)>,  // content IDs with richness 1–3
}
```

### 2.2 How each value is generated

All from `hash(universe_seed, galaxy seed, StarId, stream)` with the existing
splitmix64 RNG and `libm`. Each group has its own RNG stream, so adding a
field to one group never shifts another.

| Value | Rule (placeholder, tuning constants in § 5.3 and the G2 table) |
|---|---|
| mass, radius | from kind and temperature with standard main-sequence relations (`L ∝ M^3.5`, `R ∝ M^0.8`); giants, supergiants and white dwarfs from per-kind ranges |
| age | cluster members: the cluster's `age_myr`; field stars: uniform up to min(galaxy age, the kind's main-sequence lifetime `10 Gyr × M^-2.5`); ellipticals skew old |
| metallicity | galaxy-type mean minus a radial gradient, plus scatter |
| companion | when `binary`: mass ratio 0.1–1, separation log-uniform 0.1–1000 AU |
| planets | count ~ Poisson(λ by kind: F/G/K 4–6, M 3, A 2, O/B 0.5, giants 1–2, white dwarfs 0.5); orbits spaced geometrically from an inner edge; none inside a close companion's unstable zone; class from orbit versus the habitable zone (lava, rocky, temperate, ice, gas giant, ice giant); rings and moons more likely on giants |
| belts | 0–2: one past the last rocky planet and/or past the outermost giant; debris belt more likely in young systems |
| stations | 0–3, only when the system has a faction; more when threat is low |
| faction | placeholder: a few faction regions per galaxy (seeded Voronoi over the disk), none in high-threat space. Real factions wait for TAKOAI-6 |
| threat | placeholder: grows with jump distance from the home system and with fissure activity; elliptical cores and starbursts skew higher |
| fissure activity | placeholder: seeded, more likely near the bulge and in high-threat galaxies |
| resources | from the bodies: belts → ore, gas giants → gas, ice → ice; a few rare ones by spectral class. IDs are content IDs (`core.resource.*`) so they line up with the economy when it lands |
| name | a generated name from a syllable table for ~1 in 4 systems; authored names (`assets/content/…/systems.toml`, keyed by designation) override |

### 2.3 Designation

`G{galaxy:02}-{rank:03}`, where `rank` is the system's place in the galaxy's
notable list (draw order). Galaxies get `G{id:02}` plus an optional name.
Designations are labels only; saves store `SystemId`, never the rank.

### 2.4 Generated versus player state

| Generated (never stored) | Player state (`StarChart`, in the save) |
|---|---|
| everything in § 2.1, the universe, the sky | `universe_seed`, `generator: u32` (the generator version the save was made with) |
| the catalogue designation and generated name | `current: SystemId` (where the carrier is) |
| the starter links (§ 4.1) | `observed: BTreeMap<SystemId, u8>` and `galaxies_observed: BTreeMap<GalaxyId, u8>` (levels 1–3; 0 is not stored) |
| | `visited: BTreeSet<SystemId>` |
| | `links: BTreeSet<Link>` (sorted `SystemId` pairs, § 4) |
| | later, only when design asks: per-system changes the player causes (a fissure closed, a station freed) |

`SaveGame` goes to **v7** with `star_chart: StarChart` (`#[serde(default)]`).
An older save gets a new chart at the home system with its starter links.

**Save stability.** A saved `SystemId` only stays valid while the generator
produces the same notable systems. `GENERATOR_VERSION` is a constant, and a
golden test pins the home galaxy's notable `StarId`s and a hash of every
galaxy record. A change that moves them must bump the version and add a
migration that snaps each saved system to the nearest new system in the same
galaxy (§ 8 risks).

## 3. Telescope and observation

### 3.1 The telescope view

- **UI-agnostic.** `TelescopePlugin` adds the view; any screen opens it by
  sending `OpenTelescope { at: SystemId, focus: Option<Target> }` and closes
  it with `CloseTelescope` (Esc). While open it owns its own `Camera3d` at a
  higher order with its own UI root, and hands back to the screen that opened
  it. It doesn't know about the carrier. Until the carrier redesign places it,
  it opens from the star viewer and from a debug key in the client (§ 8 D12).
- **Looking around.** The camera sits at the current system and shows the
  same cubemap the battle uses (`atlas.sky(at)`). Drag or WASD turns it, the
  wheel zooms the field of view from 90° down to `TELESCOPE_MIN_FOV`
  (2°). Past the cubemap's sharpness (about 10° at 1024² faces), G9 adds a
  detail patch.
- **Picking.** No pixel picking on the skybox. Each frame the view projects
  the `SkyView` lists (39 systems, 19 galaxies) to the screen. A click picks
  the nearest system within `PICK_RADIUS_PX`, or the galaxy whose apparent
  ellipse contains the cursor. Hover shows a reticle.
- **Labels.** Catalogue labels for systems and galaxies above a brightness
  limit that drops as you zoom in. Brightest first, skipping any label that
  would overlap one already placed. A label shows what the observation level
  allows (designation only at level 0). A filter bar shows only matching
  targets (uses `Atlas::search`).
- **Side panel.** The selected target's attributes at its observation level,
  an **Observe** button, **Zoom-in** (§ 3.3) and, for systems, **Plot route**
  and **Open tunnel** (§ 4) when the rules allow.

### 3.2 What observing reveals

Levels are per target and live in the chart. The values are placeholders
until design sets them.

| Level | System reveals | Galaxy reveals |
|---|---|---|
| 0 uncharted | a dot, designation | a smudge, `G{id}` |
| 1 sighted | spectral class, colour, distance, binary | type, distance, size, mood |
| 2 observed | mass, radius, age; planet, belt and station counts; faction | face-on detail image; its notable systems appear as pickable targets (computes them) |
| 3 surveyed | every body with orbits and classes, resources, threat, fissure activity, name | name, faction mix and threat of its known systems |

- **One Observe action raises a target by one level.** It takes
  `OBSERVE_SECONDS` (3 s, a progress ring) of real time in the telescope; it
  is UI, not mission simulation, so it may use the clock. Costs (time passing
  on the carrier, power, a research link) wait for design.
- **Range caps:** the level you can reach drops with distance: level 3 only
  within `OBSERVE_FULL_PC` (10 kpc) in the same galaxy, level 2 across the
  galaxy and for neighbour galaxies within `OBSERVE_NEIGHBOUR_PC` (1 Mpc),
  level 1 for everything else. A later telescope upgrade can raise the caps.
  _Tuned in TAKOAI-205 (G8):_ the plan's 3 kpc let home survey only 1 of the
  home galaxy's 39 other systems at level 3 (found in G7); at 10 kpc, **28 of
  the 39** can be surveyed from home, so the telescope has something to do
  at the start.
- **Visiting** a system sets it to level 3. Opening a tunnel to it needs
  level 2 (§ 4.2).

### 3.3 Zoom-in images

| | System close-up | Galaxy close-up |
|---|---|---|
| what it shows | an orrery: the star disc with its spectral colour and a corona glow, the companion, orbits as thin ellipses at a slight tilt, planets as shaded discs sized on a log scale, belts as dotted rings, stations as icons; unknown bodies (below level 3) as "?" silhouettes | a detailed face-on render from the galaxy's density model: bulge, arms, dust lanes, H II haze (the existing `map.rs` / `FaceOn` path at 512²), the known notable systems marked, the player's position and tunnels |
| how | CPU, in `galaxy::zoom`, into an RGBA buffer; the client uploads it as an `Image` | same |
| cost (estimate, M2 release) | < 20 ms at 512² | 100–300 ms at 512² (density integral per pixel, all cores); the home galaxy's map already renders in this range |
| caching | in memory, LRU of 32, keyed by `(SystemId, level, ZOOM_STYLE_VERSION)` | same, plus an on-disk PNG cache under the user cache folder; both can be rebuilt at any time |
| testing | headless: a golden hash of a small (128²) render per type; PNG dump through `galaxy_tool zoom` | same |

- **Why CPU images first:** they are deterministic, headless-testable, cheap,
  and any screen can show them in a Bevy UI `ImageNode`. A live 3D orrery
  (placeholder spheres orbiting, Art's planet materials later) is a later
  option (G9, § 8 D5).
- **Art owns the style:** the planet palette per class, the star disc and
  corona look, line weights, icons and the frame around the image. Until Art
  delivers, the placeholders follow the existing spectral colours. Art's
  style arrives as numbers and sprites (a `zoom_style` file and images under
  `design/art/`), which the code reads as they are. Per ART_GUIDELINES § Who
  fixes art, the code never repaints them.

## 4. Wormhole network and travel

### 4.1 The graph

- **Nodes:** systems (`SystemId`). Each galaxy is one of the story's **space
  segments** (STORY.md § Setting), and wormholes are the only way between
  them (§ 8 D6).
- **Edges:** `Link { a: SystemId, b: SystemId }` with `a < b`, both
  directions usable. Two sources:
  - **starter links** (generated, not stored): the home system links to its
    `STARTER_LINKS` (2) nearest systems, so the first travel needs no
    tunnel;
  - **player tunnels** (stored in the chart).
- **Home system:** the notable system in galaxy 0 nearest the Sun-like
  position (smallest reversible default; STORY.md leaves the start location
  open).

### 4.2 Opening a tunnel (design placeholders)

A tunnel from the current system `A` to a target `B` needs:

1. `B` observed at level 2 or more (its galaxy at level 2 if it is in
   another galaxy);
2. `distance(A, B) ≤ range(tier)`, by the carrier's wormhole engine tier:

   | tier | reach |
   |---|---|
   | 1 | same galaxy, ≤ `TUNNEL_RANGE_1` (5 kpc; was 2 kpc) |
   | 2 | same galaxy, ≤ `TUNNEL_RANGE_2` (10 kpc) |
   | 3 | also galaxies within `TUNNEL_RANGE_3` (1 Mpc): satellites and group neighbours |
   | 4 | anywhere |

   Until the engine exists as a module or upgrade, every player is tier 1
   with a dev flag to raise it.
   _Tuned in TAKOAI-207 (G9):_ `TUNNEL_RANGE_1` went from 2 kpc to 5 kpc.
   Home's two starter links are its nearest systems, and the nearest
   system after them is 4.2 kpc away, so at 2 kpc a tier-1 player at home
   could open no new tunnel at all. At 5 kpc three systems are in reach
   (the two starters and **one new tunnel target**), checked by the galaxy
   test `tier_1_reaches_a_new_tunnel_from_home`;
3. a cost: `TUNNEL_COST_BASE × (1 + log10(1 + d / 100 pc))` credits plus a
   resource (`core.resource.void_crystal`, placeholder), more for tunnels
   between galaxies.

`galaxy::wormhole::can_open(&atlas, &chart, a, b, tier) -> Result<Cost,
Refusal>` returns the exact reason on refusal (not observed, out of range,
already linked, can't afford), so every UI shows the same message.

### 4.3 Travel

- **When:** between missions, from the carrier (a console or the telescope's
  **Travel** button). Not during a mission.
- **How:** pick a destination; `route(&atlas, &chart, from, to)` runs
  Dijkstra over the links. Weight = hops (a tie-break on total distance,
  then on `SystemId` order, so everyone gets the same route). 800
  nodes and a few hundred edges: microseconds. The route plays as a
  sequence of jumps with a short transition (Art, G8).
- **Cost:** free along existing links (placeholder). Fuel or time per hop
  waits for design.
- **What arriving changes:**
  1. `chart.current` and `visited`; the system becomes level 3;
  2. **the sky:** the next mission (and the carrier's window, when the 3D
     carrier has one) builds its skybox at the new system;
  3. **the mood:** the host galaxy's mood (a per-system variant later);
  4. **the missions on offer:** § 4.4.

### 4.4 Missions at a system

`missions_at(&System, &StarChart, mission_count) -> Vec<MissionOffer>` is a
pure function in `oni-galaxy` (seeded by the system and the mission count).
Placeholder mapping until design sets it:

| System value | Mission effect |
|---|---|
| `threat` 0–5 | mission tier (BATTLE_3D_PLAN's tiers) and density ramp |
| `fissure_activity` | number of fissures; Guardian Hunt offered only at 2+ |
| `faction` | who offers the mission (no effect until factions exist) |
| `resources` | salvage and loot table bias |
| no fissure activity and no threat | no combat missions (a quiet system) |

The client turns an offer into today's `MissionRequest`, so `sim` stays
unchanged.

## 5. The battle sky

### 5.1 Per mission (BATTLE_3D_PLAN § 5.1, § 5.2)

- `MissionConfig` (client side) gains `system: SystemId`; stage 2 of the
  loading screen calls `atlas.sky(system)` on an `AsyncComputeTaskPool`
  task, so the progress bar keeps moving. Budget < 1 s on M2 at 1024² faces.
  Measured today: 80–270 ms per sky, plus 5–50 ms the first time a galaxy's
  notable systems are computed and ~12 ms to pack the cubemap.
- **Observer:** at the system, a fixed offset from its star
  (`BATTLE_STAR_OFFSET_AU`, 3 AU). The system's own star is not in the
  skybox (`min_star_distance` already removes it). It becomes a **3D sun**: an
  emissive sphere far away in its direction with a glow sprite. The battle's
  `DirectionalLight` takes its direction and its spectral colour. Nearby
  planets can appear as distant backdrop spheres later (Art, G9).
- The skybox and sun are presentation only, outside the rollback schedule, as
  today. No peer needs the same pixels.
- `proto_flight`'s `sky.rs` moves into `oni-starmap`; `proto_flight` and the
  client both use it, so there is one cubemap upload path.

### 5.2 Far-galaxy LOD (Wei's TAKOAI-155 request)

Each other galaxy gets a level of detail from its apparent radius `r_px` in
cubemap pixels and its distance `d`:

| LOD | When | Drawn | Cost |
|---|---|---|---|
| point | `r_px < LOD_POINT_PX` (1.5) | one point with the galaxy's total flux (today) | ~0 |
| glow + few stars | `r_px ≥ LOD_POINT_PX` and `d > LOD_FULL_PC` | the face-on glow shape (today) plus `n` bright points: `n = round(clamp((r_px − LOD_STARS_MIN_PX) / (LOD_STARS_FULL_PX − LOD_STARS_MIN_PX), 0, 1) × LOD_MAX_STARS)` | the glow as today; the points are sampled ∝ the face-on brightness with the galaxy's seed, so no stars are generated |
| full | the host galaxy, and any galaxy within `LOD_FULL_PC` (e.g. a satellite you are near) | notable systems with halos + glow (+ field stars for the host) | the neighbour's notable systems (5–50 ms, cached) |

The few bright points of a far galaxy are **stylised**: at Mpc distances no
real star would show. They are not pickable. Picking a far galaxy's systems
needs it observed at level 2 (§ 3.2), which computes its real notable systems
for the telescope and the galaxy zoom-in.

### 5.3 Tuning table (new constants)

| constant | default | meaning |
|---|---|---|
| `LOD_POINT_PX` | 1.5 px | below: a point (existing threshold) |
| `LOD_STARS_MIN_PX` / `LOD_STARS_FULL_PX` / `LOD_MAX_STARS` | 4 px / 64 px / 20 | bright points on a far galaxy, 0 → 20 with apparent size |
| `LOD_FULL_PC` | 50 kpc | galaxies closer than this get full notable systems |
| `BATTLE_STAR_OFFSET_AU` | 3 AU | observer offset from the system's star in battle |
| `TELESCOPE_MIN_FOV` / `PICK_RADIUS_PX` | 2° / 12 px | telescope zoom limit, pick tolerance |
| `OBSERVE_SECONDS` | 3 s | one observation |
| `OBSERVE_FULL_PC` / `OBSERVE_NEIGHBOUR_PC` | 10 kpc / 1 Mpc | observation range caps (level 3 / level 2); `OBSERVE_FULL_PC` was 3 kpc, raised in TAKOAI-205 so 28 of home's 39 galaxy-mates can be surveyed at level 3 (§ 3.2) |
| `STARTER_LINKS` | 2 | generated links from the home system |
| `TUNNEL_RANGE_1` / `_2` / `_3` | 5 kpc / 10 kpc / 1 Mpc | tunnel reach by engine tier; `_1` was 2 kpc, raised in TAKOAI-207 so tier 1 reaches 1 new tunnel target from home (§ 4.2) |
| `TUNNEL_COST_BASE` | 100 credits | tunnel cost scale |
| `ZOOM_RES` / `ZOOM_CACHE` | 512 px / 32 images | zoom-in size, in-memory cache |

All of them are added to ARCHITECTURE.md § Procedural galaxy as each
milestone lands.

## 6. Tools

**`star_viewer`** (`cargo run -p oni-starmap --bin star_viewer`), built like
the model gallery, with no game and no sim:

- **Left sidebar:** the universe's galaxies (designation, type, mood, distance
  from home), then the selected galaxy's systems with the § 1.3 filters.
- **Centre, four modes:** **Universe** (the existing universe map), **Galaxy**
  (the top-down map with the systems as clickable dots and the tunnels),
  **Sky** (the telescope view from the selected system), **Zoom** (the
  zoom-in image).
- **Right panel:** every attribute of the selection, with an observation-level
  slider (0–3, "what the player sees") and a reveal-all toggle.
- **Network:** a scratch `StarChart` you can edit (open tunnels, set the
  current system, set the engine tier), load from or save to a file; route
  planner between two picked systems.
- Keys and flags in the gallery's style (`--galaxy G`, `--system DESIGNATION`,
  `--mode sky`), and `--offscreen OUT.png` to render one still with no window.

**`galaxy_tool`** (headless, existing) adds `systems --galaxy G` (CSV of every
attribute), `system OUT.png --system D` (zoom-in), `zoom-galaxy OUT.png
--galaxy G`, `route A B --chart FILE`.

## 7. Milestones

Each milestone is one issue and one PR that merges and verifies on its own.
Sizes: **S** ≈ 1 run, **M** ≈ 2–3 runs, **L** ≈ 4+ runs. Every milestone
ends with `ci/check.sh` inside its 30 s budget. Tests that are new here run in
the `galaxy` scope, and none opens a window.

| # | Milestone | Acceptance criteria | Size | Depends on | Engineer | Art |
|---|---|---|---|---|---|---|
| G1 | **Atlas and SystemId** | `SystemId` (serde, Ord); `Atlas` with `systems` (lazy, thread-count independent), `search`, `nearest`, `galaxies_near`, `visible_from`, `sky`, `distance`, `home`; `GENERATOR_VERSION` and the golden test (home notable `StarId`s + galaxy-record hash); designations; ARCHITECTURE.md updated | S | this plan | all | — |
| G2 | **System records** | `System` with physics, bodies, traits and names per § 2 (placeholder rules, tuning table); per-group RNG streams; `galaxy_tool systems` CSV; tests: determinism, planet counts and classes by spectral type, every record valid (orbits ordered, habitable zone sane), no O/B systems with temperate planets | M | G1 | all | — |
| G3 | **Battle sky from a system** | `oni-starmap` crate with the cubemap upload moved from `proto_flight`; `MissionConfig.system`; loading stage 2 off-thread < 1 s; system star as the 3D sun + light colour and direction; far-galaxy LOD (§ 5.2) with its constants; one capture batch (`--battle 3d --autopilot`) of 3 systems in different galaxy types | M | G1 | all | sun glow sprite and sky look tuning (optional, later) |
| G4 | **StarChart and save v7** | `StarChart` per § 2.4; save v7 with migration (v1–v6 → a chart at home with starter links); `chart.current` picks the mission sky; a dev flag to set the current system; byte-stable sorted save | S | G1, G3 | all | — |
| G5 | **Zoom-in images** | `galaxy::zoom` system orrery and galaxy close-up (§ 3.3), per-level hiding; in-memory + disk cache; `galaxy_tool system` / `zoom-galaxy`; golden-hash tests at 128² (< 0.5 s) | M | G2 | renderer and placeholders | **zoom-in image style**: planet palette per class, star disc and corona, line weights, icons, frame (an Art issue filed after G5's placeholders merge) |
| G6 | **star_viewer** | the tool in § 6: universe, galaxy, zoom modes, filters, attribute panel with level slider, `--offscreen` still | M | G2, G5 | all | — |
| G7 | **Telescope** | `TelescopePlugin` per § 3.1 (open / close events, look, FOV zoom, picking, decluttered labels, filter bar); observation levels, range caps and `OBSERVE_SECONDS` per § 3.2, saved in the chart; Sky mode in the viewer; a debug key in the client; tests: pick at fixed camera, label declutter, level rules (< 0.3 s) | M | G4, G6 | view and rules | **telescope UI look**: reticle, label style, side panel, observe progress and reveal effect |
| G8 | **Wormholes and travel** | starter links, `can_open` with refusals, costs, tiers, `route` (Dijkstra with the tie-breaks), travel updates the chart and the next mission's sky and mood; network overlay in the viewer and the Galaxy map; tests: route determinism, refusal reasons, range per tier (< 0.2 s) | M | G4, G7 | graph, rules, overlay | **wormhole visuals**: tunnel lines on the maps, the jump transition, a wormhole mouth object in the battle or carrier sky |
| G9 | **Missions per system, and detail** | `missions_at` with the § 4.4 mapping feeding `MissionRequest`; telescope detail patch for FOV < 10° (cone-limited star render); optional live 3D orrery and planet backdrops in battle | M | G8 and design answers for § 4.4 | all code | **planet looks** (materials or models by class), used by the orrery and the battle backdrop |

- Order: G1 → G2 and G3 in parallel → G4 → G5 → G6 → G7 → G8 → G9. G3 gives
  the real battle its sky early and doesn't wait for any UI.
- No code milestone waits on Art: every view runs on placeholders and takes
  Art's files as they are when they arrive.
- The carrier redesign decides where the telescope and the travel console sit.
  G7 and G8 only add an event and a debug key, so they don't wait for it.

### Tests and the 30 s budget

| Milestone | Default run (target) | Opt-in (`full-check.sh` or `#[ignore]`) |
|---|---|---|
| G1 (built) | golden record hash + every galaxy's system ids + home id, search / nearest / visible_from over the whole universe; all galaxy tests together ≤ 1 s | — (the all-galaxy checks now run by default) |
| G2 | records for all 800 systems, rule checks (inside the galaxy 1 s budget) | — |
| G3 | LOD rule unit tests, a 64² sky build from a system (< 0.3 s) | full-size build timing |
| G4 | migration, round trip (< 0.1 s) | — |
| G5 | 128² golden hashes (< 0.5 s) | 512² timing |
| G7, G8 | pure rule tests (< 0.5 s together) | — |

## 8. Decisions for Wei and risks

### Decisions (each has the default the plan builds with)

1. **D1 Crates.** Split `oni-galaxy` (data, no Bevy) + new `oni-starmap`
   (Bevy views and tools), or one crate? _Default: split (§ 1.1)._
2. **D2 What is a system.** Only the 40 notable stars per galaxy are
   systems you can observe in detail, travel to and fly missions in; the rest
   are scenery. _Default: yes. Raising `NOTABLE_COUNT` later is possible but
   changes designations, so it needs a generator bump (§ 2.4)._
3. **D3 Universe seed.** One universe for every player (a game constant,
   seed 1, which matches today's home galaxy), or one per save? A shared
   universe fits the shared hub and makes co-op missions trivial. _Default:
   shared constant._
4. **D4 Observation.** Four levels (§ 3.2), one level per 3-second observe,
   capped by distance, no other cost yet. _Default: yes._
5. **D5 Zoom-in images.** CPU-rendered 2D images first (orrery and galaxy
   close-up), a live 3D orrery later in G9 only if wanted. _Default: 2D
   first._
6. **D6 Space segments.** Treat each galaxy as one of the story's space
   segments, with wormholes as the only travel between them (STORY.md §
   Setting)? _Default: yes. It is a framing only and changes no code._
7. **D7 Tunnels.** Player-opened, two-way, within and between galaxies, by
   engine tier with range limits and a credit + resource cost; two
   generated starter links at home. _Default: § 4.2 numbers._
8. **D8 Travel.** Between missions only, free along existing links, route by
   fewest hops. _Default: yes; fuel or time per hop waits for design._
9. **D9 Missions per system.** Threat sets the tier and density, fissure
   activity sets the fissures and Guardian Hunt, quiet systems have no combat
   (§ 4.4). _Default: that mapping, behind constants, in G9._
10. **D10 Far-galaxy stars.** The few bright points on far galaxies are
    stylised (sampled from the glow), not real stars, and not pickable.
    _Default: yes (§ 5.2)._
11. **D11 Battle position.** Missions take place inside their system, 3 AU
    from its star, which is drawn as the battle's sun and sets its light.
    _Default: yes._
12. **D12 Where the telescope lives.** Until the carrier redesign places it
    (for example an Observatory station), it opens from the star viewer and a
    client debug key only. _Default: yes._
13. **D13 Home system and factions.** Home = the notable system nearest the
    Sun-like position in galaxy 0; factions are placeholder regions with no
    gameplay effect until TAKOAI-6. _Default: yes._

### Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Computing every galaxy's notable systems took ~10 s (100 × 100) | a universe-wide search or map would stall | resolved in TAKOAI-196: 20 × 40 and faster box queries, all galaxies ≈ 0.35 s; `Atlas::warm_all` on a background task at start-up |
| A change to the galaxy model moves stars and breaks saved `SystemId`s | links and the current system point at nothing | golden test fails loudly; `GENERATOR_VERSION` bump with a nearest-system migration; keep tuning changes to the look (sky, mood) apart from generation |
| Cubemap texels go soft at high telescope zoom | blurry close views | cap at `TELESCOPE_MIN_FOV`; the zoom-in image covers the close-up; detail patch in G9 |
| Memory for many cubemaps | ~50 MB per 1024² `Rgba16Float` cube | keep one cube (current system) plus the one being built; telescope and battle share it |
| Design answers arrive late (factions, costs, mission mapping) | placeholder rules ship | every rule is one pure function with constants, behind the chart; swapping them doesn't change the save |
| Sky build on the loading screen exceeds 1 s for dense galaxies | longer load | off-thread, LOD on neighbours, notable lists cached per galaxy; measured in G3's capture batch |
| Telescope labels crowd at wide FOV | unreadable sky | brightness limit that follows zoom, greedy declutter, filters |
| Players in one co-op mission are at different systems in their own saves | each sees a different sky | the host's `SystemId` is sent in the mission config; peers build that sky |
