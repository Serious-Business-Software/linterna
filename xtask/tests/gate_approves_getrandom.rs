mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::unapproved_dependencies;

/// Online play makes room join codes from the operating system's randomness with `getrandom` (MIT OR Apache-2.0),
/// in the `app` devserver and in `netplay_native`, so codes can't be predicted from earlier ones (OP-13, security
/// review). It must pass the approved-dependency check as a normal dependency.
#[test]
fn getrandom_is_an_approved_dependency() {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"netplay_native\"]\nresolver = \"3\"\n",
        ),
        (
            "netplay_native/Cargo.toml",
            "[package]\nname = \"netplay_native\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\ngetrandom = \"0.3\"\n",
        ),
        ("netplay_native/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
}
