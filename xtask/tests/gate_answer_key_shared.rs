use std::path::Path;
use xtask::gate::checks::tests::answer_target;

#[test]
fn the_answer_key_builds_in_the_candidates_own_target() {
    let candidate = Path::new("/work/repo/.worktrees/gate-0123456789ab");
    assert_eq!(answer_target(candidate), candidate.join("target"));
    assert_ne!(answer_target(candidate), candidate.join("target/answer"));
}

#[test]
fn each_worktree_answers_in_its_own_shared_target() {
    let a = answer_target(Path::new("/work/a"));
    let b = answer_target(Path::new("/work/b"));
    assert_ne!(a, b);
    assert_eq!(a.parent().unwrap(), Path::new("/work/a"));
}
