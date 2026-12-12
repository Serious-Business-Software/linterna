mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::unapproved_dependencies;

/// Clip export (QW-2) encodes animated GIFs with `gif`, a pure Rust crate whose only dependencies are `weezl` and
/// `color_quant`. A direct dependency on it, normal or dev, must pass the approved-dependency check.
#[test]
fn gif_is_an_approved_dependency() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"render\"]\nresolver = \"3\"\n"),
        (
            "render/Cargo.toml",
            "[package]\nname = \"render\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\ngif = \"0.13\"\n[dev-dependencies]\ngif = \"0.13\"\n",
        ),
        ("render/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
}
