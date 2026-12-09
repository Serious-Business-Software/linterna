//! `--allow-large-step <reason>` lets a squashed lane over the size limits pass, keeping the counts and the reason in
//! the report; without it, or with a blank reason, the step still fails (F-174).

mod support;

use support::{TempRepo, lines};
use xtask::gate::checks::size::check_with;
use xtask::{Report, Status};

const ENGINE_MANIFEST: &str =
    "[package]\nname = \"e\"\n\n[dependencies]\nfixed = { path = \"../fixed\" }\n";

fn row(repo: &TempRepo, parent: &str, candidate: &str, why: Option<&str>) -> (Status, String) {
    let mut report = Report::default();
    check_with(&mut report, &repo.path, parent, candidate, why);
    let row = report.rows.iter().find(|r| r.0 == "size").unwrap();
    (row.1, row.2.clone())
}

#[test]
fn a_large_step_passes_only_with_a_reason_and_records_it() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[
        ("crates/e/Cargo.toml", ENGINE_MANIFEST),
        ("crates/e/src/lib.rs", "// lib\n"),
    ]);
    let body = format!("// lib\n{}", lines(400));
    let big = repo.commit(&[("crates/e/src/lib.rs", body.as_str())]);

    let (status, detail) = row(&repo, &parent, &big, None);
    assert!(matches!(status, Status::Fail), "{detail}");
    assert!(detail.contains("split the step"), "{detail}");

    let (status, detail) = row(&repo, &parent, &big, Some("   "));
    assert!(
        matches!(status, Status::Fail),
        "a blank reason must not count: {detail}"
    );

    let (status, detail) = row(&repo, &parent, &big, Some("lane squash of U0-8..U-C2"));
    assert!(matches!(status, Status::Pass), "{detail}");
    assert!(
        detail.contains("400 changed engine source lines")
            && detail.contains("--allow-large-step")
            && detail.contains("lane squash of U0-8..U-C2"),
        "{detail}"
    );
}

#[test]
fn a_small_step_passes_with_or_without_the_override() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[
        ("crates/e/Cargo.toml", ENGINE_MANIFEST),
        ("crates/e/src/lib.rs", "// lib\n"),
    ]);
    let body = format!("// lib\n{}", lines(10));
    let small = repo.commit(&[("crates/e/src/lib.rs", body.as_str())]);
    for why in [None, Some("unused")] {
        let (status, detail) = row(&repo, &parent, &small, why);
        assert!(matches!(status, Status::Pass), "{detail}");
        assert!(!detail.contains("--allow-large-step"), "{detail}");
    }
}
