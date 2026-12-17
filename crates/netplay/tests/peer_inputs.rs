//! RN-12a-2: Peer input exchange, Dest::Group(Group::Players), no tick < D sent, keep-alive, and sampling.

use game::{Netplay, PlayerInput};
use netplay::conformance::Counter;
use netplay::peer::{Dest, JoinRole, KEEPALIVE_INTERVAL_MS, LinkCaps, Peer, RoomMember};
use netplay::sim::SimNet;
use netplay::start::{DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup};
use netplay::wire::{Datagram, decode_datagram};
use netplay::{Group, InputScript, PeerId, SlotInput};
use serde_json::json;

fn setup(delay: u8) -> HostSetup {
    let mut s = 7u64;
    HostSetup {
        config: json!(null),
        seed: 19,
        launch: None,
        delay: DelayPolicy::Fixed(delay),
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Netplay::players(2, 4),
        random: Box::new(move || {
            s = s.wrapping_add(1);
            s
        }),
    }
}

#[test]
fn peer_exchanges_inputs_via_players_group_never_sends_before_d_and_samples_per_tick() {
    let match_id = 0x12A2_0001u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let d: u8 = 3;
    let members = vec![
        RoomMember {
            peer: p1,
            name: "p1".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
        RoomMember {
            peer: p2,
            name: "p2".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
    ];
    let mut sim = SimNet::new(99);
    sim.add_endpoint(p1);
    sim.add_endpoint(p2);
    let mut h = Peer::<Counter>::host(setup(d), match_id, p1, &[(p1, 1), (p2, 1)]).unwrap();
    let mut j = Peer::<Counter>::join(match_id, p1, p2, JoinRole::Start, &members);

    let script = InputScript::new(55);
    let mut h_samples = 0u32;
    let mut j_samples = 0u32;
    let mut saw_group_inputs = false;
    let mut saw_keepalive = false;
    let mut inbox = Vec::new();
    let mut out = Vec::new();

    for frame in 0..300u64 {
        let ms = frame * 17;
        sim.advance_to_us(ms * 1000);
        // Deliver & step host.
        inbox.clear();
        sim.deliver(p1, &mut inbox);
        for (from, raw) in inbox.drain(..) {
            h.receive(from, &raw, ms);
        }
        let h_due = if h.match_start().is_some() {
            if frame == 200 {
                3
            } else if frame > 220 {
                0
            } else {
                1
            }
        } else {
            0
        };
        let before_h = h_samples;
        let h_upd = h.update(h_due, ms, &mut |_| {
            let t = h_samples;
            h_samples += 1;
            vec![script.at(t, 0)]
        });
        if frame == 200 && h_upd.ticks_run == 3 {
            assert_eq!(
                h_samples - before_h,
                3,
                "3 ticks in one frame must sample 3 times"
            );
        }
        out.clear();
        h.drain(&mut out);
        for (dest, raw) in out.drain(..) {
            if let Ok((_, Datagram::Inputs(dg))) = decode_datagram(&raw) {
                assert_eq!(dest, Dest::Group(Group::Players));
                saw_group_inputs = true;
                for run in &dg.runs {
                    assert!(
                        run.first_tick >= u32::from(d),
                        "input datagram carried tick {} before D={d}",
                        run.first_tick
                    );
                }
                if frame > 240 && dg.runs.is_empty() {
                    saw_keepalive = true;
                }
            }
            match dest {
                Dest::Peer(to) => {
                    sim.send(p1, to, raw);
                }
                Dest::Group(Group::Players | Group::Members) => {
                    sim.send(p1, p2, raw);
                }
                Dest::Group(Group::Spectators) => {}
            }
        }

        // Deliver & step joiner.
        inbox.clear();
        sim.deliver(p2, &mut inbox);
        for (from, raw) in inbox.drain(..) {
            j.receive(from, &raw, ms);
        }
        let j_due = if j.match_start().is_some() && frame <= 220 {
            1
        } else {
            0
        };
        j.update(j_due, ms, &mut |_| {
            let t = j_samples;
            j_samples += 1;
            vec![SlotInput {
                player: PlayerInput {
                    axis: [1, 0],
                    buttons: (t % 2) as u16,
                },
                ..SlotInput::default()
            }]
        });
        out.clear();
        j.drain(&mut out);
        for (dest, raw) in out.drain(..) {
            if let Ok((_, Datagram::Inputs(dg))) = decode_datagram(&raw) {
                assert_eq!(dest, Dest::Group(Group::Players));
                for run in &dg.runs {
                    assert!(run.first_tick >= u32::from(d));
                }
            }
            match dest {
                Dest::Peer(to) => {
                    sim.send(p2, to, raw);
                }
                Dest::Group(Group::Players | Group::Members) => {
                    sim.send(p2, p1, raw);
                }
                Dest::Group(Group::Spectators) => {}
            }
        }
    }

    assert!(saw_group_inputs, "must emit Inputs to Group::Players");
    assert!(
        saw_keepalive,
        "must emit keep-alive Inputs every {KEEPALIVE_INTERVAL_MS}ms even when idle"
    );
    let rec_h = h.timeline().unwrap().record().unwrap();
    let rec_j = j.timeline().unwrap().record().unwrap();
    let common = rec_h.hashes.len().min(rec_j.hashes.len());
    assert!(common >= 60, "expected >= 60 confirmed ticks, got {common}");
    assert_eq!(rec_h.inputs[..common], rec_j.inputs[..common]);
    assert_eq!(rec_h.hashes[..common], rec_j.hashes[..common]);
}
