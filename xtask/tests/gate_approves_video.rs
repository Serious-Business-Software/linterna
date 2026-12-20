mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::unapproved_dependencies;

/// Video playback (VP) decodes Ogg Theora with `oxideav-theora` and its `oxideav-core` dependency, demuxes Ogg
/// pages with `ogg`, and fetches web video chunks with `js-sys` typed arrays. Normal and dev dependencies on all
/// four must pass the approved-dependency check.
#[test]
fn video_codec_crates_are_approved_dependencies() {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"video\", \"web\"]\nresolver = \"3\"\n",
        ),
        (
            "video/Cargo.toml",
            "[package]\nname = \"video\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\noxideav-theora = \"0.0.14\"\noxideav-core = \"0.1.44\"\nogg = \"0.9.2\"\n[dev-dependencies]\noxideav-theora = \"0.0.14\"\noxideav-core = \"0.1.44\"\nogg = \"0.9.2\"\n",
        ),
        ("video/src/lib.rs", ""),
        (
            "web/Cargo.toml",
            "[package]\nname = \"web\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\njs-sys = \"0.3\"\n[dev-dependencies]\njs-sys = \"0.3\"\n",
        ),
        ("web/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
}

/// Approving the video crates must not open the list: a video decoder that is not approved is still refused.
#[test]
fn unapproved_video_crates_are_still_refused() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"video\"]\nresolver = \"3\"\n"),
        (
            "video/Cargo.toml",
            "[package]\nname = \"video\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\noxideav-theora = \"0.0.14\"\ndav1d = \"0.12\"\n",
        ),
        ("video/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].contains("dav1d"), "{bad:?}");
}
