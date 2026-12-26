//! RN-8d: Ping, Pong, Confirmed, ConfirmedAck datagrams and Confirmed newest-end trimming (rules 21, 25, 27a, 34, 36).

use fixed::{CHUNK_MASK, Fx, StateHash, WorldPos};
use game::{Inputs, MouseInput, NetInputs, PlayerInput, UiAction, UiText, WidgetId, buttons};
use netplay::PeerId;
use netplay::start::PROTOCOL_VERSION;
use netplay::wire::{
    ConfirmedDatagram, Datagram, DatagramKind, Header, MAX_DATAGRAM, MAX_RUN_TICKS, WireError,
    decode_datagram, encode_confirmed_trimmed, encode_datagram,
};
use proptest::prelude::*;

fn header_for(kind: DatagramKind, sender: PeerId) -> Header {
    Header {
        protocol: PROTOCOL_VERSION,
        kind,
        flags: 0,
        match_id_low: 0xABCD_1234,
        sender,
    }
}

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

fn arb_merged_inputs() -> impl Strategy<Value = Inputs> {
    (
        0u8..=0b1111u8,
        prop::array::uniform4((
            -1i8..=1i8,
            -1i8..=1i8,
            any::<u16>().prop_map(|b| b & !(buttons::BACKGROUNDED | buttons::RESUMED)),
            arb_aim(),
            prop::option::of(arb_mouse()),
        )),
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
                    players[s] = PlayerInput {
                        axis: [slots[s].0, slots[s].1],
                        buttons: slots[s].2,
                    };
                    aim[s] = slots[s].3;
                    pointers[s] = slots[s].4;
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
    fn ping_pong_and_confirmed_datagrams_round_trip(
        stamp in any::<u32>(),
        ack_tick in prop::option::of(any::<u32>()),
        first_tick in 0u32..100_000u32,
        inputs in prop::collection::vec(arb_merged_inputs(), 1..=6),
        ha in any::<u32>(),
        hb in any::<u32>(),
    ) {
        for (hdr, dg) in [
            (header_for(DatagramKind::Ping, PeerId(1)), Datagram::Ping { stamp }),
            (header_for(DatagramKind::Pong, PeerId(2)), Datagram::Pong { stamp }),
            (header_for(DatagramKind::ConfirmedAck, PeerId(3)), Datagram::ConfirmedAck { ack_tick }),
            (
                header_for(DatagramKind::Confirmed, PeerId(1)),
                Datagram::Confirmed(ConfirmedDatagram {
                    first_tick,
                    inputs,
                    checksums: vec![(first_tick, StateHash { a: ha, b: hb })],
                }),
            ),
        ] {
            let bytes = encode_datagram(&hdr, &dg).unwrap();
            prop_assert!(bytes.len() <= MAX_DATAGRAM);
            prop_assert_eq!(decode_datagram(&bytes).unwrap(), (hdr, dg));
        }
    }

    #[test]
    fn random_bytes_never_panic_datagram_decoder(bytes in prop::collection::vec(any::<u8>(), 0..=1300)) {
        let _ = decode_datagram(&bytes);
    }
}

#[test]
fn confirmed_trimming_and_u32_max_bounds() {
    let worst_merged: Vec<Inputs> = (0..MAX_RUN_TICKS)
        .map(|t| Inputs {
            players: [PlayerInput {
                axis: [1, -1],
                buttons: (t as u16) + 1,
            }; 4],
            mouse: Some(MouseInput {
                pos: WorldPos {
                    chunk: [t as i32, 0],
                    local: [Fx(1), Fx(2)],
                },
                buttons: 1,
                wheel: 0,
            }),
            aim: [Some([(t as i16) + 1, 1]); 4],
            ui: Some(UiAction::Text {
                field: WidgetId(t as u32),
                chunk: UiText::new("abcdefghijklmnopqrstuvw").unwrap(),
                last: false,
            }),
            net: Some(NetInputs {
                present: 0b1111,
                ui_player: 0,
                pointers: [Some(MouseInput {
                    pos: WorldPos {
                        chunk: [t as i32, 1],
                        local: [Fx(3), Fx(4)],
                    },
                    buttons: 2,
                    wheel: 1,
                }); 4],
            }),
            signal: None,
            motion: None,
            fingers: [None; 5],
            face: None,
            crank: None,
        })
        .collect();
    let conf = ConfirmedDatagram {
        first_tick: 50,
        inputs: worst_merged.clone(),
        checksums: vec![
            (50, StateHash { a: 1, b: 2 }),
            (50 + 63, StateHash { a: 3, b: 4 }),
        ],
    };
    let hdr = header_for(DatagramKind::Confirmed, PeerId(1));
    let (bytes, trimmed) = encode_confirmed_trimmed(&hdr, &conf).unwrap();
    assert!(trimmed);
    assert!(bytes.len() <= MAX_DATAGRAM);
    let (_, Datagram::Confirmed(dec)) = decode_datagram(&bytes).unwrap() else {
        panic!("expected Confirmed");
    };
    assert_eq!(dec.first_tick, 50);
    assert!(!dec.inputs.is_empty());
    assert_eq!(dec.inputs[0], worst_merged[0]);
    assert_eq!(dec.checksums, vec![(50, StateHash { a: 1, b: 2 })]);

    let mut bad = Vec::new();
    netplay::wire::encode_header(&hdr, &mut bad);
    bad.extend_from_slice(&0u32.to_le_bytes());
    bad.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        decode_datagram(&bad),
        Err(WireError::TooLong { .. })
    ));

    // Tick range overflowing u32 is rejected on encode.
    let overflow_conf = ConfirmedDatagram {
        first_tick: u32::MAX,
        inputs: vec![worst_merged[0], worst_merged[1]],
        checksums: Vec::new(),
    };
    assert!(matches!(
        encode_datagram(&hdr, &Datagram::Confirmed(overflow_conf)),
        Err(WireError::InvalidValue { .. })
    ));

    // Boundary at u32::MAX: 2 ticks ending at u32::MAX keeps checksum at u32::MAX, and 64 ticks ending at u32::MAX trims cleanly.
    let boundary = ConfirmedDatagram {
        first_tick: u32::MAX - 1,
        inputs: vec![worst_merged[0], worst_merged[1]],
        checksums: vec![(u32::MAX, StateHash { a: 9, b: 10 })],
    };
    let (b_bytes, b_trimmed) = encode_confirmed_trimmed(&hdr, &boundary).unwrap();
    assert!(!b_trimmed);
    let (_, Datagram::Confirmed(b_dec)) = decode_datagram(&b_bytes).unwrap() else {
        panic!("expected Confirmed");
    };
    assert_eq!(b_dec.checksums, vec![(u32::MAX, StateHash { a: 9, b: 10 })]);

    let hi_first = u32::MAX - (MAX_RUN_TICKS as u32 - 1);
    let hi_conf = ConfirmedDatagram {
        first_tick: hi_first,
        inputs: worst_merged.clone(),
        checksums: vec![
            (hi_first, StateHash { a: 1, b: 2 }),
            (u32::MAX, StateHash { a: 3, b: 4 }),
        ],
    };
    let (hi_bytes, hi_trimmed) = encode_confirmed_trimmed(&hdr, &hi_conf).unwrap();
    assert!(hi_trimmed);
    let (_, Datagram::Confirmed(hi_dec)) = decode_datagram(&hi_bytes).unwrap() else {
        panic!("expected Confirmed");
    };
    assert_eq!(hi_dec.checksums, vec![(hi_first, StateHash { a: 1, b: 2 })]);
}
