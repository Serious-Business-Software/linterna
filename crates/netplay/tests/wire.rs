//! Rollback netcode conformance tests 13 and 14: wire codec round-trip, trimming, and hostile bytes.

use fixed::{CHUNK_MASK, Fx, StateHash, WorldPos};
use game::{Inputs, MouseInput, NetInputs, PlayerInput, UiAction, UiText, WidgetId, buttons};
use netplay::start::PROTOCOL_VERSION;
use netplay::wire::{
    ConfirmedDatagram, Datagram, DatagramKind, Header, InputsDatagram, MAX_DATAGRAM, MAX_RUN_TICKS,
    PingEcho, SlotAck, SlotRun, WireError, decode_datagram, encode_datagram, encode_inputs_trimmed,
};
use netplay::{PeerId, SlotInput};
use proptest::prelude::*;

fn header_for(kind: DatagramKind, sender: PeerId) -> Header {
    Header {
        protocol: PROTOCOL_VERSION,
        kind,
        flags: 0,
        match_id_low: 0xCAFE_BABE,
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

fn arb_datagram() -> impl Strategy<Value = (Header, Datagram)> {
    let inputs_strat = (
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        any::<i16>(),
        prop::collection::vec((1u16..1000u16, any::<u32>()), 0..=4),
        prop::collection::vec((1u16..1000u16, any::<u32>(), any::<u16>()), 0..=4),
        prop::collection::vec(
            (
                0u32..=(u32::MAX - 4),
                prop::collection::vec(arb_slot_input(true), 1..=4),
            ),
            0..=4,
        ),
    )
        .prop_map(
            |(epoch, current, ping, adv, raw_acks, raw_echoes, raw_runs)| {
                let acks = raw_acks
                    .into_iter()
                    .enumerate()
                    .map(|(slot, (peer, tick))| SlotAck {
                        peer: PeerId(peer),
                        slot: slot as u8,
                        tick,
                    })
                    .collect();
                let echoes = raw_echoes
                    .into_iter()
                    .map(|(peer, stamp, age_ms)| PingEcho {
                        peer: PeerId(peer),
                        stamp,
                        age_ms,
                    })
                    .collect();
                let runs = raw_runs
                    .into_iter()
                    .enumerate()
                    .map(|(slot, (first_tick, inputs))| SlotRun {
                        slot: slot as u8,
                        first_tick,
                        inputs,
                    })
                    .collect();
                (
                    header_for(DatagramKind::Inputs, PeerId(1)),
                    Datagram::Inputs(InputsDatagram {
                        roster_epoch: epoch,
                        current_tick: current,
                        ping_stamp: ping,
                        advantage: adv,
                        acks,
                        echoes,
                        runs,
                    }),
                )
            },
        );

    let confirmed_strat = (
        0u32..100_000u32,
        prop::collection::vec(arb_merged_inputs(), 1..=6),
        any::<u32>(),
        any::<u32>(),
    )
        .prop_map(|(first_tick, inputs, a, b)| {
            let checksums = vec![(first_tick, StateHash { a, b })];
            (
                header_for(DatagramKind::Confirmed, PeerId(1)),
                Datagram::Confirmed(ConfirmedDatagram {
                    first_tick,
                    inputs,
                    checksums,
                }),
            )
        });

    prop_oneof![
        inputs_strat,
        any::<u32>().prop_map(|stamp| (
            header_for(DatagramKind::Ping, PeerId(2)),
            Datagram::Ping { stamp }
        )),
        any::<u32>().prop_map(|stamp| (
            header_for(DatagramKind::Pong, PeerId(3)),
            Datagram::Pong { stamp }
        )),
        confirmed_strat,
        prop::option::of(any::<u32>()).prop_map(|ack_tick| (
            header_for(DatagramKind::ConfirmedAck, PeerId(4)),
            Datagram::ConfirmedAck { ack_tick },
        )),
    ]
}

proptest! {
    #[test]
    fn wire_round_trips_every_message((hdr, dg) in arb_datagram()) {
        let bytes = encode_datagram(&hdr, &dg).unwrap();
        prop_assert!(bytes.len() <= MAX_DATAGRAM);
        let (dec_hdr, dec_dg) = decode_datagram(&bytes).unwrap();
        prop_assert_eq!(dec_hdr, hdr);
        prop_assert_eq!(dec_dg, dg);
    }

    #[test]
    fn wire_refuses_garbage_without_panicking(
        bytes in prop::collection::vec(any::<u8>(), 0..=1300),
    ) {
        prop_assert!(decode_datagram(&bytes).is_err());
    }

    #[test]
    fn wire_refuses_all_truncations_and_trailing_bytes((hdr, dg) in arb_datagram()) {
        let bytes = encode_datagram(&hdr, &dg).unwrap();
        for cut in 0..bytes.len() {
            prop_assert!(decode_datagram(&bytes[..cut]).is_err());
        }
        let mut extra = bytes;
        extra.push(0);
        prop_assert!(decode_datagram(&extra).is_err());
    }
}

#[test]
fn wire_size_bounds_typical_pong_and_worst_case_trimming() {
    // Test 13: 4 slots x 64 identical ticks (without ui) <= 40 bytes per slot.
    let base_slot = SlotInput {
        player: PlayerInput {
            axis: [1, -1],
            buttons: buttons::ACTION,
        },
        aim: Some([1000, -2000]),
        pointer: Some(MouseInput {
            pos: WorldPos {
                chunk: [1, 2],
                local: [Fx(10), Fx(20)],
            },
            buttons: 1,
            wheel: 0,
        }),
        ui: None,
    };
    let identical_msg = InputsDatagram {
        roster_epoch: 0,
        current_tick: 64,
        ping_stamp: 100,
        advantage: 0,
        acks: Vec::new(),
        echoes: Vec::new(),
        runs: (0..4u8)
            .map(|slot| SlotRun {
                slot,
                first_tick: 0,
                inputs: vec![base_slot; MAX_RUN_TICKS],
            })
            .collect(),
    };
    let hdr = header_for(DatagramKind::Inputs, PeerId(1));
    let encoded = encode_datagram(&hdr, &Datagram::Inputs(identical_msg)).unwrap();
    assert!(
        encoded.len() <= 12 + 17 + 4 * 40,
        "4 slots x 64 identical ticks exceeded 40 bytes/slot budget: total {}",
        encoded.len()
    );

    // RN-8 done criterion: 4 slots x 64 ticks of typical Pong play fits in 1200 bytes untrimmed.
    let typical_runs: Vec<SlotRun> = (0..4u8)
        .map(|slot| {
            let mut inputs = Vec::with_capacity(MAX_RUN_TICKS);
            for t in 0..MAX_RUN_TICKS {
                let ay = match ((t + usize::from(slot) * 3) / 12) % 3 {
                    0 => 1,
                    1 => -1,
                    _ => 0,
                };
                inputs.push(SlotInput {
                    player: PlayerInput {
                        axis: [0, ay],
                        buttons: 0,
                    },
                    aim: None,
                    pointer: None,
                    ui: None,
                });
            }
            SlotRun {
                slot,
                first_tick: 10,
                inputs,
            }
        })
        .collect();
    let typical_msg = InputsDatagram {
        roster_epoch: 1,
        current_tick: 74,
        ping_stamp: 500,
        advantage: 1,
        acks: (0..4u8)
            .map(|slot| SlotAck {
                peer: PeerId(u16::from(slot) + 1),
                slot,
                tick: 9,
            })
            .collect(),
        echoes: vec![PingEcho {
            peer: PeerId(2),
            stamp: 480,
            age_ms: 12,
        }],
        runs: typical_runs,
    };
    let (typical_bytes, trimmed) = encode_inputs_trimmed(&hdr, &typical_msg).unwrap();
    assert!(
        !trimmed,
        "typical 4-slot 64-tick Pong play must fit untrimmed"
    );
    assert!(typical_bytes.len() <= MAX_DATAGRAM);

    // RN-8 done criterion: worst-case 4 slots x 64 ticks trimmed from newest end, preserving oldest tick of every slot.
    let worst_runs: Vec<SlotRun> = (0..4u8)
        .map(|slot| {
            let inputs: Vec<SlotInput> = (0..MAX_RUN_TICKS)
                .map(|t| SlotInput {
                    player: PlayerInput {
                        axis: [1, -1],
                        buttons: (t as u16) + 1,
                    },
                    aim: Some([(t as i16) + 1, -((slot as i16) + 1)]),
                    pointer: Some(MouseInput {
                        pos: WorldPos {
                            chunk: [t as i32, i32::from(slot)],
                            local: [Fx(t as i32), Fx(1)],
                        },
                        buttons: 1,
                        wheel: t as i16,
                    }),
                    ui: Some(UiAction::Text {
                        field: WidgetId(t as u32),
                        chunk: UiText::new("abcdefghijklmnopqrstuvw").unwrap(),
                        last: true,
                    }),
                })
                .collect();
            SlotRun {
                slot,
                first_tick: 100,
                inputs,
            }
        })
        .collect();
    let worst_msg = InputsDatagram {
        roster_epoch: 2,
        current_tick: 164,
        ping_stamp: 900,
        advantage: -2,
        acks: Vec::new(),
        echoes: Vec::new(),
        runs: worst_runs.clone(),
    };
    assert!(matches!(
        encode_datagram(&hdr, &Datagram::Inputs(worst_msg.clone())),
        Err(WireError::Oversize { .. })
    ));
    let (trimmed_bytes, was_trimmed) = encode_inputs_trimmed(&hdr, &worst_msg).unwrap();
    assert!(was_trimmed);
    assert!(trimmed_bytes.len() <= MAX_DATAGRAM);
    let (_, Datagram::Inputs(decoded)) = decode_datagram(&trimmed_bytes).unwrap() else {
        panic!("expected Inputs datagram");
    };
    assert_eq!(decoded.runs.len(), 4);
    for (orig, dec) in worst_runs.iter().zip(decoded.runs.iter()) {
        assert_eq!(dec.slot, orig.slot);
        assert_eq!(dec.first_tick, orig.first_tick);
        assert!(!dec.inputs.is_empty(), "oldest tick must always be present");
        assert!(dec.inputs.len() < orig.inputs.len());
        assert_eq!(dec.inputs.as_slice(), &orig.inputs[..dec.inputs.len()]);
    }
}

#[test]
fn wire_refuses_inputs_u32_max_length_and_truncations() {
    let mut bad_in = Vec::new();
    netplay::wire::encode_header(&header_for(DatagramKind::Inputs, PeerId(1)), &mut bad_in);
    bad_in.extend_from_slice(&0u32.to_le_bytes()); // epoch
    bad_in.extend_from_slice(&0u32.to_le_bytes()); // current_tick
    bad_in.extend_from_slice(&0u32.to_le_bytes()); // ping_stamp
    bad_in.extend_from_slice(&0i16.to_le_bytes()); // advantage
    bad_in.push(0); // acks count
    bad_in.push(0); // echoes count
    bad_in.push(1); // runs count
    bad_in.push(0); // slot 0
    bad_in.extend_from_slice(&0u32.to_le_bytes()); // first_tick
    bad_in.extend_from_slice(&u32::MAX.to_le_bytes()); // claimed RLE entries
    assert!(matches!(
        decode_datagram(&bad_in),
        Err(WireError::TooLong { .. })
    ));

    // SlotRun tick range overflowing u32 is refused.
    let overflow_in = InputsDatagram {
        roster_epoch: 0,
        current_tick: u32::MAX,
        ping_stamp: 0,
        advantage: 0,
        acks: Vec::new(),
        echoes: Vec::new(),
        runs: vec![SlotRun {
            slot: 0,
            first_tick: u32::MAX,
            inputs: vec![SlotInput::default(), SlotInput::default()],
        }],
    };
    assert!(matches!(
        encode_datagram(
            &header_for(DatagramKind::Inputs, PeerId(1)),
            &Datagram::Inputs(overflow_in)
        ),
        Err(WireError::InvalidValue { .. })
    ));

    // run_count claiming 4 runs with only 10 bytes remaining is refused as TooLong before allocating.
    let mut bad_runs = Vec::new();
    netplay::wire::encode_header(&header_for(DatagramKind::Inputs, PeerId(1)), &mut bad_runs);
    bad_runs.extend_from_slice(&0u32.to_le_bytes());
    bad_runs.extend_from_slice(&0u32.to_le_bytes());
    bad_runs.extend_from_slice(&0u32.to_le_bytes());
    bad_runs.extend_from_slice(&0i16.to_le_bytes());
    bad_runs.push(0); // acks
    bad_runs.push(0); // echoes
    bad_runs.push(4); // 4 runs requires >= 44 bytes
    bad_runs.extend_from_slice(&[0u8; 10]);
    assert!(matches!(
        decode_datagram(&bad_runs),
        Err(WireError::TooLong { .. })
    ));

    let ping = encode_datagram(
        &header_for(DatagramKind::Ping, PeerId(1)),
        &Datagram::Ping { stamp: 42 },
    )
    .unwrap();
    for cut in 0..ping.len() {
        assert!(decode_datagram(&ping[..cut]).is_err());
    }
    let mut extra = ping.clone();
    extra.push(0);
    assert!(matches!(
        decode_datagram(&extra),
        Err(WireError::TrailingBytes { .. })
    ));
}
