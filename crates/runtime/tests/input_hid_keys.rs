//! A hardware keyboard on iOS is read by polling Apple's GameController framework, which names keys by their USB
//! HID usage (F-148). Each poll gives the keys held now; the difference from the last poll becomes key events.

use runtime::input::{DeviceEvent, HID_KEYS, HidKeys, KeyCode, key_for_hid};

#[test]
fn hid_usages_name_the_engines_keys() {
    assert_eq!(key_for_hid(0x04), Some(KeyCode::KeyA));
    assert_eq!(key_for_hid(0x1d), Some(KeyCode::KeyZ));
    assert_eq!(key_for_hid(0x1e), Some(KeyCode::Digit1));
    assert_eq!(key_for_hid(0x27), Some(KeyCode::Digit0));
    assert_eq!(key_for_hid(0x28), Some(KeyCode::Enter));
    assert_eq!(key_for_hid(0x29), Some(KeyCode::Escape));
    assert_eq!(key_for_hid(0x2c), Some(KeyCode::Space));
    assert_eq!(key_for_hid(0x38), Some(KeyCode::Slash));
    assert_eq!(key_for_hid(0x3a), Some(KeyCode::F1));
    assert_eq!(key_for_hid(0x45), Some(KeyCode::F12));
    assert_eq!(key_for_hid(0x4f), Some(KeyCode::ArrowRight));
    assert_eq!(key_for_hid(0x52), Some(KeyCode::ArrowUp));
    assert_eq!(key_for_hid(0x58), Some(KeyCode::NumpadEnter));
    assert_eq!(key_for_hid(0x59), Some(KeyCode::Numpad1));
    assert_eq!(key_for_hid(0x62), Some(KeyCode::Numpad0));
    assert_eq!(key_for_hid(0xe1), Some(KeyCode::ShiftLeft));
    assert_eq!(key_for_hid(0xe6), Some(KeyCode::AltRight));
    assert_eq!(
        key_for_hid(0x32),
        None,
        "the non-US hash key has no engine key"
    );
    assert_eq!(key_for_hid(0xe3), None, "nor has the Command key");
}

#[test]
fn every_polled_usage_has_a_key_and_each_key_one_usage() {
    let mut keys: Vec<KeyCode> = HID_KEYS.iter().map(|&u| key_for_hid(u).unwrap()).collect();
    let all = keys.len();
    keys.sort_by_key(|k| format!("{k:?}"));
    keys.dedup();
    assert_eq!(keys.len(), all);
    assert_eq!(all, 85, "every engine key");
}

#[test]
fn held_keys_become_presses_and_releases() {
    let mut keys = HidKeys::default();
    let mut out = Vec::new();
    keys.update(&[0x07, 0x2c], &mut out);
    assert_eq!(
        out,
        vec![
            DeviceEvent::Key(KeyCode::KeyD, true),
            DeviceEvent::Key(KeyCode::Space, true)
        ]
    );
    out.clear();
    keys.update(&[0x2c, 0x07], &mut out);
    assert_eq!(out, vec![], "unchanged, in any order");
    keys.update(&[0x2c, 0x32], &mut out);
    assert_eq!(
        out,
        vec![DeviceEvent::Key(KeyCode::KeyD, false)],
        "unmapped usages are ignored"
    );
    out.clear();
    keys.release_all(&mut out);
    assert_eq!(out, vec![DeviceEvent::Key(KeyCode::Space, false)]);
    out.clear();
    keys.update(&[], &mut out);
    assert_eq!(out, vec![]);
}
