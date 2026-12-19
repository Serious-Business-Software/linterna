//! GSP-4: the parallel stage gave red_green the `--allow-answer-key-failure` names where the sequential gate gives it
//! the `--allow-protected-edits` files. Both paths now take their reviewer lists from `check_lists`.
use clap::{Args, FromArgMatches};
use xtask::gate::{GateArgs, check_lists};

#[test]
fn red_green_gets_the_protected_edits_and_the_answer_key_gets_its_own_lists() {
    let matches = GateArgs::augment_args(clap::Command::new("gate")).get_matches_from([
        "gate",
        "--allow-protected-edits",
        "crates/a/tests/old.rs",
        "--allow-answer-key-failure",
        "old::still_fails",
    ]);
    let gate = GateArgs::from_arg_matches(&matches).expect("the gate flags parse");
    let lists = check_lists(&gate);
    assert_eq!(lists.red_green_allowed, vec!["crates/a/tests/old.rs"]);
    assert_eq!(lists.answer_failures, vec!["old::still_fails"]);
    assert_eq!(lists.answer_kept, vec!["crates/a/tests/old.rs"]);
}
