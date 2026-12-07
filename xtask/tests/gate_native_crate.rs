//! `crates/ios_native` is the one crate allowed `unsafe` code, for Apple framework calls (F-153). The static check
//! exempts it, by name and path only, from `#![forbid(unsafe_code)]` (as long as it denies unsafe operations
//! outside `unsafe` blocks) and from the workspace lints, and lets it alone use the `objc2` binding crates.

mod support;

use std::path::PathBuf;
use support::TempRepo;
use xtask::gate::checks::static_checks::{
    missing_forbid_unsafe, missing_workspace_lints, unapproved_dependencies,
};

const PKG: &str = "[package]\nname = \"NAME\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const WORKSPACE: &str = "[workspace]\nmembers = [\"crates/ios_native\", \"crates/other\"]\nresolver = \"3\"\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n";
const OBJC: &str = "[dependencies]\nobjc2 = \"0.6\"\nblock2 = \"0.6\"\nobjc2-foundation = \"0.3\"\nobjc2-game-controller = \"0.3\"\nobjc2-avf-audio = \"0.3\"\n";
const NATIVE_ROOT: &str = "//! iOS only.\n#![deny(unsafe_op_in_unsafe_fn)]\n";

fn pkg(name: &str, rest: &str) -> String {
    PKG.replace("NAME", name) + rest
}

#[test]
fn the_native_crate_root_may_allow_unsafe_but_must_deny_unsafe_ops() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("crates/ios_native/src/lib.rs", NATIVE_ROOT),
        ("crates/other/src/lib.rs", NATIVE_ROOT),
    ]);
    assert_eq!(
        missing_forbid_unsafe(&repo.path),
        vec![PathBuf::from("crates/other/src/lib.rs")],
        "only ios_native is exempt"
    );
    let repo = TempRepo::new();
    repo.commit(&[("crates/ios_native/src/lib.rs", "//! iOS only.\n")]);
    assert_eq!(
        missing_forbid_unsafe(&repo.path),
        vec![PathBuf::from("crates/ios_native/src/lib.rs")],
        "without the deny it is not exempt"
    );
}

#[test]
fn the_native_crate_alone_skips_the_workspace_lints_and_uses_objc2() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", WORKSPACE),
        ("crates/ios_native/Cargo.toml", &pkg("ios_native", OBJC)),
        ("crates/ios_native/src/lib.rs", ""),
        (
            "crates/other/Cargo.toml",
            &pkg("other", &format!("[lints]\nworkspace = true\n{OBJC}")),
        ),
        ("crates/other/src/lib.rs", ""),
    ]);
    assert_eq!(
        missing_workspace_lints(&repo.path).unwrap(),
        Vec::<String>::new()
    );
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert_eq!(bad.len(), 5, "{bad:?}");
    assert!(
        bad.iter().all(|m| m.starts_with("other depends on")),
        "{bad:?}"
    );
}

#[test]
fn a_crate_named_ios_native_elsewhere_gets_no_exemption() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"elsewhere\"]\nresolver = \"3\"\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n"),
        ("elsewhere/Cargo.toml", &pkg("ios_native", OBJC)),
        ("elsewhere/src/lib.rs", ""),
    ]);
    assert_eq!(missing_workspace_lints(&repo.path).unwrap().len(), 1);
    assert_eq!(unapproved_dependencies(&repo.path).unwrap().len(), 5);
}
