//! MD-7a, conformance test 10b: a save's format version and its content must agree (mods and runtime content
//! contract, rule 16).

use game::content::{ContentManifest, ContentRef};
use game::save::{SAVE_CONTENT_FORMAT_VERSION, SaveError, SaveFile, seal};

fn document(format_version: u32, content: Option<ContentManifest>) -> String {
    let mut value = serde_json::json!({
        "format": "linterna-save",
        "format_version": format_version,
        "game": "saver",
        "state_version": 1,
        "saved_at_ms": 0,
        "tick": 0,
        "seed": 0,
        "config": 0,
        "hash": "0000000000000000",
        "state": {"value": 0},
    });
    if let Some(content) = content {
        value["content"] = serde_json::to_value(content).unwrap();
    }
    seal(&value.to_string())
}

fn one_pack() -> ContentManifest {
    ContentManifest {
        packs: vec![ContentRef {
            id: "base".into(),
            version: "1.0.0".into(),
            hash: "ab".repeat(32),
        }],
        mods_runtime: None,
    }
}

fn corrupt(text: &str) -> bool {
    matches!(SaveFile::from_json(text), Err(SaveError::Corrupt(_)))
}

#[test]
fn format_and_content_must_agree() {
    assert!(SaveFile::from_json(&document(3, Some(one_pack()))).is_ok());
    assert!(SaveFile::from_json(&document(2, None)).is_ok());
    assert!(corrupt(&document(3, None)));
    assert!(corrupt(&document(3, Some(ContentManifest::default()))));
    assert!(corrupt(&document(2, Some(one_pack()))));
    assert!(corrupt(&document(1, Some(one_pack()))));
    assert_eq!(
        SaveFile::from_json(&document(4, Some(one_pack()))),
        Err(SaveError::NewerFormat {
            found: 4,
            supported: SAVE_CONTENT_FORMAT_VERSION
        })
    );
}
