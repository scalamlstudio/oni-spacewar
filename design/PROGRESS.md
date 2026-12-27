# Progress

_Running log of what's decided and what's built. Newest entries on top._

## 2026-12-27 — 3D space flight becomes the core battle (TAKOAI-149)

- After playtesting `crates/proto_flight` rounds 1–3 (TAKOAI-146/147/148),
  Wei said "the gameplay is good": 3D space flight (Archwing / Ace Combat
  style) replaces the 2D top-down battle. Controls as in the prototype:
  WASD + mouse look, Space/Ctrl up/down, Shift dash, left = homing missile
  batches (24 × 2/s) with splash, right = multi-ring radial burst.
- The build matters more than dodging: most enemies are one-hit trash that
  a decent build clears, and the player focuses on one or two priority
  targets at most. Elites and priority targets have health bars, on their
  pointers too. Readability: enemies mostly from the fissure's direction,
  distinct symbols for priority targets, pointers sized by distance.
- Missions need clear goals, and enemy density ramps from far fewer in the
  early game to the prototype's 300–500 at mid to late game.
- Galaxy: our own procedurally generated galaxy with a realistic star
  distribution, a skybox generated per mission from the player's position,
  and stars that carry data for travel later (TAKOAI-150). Everything that
  moves gets a 3D model.
- Recorded in BATTLE.md § 3D space-flight battle (Revision 1 kept with its
  2D parts marked superseded) and DESIGN.md § Battle Direction. Four new
  open questions: mission goal types, the early-game density curve, how
  components map onto missiles and burst, and enemy roles in 3D.

## 2026-12-06 — Art problems are fixed by Art, never by engineering (TAKOAI-132)

- Wei's rule after three cases where an art fault was handed to
  engineering (TAKOAI-79 ears, TAKOAI-130 legs, the TAKOAI-138/139 SE/SW
  walk): the owner of a fix is whoever owns the faulty part, art defects go
  to Art, and a blocked Art task is unblocked rather than reassigned.
- Written into `design/ART_GUIDELINES.md` § Who fixes art, the project
  rules, and the Mika, Art and Engineer agent instructions.

## 2026-12-06 — Berth = loadout, Command Console = missions (TAKOAI-134)

- Wei's Playtest #2b feedback: a battleship's Berth only opens that ship's
  loadout (main gun today, components later) and never launches. Picking the
  mission and the ship and launching moved to the Command Console on the
  Bridge. Equipment is now saved per ship.
- Lands the unmerged TAKOAI-130 work on top of TAKOAI-131/133: the redrawn
  Pilot walk frames, the whole-drawing rule in ART_GUIDELINES.md
  § Animation frames, and the populated Elimination start (dormant groups).
  The populated start is Elimination only; Guardian Hunt stays a clean boss
  fight. Kill targets keep the TAKOAI-133 rule (10, cap 50).
- Pilot walk smoothed against a CC0 8-direction reference: slower cadence
  (0.6 s cycle), no idle flash on a one-frame pause, facing hysteresis near
  diagonals. Four drawn frames per facing stay for now.

## 2026-12-05 — Playtest #2b: separate missions, 10-kill Elimination, gun tuning (TAKOAI-133)

- Wei decided Elimination and the Fissure Guardian are two separate missions
  the player picks (BATTLE.md B5, DESIGN.md § Elimination / § Guardian
  Hunt): Elimination is won at the kill target with no boss; **Guardian
  Hunt** (working name) is the boss fight on its own, with only the
  Guardian's summons as adds. Picked with M in the Berth's launch panel.
- Wei decided the kill target never exceeds 50 (B7: Threat included), and
  every Elimination is 10 kills until Wei says otherwise (READINESS.md
  § Elimination mission). Replaces the TAKOAI-128 1–100 roll, which stays in
  the code behind one switch.
- Main guns retuned after Wei found them too short, slow and weak:
  semi-auto 6 dmg / 0.15 s / 420 px, heavy 12–40 dmg / 0.25 s recovery /
  520 px. Playtest-tuned proposals for Wei to try, not decisions.

## 2026-11-08 — Playtest #2 component direction (TAKOAI-120)

- Recorded Wei's accepted six replaceable component categories at the existing
  battleship interaction point and separate mission selection/launch station;
  boss fight accepted. Updates BATTLE.md B3/B7 location and DESIGN.md station
  responsibilities; TAKOAI-130 implements the station separation.
- Drafted the component mapping, 31 templates (12 skill variants, four basic
  gun variants, shared utility components and four uniques), rarity/drop
  tables, VC salvage/craft loop and Threat 1–5 balance in BATTLE.md. These
  are proposals, not new decisions by an agent. Canonical confirmation items
  C1–C3 live only in OPEN_QUESTIONS.md; no accepted question remains there.
- Added downstream ownership, deterministic loadout/drop contracts, stock-save
  migration and verification examples. No gameplay code changed.

## 2026-09-20

- Bootstrapped project from the `space-sandbox` architecture (Agent/Enemy/Object/Shape
  class hierarchy, World/Camera/Panel/Physics/Control systems). No game-specific code yet.
- Created `design/` folder to work out concept and design before writing more code.
- Concept defined: colony/base management (ONI-style) + space exploration/looting +
  2D space combat. "Oni" = Oxygen Not Included nod + the in-game species (walking fat
  cat) the player manages.
- Story structure decided: start on one semi-functional ship (wormhole accident) with
  1 main character + 2-3 companions, introducing repair/build mechanics; ship later
  returns to a colony/hub that expands into the fuller base-management loop.
- Companions use ONI-style task assignment (not direct control).
- Core structure clarified: the **ship** is the player's persistent base (all ONI-
  style building/repair lives there). The hub is a dev-managed MMO-style social/
  trade space — players join factions, do missions and resource-gathering quests
  for credits, but don't build or shape the hub itself.

## 2026-09-21

- Mission structure modeled on Warframe: discrete, self-contained runs taken on
  separately from the persistent ship/hub state.
- Stakes clarified: losing the ship in a mission only costs the time/rewards of
  that mission — it doesn't threaten the ship's persistent upgrades or crew
  progression.
- Ships and crews belong only to a single player (never shared/co-owned). Missions
  support up to 4 players joining, but every mission must be completable solo.
  Each player brings their own ship into the shared mission instance (a small
  co-present fleet, not one shared ship).
- Mission failure: most rewards are lost, but there can be exceptions (specifics
  TBD).
- Split narrative/lore into its own `design/STORY.md`, separate from mechanics in
  `design/DESIGN.md`.
- Added `design/OPEN_QUESTIONS.md` as a rollup of every unresolved question across
  the other docs.
- Removed the duplicate "Open Questions" list sections from DESIGN.md and
  STORY.md — OPEN_QUESTIONS.md is now the single canonical list; other docs just
  point to it.
- On-ship crafting confirmed (ONI-style resource/machine input-output balancing) —
  new § Crafting & Tech Tree in DESIGN.md. Trading (player-to-player and with hub
  NPCs) is the source of key resources that expand the tech tree.
- Failure-reward exceptions: mechanism decided (per-reward-type configurable
  "survives failure" flag), specific rewards left pending on purpose for future
  tuning.
- New § Crew Skill Trees in DESIGN.md: each crew member has 2 branching, node-
  based skill trees (Research, Combat Operation), Warframe Focus-School style —
  nodes have stages, unlocking one opens further nodes/branches. Relationship to
  the ship's crafting tech tree is still open.

## 2026-09-22

- Split ship progression into two confirmed-separate layers: **Ship Modules**
  (coarse unlocks that introduce a basic mechanic + ship area, e.g. unlocking
  Manufacturing lets you start building manufacturing buildings at all) vs.
  **Crew Skill Trees** (the actual progression — leveling crew unlocks which
  specific buildings/recipes are available within an already-unlocked module).
  Renamed DESIGN.md's "Crafting & Tech Tree" section to "Ship Modules" to match.
- Resolved which crew skill tree does what: Research unlocks recipes/buildings;
  Combat Operation unlocks combat skills/passives that trigger automatically when
  a condition is met (not manually activated), fitting the existing ONI-style
  autonomous behavior for companions.
- Trigger conditions are per-skill, e.g. repair skill → ship HP low, damage skill
  → enemy in range. Full condition range and multi-trigger priority still open.
- Main character confirmed as the ship's pilot — player directly controls ship
  flight. Main character's Combat Operation skills are manually triggered while
  flying (unlike companions' auto-trigger); their Research skills lean toward
  passive production/research boosts.
- Confirmed passive-boost Research nodes aren't main-character-specific — any
  crew member's Research tree can include boosting-type skills.
- Skill point sources detailed: Combat points from defeating enemies. Research
  points from (1) researching "extraordinary samples" — a chance byproduct of
  manufacturing, different sample kinds give different point payouts — and
  (2) studying "advanced tech documents," bought at the hub or found as mission
  loot. Exact mechanics of the research/study action itself still open.
- Ship control scheme settled: click-to-move, League of Legends champion-style —
  player always controls their own ship (no unit selection), moves slowly, uses
  abilities on hotkeys. StarCraft II Mothership was the movement-feel reference
  (slow, ability-driven). Companions still auto-trigger skills on condition.
- Revised Oni visual design, superseding the earlier "walking fat cat"
  description in CONCEPT.md/STORY.md (since redesigned — see 2026-09-25).
- Wrote the universe's core cosmology into STORY.md § Setting: the Oni
  civilization fractured the universe into "space segments" to survive an
  oncoming Big Rip, later invented wormhole-jump engines to travel between
  segments, and found many segments already held by hostile "void monsters."
  Oni origin resolved: the Oni gained magical abilities through the war against
  the void monsters. Void monsters are the likely narrative source for
  DESIGN.md § Enemies / Opposition.
- Ship building/art direction referenced to Mindustry (2D factory building —
  machines, conveyors, resource routing), bounded by the ship's current interior
  space rather than Mindustry's unbounded map. Ship size grows over time by
  adding more modules (see § Ship Modules).
- Major structural clarification: the persistent base is a **carrier**, not the
  ship the player fights with. Missions are played with a separate **battleship**
  (built/stored via a new **Docking Module**), selected along with companions and
  teleported to a space segment. Also confirmed **Manufacturing Module** and
  **Lab Module** (research) as known modules. Reworked DESIGN.md throughout to
  distinguish carrier (persistent, stays behind) from battleship (mission
  vessel, at risk each run) — this also sharpens why mission stakes are low: the
  carrier itself is never directly at risk.

## 2026-09-25

- Added `design/READINESS.md`: a proposed first-playable scope (one carrier with
  Docking + Manufacturing, one solo hand-built mission, stub skill trees, no hub
  or multiplayer), a design-done checklist, a triage of every
  `OPEN_QUESTIONS.md` entry as blocking or deferrable, and a recommended decision
  order. The scope is a proposal pending Wei's confirmation — nothing in it is
  decided yet.
- Task tracking moved to the Multica board (TAKOAI-2 … TAKOAI-7, one issue per
  decision area). `README.md`'s Todo list was removed in favor of pointers to
  `design/`; `OPEN_QUESTIONS.md` stays the single canonical question list.
- Consolidated open questions into `design/OPEN_QUESTIONS.md` only: each entry
  now carries its first-playable tag (`Blocks first playable` /
  `Blocks (partial)` / `Deferred`) and board issue, and a "Decide next" list at
  the top gives the recommended order by name. `design/READINESS.md` dropped its
  Question Triage and Recommended Decision Order sections (which restated the
  questions) and keeps only § First Playable Scope and § Design-Done Checklist.
  First-playable resources, machines/rooms and the research/training action now
  track under TAKOAI-8. No question's substance changed.
- Oni redesigned as a cat-like species (decided with collaborators). They are
  now their own species rather than descended from another one — every such
  reference is removed from the design and cosmology — and the Oni are the
  civilization that segmented the universe. Updated CONCEPT.md, STORY.md,
  DESIGN.md and OPEN_QUESTIONS.md to match, and edited the 2026-09-22 entries
  above to match too.
- Added exploratory concept art in `design/concept-art/` (TAKOAI-12): four
  flat-vector SVG sheets with PNG renders — the Oni crew lineup, the carrier
  (exterior + Mindustry-style interior), a battleship-vs-void-monsters mission
  moment with a Q/W/E/R bar, and a mood/palette board. These are for reaction
  only, not a decided art direction; art direction stays open under TAKOAI-7.

## 2026-09-26

- Revised the concept art in `design/concept-art/` after Wei's feedback on
  TAKOAI-12 (still exploratory, not a decided art direction; palette kept):
  rounder, chubbier Oni; the carrier redrawn as a spine of repeatable module
  sockets (several Docks each holding a different battleship, several
  Manufacturing modules each on a different production line); and the mission
  sheet redrawn as a bullet-hell fight with a much smaller battleship. The
  design docs are not yet updated for the multi-module carrier or bullet-hell
  combat — those await Wei's confirmation as design decisions.
- Moved the game code into `src/` (main.lua, requirement.lua, class/, general/,
  enemy/, projectile/, shader/, world/), separating it from `design/` at the
  repo root. No Lua changed; `love.sh`, `README.md` and `ARCHITECTURE.md`
  updated to point at `src/`.
- Basic attack decided (TAKOAI-3): the battleship's main weapon auto-fires at
  the nearest enemy within weapon range at a fixed rate, rather than a
  targeted LoL-style auto-attack or no basic attack at all. Click-to-move
  stays the movement input; Q/W/E/R Combat Operation skills are unaffected.
  Updated DESIGN.md § Player and READINESS.md § First Playable Scope;
  removed from OPEN_QUESTIONS.md.
- Companion combat skill trigger conditions (TAKOAI-3) deliberately left
  undecided: Wei doesn't want the full condition range or multi-trigger
  priority rule fixed this early, since it'll need fine-tuning once detailed
  skill design starts. The existing two examples in DESIGN.md § Crew Skill
  Trees (repair on low HP, damage on enemy in range) stand as-is for the
  first playable. Re-tagged `Deferred` in OPEN_QUESTIONS.md instead of
  resolving it.

## 2026-09-28

- Removed the superseded `design/concept-art/` folder (v1/v2 sheets plus
  `generate.py` and `render.sh`) after Wei approved the v3 renders
  (TAKOAI-16). `design/art/` replaces it; the old files remain in git history.
  README now links to `design/art/` (TAKOAI-17).

## 2026-10-03

- **First Playable Demo scope confirmed** by Wei (TAKOAI-36), replacing the
  2026-09-25 proposal. The demo is one repeatable loop: Title → Carrier → Dock
  (pick battleship + briefing) → Battle (Elimination) → Result → Carrier →
  spend rewards at the Workshop → go again. It is single-player and offline,
  with battle logic kept in the deterministic `sim` crate so multiplayer stays
  possible. Rewrote design/READINESS.md § First Playable Scope.
- Moved out of first-playable scope (deferred, not rejected): the Manufacturing
  Module and production chain, companion task assignment, and the research
  loop (Research points, samples, tech documents, skill-tree stubs).
- Carrier control decided (TAKOAI-2): the main character (the Pilot) walks
  around the carrier interior in a side-view, ONI-style cross-section, talks
  to crew and uses modules (A / D to walk, E to interact). Building placement
  and task assignment are deferred with manufacturing. Updated DESIGN.md
  § Player and § Crew / Companions.
- Enemies and levels decided for the demo (TAKOAI-5, in part): 2 void-monster
  types (Void Swarmer, Void Spitter) in DESIGN.md § Enemies / Opposition. New
  mission type **Elimination** (kill N enemies across waves, one hand-built
  arena) in DESIGN.md § Missions. No reward survives failure in the demo.
- New demo-only module, the **Workshop**: Credits and Void Crystal from
  mission loot buy 3 upgrades (Hull Plating, Weapon Tuning, Thruster Tuning;
  2 levels each) that apply to every battleship. Two battleships, **Kite**
  and **Bulwark**, each with 2 skills.
- Added design/READINESS.md § Demo Spec: carrier layout, ship and enemy stats,
  wave plan, kill target (20), loot rates, upgrade costs, crew dialogue lines,
  tutorial hints and save contents. Mika wrote these numbers as defaults for
  Wei to tune (TAKOAI-37).
- design/OPEN_QUESTIONS.md: no question blocks the first playable any more.
  Carrier control, enemies and level design are answered for the demo; the
  rest are re-tagged `Deferred`.

## 2026-10-04

- **2.5D expandable carrier** (TAKOAI-52, First Playable Demo Revision 1):
  the one-deck side-view corridor is replaced by a 3/4 top-down grid of rooms
  and corridors that the player expands at the Workshop, dungeon-builder
  style. Wei approved the 3/4 view and building at the Workshop; Mika chose
  the rest as defaults. New DESIGN.md § Carrier; § Player updated (WASD,
  8 directions).
- Layout model: 12 × 8-cell hull, 128 px cells; rooms with fixed footprints
  and door sockets (no rotation); corridors shape themselves from their
  neighbours; everything must connect to the Bridge. Player-built pieces can
  be demolished for a full refund if nothing gets cut off.
- Starting carrier: Bridge, Crew Quarters, Workshop and Dock joined by 7
  corridor cells. Buildable: **Salvage Bay** (+25% mission haul on success,
  120 cr + 3 VC), **Training Room** (−15% Q/W cooldowns, 200 cr + 6 VC),
  corridors (10 cr).
- Dock: one battleship per berth, drawn with its combat sprite; two berths in
  the demo. More berths come later from a Hangar Bay when there are more ships.
- Save version 3 adds the carrier layout; v1/v2 saves get the starting
  layout. design/READINESS.md § Demo Spec › Carrier holds the numbers, the
  Stage 7 art list and the Stage 8 engineer scope.

## 2026-10-12

- **Carrier interior Revision 2, proposed** (TAKOAI-88, awaiting Wei's
  approval). Wei's direction: stop drawing whole rooms; draw lots of
  furniture and work stations and let players place them freely. The
  room-and-corridor model of TAKOAI-52/56 is retired. Mika chose the rest as
  defaults: ONI-style floor tiles (walls are whatever isn't floor, doors are
  one-tile walls between two floors), 64 px tiles in a 24 × 16 hull, items
  with footprints, four facings and three layers (object, floor, wall),
  "against a wall" / "on a wall" placement, and a front strip that must stay
  clear and reachable from the Command Console.
- Every Revision 1 room becomes a station: Bridge → Command Console,
  Workshop → Upgrade Bench, Dock → one Berth per battleship, Crew Quarters →
  Sample Analyzer (the Researcher's post), Salvage Bay → Salvage Sorter,
  Training Room → Combat Simulator (same effects and prices). 19 furniture
  and decor pieces, cosmetic only; comfort and room bonuses are deferred to
  TAKOAI-4.
- Build mode opens anywhere with B and places instantly (no walking, no
  build time). Everything is unlocked; removing refunds in full; starter
  pieces refund nothing.
- Save version 5 stores a tile map and an item list. Older saves get the
  starting carrier and a full refund of everything they built.
- Updated DESIGN.md § Carrier and § Player, READINESS.md § Demo Spec ›
  Carrier (catalogue, rules, starting layout, art spec, retired code and
  art, engineer scope) and OPEN_QUESTIONS.md. Starting-layout mock and
  checker: `design/art/carrier-furniture/`.

## 2026-10-17

- **Carrier interior Revision 3, approved** (TAKOAI-88). Wei's answers to
  Revision 2: six stations is fine; building takes a few seconds as a
  placeholder; every item faces S, so each is drawn once; rooms come back
  as **two buildable shells, Small 6 × 4 and Large 13 × 9**, paid for with
  resources, which open a doorway into a neighbouring room by themselves
  (no doors or corridors to build); the starting-layout mock makes sense;
  one deck for now, more decks later.
- Mika's defaults on top: rooms have a one-tile wall ring and share walls;
  a shared wall with at least 2 facing floor tiles gets one 2-tile doorway
  at its middle, with a clear tile on each side; a new room must share a
  wall with an existing one. Small Room 60 cr + 1 VC, Large Room 220 cr +
  4 VC. Build times: Small Room 5 s, Large Room 8 s, station 4 s, furniture
  2 s; sites build on a timer while the Carrier is open, saved across
  missions. Hull 36 × 22 tiles (Overview zoom 0.5); the starting carrier
  is four Small rooms and one Large Hangar in its north-west corner.
- Painted floor tiles and doors from Revision 2 are dropped; save version
  5 stores rooms and items, with tiles rebuilt from the rooms. Updated
  DESIGN.md § Carrier and § Player, READINESS.md § Demo Spec › Carrier,
  OPEN_QUESTIONS.md and the mock and checker in
  `design/art/carrier-furniture/`.

## 2026-11-02

- **Battle direction, proposed** (TAKOAI-109, awaiting Wei's review). Wei:
  battle is the main reason the game isn't fun yet; the target is a
  Diablo / Path of Exile feel on top of the bullet-hell dodging. New
  `design/BATTLE.md`: a gap analysis against six pillars (game feel and
  build crafting missing; monsters, loot and pacing weak; story in combat
  missing), a list of 14 changes ranked by fun per effort, proposed enemy
  roles (Lancer, Bloater, Brood, Warden, Fissure Guardian) for TAKOAI-5,
  elite affixes and example ship modules.
- Proposed first batch: hit and kill feedback, packs of one-hit chaff,
  telegraphs on enemy attacks, and placeholder sound. Nothing is built
  until Wei picks.
- design/OPEN_QUESTIONS.md gains § Battle direction (B1–B7: bullet-hell vs.
  ARPG balance, ship mobility, build depth, where modules come from,
  mission rhythm, sound in the demo, difficulty), each with options and a
  recommendation. DESIGN.md points to BATTLE.md.

## 2026-11-07

- **Battle direction accepted** (TAKOAI-110). Wei asked to turn the battle
  plan into tasks and start building; design/BATTLE.md is now the accepted
  direction, with a § Build order (batch 1 feel, batch 2 monsters, batch 3
  building and loot).
- B1–B7 decided **provisionally** on the recommendations; Wei can override
  any after playtests (BATTLE.md § Decisions): hybrid bullet-hell / ARPG
  with one-hit chaff; ships stay slow with one mobility or defensive skill
  each; modules first for build depth; modules from drops plus salvage;
  Elimination ends with a Fissure Guardian; a placeholder CC0 sound pack
  in the demo; Threat levels picked at the Berth. Removed from
  OPEN_QUESTIONS.md § Battle direction; DESIGN.md § Player, § Elimination,
  § Battle Direction and READINESS.md § First Playable Scope updated.

## 2026-11-08

- **Elimination kill target rolled per mission, 1–100** (TAKOAI-128, Wei on
  TAKOAI-109: the fixed 100 made missions boring). Each mission rolls its
  kill target from its seed, so every peer agrees, and nothing raises it
  above 100, Threat levels included. Wei first said 40–100, then lowered the
  minimum to 1. The Pilot's briefing no longer names a number; the Berth's
  launch panel, the HUD and the Result screen show the rolled N.
  READINESS.md § Elimination mission, DESIGN.md § Elimination and BATTLE.md
  B7 updated.
