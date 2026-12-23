//! A docs check that passed is remembered for that commit and those pages, so a snapshot does not repeat it.

mod support;
use support::TempRepo;
use xtask::docs_cache::{build_dir, passed, record_pass};

fn repo() -> TempRepo {
    let repo = TempRepo::new();
    repo.commit(&[("docs/site/_index.md", "Hello.\n")]);
    repo
}

#[test]
fn a_pass_holds_for_the_same_commit_and_pages_only() {
    let repo = repo();
    let pages = repo.path.join("docs/site");
    assert!(!passed(&pages, &repo.path));
    record_pass(&pages, &repo.path);
    assert!(passed(&pages, &repo.path));

    std::fs::write(pages.join("_index.md"), "Changed.\n").unwrap();
    assert!(
        !passed(&pages, &repo.path),
        "other pages were never checked"
    );

    std::fs::write(pages.join("_index.md"), "Hello.\n").unwrap();
    assert!(passed(&pages, &repo.path));
    repo.commit(&[("src.rs", "// new code\n")]);
    assert!(!passed(&pages, &repo.path), "other code was never checked");
}

#[test]
fn a_folder_outside_git_remembers_nothing() {
    let dir = xtask::docs::unique_temp("docs-cache");
    std::fs::create_dir(&dir).unwrap();
    record_pass(&dir, &dir);
    assert!(!passed(&dir, &dir));
    assert_eq!(build_dir(&dir), None);
    std::fs::remove_dir_all(&dir).unwrap();
}
