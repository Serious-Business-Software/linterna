//! A moved source file counts its real edits, and a move across the test boundary cannot hide source lines.

mod support;
use support::{TempRepo, lines};
use xtask::changed_source_lines;

/// Commits `from` with `original`, then removes it and commits `to` with `text`; returns the counted size of the move.
fn count_move(from: &str, to: &str, original: &str, text: &str) -> u32 {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/x/src/lib.rs", "// base\n"), (from, original)]);
    std::fs::remove_file(repo.path.join(from)).unwrap();
    let candidate = repo.commit(&[(to, text)]);
    changed_source_lines(&repo.path, &parent, &candidate).unwrap()
}

/// `lines(400)` with lines 100 to 109 rewritten.
fn edited() -> String {
    (0..400)
        .map(|i| match i {
            100..110 => format!("// changed {i}\n"),
            _ => format!("// line {i}\n"),
        })
        .collect()
}

#[test]
fn an_identical_move_of_source_counts_zero() {
    let n = count_move(
        "crates/x/src/a.rs",
        "crates/y/src/a.rs",
        &lines(400),
        &lines(400),
    );
    assert_eq!(n, 0);
}

#[test]
fn a_move_with_edits_counts_the_edits() {
    let n = count_move(
        "crates/x/src/a.rs",
        "crates/y/src/a.rs",
        &lines(400),
        &edited(),
    );
    assert_eq!(n, 20);
}

#[test]
fn a_move_into_a_test_directory_counts_the_removed_source() {
    let n = count_move(
        "crates/x/src/a.rs",
        "crates/x/tests/a.rs",
        &lines(400),
        &lines(400),
    );
    assert_eq!(n, 400);
}

#[test]
fn a_move_out_of_a_test_directory_counts_the_added_source() {
    let n = count_move(
        "crates/x/tests/a.rs",
        "crates/x/src/a.rs",
        &lines(400),
        &lines(400),
    );
    assert_eq!(n, 400);
}
