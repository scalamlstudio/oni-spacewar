#!/usr/bin/env bash
# The default check (TAKOAI-161, TESTING.md): everything an agent runs before
# merging, and what CI runs. Budget: <= 30 s of test time on a warm build
# (target <= 20 s since TAKOAI-208; ~10 s measured).
# Run from the repo root.
#
#   ci/check.sh                  whole workspace: fmt, clippy, tests, SyncTest
#   ci/check.sh sim client       only these scopes (what each CI job runs)
#
# Scopes: lint (fmt; clippy runs in the build phase), sim, client (client
# tests + two short 3D SyncTests and the negative control), content, galaxy,
# models (the oni-models crate: catalogue, contract, byte-for-byte checks),
# starmap (the oni-starmap crate: battle sky and sun, TAKOAI-198), proto_flight.
#
# Builds are not part of the budget: everything is built (and clippy'd) first,
# then the timed part runs and prints a timing table. The first launch of a
# freshly linked binary is slower on macOS (the OS scans it), so the first run
# after a code change takes a few seconds more than a repeat run.
# The longer checks moved out of this run are in ci/full-check.sh.
#
# Every step has a hard timeout (TAKOAI-177; ci/timeout.sh), so a hang fails
# fast with "::error::timed out after N s" instead of holding the laptop:
#   BUILD_TIMEOUT=3600  each build / clippy call (a cold Bevy build is long)
#   FMT_TIMEOUT=60      cargo fmt --check
#   TEST_TIMEOUT=600    cargo test (the first run after a relink is slow on
#                       macOS: 352 s once in M5; warm ~8 s)
#   GATE_TIMEOUT=300    the whole SyncTest step; each SyncTest run inside it
#                       is capped at RUN_TIMEOUT=60 by ci/determinism-gate.sh
set -euo pipefail
source "$(dirname "$0")/timeout.sh"
stay_awake "$@"  # the Mac must not idle-sleep mid-run (ci/timeout.sh)
BUILD_TIMEOUT=${BUILD_TIMEOUT:-3600}
FMT_TIMEOUT=${FMT_TIMEOUT:-60}
TEST_TIMEOUT=${TEST_TIMEOUT:-600}
GATE_TIMEOUT=${GATE_TIMEOUT:-300}

export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/Users/chenwei/.cache/oni-spacewar-target}
[[ -d $(dirname "$CARGO_TARGET_DIR") ]] || export CARGO_TARGET_DIR=target
# Wall-clock budgets (TAKOAI-209) fail only on the laptop: GitHub's shared
# runners are slower and noisier, so in CI (CI=true) an overrun is a warning.
# The tests read ONI_TIMING_ASSERTS; set it to 0 to turn them off locally.
if [[ -z ${CI:-} ]]; then
  export ONI_TIMING_ASSERTS=${ONI_TIMING_ASSERTS:-1}
else
  export ONI_TIMING_ASSERTS=${ONI_TIMING_ASSERTS:-0}
fi
# The galaxy budget (TESTING.md, TAKOAI-196): the whole oni-galaxy test
# binary in <= GALAXY_BUDGET_S wall, dev build, warm.
GALAXY_BUDGET_S=${GALAXY_BUDGET_S:-1.0}
# SyncTest length for the default run: 10 sim-seconds (600 frames), 4 players.
SYNC_MINUTES=${SYNC_MINUTES:-0.1667}
# The default run's two 3D SyncTests (TAKOAI-208; they replace a 500-enemy
# run plus one run per tier, 4.5 + 1.1 + 2.1 s):
#   - tier 5 + the roster fleet, no goal: the late mix (every role, elites
#     with 2 affixes, pulses) and one of each role and affix from frame 0;
#     the negative control runs with the same flags;
#   - tier 1 with its goal: the priority target dies and the mission reaches
#     Success under rollback (frame ~175), then keeps running to frame 600.
# The fixed 500-enemy load stays in ci/full-check.sh's 2-minute gate.
SYNC_MAIN_3D=${SYNC_MAIN_3D:---tier 5 --no-goal --fleet}
SYNC_TIERS_3D=${SYNC_TIERS_3D-1}

scopes=("$@")
all=0
[[ ${#scopes[@]} -eq 0 ]] && all=1 && scopes=(lint sim client content galaxy models starmap proto_flight)
has() { local s; for s in "${scopes[@]}"; do [[ $s == "$1" ]] && return 0; done; return 1; }

pkgs=()
has sim && pkgs+=(-p oni-sim)
has client && pkgs+=(-p oni-client)
has content && pkgs+=(-p oni-content)
has galaxy && pkgs+=(-p oni-galaxy)
has models && pkgs+=(-p oni-models)
has starmap && pkgs+=(-p oni-starmap)
has proto_flight && pkgs+=(-p proto_flight)
# The whole workspace in one cargo call: `-p` lists resolve Bevy's features
# differently and would rebuild it.
[[ $all -eq 1 ]] && pkgs=(--workspace)

# The client binary to run the SyncTest with. On macOS cargo copies the bin
# from deps/ to debug/ on every `cargo build`, even a fresh one, and the new
# copy is scanned by the OS on its first launch (~7 s for the 400 MB debug
# binary). So run the deps/ original (same size and mtime) when there is one.
client_bin() {
  local up=$CARGO_TARGET_DIR/debug/oni-spacewar f
  if [[ $(uname) == Darwin && -x $up ]]; then
    local size mtime
    read -r size mtime < <(stat -f '%z %m' "$up")
    while IFS= read -r f; do
      [[ -x $f && $(stat -f '%m' "$f") == "$mtime" ]] && { echo "$f"; return; }
    done < <(find "$CARGO_TARGET_DIR/debug/deps" -maxdepth 1 -name 'oni_spacewar-*' ! -name '*.*' -size "${size}c")
  fi
  echo "$up"
}

now() { perl -MTime::HiRes=time -e 'printf "%.1f", time'; }
report=()
# step NAME TIMEOUT CMD...: one timed step with a hard time limit.
step() {
  local name=$1 limit=$2
  shift 2
  local t0
  t0=$(now)
  echo "== $name (timeout ${limit} s)"
  with_timeout "$limit" "$@"
  report+=("$(printf '%-34s %5.1f s' "$name" "$(awk "BEGIN { print $(now) - $t0 }")")")
}

# --- build (not timed against the budget) ---------------------------------
# clippy is a compile pass (it re-checks every changed crate), so it runs with
# the build; warm, it takes under a second.
has lint && with_timeout "$BUILD_TIMEOUT" cargo clippy --locked --workspace --all-targets -- -D warnings
if [[ ${#pkgs[@]} -gt 0 ]]; then
  with_timeout "$BUILD_TIMEOUT" cargo test --locked "${pkgs[@]}" --all-targets --no-run
  has client && with_timeout "$BUILD_TIMEOUT" cargo build --locked "${pkgs[@]}"
fi
# The oni-galaxy test binary, asked of the same cargo call as the build above
# (the same package list, so nothing is rebuilt).
galaxy_bin=
if has galaxy; then
  galaxy_bin=$(with_timeout "$BUILD_TIMEOUT" cargo test --locked "${pkgs[@]}" --all-targets --no-run \
    --message-format=json 2>/dev/null | sed -n 's/.*"executable":"\([^"]*galaxy_tests[^"]*\)".*/\1/p' | tail -1)
fi

t_start=$(now)
if has lint; then
  step "fmt" "$FMT_TIMEOUT" cargo fmt --all -- --check
fi
if [[ ${#pkgs[@]} -gt 0 ]]; then
  # No doctests: the workspace has none, and rustdoc costs ~5 s to say so.
  step "cargo test" "$TEST_TIMEOUT" cargo test --locked "${pkgs[@]}" --all-targets
fi
if [[ -n $galaxy_bin ]]; then
  # The galaxy binary again on its own, now warm (cargo test above was its
  # first launch), timed against the 1 s budget.
  glog=$CARGO_TARGET_DIR/galaxy-budget.log
  step "galaxy budget (<= ${GALAXY_BUDGET_S} s)" "$TEST_TIMEOUT" "$galaxy_bin" -q > "$glog"
  cat "$glog"
  # the harness's own "finished in X s": the tests' wall time, without the
  # process start and this script's timing overhead
  g_s=$(sed -n 's/.*finished in \([0-9.]*\)s.*/\1/p' "$glog" | tail -1)
  if [[ -z $g_s ]] || awk "BEGIN { exit !($g_s > $GALAXY_BUDGET_S) }"; then
    msg="oni-galaxy tests took ${g_s} s (budget ${GALAXY_BUDGET_S} s)"
    if [[ $ONI_TIMING_ASSERTS == 1 ]]; then
      echo "::error::timing budget: $msg"
      exit 1
    fi
    echo "::warning::timing budget: $msg"
  fi
fi
if has client; then
  step "3D SyncTest + negative control" "$GATE_TIMEOUT" env \
    BIN="$(client_bin)" LOGS="$CARGO_TARGET_DIR/determinism" \
    BATTLES=3d MINUTES="$SYNC_MINUTES" NEG_MINUTES=0.1 \
    MAIN_3D="$SYNC_MAIN_3D" TIERS_3D="$SYNC_TIERS_3D" TIER_FLAGS_3D="" \
    ci/determinism-gate.sh
fi
total=$(awk "BEGIN { print $(now) - $t_start }")

echo
echo "== ci/check.sh timings (${scopes[*]})"
printf '%s\n' "${report[@]}"
printf '%-34s %5.1f s (budget 30 s, target 20 s)\n' "total" "$total"
