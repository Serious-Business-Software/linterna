//! UI conformance test 2: `WidgetId::of` is FNV-1a 32 over the key, then the index's little-endian bytes. The
//! vectors were computed independently (Python), so equal values here on the Mac and on Linux pin the rule.

use game::WidgetId;

const PLAY: WidgetId = WidgetId::of("menu.play", 0);
const SLOT_3: WidgetId = WidgetId::of("inventory.slot", 3);

#[test]
fn ids_match_independent_vectors() {
    let vectors: [(&str, u32, u32); 7] = [
        ("", 0, 0x4b95_f515),
        ("menu.play", 0, 0x09e7_db86),
        ("action.attack", 0, 0xb422_71ab),
        ("inventory.slot", 3, 0x243b_b32c),
        ("inventory.slot", 23, 0xe64e_a7f8),
        ("\u{e9}", 1, 0xe5c3_b4c0),
        ("a", u32::MAX, 0x365c_2e88),
    ];
    for (key, index, expected) in vectors {
        assert_eq!(
            WidgetId::of(key, index),
            WidgetId(expected),
            "{key:?} {index}"
        );
    }
}

#[test]
fn ids_evaluate_in_consts() {
    assert_eq!(PLAY, WidgetId(0x09e7_db86));
    assert_eq!(SLOT_3, WidgetId(0x243b_b32c));
    const ARRAY: [WidgetId; 2] = [WidgetId::of("x", 0), WidgetId::of("x", 1)];
    assert_ne!(ARRAY[0], ARRAY[1]);
}

#[test]
fn ids_write_as_plain_numbers() {
    assert_eq!(serde_json::to_string(&PLAY).unwrap(), "166189958");
    assert_eq!(serde_json::from_str::<WidgetId>("166189958").unwrap(), PLAY);
}
