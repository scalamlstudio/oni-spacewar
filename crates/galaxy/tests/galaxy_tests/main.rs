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

/// A wall-clock budget (TAKOAI-209). It fails the test only when
/// `ONI_TIMING_ASSERTS=1` is set, which `ci/check.sh` does on the laptop; in
/// CI (shared, noisy runners) and in a plain `cargo test` an overrun prints a
/// warning instead. Correctness asserts never go through this.
pub fn timing_budget(what: &str, ms: f64, limit_ms: f64) {
    if ms < limit_ms {
        return;
    }
    let msg = format!("{what} took {ms:.0} ms (budget {limit_ms:.0} ms)");
    if std::env::var("ONI_TIMING_ASSERTS").as_deref() == Ok("1") {
        panic!("{msg}");
    }
    // straight to stderr: the test harness captures `println!` of a passing
    // test, and the warning should show in the CI log
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "::warning::timing budget: {msg}");
}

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
