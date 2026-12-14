//! `crates/android_native` is the second crate allowed `unsafe` code, for JNI calls on Android (AN-1). Like
//! `ios_native`, it is exempt by name and path only, must deny unsafe operations outside `unsafe` blocks, and alone
//! may use its binding crate, `jni`.

mod support;

use std::path::PathBuf;
use support::TempRepo;
use xtask::gate::checks::static_checks::{
    missing_forbid_unsafe, missing_workspace_lints, unapproved_dependencies,
};

const PKG: &str = "[package]\nname = \"NAME\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const OBJC: &str = "[dependencies]\nobjc2 = \"0.6\"\nblock2 = \"0.6\"\nobjc2-foundation = \"0.3\"\nobjc2-game-controller = \"0.3\"\nobjc2-avf-audio = \"0.3\"\n";

fn pkg(name: &str, rest: &str) -> String {
    PKG.replace("NAME", name) + rest
}

#[test]
fn android_native_crate_may_allow_unsafe_with_deny_and_use_jni() {
    let jni_deps = "[dependencies]\njni = \"0.22\"\n";
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/android_native\", \"crates/other\"]\nresolver = \"3\"\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n",
        ),
        ("crates/android_native/Cargo.toml", &pkg("android_native", jni_deps)),
        (
            "crates/android_native/src/lib.rs",
            "//! Android only.\n#![deny(unsafe_op_in_unsafe_fn)]\n",
        ),
        (
            "crates/other/Cargo.toml",
            &pkg("other", &format!("[lints]\nworkspace = true\n{jni_deps}")),
        ),
        ("crates/other/src/lib.rs", "#![forbid(unsafe_code)]\n"),
    ]);
    assert_eq!(missing_forbid_unsafe(&repo.path), Vec::<PathBuf>::new());
    assert_eq!(
        missing_workspace_lints(&repo.path).unwrap(),
        Vec::<String>::new()
    );
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].starts_with("other depends on `jni`"), "{bad:?}");
}

#[test]
fn android_native_requires_deny_and_cannot_use_objc2_or_move_directory() {
    let repo = TempRepo::new();
    repo.commit(&[("crates/android_native/src/lib.rs", "//! Android only.\n")]);
    assert_eq!(
        missing_forbid_unsafe(&repo.path),
        vec![PathBuf::from("crates/android_native/src/lib.rs")],
        "without #![deny(unsafe_op_in_unsafe_fn)] it is not exempt"
    );

    let repo = TempRepo::new();
    repo.commit(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/android_native\"]\nresolver = \"3\"\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n",
        ),
        ("crates/android_native/Cargo.toml", &pkg("android_native", OBJC)),
        ("crates/android_native/src/lib.rs", ""),
    ]);
    assert_eq!(unapproved_dependencies(&repo.path).unwrap().len(), 5);

    let repo = TempRepo::new();
    repo.commit(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"elsewhere\"]\nresolver = \"3\"\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n",
        ),
        (
            "elsewhere/Cargo.toml",
            &pkg("android_native", "[dependencies]\njni = \"0.22\"\n"),
        ),
        ("elsewhere/src/lib.rs", ""),
    ]);
    assert_eq!(missing_workspace_lints(&repo.path).unwrap().len(), 1);
    assert_eq!(unapproved_dependencies(&repo.path).unwrap().len(), 1);
}
