//! `windows/<Name>/signing.properties` says where the certificate is, and never holds a password.

use build_windows::signing::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn parse(text: &str) -> Result<SigningConfig, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("signing-properties-{}-{number}", std::process::id());
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, text).unwrap();
    let parsed = parse_signing_properties(&path);
    std::fs::remove_file(&path).unwrap();
    parsed.map_err(|e| format!("{e:#}"))
}

#[test]
fn a_certificate_is_a_file_beside_the_settings_or_in_the_windows_store() {
    let config =
        parse("# mine\n\ncertificate = keys/app.pfx\npassword_env=PFX_PASSWORD\n").unwrap();
    let file = std::env::temp_dir().join("keys/app.pfx");
    assert_eq!(config.certificate, Certificate::File(file));
    assert_eq!(config.timestamp_url, DEFAULT_TIMESTAMP_URL);
    assert_eq!(config.password_env.as_deref(), Some("PFX_PASSWORD"));

    let config = parse("certificate=/keys/app.pfx\ntimestamp_url=http://time.example").unwrap();
    assert_eq!(
        config.certificate,
        Certificate::File(PathBuf::from("/keys/app.pfx"))
    );
    assert_eq!(config.timestamp_url, "http://time.example");
    assert_eq!(config.password_env, None);

    let config = parse(&format!("thumbprint={}", "0a 1B ".repeat(10))).unwrap();
    assert_eq!(config.certificate, Certificate::Store("0a1B".repeat(10)));
}

#[test]
fn a_mistake_is_named_without_repeating_what_may_be_a_password() {
    for (text, says) in [
        ("timestamp_url=http://time.example", "certificate"),
        ("certificate=", "certificate"),
        ("certificate=a.pfx\npassword=hunter2", "password_env"),
        ("certificate=a.pfx\npassword_env=hunter2!", "password_env"),
        ("certificate=a.pfx\npasword=hunter2", "pasword"),
        ("certificate=a.pfx\nhunter2", "key=value"),
        ("thumbprint=hunter2", "thumbprint"),
        ("certificate=a.pfx\ncertificate=b.pfx", "one certificate"),
    ] {
        let why = parse(text).unwrap_err();
        assert!(
            why.contains(says) && !why.contains("hunter2"),
            "{text}: {why}"
        );
    }
}
