//! Rollback netcode decision 11 (RN-7): `crates/netplay` joins the float-free crates scanned by the gate.

mod support;

use std::path::Path;
use support::TempRepo;
use xtask::gate::checks::static_checks::float_failures;

#[test]
fn netplay_crate_is_scanned_for_floats() {
    let repo = TempRepo::new();
    repo.commit(&[("crates/netplay/src/lib.rs", "pub fn a() -> f32 { 1.0 }\n")]);
    let floats = float_failures(&repo.path);
    assert!(
        floats
            .iter()
            .any(|f| f.starts_with("crates/netplay/src/lib.rs:1:")),
        "crates/netplay/src/lib.rs not flagged: {floats:?}"
    );

    repo.commit(&[("crates/netplay/src/lib.rs", "pub fn a() -> u32 { 1 }\n")]);
    assert_eq!(float_failures(&repo.path), Vec::<String>::new());
}

#[test]
fn workspace_passes_float_check() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives under workspace root");
    assert_eq!(float_failures(root), Vec::<String>::new());
}
