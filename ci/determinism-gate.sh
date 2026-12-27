#!/usr/bin/env bash
# Determinism gate for the `sim` crate (TAKOAI-21). Run from the repo root.
#
#   1. Headless SyncTest, 4 players, 2 simulated minutes: must reach the frame
#      limit with 0 checksum mismatches.
#   2. Negative control (--inject-desync): must be caught — non-zero exit AND a
#      reported mismatch. A clean pass here means the checker is blind.
#   3. The same two runs for the 3D battle (`--battle 3d`, sim::space,
#      design/BATTLE_3D_PLAN.md M1), the SyncTest at 500 enemies.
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
set -uo pipefail

BIN=${BIN:-target/release/oni-spacewar}
BATTLES=${BATTLES:-2d 3d}
MINUTES=${MINUTES:-2}
NEG_MINUTES=${NEG_MINUTES:-1}
ENEMIES_3D=${ENEMIES_3D:-500}
FRAMES=$(awk "BEGIN { print int($MINUTES * 3600) }")
LOGS=${LOGS:-target/determinism}
mkdir -p "$LOGS"
fail=0

mismatches() { sed -n 's/^synctest mismatches *: *\([0-9]*\).*/\1/p' "$1" | tail -n1; }
frames_reached() { sed -n 's/^sim frames reached *: *\([0-9]*\).*/\1/p' "$1" | tail -n1; }

# run_gate LABEL EXTRA_ARGS...
run_gate() {
  local label=$1
  shift
  echo "== SyncTest${label}: ${MINUTES} sim-min, 4 players =="
  "$BIN" synctest --headless --minutes "$MINUTES" --players 4 "$@" | tee "$LOGS/synctest${label// /_}.log"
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

  echo "== Negative control${label}: --inject-desync must be detected =="
  "$BIN" synctest --headless --minutes "$NEG_MINUTES" --players 2 --inject-desync "$@" | tee "$LOGS/negative${label// /_}.log"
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
    3d) run_gate " 3d" --battle 3d --enemies "$ENEMIES_3D" ;;
    *) echo "::error::unknown battle '$battle' in BATTLES" ; fail=1 ;;
  esac
done

exit $fail
