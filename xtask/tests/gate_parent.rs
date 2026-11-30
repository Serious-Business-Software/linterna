mod support;
use support::TempRepo;
use xtask::gate::git::parent_relation;

/// `a <- b <- c` on the current branch, and `d` on a side branch off `a`. Returns (a, b, c, d).
fn history(repo: &TempRepo) -> (String, String, String, String) {
    let a = repo.commit(&[("f.txt", "a\n")]);
    let b = repo.commit(&[("f.txt", "b\n")]);
    let c = repo.commit(&[("f.txt", "c\n")]);
    repo.git(&["checkout", "-q", "-b", "side", &a]);
    let d = repo.commit(&[("f.txt", "d\n")]);
    (a, b, c, d)
}

#[test]
fn the_first_parent_is_accepted_and_named() {
    let repo = TempRepo::new();
    let (_, b, c, _) = history(&repo);
    let note = parent_relation(&repo.path, &b, &c, false).unwrap();
    assert!(note.contains(&b) && note.contains("first parent"), "{note}");
}

#[test]
fn an_older_ancestor_is_not_accepted_even_on_the_integration_branch() {
    let repo = TempRepo::new();
    let (a, b, c, _) = history(&repo);
    repo.git(&["branch", "horde-foundation", &b]);
    let refused = parent_relation(&repo.path, &a, &c, false).unwrap_err();
    assert!(refused.contains(&a), "{refused}");
}

#[test]
fn a_parent_that_is_not_an_ancestor_fails_unless_a_reviewer_allows_it() {
    let repo = TempRepo::new();
    let (_, _, c, d) = history(&repo);
    let refused = parent_relation(&repo.path, &d, &c, false).unwrap_err();
    assert!(
        refused.contains("parent is not an ancestor of the candidate") && refused.contains(&d),
        "{refused}"
    );
    let allowed = parent_relation(&repo.path, &d, &c, true).unwrap();
    assert!(
        allowed.contains("foreign, overridden")
            && allowed.contains("--allow-foreign-parent")
            && allowed.contains(&d),
        "{allowed}"
    );
}

#[test]
fn the_candidate_itself_is_not_its_own_parent() {
    let repo = TempRepo::new();
    let (_, _, c, _) = history(&repo);
    assert!(parent_relation(&repo.path, &c, &c, false).is_err());
}
