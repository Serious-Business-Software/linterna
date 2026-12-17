//! Regression test for a bug report from dodge 0.7.0 at tick 120 (engine 0.7.0), written by `cargo xtask repro`.
//! Note: an example report: Dodge after two seconds of running right and two of running up
//!
//! `dodge_t120_meets_expectation` checks `/alive == true` at the report tick: it fails while the bug is there and passes
//! once it is fixed.

type Reported = samples::dodge::Dodge;

const BUNDLE: &str = include_str!("data/bug_dodge_t120.json");

#[test]
fn dodge_t120_meets_expectation() {
    let query = "/alive == true";
    if let Err(e) = linterna::repro::expect::<Reported>(BUNDLE, query) {
        panic!("{e}");
    }
}
