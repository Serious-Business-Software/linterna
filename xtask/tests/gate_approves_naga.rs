mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::unapproved_dependencies;

/// The render contract (F-200) makes `naga` a direct dependency of `render` for shader checks, and a
/// dev-dependency feature for the translation tests. Both kinds must pass the approved-dependency check.
#[test]
fn naga_is_an_approved_dependency() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"render\"]\nresolver = \"3\"\n"),
        (
            "render/Cargo.toml",
            "[package]\nname = \"render\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nnaga = { version = \"30.0.2\", features = [\"wgsl-in\", \"glsl-out\"] }\n[dev-dependencies]\nnaga = { version = \"30.0.2\", features = [\"msl-out\", \"spv-out\"] }\n",
        ),
        ("render/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
}
