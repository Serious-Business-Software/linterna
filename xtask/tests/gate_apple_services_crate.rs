//! `crates/apple_services` is the third crate allowed `unsafe` code, for the App Store bridge on iOS and macOS
//! (HS-12). Like the other native crates it is exempt by name and path only, must deny unsafe operations outside
//! `unsafe` blocks, and may use only `objc2`, `block2` and `objc2-foundation`.

mod support;

use std::path::PathBuf;
use support::TempRepo;
use xtask::gate::checks::static_checks::{
    missing_forbid_unsafe, missing_workspace_lints, unapproved_dependencies,
};

const PKG: &str = "[package]\nname = \"NAME\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const DEPS: &str =
    "[dependencies]\nobjc2 = \"0.6\"\nblock2 = \"0.6\"\nobjc2-foundation = \"0.3\"\n";

fn pkg(name: &str, rest: &str) -> String {
    PKG.replace("NAME", name) + rest
}

fn workspace(members: &str) -> String {
    format!(
        "[workspace]\nmembers = [{members}]\nresolver = \"3\"\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n"
    )
}

#[test]
fn apple_services_may_allow_unsafe_with_deny_and_use_the_binding_crates() {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "Cargo.toml",
            &workspace("\"crates/apple_services\", \"crates/other\""),
        ),
        (
            "crates/apple_services/Cargo.toml",
            &pkg("apple_services", DEPS),
        ),
        (
            "crates/apple_services/src/lib.rs",
            "//! Apple only.\n#![deny(unsafe_op_in_unsafe_fn)]\n",
        ),
        (
            "crates/other/Cargo.toml",
            &pkg("other", &format!("[lints]\nworkspace = true\n{DEPS}")),
        ),
        ("crates/other/src/lib.rs", "#![forbid(unsafe_code)]\n"),
    ]);
    assert_eq!(missing_forbid_unsafe(&repo.path), Vec::<PathBuf>::new());
    assert_eq!(
        missing_workspace_lints(&repo.path).unwrap(),
        Vec::<String>::new()
    );
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert_eq!(bad.len(), 3, "{bad:?}");
    assert!(
        bad.iter().all(|b| b.starts_with("other depends on")),
        "{bad:?}"
    );
}

#[test]
fn apple_services_requires_deny_and_cannot_use_other_bindings_or_move_directory() {
    let repo = TempRepo::new();
    repo.commit(&[("crates/apple_services/src/lib.rs", "//! Apple only.\n")]);
    assert_eq!(
        missing_forbid_unsafe(&repo.path),
        vec![PathBuf::from("crates/apple_services/src/lib.rs")]
    );

    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", &workspace("\"crates/apple_services\"")),
        (
            "crates/apple_services/Cargo.toml",
            &pkg(
                "apple_services",
                "[dependencies]\njni = \"0.22\"\nobjc2-avf-audio = \"0.3\"\n",
            ),
        ),
        ("crates/apple_services/src/lib.rs", ""),
    ]);
    assert_eq!(unapproved_dependencies(&repo.path).unwrap().len(), 2);

    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", &workspace("\"elsewhere\"")),
        ("elsewhere/Cargo.toml", &pkg("apple_services", DEPS)),
        ("elsewhere/src/lib.rs", ""),
    ]);
    assert_eq!(missing_workspace_lints(&repo.path).unwrap().len(), 1);
    assert_eq!(unapproved_dependencies(&repo.path).unwrap().len(), 3);
}
