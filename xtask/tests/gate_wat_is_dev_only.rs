//! Mods hardening step MD-18 (security review, finding 3): `wat` compiles test mods from the text format and must
//! never ship, so the gate allows it as a dev-dependency only, like `proptest`; `wasmparser` stays a normal
//! dependency because the `mods` crate scans modules with it at runtime.

mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::unapproved_dependencies;

fn mods_manifest(deps: &str) -> String {
    format!("[package]\nname = \"mods\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{deps}")
}

fn unapproved(deps: &str) -> Vec<String> {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"mods\"]\nresolver = \"3\"\n",
        ),
        ("mods/Cargo.toml", &mods_manifest(deps)),
        ("mods/src/lib.rs", ""),
    ]);
    unapproved_dependencies(&repo.path).unwrap()
}

#[test]
fn wat_is_refused_as_a_normal_dependency() {
    let bad = unapproved("[dependencies]\nwat = \"1\"\n");
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].contains("wat"), "{bad:?}");
}

#[test]
fn wat_and_proptest_are_allowed_as_dev_dependencies() {
    let bad = unapproved("[dev-dependencies]\nwat = \"1\"\nproptest = \"1\"\n");
    assert!(bad.is_empty(), "{bad:?}");
}
