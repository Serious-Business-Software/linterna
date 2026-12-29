//! SDF shapes (SD-1): `crates/field3d` joins the float-free crates scanned by the gate.

mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::float_failures;

#[test]
fn field3d_crate_is_scanned_for_floats() {
    let repo = TempRepo::new();
    repo.commit(&[("crates/field3d/src/lib.rs", "pub fn a() -> f32 { 1.0 }\n")]);
    let floats = float_failures(&repo.path);
    assert!(
        floats
            .iter()
            .any(|f| f.starts_with("crates/field3d/src/lib.rs:1:")),
        "crates/field3d/src/lib.rs not flagged: {floats:?}"
    );

    repo.commit(&[("crates/field3d/src/lib.rs", "pub fn a() -> u32 { 1 }\n")]);
    assert_eq!(float_failures(&repo.path), Vec::<String>::new());
}
