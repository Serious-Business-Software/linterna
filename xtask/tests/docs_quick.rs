//! `cargo xtask docs check --quick` checks the pages alone, and a page may leave its engine version to the snapshot.

mod support;
use support::TempRepo;
use xtask::docs::{check_site, run_check, unique_temp};

fn page(version: &str) -> String {
    format!(
        "---\ntitle: \"T\"\nweight: 1\ndescription: \"d\"\nengine_version: \"{version}\"\n---\n\nHi.\n"
    )
}

#[test]
fn engine_version_may_be_the_marker_but_not_a_wrong_number() {
    let dir = unique_temp("docs-marker");
    std::fs::create_dir_all(dir.join("start")).unwrap();
    std::fs::write(dir.join("_index.md"), page("%%ENGINE_VERSION%%")).unwrap();
    assert!(
        !check_site(&dir, "1.2.3")
            .iter()
            .any(|f| f.contains("engine_version"))
    );
    std::fs::write(dir.join("_index.md"), page("1.1.0")).unwrap();
    assert!(
        check_site(&dir, "1.2.3")
            .iter()
            .any(|f| f.contains("engine_version"))
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn quick_check_reads_the_version_at_the_tag_and_builds_nothing() {
    let repo = TempRepo::new();
    repo.commit(&[("Cargo.toml", "[workspace.package]\nversion = \"1.2.3\"\n")]);
    let dir = unique_temp("docs-quick");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("_index.md"), page("1.2.3")).unwrap();
    assert!(run_check(&dir, &repo.path, "HEAD", true).unwrap());
    std::fs::write(dir.join("_index.md"), page("1.0.0")).unwrap();
    assert!(!run_check(&dir, &repo.path, "HEAD", true).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
}
