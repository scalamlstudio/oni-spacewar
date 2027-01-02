# Testing

Two commands (TAKOAI-161). Run both from the repo root; they use the shared
build cache (`CARGO_TARGET_DIR`, default `/Users/chenwei/.cache/oni-spacewar-target`,
or `target/` on machines without it).

| command | when | time (M2, warm) |
|---|---|---|
| `ci/check.sh` | before every merge; CI runs it on every PR | ~9–10 s (≤ 30 s budget, ≤ 20 s target; TAKOAI-208) |
| `ci/full-check.sh` | only when Wei or an issue asks for it | ~2–3 min incl. a release build |

Both build first and only then start the clock; building (and clippy, which is
a compile pass) is not part of the budget. `ci/check.sh` prints a timing table
at the end. On macOS the first launch of a freshly linked binary is slower
(the OS scans it): after a change that relinks every test binary (a
`Cargo.toml` or `sim` change), the first run measured ~44–57 s and repeat runs
~9–10 s; after a client-only change, ~21 s, then ~9–10 s (TAKOAI-208). A change to one crate relinks only that crate's binaries. Adding the
terminal app under System Settings → Privacy & Security → Developer Tools
turns that scan off for processes it starts.

## Default run: `ci/check.sh`

`ci/check.sh [scope...]`; no scope = the whole workspace in one cargo call
(per-package `-p` lists resolve Bevy's features differently and rebuild it).
Scopes: `lint`, `sim`, `client`, `content`, `galaxy`, `models`, `starmap`,
`proto_flight`.
Each CI workflow calls its own scopes: `determinism.yml` → `sim client models starmap`,
`content.yml` → `content`, `galaxy.yml` → `galaxy`.

| step | covers | time |
|---|---|---|
| build + `cargo clippy --workspace --all-targets -D warnings` | compiles everything, lints | not counted (< 1 s warm) |
| `cargo fmt --all --check` | formatting | 0.5 s |
| `cargo test --workspace --all-targets` | every non-ignored unit and integration test (no doctests: there are none) | ~4.5–5 s |
| `ci/determinism-gate.sh`, 3D only | two 3D SyncTests, 4 players, 10 sim-seconds (600 frames) each on the debug binary, 0 mismatches: density tier 5 with the roster fleet and no goal (`--tier 5 --no-goal --fleet`: the late mix, pulses, every role and affix from frame 0; ~2 s), and tier 1 with its goal (the priority target dies, Success at frame ~175 under rollback; ~1 s); the 3D `--inject-desync` negative control (tier 5 + fleet flags) must be caught (~1 s) | ~3.8 s |

The slowest tests left are the client loading tests (`loading::tests`, ~0.9
and ~0.75 s) and `render::tests::every_battle_visual_has_sprite_art`
(~0.7 s); they run side by side, so the client unit-test binary takes ~1.7 s.

**Timings before and after TAKOAI-208** (warm, whole workspace, M-series
laptop, `nice -n 10`; G9 had measured 33.0 s on a busier run):

| step | before | after |
|---|---|---|
| fmt | 0.5 s | 0.5–0.6 s |
| cargo test | 6.4 s | 4.5–5.0 s |
| 3D SyncTest + negative control | 9.2 s | 3.8–3.9 s |
| total | 16.2 s | 9.0–9.6 s |

What moved: the 500-enemy SyncTest (4.5 s; `--enemies 500` is tier 4's mix
and the roster fleet at a fixed count) and the separate tier-5 run merged
into one tier-5 + fleet run, the tier-1 run now keeps its goal, and the 2D
carrier's image check (`art::tests::every_carrier_image_ships`, 2.2 s: it
enumerates every reachable hull-wall mask) is `#[ignore]`d with the other
2D-carrier tests. The 500-enemy SyncTest still runs at 2 sim-minutes in
`ci/full-check.sh`.

**Galaxy budget (TAKOAI-196): every `oni-galaxy` test together ≤ 1 s wall**
(dev build, warm; measured 0.70–0.77 s on the M-series laptop). That covers
the whole universe (20 galaxies), every galaxy's notable systems, the
seam / determinism checks and the golden system-id test. To stay inside it:
all galaxy integration tests live in one binary (`tests/galaxy_tests/`, so
they run side by side instead of one binary after another) and share one
computed `Atlas` (`shared_atlas()`); the statistical tests use small samples
(the TAKOAI-150 distribution tests use 4–8× smaller volumes than before, still
far inside their tolerances). A new galaxy test must keep the whole binary
under 1 s; check with
`/usr/bin/time -p $CARGO_TARGET_DIR/debug/deps/galaxy_tests-<hash> -q`.

`ci/check.sh` measures this budget itself (TAKOAI-209): after `cargo test`
it runs the galaxy binary once more, warm, and checks the harness's
`finished in X s` against `GALAXY_BUDGET_S` (default 1.0).

**Timing budgets are local-only (TAKOAI-209).** Wall-clock limits fail only
when `ONI_TIMING_ASSERTS=1`, which `ci/check.sh` sets on the laptop; with
`CI` set (GitHub Actions) it sets `0`, and an overrun prints a
`::warning::timing budget: ...` line instead of failing, because the shared
runners are slower and noisier than the M-series laptop. A plain
`cargo test` does not enforce them either. Set `ONI_TIMING_ASSERTS=0` to skip
them locally. The gated budgets: the galaxy binary's 1 s above,
`lod::small_sky_from_a_system` (two 64² skies < 300 ms, through
`timing_budget` in `crates/galaxy/tests/galaxy_tests/main.rs`) and the
opt-in `full_size_build_timing` in `crates/starmap/tests/starmap.rs`
(< 1 s per 1024² sky). A new wall-clock budget goes through the same
helper, never a bare `assert!(elapsed < X)`. Hang guards (a loop that gives
up after 10–20 s, e.g. the starmap request → attach test and the client's
loading test) stay plain asserts: they catch a test that never finishes,
not a slow one.

**Dev-profile optimisation.** `Cargo.toml` builds `oni-sim`, `oni-galaxy`
and `libm` with `opt-level = 3` in the dev profile (debug assertions and
overflow checks stay on). That makes the debug test build and the debug
SyncTest fast enough that the default run needs no separate `--release`
build: the galaxy tests went from ~30 s to ~3.5 s (then < 1 s with the
smaller universe, TAKOAI-196), the 3D SyncTest from
~7.5 ms to ~4 ms per frame.

## Moved to the opt-in run: `ci/full-check.sh`

Runs `ci/check.sh`, then:

| check | why it left the default run | time |
|---|---|---|
| 2D-carrier tests (`#[ignore]`d: all of `carrier.rs` and `layout.rs` tests, `art::tests::every_carrier_image_ships`, the 4 hull/floor recolour tests in `settings.rs`, `content/tests/carrier_tiles.rs`, `content/tests/character_frames.rs`) — run with `-- --ignored` | the 2D carrier is being replaced by a 3D one (TAKOAI-162); `layout::tests::random_layouts_…` alone took 12.6 s | ~13 s |
| doctests | the workspace has none; rustdoc took ~5 s to find that out | ~5 s |
| release build + `space_bench --gate` (tier 5 and a fixed 500 × 4 players, p99 ≤ 1 ms) | needs a release build (~25 s); a performance budget, not a correctness check, and the sim's step p99 is ~85 µs, far under the gate | ~0.5 s + build |
| full `ci/determinism-gate.sh`: 2D and 3D SyncTest, 4 players, 2 sim-minutes, 500 enemies in 3D, tiers 1 and 5 with `--no-goal`, both negative controls (release binary) | the 2D battle is frozen until M10 and has passed every run; the 3D one keeps two 10 s SyncTests and its negative control in the default run | ~14 s |
| galaxy tests in release with `--nocapture` (histograms) | the same tests run in the default run; this is for reading the statistics | ~2 s |
| 3D P2P soak (M4): `ci/p2p-soak.sh`, 4 peers, 5 min, 50 ms ± 5 + 2% loss, `--battle 3d --tier 5 --no-goal`, 0 desyncs | real time; needs `matchbox_server` (PATH or `~/.cargo/bin`). `SOAK=0` skips it, `SOAK_MINUTES` shortens it | ~5 min |

The 2D carrier tests are ignored, not fixed or deleted: if one fails or
flakes, leave it (TAKOAI-162 replaces them). Each carries
`#[ignore = "2D carrier, out of the default run until the 3D rework (TAKOAI-162); …"]`.

**Timeouts and sleep (TAKOAI-177).** Every step of `ci/check.sh` has a hard
timeout (`BUILD_TIMEOUT` 3600, `FMT_TIMEOUT` 60, `TEST_TIMEOUT` 600,
`GATE_TIMEOUT` 300 s) and every SyncTest run in `ci/determinism-gate.sh` one
of `RUN_TIMEOUT` 60 s; a hang fails with `::error::timed out after N s`.
The client also fails a SyncTest by itself after 600 updates without a new
sim frame (`SYNCTEST STALLED`). The scripts run under `caffeinate -i -s` on
macOS: with the screen locked the Mac otherwise sleeps mid-run and an 8 s
step takes 17 min (M5).

## Never in either run

Captures, GIFs (`--shots`, `--make-gif`, proto_flight captures) and long
soaks outside `ci/full-check.sh`. They run only when an issue asks for them.

## Captures: offscreen by default

`ci/capture-3d.sh OUT.mp4 [client flags]` is the default capture (TAKOAI-177).
It renders the 3D battle into a 1280×720 offscreen image: **no window, no
focus change, no sound, and it works with the screen locked.** One PNG per
60 Hz sim tick (the clock is pinned, so the video is exactly 60 fps of sim
time however slow the machine is), then ffmpeg encodes an H.264 MP4 and the
PNGs are deleted. Build the release client first. Example (M5 roster fleet,
TAKOAI-177; ~40 s wall, 20 s of video):

    cargo build --release --locked -p oni-client
    ci/capture-3d.sh m5.mp4 --autopilot --fleet --tier 3 --players 1 --no-goal

Knobs: `FROM` (start, sim s, default 5), `SECS` (length, default 20), `CRF`
(quality, default 20), `BIN`, `CAPTURE_TIMEOUT` (600 s). Any `synctest
--battle 3d` view flag works (`--chase`, `--cam-yaw`, `--frame-all`,
`--clean`, `--clip-tour`, …). Use `--no-goal` for long clips: otherwise the
mission can end within seconds and the rest is a frozen banner. Under the
hood it is `oni-spacewar synctest --battle 3d --offscreen --shots DIR
--shots-every 1 …`.

Windowed `--shots` (no `--offscreen`) and the 2D `--autoplay --shots` still
exist but are no longer always-on-top, so they need an uncovered window and
an unlocked screen; use them only when an issue asks for a window.
A short P2P run (`PEERS=4 MINUTES=0.25 EXTRA="--battle 3d --tier 5 --no-goal"
ci/p2p-soak.sh`, ~21 s) is the quick scale check when an issue asks for one.
To test a battle, launch it directly (`--battle 3d`); don't play through the
carrier to reach it.

Real frame rate and video (TAKOAI-171). `--shots` steps the clock one tick
per screenshot, so its frames say nothing about the real frame rate. When an
issue asks for FPS, run a release build in real time, e.g.
`oni-spacewar synctest --battle 3d --autopilot --no-goal --tier 5 --players 1
--minutes 1.5 --check-distance 0 --fps` (`--check-distance 0`: no SyncTest
resimulation, the cost of a local game; `--fps` puts a counter on screen),
and read the run report's frame-time line. For video, use the offscreen
capture above, not a screen recording; GIFs are for still-like shots.

## Model gallery

    cargo run -p oni-models --bin gallery [-- --model lancer --sky --lineup ...]

Every battle 3D model in `crates/models/catalogue.toml`, grouped by
category in a sidebar (empty categories show as "planned"). No game, no sim.
Pick a model to put it on a turntable: drag to orbit, wheel to zoom; the bar
under the view switches auto-rotate, the background (neutral grey or the
battle's dark sky with stars), the hit sphere, the line-up (the whole
category side by side at true scale), the clip speed (1x / 0.5x) and loop /
once, and plays any of the model's clips (or the rest pose). Mechs get a
player-tint picker (P1–P4, the game's tints). The right panel shows the
catalogue entry (ID, category, hit radius, file, Art source), the `.glb`'s
size, bounding radius, triangles, materials and clips, and the contract
result (PASS, or each failure). Keys: Up/Down model, R rotate, B background,
H hit sphere, L line-up, S speed, O loop, Space replay, T tint, 0–9 clip.

Flags: `--model ID|name`, `--clip NAME|rest`, `--sky`, `--hit-sphere`,
`--lineup`, `--no-rotate`, `--tint 1-4`. `--offscreen OUT.png [--frames N]`
renders one 1280×720 still with no window (like the client's
`--offscreen`, works with the screen locked) once the models are loaded
(at least N frames, default 150) and quits; use it for captures. Note that
`cargo run -p oni-models` resolves Bevy's features on its own and can
rebuild Bevy once; `cargo build --workspace` then running
`$CARGO_TARGET_DIR/debug/gallery` avoids that.

**Adding a model.** Art commits the `.glb` under `design/art/`. Add a
`[[model]]` to `catalogue.toml` (`id`, `file`, `art`, `name`, `category`,
`sub`, `hit_radius`, `clips`, `contract`, `tint`), run
`cargo run --bin content-pipeline -- .` (copies `design/art/<art>` to
`crates/models/assets/<file>`), and `ci/check.sh models`: the tests fail
until the file is byte for byte Art's, its clips match the list and it meets
its contract class. If the game draws it, add its ID to `oni_models::ids`
(and a placeholder to `placeholder.rs`); the gallery needs no code.
**Adding a category:** a `[[category]]` (`id`, `name`, optional `note`) in
the order the sidebar shows it.

## Star viewer

    cargo run -p oni-starmap --bin star_viewer [-- --system G00-017 --mode sky ...]

Browse the whole universe without playing (TAKOAI-202, star system plan G6).
No game, no sim. Left: the 20 galaxies (designation, type, mood, distance
from home), then the selected galaxy's systems, narrowed by the filters
(click one to cycle it: faction, threat, fissures, planets, belts, stations,
resource). Centre, four modes: **Universe** (the universe map, x–y and x–z;
click a galaxy), **Galaxy** (the face-on map with the systems as dots; click
one), **Sky** (opens the telescope at the selected system, TAKOAI-203: drag
or WASD to look, wheel to zoom, click to pick, Observe, Zoom-in; Esc back)
and **Zoom** (the zoom-in image of the system, or of the galaxy when
only the galaxy is selected). Right: every attribute of the selection at the
observation level (0–3) the buttons pick, or all of them with **Reveal all**
(hidden ones muted and tagged with the level that reveals them). Bottom: the
scratch star chart (set the selected system as current, save, load; its own
file, never the game's save). **Chart's** sets the level to the chart's
observation of the selection.

Keys: 1–4 mode, Up/Down system, PageUp/PageDown galaxy, Esc back to the
galaxy, [ / ] level, A reveal all, V chart's level, C set current, S save, L load.

Flags: `--galaxy G` (`3` or `G03`), `--system G00-017`,
`--mode universe|galaxy|sky|zoom`, `--level 0-3`, `--reveal-all`,
`--chart FILE` (default `~/Library/Caches/oni-spacewar/star_viewer_chart.json`).
`--offscreen OUT.png [--frames N]` renders one 1440×900 still with no window
(once the centre, or with `--mode sky` the telescope's sky, is ready, plus
N frames, default 20) and quits; use it for captures.
`--telescope-board OUT.png` renders four telescope stills offscreen on a new
chart (labels, a selected target with its panel, mid-observe, the zoom-in)
and stitches them 2×2 into one 1440×900 PNG (~15 s in a debug build).
`--network-board OUT.png` (TAKOAI-205) renders six wormhole stills offscreen
on a scripted chart at engine tier 2 (the Galaxy map's network and route,
Open tunnel allowed, a refusal, the sky with the route before Travel, the
jump's fade, the sky after) and stitches them 2×3 into one 1440×1350 PNG
(~9 s in a release build).

In the game, F8 on the Title or Carrier screen opens the same telescope at
the save's current system (a debug key until the carrier places it). As with the gallery, building the
workspace and running `$CARGO_TARGET_DIR/debug/star_viewer` avoids a Bevy
feature rebuild.

## Command Console board

    oni-spacewar --console-board OUT.png

The Command Console's Missions panel (TAKOAI-207) at home, the nearest
system offering a Guardian Hunt and a quiet system, rendered offscreen (no
window, no sound) and stacked into one 1280×1410 PNG (~10 s in a debug
build). Use it to check the offers per system without playing the carrier.

## Knobs

- `SYNC_MINUTES` (ci/check.sh): default-run SyncTest length, default 0.1667.
- `SYNC_MAIN_3D`, `SYNC_TIERS_3D` (ci/check.sh): the default run's main 3D
  SyncTest flags (`--tier 5 --no-goal --fleet`) and its tier runs (`1`).
- `BATTLES`, `MINUTES`, `NEG_MINUTES`, `ENEMIES_3D`, `MAIN_3D`, `TIERS_3D`,
  `TIER_FLAGS_3D`, `BIN`, `LOGS`
  (ci/determinism-gate.sh): see the script header.

## Known hazard: the shared build cache

Several worktrees build into the same `CARGO_TARGET_DIR`. Cargo fingerprints a
workspace crate by its path relative to the workspace root and its source
mtimes, so an artifact built from *another* worktree's newer sources can look
fresh here, and the build fails with errors about code that isn't in your
checkout (seen twice in TAKOAI-161). Fix: `find crates -name '*.rs' -exec touch {} +`
and build again.
