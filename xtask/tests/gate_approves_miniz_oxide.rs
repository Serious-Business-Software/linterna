mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::unapproved_dependencies;

/// Aseprite import (the quick-win lane) inflates zlib-compressed cels with `miniz_oxide`, a pure Rust crate already
/// in Cargo.lock through `png`. A direct dependency on it must pass the approved-dependency check.
#[test]
fn miniz_oxide_is_an_approved_dependency() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"assets\"]\nresolver = \"3\"\n"),
        (
            "assets/Cargo.toml",
            "[package]\nname = \"assets\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nminiz_oxide = \"0.8.9\"\n",
        ),
        ("assets/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
}
