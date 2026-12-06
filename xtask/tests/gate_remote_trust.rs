mod support;

use support::TempRepo;
use xtask::gate::remote::{GATE_EPOCH, TRUSTED_REF, TRUSTED_URL, judge, parse_ls_remote};

#[test]
fn the_trust_anchor_is_pinned_to_the_canonical_repository() {
    assert_eq!(
        TRUSTED_URL,
        "https://github.com/Serious-Business-Software/linterna.git"
    );
    assert_eq!(TRUSTED_REF, "refs/heads/horde-foundation");
    assert_eq!(GATE_EPOCH.len(), 40);
}

#[test]
fn ls_remote_output_must_name_the_branch_exactly_once() {
    let sha = "fc3a54666947dce565325c2f48a4efdc3e2f3ffb";
    let line = format!("{sha}\trefs/heads/horde-foundation\n");
    assert_eq!(parse_ls_remote(&line), Ok(sha.to_string()));
    for bad in [
        String::new(),
        format!("{sha}\trefs/heads/develop\n"),
        format!("{line}{line}"),
        "xyz\trefs/heads/horde-foundation\n".to_string(),
    ] {
        assert!(parse_ls_remote(&bad).is_err(), "{bad:?} was accepted");
    }
}

#[test]
fn the_judge_is_the_merge_base_with_the_trusted_tip() {
    let repo = TempRepo::new();
    let base = repo.commit(&[("a.txt", "a\n")]);
    let parent = repo.commit(&[("b.txt", "b\n")]);
    let candidate = repo.commit(&[("xtask/src/gate/mod.rs", "// the candidate's gate\n")]);
    assert_eq!(
        judge(&repo.path, &parent, &candidate, &base, &base),
        Ok(base)
    );
}

#[test]
fn a_tip_ahead_of_the_candidate_still_gives_the_fork_point() {
    let repo = TempRepo::new();
    let base = repo.commit(&[("a.txt", "a\n")]);
    let ahead = repo.commit(&[("c.txt", "c\n")]);
    repo.git(&["checkout", "-q", "-b", "step", &base]);
    let parent = repo.commit(&[("b.txt", "b\n")]);
    let candidate = repo.commit(&[("d.txt", "d\n")]);
    assert_eq!(
        judge(&repo.path, &parent, &candidate, &ahead, &base),
        Ok(base)
    );
}

#[test]
fn a_tip_missing_locally_fails_closed() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("a.txt", "a\n")]);
    let candidate = repo.commit(&[("b.txt", "b\n")]);
    let missing = "0123456789abcdef0123456789abcdef01234567";
    let e = judge(&repo.path, &parent, &candidate, missing, &parent).unwrap_err();
    assert!(e.contains("not in this repository"), "{e}");
}

#[test]
fn a_judge_older_than_the_gate_epoch_fails_closed() {
    let repo = TempRepo::new();
    let old = repo.commit(&[("a.txt", "a\n")]);
    let epoch = repo.commit(&[("rules.txt", "harder\n")]);
    repo.git(&["checkout", "-q", "-b", "step", &old]);
    let parent = repo.commit(&[("b.txt", "b\n")]);
    let candidate = repo.commit(&[("c.txt", "c\n")]);
    let e = judge(&repo.path, &parent, &candidate, &epoch, &epoch).unwrap_err();
    assert_eq!(
        e,
        format!("rebase onto horde-foundation: the judge predates gate epoch {epoch}")
    );
}

#[test]
fn a_foreign_parent_never_becomes_the_judge() {
    let repo = TempRepo::new();
    let base = repo.commit(&[("a.txt", "a\n")]);
    let trusted = repo.commit(&[("t.txt", "t\n")]);
    let candidate = repo.commit(&[("c.txt", "c\n")]);
    repo.git(&["checkout", "-q", "-b", "side", &base]);
    let foreign = repo.commit(&[("xtask/src/gate/mod.rs", "// a foreign gate\n")]);
    let e = judge(&repo.path, &foreign, &candidate, &trusted, &base).unwrap_err();
    assert!(e.contains("does not descend from the judge"), "{e}");
    assert!(e.contains(&trusted), "{e}");
}
