//! F-70: the answer key builds the workspace from its own `gate-answer-*` checkout into the candidate's target, then
//! removes that checkout. Workspace artifacts it leaves behind look fresh to cargo in the candidate's checkout (same
//! relative paths, newer than the sources), so a later `cargo test` there ran binaries whose `CARGO_MANIFEST_DIR`
//! pointed at the removed answer checkout.
mod support;
use std::process::Command;
use support::TempRepo;
use xtask::gate::checks::tests::{answer_key_keeping, answer_target};
use xtask::gate::git::worktree;

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const READS_ITS_SOURCE: &str = "#[test]\nfn reads_its_source() {\n    let path = std::path::Path::new(env!(\"CARGO_MANIFEST_DIR\")).join(\"src/lib.rs\");\n    assert!(std::fs::read_to_string(&path).is_ok(), \"missing {}\", path.display());\n}\n";

#[test]
fn tests_after_the_answer_key_run_binaries_built_from_the_candidate_checkout() {
    let repo = TempRepo::new();
    repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n"),
        ("crates/a/tests/source.rs", READS_ITS_SOURCE),
    ]);
    let parent = repo.git(&["rev-parse", "HEAD"]);
    let candidate = repo.commit(&[("crates/a/src/lib.rs", "pub fn f() -> i32 { 2 }\n")]);
    answer_key_keeping(&repo.path, &parent, &candidate, &[], &[])
        .unwrap()
        .unwrap();
    let checkout = worktree(&repo.path, &candidate).unwrap();
    let out = Command::new("cargo")
        .current_dir(&checkout)
        .args(["test", "--workspace"])
        .env("CARGO_TARGET_DIR", answer_target(&checkout))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
