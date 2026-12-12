mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::unapproved_dependencies;

/// The HTTP cloud saves backend talks to its server with `ureq`, a small blocking HTTP client (MIT OR Apache-2.0)
/// using rustls for TLS. A direct dependency on it must pass the approved-dependency check.
#[test]
fn ureq_is_an_approved_dependency() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"cloud_http\"]\nresolver = \"3\"\n"),
        (
            "cloud_http/Cargo.toml",
            "[package]\nname = \"cloud_http\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nureq = { version = \"3\", default-features = false, features = [\"rustls\"] }\n",
        ),
        ("cloud_http/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
}
