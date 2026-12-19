//! GSP-5: the parallel stage runs on a gate server without a dependency cache; elsewhere an uncached gate stays
//! sequential, and a configured cache must still seed every target.
use xtask::gate::parallel::{STAGE, staged};

fn checks(off: Option<&str>) -> Vec<(String, bool)> {
    STAGE
        .iter()
        .map(|id| (id.to_string(), Some(*id) != off))
        .collect()
}

#[test]
fn a_gate_server_runs_the_stage_without_a_cache() {
    let all = checks(None);
    assert!(staged(false, false, true, &all));
    assert!(
        !staged(false, false, false, &all),
        "an uncached gate off a server stays sequential"
    );
    for missing in STAGE {
        assert!(
            !staged(false, false, true, &checks(Some(missing))),
            "{missing} was not required"
        );
    }
}

#[test]
fn a_configured_cache_must_seed_every_target_even_on_a_server() {
    let all = checks(None);
    assert!(staged(true, true, false, &all));
    assert!(staged(true, true, true, &all));
    assert!(!staged(true, false, true, &all), "a failed seed falls back");
    assert!(!staged(true, false, false, &all));
}
