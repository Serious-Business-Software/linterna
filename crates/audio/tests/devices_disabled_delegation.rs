//! Verifies `audio::devices_disabled()` delegates to `audio::devices_disabled_value()`.

use audio::{devices_disabled, devices_disabled_value};
use std::ffi::OsStr;
use std::path::Path;

fn function_body<'a>(src: &'a str, signature: &str) -> &'a str {
    let start = src
        .find(signature)
        .unwrap_or_else(|| panic!("missing `{signature}` in src/lib.rs"));
    let rest = &src[start..];
    let open = rest.find('{').expect("opening brace");
    let mut depth = 0usize;
    for (idx, ch) in rest[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &rest[open..=open + idx];
                }
            }
            _ => {}
        }
    }
    panic!("unclosed function body for `{signature}`");
}

#[test]
fn devices_disabled_delegates_to_devices_disabled_value() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs");
    let src = std::fs::read_to_string(&path).expect("read audio src/lib.rs");
    let body = function_body(&src, "pub fn devices_disabled() -> bool");
    assert!(
        body.contains("devices_disabled_value("),
        "devices_disabled() must delegate to devices_disabled_value(), got:\n{body}"
    );
    assert!(
        !body.contains("!= \"0\"") && !body.contains("is_empty()"),
        "devices_disabled() must not duplicate value parsing logic, got:\n{body}"
    );
}

#[test]
fn devices_disabled_matches_devices_disabled_value_for_process_env() {
    let raw = std::env::var_os("LINTERNA_NO_DEVICES");
    let text = raw.as_deref().map(OsStr::to_string_lossy);
    assert_eq!(devices_disabled(), devices_disabled_value(text.as_deref()));

    assert!(!devices_disabled_value(None));
    assert!(!devices_disabled_value(Some("")));
    assert!(!devices_disabled_value(Some("0")));
    assert!(devices_disabled_value(Some("1")));
    assert!(devices_disabled_value(Some("00")));
    assert!(devices_disabled_value(Some("false")));
    assert!(devices_disabled_value(Some(" ")));
}
