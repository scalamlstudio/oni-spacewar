#!/usr/bin/env bash
# The opt-in full check (TAKOAI-161, TESTING.md): everything ci/check.sh runs
# plus the checks moved out of the default run. Not run on every PR; run it
# when Wei or an issue asks for it. Takes a few minutes. Run from the repo root.
#
#   - every #[ignore]d test (the 2D carrier tests, TAKOAI-162)
#   - doctests
#   - a release build, the 3D sim benchmark gate (p99 <= 1 ms)
#   - the original determinism gate: 2D and 3D SyncTest at 2 sim-minutes,
#     4 players, both negative controls
#   - the galaxy tests in release with their histograms printed
#   - the 3D P2P soak (design/BATTLE_3D_PLAN.md M4): 4 peers, 5 real
#     minutes at density tier 5 with 50 ms +-5 lag and 2% loss, 0 desyncs.
#     Needs matchbox_server (PATH or ~/.cargo/bin). SOAK=0 skips it;
#     SOAK_MINUTES changes its length.
#
# Captures and GIFs are never part of either run; they happen only when an
# issue asks for them.
set -euo pipefail

export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/Users/chenwei/.cache/oni-spacewar-target}
[[ -d $(dirname "$CARGO_TARGET_DIR") ]] || export CARGO_TARGET_DIR=target

ci/check.sh
echo "== ignored tests (2D carrier)"
cargo test --locked --workspace --all-targets -- --ignored
echo "== doctests"
cargo test --locked --workspace --doc
echo "== release build"
cargo build --release --locked -p oni-client -p oni-sim
echo "== 3D sim benchmark gate"
cargo run --release --locked -p oni-sim --bin space_bench -- --gate
echo "== full determinism gate (2D + 3D, 2 sim-minutes)"
BIN="$CARGO_TARGET_DIR/release/oni-spacewar" LOGS="$CARGO_TARGET_DIR/determinism" ci/determinism-gate.sh
echo "== galaxy tests (release, histograms)"
cargo test --locked -p oni-galaxy --release -- --nocapture
if [[ ${SOAK:-1} != 0 ]]; then
  echo "== 3D P2P soak: 4 peers, tier 5, ${SOAK_MINUTES:-5} min"
  [[ -x $HOME/.cargo/bin/matchbox_server ]] && export MATCHBOX=${MATCHBOX:-$HOME/.cargo/bin/matchbox_server}
  BIN="$CARGO_TARGET_DIR/release/oni-spacewar" LOGS="$CARGO_TARGET_DIR/p2p-soak" PEERS=4 \
    MINUTES=${SOAK_MINUTES:-5} EXTRA="--battle 3d --tier 5 --no-goal" ci/p2p-soak.sh
fi
echo "full check OK"
