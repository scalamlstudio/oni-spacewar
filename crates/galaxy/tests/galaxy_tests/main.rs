//! Every `oni-galaxy` test in one binary (TAKOAI-196), so the tests run side
//! by side and share one computed atlas. Budget: all of them together <= 1 s
//! wall time in the dev build `ci/check.sh` uses (TESTING.md). Run
//! `cargo test -p oni-galaxy --release -- --nocapture` to see the histograms
//! and statistics.

mod atlas;
mod chart;
mod distribution;
mod lod;
mod system;
mod universe;
mod wormhole;
mod zoom;

use galaxy::Atlas;

/// One atlas of the shared universe (seed 1) with every galaxy's systems
/// computed, shared by the tests of this binary.
pub fn shared_atlas() -> &'static Atlas {
    static A: std::sync::OnceLock<Atlas> = std::sync::OnceLock::new();
    A.get_or_init(|| {
        let a = Atlas::new(1);
        a.warm_all();
        a
    })
}
