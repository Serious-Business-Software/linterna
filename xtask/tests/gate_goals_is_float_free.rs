//! Design by goals step DG-G: `crates/goals` joins the float-free crates scanned by the gate, so every statistic
//! and search decision stays integer (contract rule 12, decision 9).

mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::float_failures;

#[test]
fn goals_crate_is_scanned_for_floats() {
    let repo = TempRepo::new();
    repo.commit(&[("crates/goals/src/stats.rs", "pub fn a() -> f64 { 0.5 }\n")]);
    let floats = float_failures(&repo.path);
    assert!(
        floats
            .iter()
            .any(|f| f.starts_with("crates/goals/src/stats.rs:1:")),
        "crates/goals/src/stats.rs not flagged: {floats:?}"
    );

    repo.commit(&[("crates/goals/src/stats.rs", "pub fn a() -> u32 { 1 }\n")]);
    assert_eq!(float_failures(&repo.path), Vec::<String>::new());
}
