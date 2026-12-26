//! RN-8c: RLE runs and merged recorded `Inputs` wire codec (rules 26, 36).

use fixed::{CHUNK_MASK, Fx, WorldPos};
use game::{Inputs, MouseInput, NetInputs, PlayerInput, UiAction, UiText, WidgetId, buttons};
use netplay::SlotInput;
use netplay::wire::{
    WireError, decode_merged_inputs, decode_merged_run, decode_slot_run, encode_merged_inputs,
    encode_merged_run, encode_slot_run,
};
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

fn arb_slot_input(with_ui: bool) -> impl Strategy<Value = SlotInput> {
    let ui_strat = if with_ui {
        prop::option::of(arb_ui_action()).boxed()
    } else {
        Just(None).boxed()
    };
    (
        -1i8..=1i8,
        -1i8..=1i8,
        any::<u16>().prop_map(|b| b & !(buttons::BACKGROUNDED | buttons::RESUMED)),
        arb_aim(),
        prop::option::of(arb_mouse()),
        ui_strat,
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

fn arb_merged_inputs() -> impl Strategy<Value = Inputs> {
    (
        0u8..=0b1111u8,
        prop::array::uniform4(arb_slot_input(false)),
        prop::option::of(arb_mouse()),
        prop::option::of(arb_ui_action()),
        0u8..4u8,
    )
        .prop_map(|(present, slots, mouse, ui, raw_ui_player)| {
            let mut players = [PlayerInput::default(); 4];
            let mut aim = [None; 4];
            let mut pointers = [None; 4];
            for s in 0..4 {
                if (present & (1 << s)) != 0 {
                    players[s] = slots[s].player;
                    aim[s] = slots[s].aim;
                    pointers[s] = slots[s].pointer;
                }
            }
            let ui_player = if ui.is_some() { raw_ui_player } else { 0 };
            Inputs {
                players,
                mouse,
                aim,
                ui,
                net: Some(NetInputs {
                    present,
                    ui_player,
                    pointers,
                }),
                signal: None,
                motion: None,
                fingers: [None; 5],
                face: None,
                crank: None,
            }
        })
}

proptest! {
    #[test]
    fn slot_and_merged_runs_round_trip(
        slot_run in prop::collection::vec(arb_slot_input(true), 1..=64),
        merged in arb_merged_inputs(),
        merged_run in prop::collection::vec(arb_merged_inputs(), 1..=32),
    ) {
        let mut sbuf = Vec::new();
        encode_slot_run(&slot_run, &mut sbuf).unwrap();
        prop_assert_eq!(decode_slot_run(&sbuf, 64).unwrap(), slot_run);

        let mut mbuf = Vec::new();
        encode_merged_inputs(&merged, &mut mbuf).unwrap();
        prop_assert_eq!(decode_merged_inputs(&mbuf).unwrap(), merged);

        let mut mrbuf = Vec::new();
        encode_merged_run(&merged_run, &mut mrbuf).unwrap();
        prop_assert_eq!(decode_merged_run(&mrbuf, 64).unwrap(), merged_run);
    }

    #[test]
    fn random_bytes_never_panic_run_or_merged_decoders(bytes in prop::collection::vec(any::<u8>(), 0..=256)) {
        let _ = decode_slot_run(&bytes, 64);
        let _ = decode_merged_inputs(&bytes);
        let _ = decode_merged_run(&bytes, 64);
    }
}

#[test]
fn sixty_four_identical_ticks_and_u32_max_length_bounds() {
    let slot = SlotInput {
        player: PlayerInput {
            axis: [1, -1],
            buttons: buttons::ACTION | buttons::RUN,
        },
        aim: Some([12000, -8000]),
        pointer: Some(MouseInput {
            pos: WorldPos {
                chunk: [3, -2],
                local: [Fx(100), Fx(200)],
            },
            buttons: 3,
            wheel: -1,
        }),
        ui: None,
    };
    let run = vec![slot; 64];
    let mut buf = Vec::new();
    encode_slot_run(&run, &mut buf).unwrap();
    assert!(
        buf.len() <= 40,
        "64 identical ticks without ui must fit in <= 40 bytes, got {}",
        buf.len()
    );
    assert_eq!(decode_slot_run(&buf, 64).unwrap(), run);

    // Claiming u32::MAX entries returns WireError::TooLong before allocating.
    let huge = u32::MAX.to_le_bytes();
    assert!(matches!(
        decode_slot_run(&huge, 64),
        Err(WireError::TooLong { .. })
    ));
    assert!(matches!(
        decode_merged_run(&huge, 64),
        Err(WireError::TooLong { .. })
    ));

    // Entry count exceeding remaining / min_entry_bytes (2 for SlotInput, 5 for merged Inputs) returns TooLong.
    let mut over_slot = 20u32.to_le_bytes().to_vec();
    over_slot.resize(4 + 30, 1); // 20 * 2 = 40 > 30
    assert!(matches!(
        decode_slot_run(&over_slot, 64),
        Err(WireError::TooLong { .. })
    ));
    let mut over_merged = 40u32.to_le_bytes().to_vec();
    over_merged.resize(4 + 46, 1); // 40 * 5 = 200 > 46
    assert!(matches!(
        decode_merged_run(&over_merged, 64),
        Err(WireError::TooLong { .. })
    ));

    // Zero repeat count refused.
    let mut zero_rep = 1u32.to_le_bytes().to_vec();
    zero_rep.push(0);
    zero_rep.push(0);
    assert!(matches!(
        decode_slot_run(&zero_rep, 64),
        Err(WireError::InvalidValue { .. })
    ));

    // Non-zero ui_player without ui in merged inputs refused.
    let bad_merged = [0u8, 2u8, 0u8, 0u8];
    assert!(matches!(
        decode_merged_inputs(&bad_merged),
        Err(WireError::InvalidValue { .. })
    ));
}
