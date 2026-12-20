//! Mods and runtime content step MD-1: `crates/content` and `crates/mods` join the float-free crates scanned by the
//! gate before either exists, so pack hashing, manifests and the mod host stay integer from their first line (contract
//! rules 21 and 23).

mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::float_failures;

#[test]
fn content_and_mods_crates_are_scanned_for_floats() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("crates/content/src/set.rs", "pub fn a() -> f64 { 0.5 }\n"),
        ("crates/mods/src/host.rs", "pub fn b() -> f32 { 1.0 }\n"),
    ]);
    let floats = float_failures(&repo.path);
    for path in ["crates/content/src/set.rs", "crates/mods/src/host.rs"] {
        assert!(
            floats.iter().any(|f| f.starts_with(&format!("{path}:1:"))),
            "{path} not flagged: {floats:?}"
        );
    }

    repo.commit(&[
        ("crates/content/src/set.rs", "pub fn a() -> u32 { 1 }\n"),
        ("crates/mods/src/host.rs", "pub fn b() -> i64 { 2 }\n"),
    ]);
    assert_eq!(float_failures(&repo.path), Vec::<String>::new());
}
