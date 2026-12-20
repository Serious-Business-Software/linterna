//! CL contract test 2: palette colours serialize by name exactly as before, `Color::Rgba` as `"#rrggbbaa"`, both hex
//! forms read in either case, bad strings fail naming the accepted forms, the schema accepts both, and a particle
//! config written before the contract reads and writes back byte for byte.

use game::particles::EmitterConfig;
use game::{Color, Rgba};
use schemars::schema_for;

#[test]
fn palette_names_round_trip_byte_for_byte() {
    for name in [
        "Clear", "White", "Gray", "Red", "Orange", "Yellow", "Green", "Cyan", "Blue", "Purple",
        "Pink", "Black", "Dim",
    ] {
        let text = format!("\"{name}\"");
        let color: Color = serde_json::from_str(&text).unwrap();
        assert!(color.palette_index().is_some(), "{name}");
        assert_eq!(serde_json::to_string(&color).unwrap(), text);
    }
}

#[test]
fn custom_colours_write_lowercase_hex_with_alpha() {
    let color = Color::Rgba(Rgba::new(0xAB, 0x0C, 0xEF, 0x80));
    assert_eq!(serde_json::to_string(&color).unwrap(), "\"#ab0cef80\"");
    let back: Color = serde_json::from_str("\"#ab0cef80\"").unwrap();
    assert_eq!(back, color);
}

#[test]
fn both_hex_forms_read_in_either_case() {
    let read = |s: &str| serde_json::from_str::<Color>(&format!("\"{s}\"")).unwrap();
    assert_eq!(read("#3a7f20"), Color::Rgba(Rgba::rgb(0x3a, 0x7f, 0x20)));
    assert_eq!(read("#3A7F20"), Color::Rgba(Rgba::rgb(0x3a, 0x7f, 0x20)));
    assert_eq!(
        read("#3A7f20C0"),
        Color::Rgba(Rgba::new(0x3a, 0x7f, 0x20, 0xc0))
    );
}

#[test]
fn bad_colours_fail_naming_the_forms() {
    for bad in [
        "\"yellow\"",
        "\"#12345\"",
        "\"#1234567\"",
        "\"#12345g\"",
        "\"\"",
        "3",
        "{\"Rgba\":1}",
    ] {
        let err = serde_json::from_str::<Color>(bad).unwrap_err().to_string();
        assert!(
            err.contains("#rrggbb") && err.contains("#rrggbbaa") && err.contains("Yellow"),
            "{bad}: {err}"
        );
    }
}

#[test]
fn the_schema_accepts_names_and_hex() {
    let schema = serde_json::to_value(schema_for!(Color)).unwrap();
    let text = schema.to_string();
    assert!(text.contains("anyOf"), "{text}");
    assert!(
        text.contains("\"Yellow\"") && text.contains("\"Dim\""),
        "{text}"
    );
    assert!(
        text.contains("^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$"),
        "{text}"
    );
}

#[test]
fn an_old_particle_config_reads_and_writes_back_identically() {
    let old = serde_json::to_string(&EmitterConfig::default()).unwrap();
    assert!(
        old.contains("\"colors\":[\"Yellow\",\"Orange\",\"Red\"]"),
        "{old}"
    );
    let read: EmitterConfig = serde_json::from_str(&old).unwrap();
    assert_eq!(serde_json::to_string(&read).unwrap(), old);
    let custom = old.replace("\"Orange\"", "\"#3a7f20\"");
    let read: EmitterConfig = serde_json::from_str(&custom).unwrap();
    assert_eq!(read.colors[1], Color::Rgba(Rgba::rgb(0x3a, 0x7f, 0x20)));
    assert_eq!(
        serde_json::to_string(&read).unwrap(),
        old.replace("\"Orange\"", "\"#3a7f20ff\"")
    );
}
