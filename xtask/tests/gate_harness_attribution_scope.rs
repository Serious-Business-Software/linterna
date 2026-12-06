//! F-68 review: answer-key attribution rebuilds only the packages cargo named as failing.
use xtask::gate::checks::tests::failed_packages;

#[test]
fn only_the_packages_cargo_names_are_rebuilt() {
    let out = "error[E0425]: cannot find function `g`\nerror: could not compile `physics` (test \"physics_tests\") due to 1 previous error\nerror: test failed, to rerun pass `-p game-core --test game_core_tests`\n";
    let found: Vec<String> = failed_packages(out).into_iter().collect();
    assert_eq!(found, ["game-core", "physics"]);
    assert!(failed_packages("test result: ok. 3 passed\n").is_empty());
}
