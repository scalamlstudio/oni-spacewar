#!/usr/bin/env bash
# Determinism gate for the `sim` crate (TAKOAI-21). Run from the repo root.
#
#   1. Headless SyncTest, 4 players, 2 simulated minutes: must reach the frame
#      limit with 0 checksum mismatches.
#   2. Negative control (--inject-desync): must be caught — non-zero exit AND a
#      reported mismatch. A clean pass here means the checker is blind.
#   3. The same two runs for the 3D battle (`--battle 3d`, sim::space,
#      design/BATTLE_3D_PLAN.md M1), the SyncTest at 500 enemies.
#   4. One more 3D SyncTest per density tier in TIERS_3D (M4: ramp, pulses,
#      the tier's mix; `--no-goal` so the bots can't win early), same length
#      and players.
#
# Relies on the client's run report ("synctest mismatches : N") and its exit
# code (1 on the first mismatch). Build first: cargo build --release --locked.
#
# Knobs (TAKOAI-161, TESTING.md). The defaults are the full gate above, which
# ci/full-check.sh runs; ci/check.sh runs a short 3D-only version:
#   BATTLES="2d 3d"   which battles to gate (2d = the frozen 2D battle)
#   MINUTES=2         SyncTest length in sim-minutes (fractions allowed)
#   NEG_MINUTES=1     negative-control length (it fails at frame ~132)
#   ENEMIES_3D=500    3D SyncTest enemy count
#   MAIN_3D="--enemies $ENEMIES_3D"
#                     the 3D SyncTest's and negative control's battle flags
#                     (ci/check.sh: "--tier 5 --no-goal --fleet", TAKOAI-208)
#   TIERS_3D="1 5"    3D density tiers to SyncTest as well (empty = none)
#   TIER_FLAGS_3D="--no-goal"
#                     extra flags for each TIERS_3D run (ci/check.sh: "",
#                     so its tier-1 run plays the goal to Success)
#   RUN_TIMEOUT=60    hard wall-clock limit per run in seconds (TAKOAI-177;
#                     a 2-min 3D run takes ~10 s in release). A run that
#                     hits it fails with "timed out". The client also fails
#                     by itself after 600 updates without a new sim frame
#                     ("SYNCTEST STALLED").
set -uo pipefail
source "$(dirname "$0")/timeout.sh"
stay_awake "$@"  # the Mac must not idle-sleep mid-run (ci/timeout.sh)
RUN_TIMEOUT=${RUN_TIMEOUT:-60}

BIN=${BIN:-target/release/oni-spacewar}
BATTLES=${BATTLES:-2d 3d}
MINUTES=${MINUTES:-2}
NEG_MINUTES=${NEG_MINUTES:-1}
ENEMIES_3D=${ENEMIES_3D:-500}
MAIN_3D=${MAIN_3D:---enemies $ENEMIES_3D}
TIERS_3D=${TIERS_3D-1 5}
TIER_FLAGS_3D=${TIER_FLAGS_3D---no-goal}
FRAMES=$(awk "BEGIN { print int($MINUTES * 3600) }")
LOGS=${LOGS:-target/determinism}
mkdir -p "$LOGS"
fail=0

mismatches() { sed -n 's/^synctest mismatches *: *\([0-9]*\).*/\1/p' "$1" | tail -n1; }
frames_reached() { sed -n 's/^sim frames reached *: *\([0-9]*\).*/\1/p' "$1" | tail -n1; }

# run_sync LABEL EXTRA_ARGS...: the SyncTest alone.
run_sync() {
  local label=$1
  shift
  echo "== SyncTest${label}: ${MINUTES} sim-min, 4 players ($*) =="
  with_timeout "$RUN_TIMEOUT" "$BIN" synctest --headless --minutes "$MINUTES" --players 4 "$@" | tee "$LOGS/synctest${label// /_}.log"
  local code=${PIPESTATUS[0]}
  local m f
  m=$(mismatches "$LOGS/synctest${label// /_}.log")
  f=$(frames_reached "$LOGS/synctest${label// /_}.log")
  if [[ $code -ne 0 || "$m" != "0" || -z "$f" || "$f" -lt "$FRAMES" ]]; then
    echo "::error::SyncTest${label} failed (exit $code, mismatches '${m}', frames '${f}' of $FRAMES)"
    fail=1
  else
    echo "SyncTest${label} OK: $f frames, 0 mismatches"
  fi
}

# run_gate LABEL EXTRA_ARGS...: the SyncTest and its negative control.
run_gate() {
  local label=$1
  shift
  local code m
  run_sync "$label" "$@"

  echo "== Negative control${label}: --inject-desync must be detected =="
  with_timeout "$RUN_TIMEOUT" "$BIN" synctest --headless --minutes "$NEG_MINUTES" --players 2 --inject-desync "$@" | tee "$LOGS/negative${label// /_}.log"
  code=${PIPESTATUS[0]}
  m=$(mismatches "$LOGS/negative${label// /_}.log")
  if [[ $code -eq 0 || -z "$m" || "$m" -eq 0 ]]; then
    echo "::error::Negative control${label} NOT detected (exit $code, mismatches '${m}') — the desync checker is not firing"
    fail=1
  else
    echo "Negative control${label} OK: injected desync caught ($m mismatch event(s), exit $code)"
  fi
}

for battle in $BATTLES; do
  case $battle in
    2d) run_gate "" ;;
    3d)
      # shellcheck disable=SC2086 # flag lists
      run_gate " 3d" --battle 3d $MAIN_3D
      for tier in $TIERS_3D; do
        # shellcheck disable=SC2086
        run_sync " 3d tier $tier" --battle 3d --tier "$tier" $TIER_FLAGS_3D
      done
      ;;
    *) echo "::error::unknown battle '$battle' in BATTLES" ; fail=1 ;;
  esac
done

exit $fail
