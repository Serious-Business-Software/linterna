//! Skeletal animation contract rule 7 (SK-G): `crates/skel` joins the float-free crates scanned by the gate.

mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::float_failures;

#[test]
fn skel_crate_is_scanned_for_floats() {
    let repo = TempRepo::new();
    repo.commit(&[("crates/skel/src/lib.rs", "pub fn a() -> f32 { 1.0 }\n")]);
    let floats = float_failures(&repo.path);
    assert!(
        floats
            .iter()
            .any(|f| f.starts_with("crates/skel/src/lib.rs:1:")),
        "crates/skel/src/lib.rs not flagged: {floats:?}"
    );

    repo.commit(&[("crates/skel/src/lib.rs", "pub fn a() -> u32 { 1 }\n")]);
    assert_eq!(float_failures(&repo.path), Vec::<String>::new());
}
