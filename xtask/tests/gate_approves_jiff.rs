mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::unapproved_dependencies;

/// The desktop host reads the device's local date for launch contexts (E4) with `jiff`, which finds the system
/// time zone and converts the current time to a civil date. A direct dependency on it must pass the
/// approved-dependency check.
#[test]
fn jiff_is_an_approved_dependency() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"runtime\"]\nresolver = \"3\"\n"),
        (
            "runtime/Cargo.toml",
            "[package]\nname = \"runtime\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\njiff = { version = \"1\", default-features = false, features = [\"std\", \"tz-system\", \"tzdb-zoneinfo\"] }\n",
        ),
        ("runtime/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
}
