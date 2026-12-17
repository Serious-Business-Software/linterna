mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::unapproved_dependencies;

/// Native netplay (`netplay_native`) talks to the lobby and relay over WebSockets with `tungstenite`
/// (MIT OR Apache-2.0, `rustls-tls-webpki-roots`) and enables `rustls`'s crypto provider (`aws-lc-rs`,
/// matching `ureq`) because `tungstenite` leaves rustls's crypto provider unselected. Both direct
/// dependencies must pass the approved-dependency check.
#[test]
fn tungstenite_and_rustls_are_approved_dependencies() {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"netplay_native\"]\nresolver = \"3\"\n",
        ),
        (
            "netplay_native/Cargo.toml",
            "[package]\nname = \"netplay_native\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\ntungstenite = { version = \"0.30\", features = [\"rustls-tls-webpki-roots\"] }\nrustls = { version = \"0.23\", default-features = false, features = [\"aws-lc-rs\"] }\n",
        ),
        ("netplay_native/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
}
