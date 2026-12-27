# Oni Spacewar

A Rust/Bevy game: manage a modular carrier ship and its Oni crew
(Oxygen Not Included-style base building), then take a battleship out on
Warframe-style missions with twin-stick battleship combat.

The First Playable Demo is in: Title → Carrier → Berth loadout → Command
Console → Battle (Elimination or Guardian Hunt)
→ Result → Carrier → Workshop upgrades → go again. It is a Cargo workspace
under [`crates/`](crates/), separate from the design docs — see
[`ARCHITECTURE.md`](ARCHITECTURE.md).

### Run

 - `cargo run --release --bin oni-spacewar` — the demo (Title screen → New Game / Continue)
   - Carrier: left-click the floor to walk there (WASD / arrows also walk),
     left-click a crew member, a station or a docked battleship to walk up
     and use it (or walk up and press E), mouse wheel zoom
   - Berth (click a docked battleship): that ship's loadout. G (or click
     "Gun") switches its main gun between Semi-auto and Heavy; each ship
     keeps its own. Below it are the ship's module sockets (engine,
     extra equipment, main-gun mod, armor, targeting): W / S or click
     picks a socket, A / D or click fits a module from its list (each
     says what it does; stock is always free). Every save starts with a
     starter set of every module until drops arrive. The Berth never
     launches
   - Command Console (on the Bridge, where a new game starts): the mission
     screen. M or click picks Elimination / Guardian Hunt, 1 / 2, A / D or
     click picks the battleship (its loadout shows read-only), E "Launch
     prep" runs the Pilot's briefing, and E on its last line launches
   - Building: B (or the HUD's Build button) opens Build mode: pick a room
     or an item from Rooms / Stations / Furniture / Decor, then left-click
     to start building it (the ghost says why not); Move and Remove (full
     refund) work on what is there; WASD / arrows pan, mouse wheel zooms,
     right click / Esc drops the pick, Esc / B again leaves
   - Battle: WASD to move, the mouse aims, hold left click to fire
     (semi-auto) or hold and release to fire a charged shot (heavy),
     1 / 2 skills, Esc pause;
     Elimination: groups of enemies wait around the start and wake when you
     come near or a fight breaks out beside them; destroy 10 enemies (they come in packs; Spitters glow and
     show an aim line before they fire; as kills rise, Lancers draw a
     charge line, Bloaters burst a second after they die or touch you,
     Broods release Swarmers and Wardens shield nearby monsters; later
     some packs are led by a named elite with an affix, and it drops
     extra loot under a light beam) and fly over loot to collect it.
     Guardian Hunt: the Fissure Guardian comes out a few seconds in: fly
     through the gaps in its shot rings and off its charge line, and the
     mission is won when it dies
   - Save: `~/Library/Application Support/oni-spacewar/save.json` (macOS),
     `%APPDATA%\oni-spacewar\save.json` (Windows); `ONI_SAVE_DIR` overrides
 - `cargo run --release --bin oni-spacewar -- --autoplay --missions 2` — scripted demo run (QA)
 - `cargo run --release --bin oni-spacewar -- synctest --players 1` — rollback sandbox
 - `ci/check.sh` — the default check (fmt, clippy, tests, short SyncTest; ≤ 30 s, see [`TESTING.md`](TESTING.md)); `ci/full-check.sh` — the opt-in full run

### Design

 - [`design/CONCEPT.md`](design/CONCEPT.md) — pitch
 - [`design/DESIGN.md`](design/DESIGN.md) — mechanics
 - [`design/STORY.md`](design/STORY.md) — setting and lore
 - [`design/READINESS.md`](design/READINESS.md) — first-playable scope and design-done checklist
 - [`design/OPEN_QUESTIONS.md`](design/OPEN_QUESTIONS.md) — open questions, what blocks the first playable, and what to decide next
 - [`design/PROGRESS.md`](design/PROGRESS.md) — decision log
 - [`design/ART_GUIDELINES.md`](design/ART_GUIDELINES.md) — art rules, including who fixes art (Art, never engineering)
 - [`design/art/`](design/art/) — concept art (concept-art, ships, carriers, enemies)

Tasks are tracked on the project's Multica board, not in this README.
