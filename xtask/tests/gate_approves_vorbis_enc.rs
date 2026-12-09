mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::unapproved_dependencies;

/// Compressed audio (F-120 to F-124) uses `vorbis-enc`, a pure Rust Ogg Vorbis encoder, as a dev-dependency of
/// `audio` for test fixtures and as a dependency of `xtask` for `cargo xtask audio`. Both kinds must pass.
#[test]
fn vorbis_enc_is_an_approved_dependency() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"audio\", \"tool\"]\nresolver = \"3\"\n"),
        (
            "audio/Cargo.toml",
            "[package]\nname = \"audio\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dev-dependencies]\nvorbis-enc = \"0.1.2\"\n",
        ),
        ("audio/src/lib.rs", ""),
        (
            "tool/Cargo.toml",
            "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nvorbis-enc = \"0.1.2\"\n",
        ),
        ("tool/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
}
