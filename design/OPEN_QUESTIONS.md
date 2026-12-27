# Open Questions

_The single canonical list of unresolved design questions, grouped by topic. Other
docs may flag a spot as open inline (e.g. "TBD", "Open:") for context, but the
enumerated list lives only here — when a question is answered, update the relevant
doc's content and remove it from this list, rather than keeping a second copy._

_Each entry is tagged against the first playable scope in design/READINESS.md,
and names the Multica board issue that tracks it:_

- _`Blocks first playable` — must be decided before development starts._
- _`Blocks (partial)` — a first-playable answer is needed now (noted on the
  entry); the full answer can wait._
- _`Deferred` — out of first-playable scope; can't block implementation._

## Decide next

Nothing blocks the first playable. Wei confirmed the First Playable Demo scope
on 2026-10-03 (design/READINESS.md § First Playable Scope, TAKOAI-36). The
demo answered the questions that used to block it (carrier control, enemies,
level design), and the rest left scope with manufacturing and the research loop
(resources, machines, research action). Each is re-tagged below.

## Mechanics (design/DESIGN.md)

- **Companion combat skill trigger conditions:** each skill has its own trigger
  condition (e.g. repair skill → battleship HP low, damage skill → enemy in
  range) — what's the full range of condition types, and what happens when
  multiple skills' conditions are met simultaneously (priority/cooldowns)?
  _(§ Crew Skill Trees)_
  `Deferred` · TAKOAI-3 — Wei decided this needs the detailed skill design
  pass to fine-tune, not a call made this early; the existing two examples
  (repair on low HP, damage on enemy in range) are enough for the first
  playable.
- **Extraordinary sample variety:** what different kinds of samples exist, and
  how do their Research point payouts differ? _(§ Crew Skill Trees, § Ship
  Modules)_
  `Deferred` · TAKOAI-4 — the First Playable Demo has no samples.
- **Research/training as an action:** how does "researching" a sample or
  "studying" a tech document actually play out mechanically — likely happens in
  the Lab Module (unconfirmed), but is it a timed task assignment, passive over
  time, something else? _(§ Crew Skill Trees, § Ship Modules)_
  `Deferred` · TAKOAI-8 — the First Playable Demo has no research loop; loot
  is spent at the Workshop instead.
- **Crew task assignment:** the main character walks around the carrier
  between missions (decided 2026-10-03), and the player builds rooms and
  places stations and furniture freely (decided 2026-10-17, TAKOAI-88,
  DESIGN.md § Carrier). Manufacturing stations will use the same placement.
  Still open: how the player assigns companions their jobs, whether crew
  carry out construction (the demo's sites finish on a timer), and whether/how the
  carrier itself "moves". _(§ Player, § Crew / Companions, § Carrier)_
  `Deferred` · TAKOAI-2 — the First Playable Demo has neither manufacturing
  nor companion jobs.
- **Room bonuses and comfort:** should an enclosed area count as a room type
  from the furniture in it (ONI room bonuses), and should furniture feed a
  comfort or morale stat? The room-and-item model allows both without a
  save change. _(§ Carrier)_
  `Deferred` · TAKOAI-4 — furniture is cosmetic in the First Playable Demo.
- **Key-resource trading target:** does trading for key resources unlock ship
  *modules*, or feed the *recipes* crew leveling unlocks, or both?
  _(§ Ship Modules)_
  `Deferred` · TAKOAI-4 — trading is out of first-playable scope.
- **Module roster:** what modules exist besides Docking, Manufacturing, and Lab,
  and what area/mechanic does each introduce? _(§ Ship Modules)_
  `Deferred` · TAKOAI-4 — the First Playable Demo uses only the Dock and the
  Workshop.
- **Ship size extension:** mechanically, how does adding a module grow the
  carrier's buildable space — new rooms/tiles attached to the existing layout, a
  pre-designed set of expansion shapes, something else? _(§ Ship Modules)_
  `Deferred` · TAKOAI-4 — the first playable builds 6 × 4 and 13 × 9 rooms,
  stations and furniture inside a fixed 36 × 22-tile hull on one deck
  (DESIGN.md § Carrier). Growing the hull, and extra decks for base
  expansion (Wei, 2026-10-17: a good idea for later), are still open.
- **Resource categories:** raw/refined/key-trade breakdown feeding ship
  progression. _(§ Ship Modules)_
  `Deferred` · TAKOAI-8 — the First Playable Demo has only Credits and Void
  Crystal, and no production chain.
- **Machines/rooms progression:** which ones exist early vs. late game.
  _(§ Ship Modules)_
  `Deferred` · TAKOAI-8 — the First Playable Demo has no manufacturing.
- **Failure reward exceptions:** the mechanism is decided (per-reward-type
  configurable "survives failure" flag), but which specific rewards get flagged
  that way is still open — deliberately left pending for later tuning.
  _(§ Missions)_
  `Deferred` · TAKOAI-5 — the First Playable Demo flags none.
- **Enemies/opposition beyond the demo:** the 2 void-monster types are
  decided (Void Swarmer, Void Spitter). Still open: the wider enemy roster, and
  whether there is also Oni opposition (rival Oni groups). TAKOAI-109
  proposes four roles, elite affixes and a Fissure Guardian for this
  (design/BATTLE.md § Enemy roles; the Guardian itself is decided, B5). _(§ Enemies / Opposition)_
  `Deferred` · TAKOAI-5
- **Level design within missions:** the demo has one hand-built arena and one
  objective type, Elimination (§ Missions). Still open: procedural vs.
  hand-designed long term, and which other objective types exist.
  _(§ Missions)_
  `Deferred` · TAKOAI-5

## 3D space-flight battle (design/BATTLE.md)

_Raised by the 3D direction (Wei, 2026-12-27, TAKOAI-149). The 2D demo
doesn't need these answered, but the 3D battle does before it replaces the
2D one._

- **Mission goal types:** what clear goals do 3D missions have (e.g.
  destroy the priority target, close the fissure, survive or hold until
  extraction, escort, reach a point)? How is each shown on screen, and do
  Elimination and Guardian Hunt carry over as they are?
  _(BATTLE.md § Missions need clear goals, DESIGN.md § Missions)_
  `Blocks (partial)` · TAKOAI-149 — the first 3D mission needs one goal
  type; the full list can wait.
- **Early-game density curve:** how many enemies does the first mission
  have, and how does the count grow to the prototype's 300–500 (mid- to
  late-game)? Is the curve tied to story progress, Threat, the star system,
  or more than one of these? How many priority targets appear at each stage
  (never more than two in focus at once)?
  _(BATTLE.md § Density ramps with progression)_
  `Blocks (partial)` · TAKOAI-149 — the first 3D mission needs a starting
  count.
- **Components and skills on missiles and burst:** how do the six
  component categories and Q/W modifiers from TAKOAI-120 (BATTLE.md § Ship
  modules) map onto the two 3D weapons? E.g. main gun → missile batch
  (count, rate, lock cone, splash), extra equipment → burst (rings, radius,
  cooldown), engine → dash, targeting → lock range and priority picks. Do
  E/R become extra 3D skills? This also decides whether C1–C3 below still
  apply as written.
  _(BATTLE.md § What carries over from Revision 1)_
  `Blocks (partial)` · TAKOAI-149/120 — "the build matters more than
  dodging" needs at least one component that changes each weapon.
- **Enemy roles in 3D:** which Revision 1 roles (Lancer, Bloater, Brood,
  Warden, elite affixes, Fissure Guardian) carry over, and how do their
  telegraphs read in 3D without a ground plane? How do the prototype's
  Hunter and Warden priority targets relate to them?
  _(BATTLE.md § Enemy roles)_
  `Deferred` · TAKOAI-5

## Story (design/STORY.md)

- **Timeline & map:** how long ago the Big Rip/segmentation happened, how much
  of the universe is explored/reclaimed vs. still void-monster territory, and
  where the hub and the player's starting point sit in that map. _(§ Setting)_
  `Deferred` · TAKOAI-6 — one mission segment needs no map.
- **Wormhole accident specifics:** what specifically caused it, and what
  state/location it leaves the crew/ship in (near void-monster territory?).
  _(§ Opening: The Wormhole Accident)_
  `Deferred` · TAKOAI-6 — the premise is enough for a title card.
- **Oni evolution & culture:** what specifically triggered the awakening of
  the Oni's magical abilities, what "magical abilities" means concretely (ties
  to design/DESIGN.md § Crew Skill Trees), and why the Oni are out exploring
  space now.
  _(§ The Oni)_
  `Deferred` · TAKOAI-6 — not needed until skill trees grow past a stub.
- **Factions:** Oni political/military groups, trade guilds, or organized
  around fighting the void monsters? What does each faction want?
  _(§ Factions)_
  `Deferred` · TAKOAI-6 — the hub and factions are out of first-playable scope.

## Concept (design/CONCEPT.md)

- No open questions currently — pitch and double-meaning are settled.

## Not yet started

- Art direction / visual style beyond "Oni = cat-like creatures" and
  "ship-building interior = Mindustry-style factory/conveyor visuals" (see
  design/DESIGN.md § Ship Modules) — ship exterior, characters, UI, etc. still
  undefined.
  `Deferred` · TAKOAI-7
- Audio direction. The demo uses a placeholder CC0 sound pack in the
  meantime (design/BATTLE.md § Decisions, B6).
  `Deferred` · TAKOAI-7

## Component and loot proposal

- **C1. Component mapping and catalogue:** approve BATTLE.md § Ship modules as
  the next implementation baseline (recommended), or keep the six requested
  component categories but revise which carry Q/W modifiers? The proposal
  unlocks six sockets immediately, keeps stock fallbacks, and offers 31 item
  templates including four uniques. `Blocks (partial)` · TAKOAI-120/122.
- **C2. Loot and economy:** approve the proposed rarity/drop tables and
  VC-only salvage/craft costs as playtest defaults (recommended), or defer
  quality rolls and ship common behavior variants first? Common crafting
  makes every non-unique behavior directly accessible; rare hull/speed rolls
  add power and compete with existing Workshop spending.
  `Blocks (partial)` · TAKOAI-120/123.
- **C3. Threat tuning:** approve all five levels available immediately with
  fixed 4-HP chaff and quantity-only loot bonuses (recommended), or gate each
  level behind a win on the previous one? See BATTLE.md § Threat 1–5 for the
  single numeric table. Mission selection stays separate from refit in either
  option, as Wei already decided. `Blocks (partial)` · TAKOAI-120/124.
