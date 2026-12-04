//! Regression test for the survival bench scenario hash.

use app::survival_bench::run_bench;

#[test]
fn the_bench_scenario_keeps_its_hash_over_a_few_ticks() {
    let report = run_bench(42, 2000, 30).expect("bench");
    assert_eq!(report.zombies, 2000);
    assert_eq!(report.hunting, 2000);
    assert_eq!(report.ticks, 30);
    assert_eq!(report.hash, "78d37c4c03f7fc69");
}
