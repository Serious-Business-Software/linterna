//! GSP-2: in the parallel stage red_green builds the candidate in a checkout of its own, so the single-module harness
//! it writes is never in the shared candidate worktree that `tests` and `static` read at the same time.
mod support;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use support::TempRepo;
use xtask::gate::checks::red_green::{RedFlags, candidate_checkout, check_flags};
use xtask::gate::git::worktree;
use xtask::{Report, Status};

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\nautotests = false\n\n[[test]]\nname = \"a_tests\"\npath = \"tests/suite/main.rs\"\n";
const HARNESS: &str = "#[path = \"../one.rs\"]\nmod one;\n#[path = \"../two.rs\"]\nmod two;\n";

fn commits(repo: &TempRepo) -> (String, String) {
    let parent = repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n"),
        (
            "crates/a/tests/one.rs",
            "#[test]\nfn one() { assert_eq!(a::f(), 1); }\n",
        ),
        (
            "crates/a/tests/two.rs",
            "#[test]\nfn two() { assert_eq!(a::f(), 1); }\n",
        ),
        ("crates/a/tests/suite/main.rs", HARNESS),
    ]);
    let candidate = repo.commit(&[
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 2 }\n"),
        (
            "crates/a/tests/one.rs",
            "#[test]\nfn one() { assert_eq!(a::f(), 2); }\n",
        ),
        (
            "crates/a/tests/two.rs",
            "#[test]\nfn two() { assert_eq!(a::f(), 2); }\n",
        ),
    ]);
    (parent, candidate)
}

#[test]
fn the_parallel_red_green_never_writes_into_the_shared_candidate_worktree() {
    let repo = TempRepo::new();
    let (parent, candidate) = commits(&repo);
    let shared = worktree(&repo.path, &candidate).unwrap();
    let harness = shared.join("crates/a/tests/suite/main.rs");
    let (stop, touched) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let watcher = {
        let (stop, touched, harness) = (stop.clone(), touched.clone(), harness.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                if std::fs::read_to_string(&harness).ok().as_deref() != Some(HARNESS) {
                    touched.store(true, Ordering::SeqCst);
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        })
    };
    let mut report = Report::default();
    let flags = RedFlags::default();
    check_flags(
        &mut report,
        &repo.path,
        &parent,
        &candidate,
        &flags,
        Some("red_green"),
    );
    stop.store(true, Ordering::SeqCst);
    watcher.join().unwrap();
    let (_, status, detail) = report.rows.pop().unwrap();
    assert_eq!(status, Status::Pass, "{detail}");
    assert!(
        !touched.load(Ordering::SeqCst),
        "red_green wrote its single-module harness into the shared candidate worktree"
    );
    let own = candidate_checkout(&repo.path, &candidate, Some("red_green")).unwrap();
    assert_ne!(own, shared);
    assert_eq!(
        candidate_checkout(&repo.path, &candidate, None).unwrap(),
        shared
    );
}
