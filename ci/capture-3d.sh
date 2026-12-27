#!/usr/bin/env bash
# Offscreen 60 fps capture of the 3D battle to an MP4 (TAKOAI-177,
# TESTING.md § Captures). No window, no focus change, no sound; works with
# the screen locked. Run from the repo root:
#
#   ci/capture-3d.sh OUT.mp4 [extra client flags...]
#   ci/capture-3d.sh m5.mp4 --autopilot --fleet --tier 3 --players 1
#
# Runs `oni-spacewar synctest --battle 3d --offscreen --shots DIR
# --shots-every 1` (one 1280x720 PNG per 60 Hz sim tick, the clock pinned to
# one tick per update), then encodes the PNGs with ffmpeg (H.264, yuv420p)
# and deletes them.
#
# Knobs:
#   BIN=…/release/oni-spacewar   the client binary (build it first:
#                                cargo build --release --locked -p oni-client)
#   FROM=5   SECS=20             capture start (sim s) and length
#   CRF=20                       x264 quality (lower = bigger, better)
#   CAPTURE_TIMEOUT=600          hard limit for the client run (s)
set -euo pipefail
source "$(dirname "$0")/timeout.sh"
stay_awake "$@"  # the Mac must not idle-sleep mid-run (ci/timeout.sh)

[[ $# -ge 1 ]] || { echo "usage: ci/capture-3d.sh OUT.mp4 [client flags...]" >&2; exit 2; }
out=$1
shift
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/Users/chenwei/.cache/oni-spacewar-target}
BIN=${BIN:-$CARGO_TARGET_DIR/release/oni-spacewar}
FROM=${FROM:-5}
SECS=${SECS:-20}
CRF=${CRF:-20}
CAPTURE_TIMEOUT=${CAPTURE_TIMEOUT:-600}
command -v ffmpeg >/dev/null || { echo "::error::ffmpeg not found" >&2; exit 1; }
[[ -x $BIN ]] || { echo "::error::no client binary at $BIN (build it first)" >&2; exit 1; }

frames=$(mktemp -d "${TMPDIR:-/tmp}/oni-capture.XXXXXX")
trap 'rm -rf "$frames"' EXIT
# Minutes long enough that the capture, not the run limit, ends the run.
minutes=$(awk "BEGIN { print ($FROM + $SECS) / 60 + 0.5 }")

echo "== offscreen capture: ${SECS} s from sim second ${FROM} -> $out"
with_timeout "$CAPTURE_TIMEOUT" nice -n 10 "$BIN" synctest --battle 3d --offscreen \
  --shots "$frames" --shots-from "$FROM" --shots-every 1 --shots-secs "$SECS" \
  --minutes "$minutes" "$@"
n=$(find "$frames" -name 'frame_*.png' | wc -l | tr -d ' ')
want=$(awk "BEGIN { print int($SECS * 60) }")
echo "frames written: $n of $want"
[[ $n -gt 0 ]] || { echo "::error::no frames written" >&2; exit 1; }
[[ $n -eq $want ]] || echo "::warning::$((want - n)) frame(s) missing"

nice -n 10 ffmpeg -hide_banner -loglevel warning -y -framerate 60 \
  -i "$frames/frame_%04d.png" -c:v libx264 -preset medium -crf "$CRF" \
  -pix_fmt yuv420p -movflags +faststart "$out"
echo "wrote $out ($(du -h "$out" | cut -f1), ${n} frames at 60 fps)"
