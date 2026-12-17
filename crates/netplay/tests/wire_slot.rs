//! RN-8b: SlotInput, pointer, and UiAction wire codec (rules 26, 36).

use fixed::{CHUNK_MASK, Fx, WorldPos};
use game::{MouseInput, PlayerInput, UiAction, UiText, WidgetId, buttons};
use netplay::SlotInput;
use netplay::wire::{WireError, decode_slot_input, encode_slot_input};
use proptest::prelude::*;

fn arb_mouse() -> impl Strategy<Value = MouseInput> {
    (
        any::<i32>(),
        any::<i32>(),
        0..=CHUNK_MASK,
        0..=CHUNK_MASK,
        any::<u8>(),
        any::<i16>(),
    )
        .prop_map(|(cx, cy, lx, ly, btns, wheel)| MouseInput {
            pos: WorldPos {
                chunk: [cx, cy],
                local: [Fx(lx), Fx(ly)],
            },
            buttons: btns,
            wheel,
        })
}

fn arb_ui_action() -> impl Strategy<Value = UiAction> {
    prop_oneof![
        any::<u32>().prop_map(|w| UiAction::Focus(WidgetId(w))),
        any::<u32>().prop_map(|w| UiAction::Activate(WidgetId(w))),
        any::<u32>().prop_map(|w| UiAction::Alternate(WidgetId(w))),
        (any::<u32>(), any::<i32>()).prop_map(|(w, v)| UiAction::Set(WidgetId(w), v)),
        (any::<u32>(), any::<u32>()).prop_map(|(a, b)| UiAction::Move {
            from: WidgetId(a),
            to: WidgetId(b),
        }),
        (any::<u32>(), "[a-zA-Z0-9 ]{0,23}", any::<bool>()).prop_map(|(w, s, last)| {
            UiAction::Text {
                field: WidgetId(w),
                chunk: UiText::new(&s).unwrap(),
                last,
            }
        }),
        Just(UiAction::Back),
    ]
}

fn arb_aim() -> impl Strategy<Value = Option<[i16; 2]>> {
    prop_oneof![
        Just(None),
        (-i16::MAX..=i16::MAX, -i16::MAX..=i16::MAX)
            .prop_filter("non-zero aim", |&(x, y)| x != 0 || y != 0)
            .prop_map(|(x, y)| Some([x, y])),
    ]
}

fn arb_slot_input() -> impl Strategy<Value = SlotInput> {
    (
        -1i8..=1i8,
        -1i8..=1i8,
        any::<u16>().prop_map(|b| b & !(buttons::BACKGROUNDED | buttons::RESUMED)),
        arb_aim(),
        prop::option::of(arb_mouse()),
        prop::option::of(arb_ui_action()),
    )
        .prop_map(|(ax, ay, btns, aim, pointer, ui)| SlotInput {
            player: PlayerInput {
                axis: [ax, ay],
                buttons: btns,
            },
            aim,
            pointer,
            ui,
        })
}

proptest! {
    #[test]
    fn slot_input_round_trips_within_58_bytes(input in arb_slot_input()) {
        let mut buf = Vec::new();
        encode_slot_input(&input, &mut buf);
        prop_assert!(buf.len() <= 58, "SlotInput worst case is 58 bytes, got {}", buf.len());
        prop_assert_eq!(decode_slot_input(&buf).unwrap(), input);
    }

    #[test]
    fn random_bytes_never_panic_slot_decoder(bytes in prop::collection::vec(any::<u8>(), 0..=256)) {
        let _ = decode_slot_input(&bytes);
    }
}

#[test]
fn slot_input_rejects_non_canonical_and_hostile_bytes() {
    // Unknown presence bit.
    assert!(matches!(
        decode_slot_input(&[0x20]),
        Err(WireError::InvalidValue { .. })
    ));

    // Lifecycle bits in wire SlotInput are refused.
    let mut bad_btns = vec![0x02];
    bad_btns.extend_from_slice(&buttons::BACKGROUNDED.to_le_bytes());
    assert!(matches!(
        decode_slot_input(&bad_btns),
        Err(WireError::InvalidValue { .. })
    ));

    // Axis out of -1..=1 or zero axis with BIT_AXIS set refused.
    assert!(matches!(
        decode_slot_input(&[0x01, 2, 0]),
        Err(WireError::InvalidValue { .. })
    ));
    assert!(matches!(
        decode_slot_input(&[0x01, 0, 0]),
        Err(WireError::InvalidValue { .. })
    ));
    // Zero buttons with BIT_BUTTONS set refused.
    assert!(matches!(
        decode_slot_input(&[0x02, 0, 0]),
        Err(WireError::InvalidValue { .. })
    ));

    // Text length > remaining refused as TooLong; > 23 refused as InvalidValue.
    let mut short_text = vec![0x10, 5, 1, 0, 0, 0, 10, b'a'];
    assert!(matches!(
        decode_slot_input(&short_text),
        Err(WireError::TooLong { .. })
    ));
    short_text[6] = 24;
    assert!(matches!(
        decode_slot_input(&short_text),
        Err(WireError::InvalidValue { .. })
    ));
}
