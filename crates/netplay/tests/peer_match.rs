//! Rollback netcode conformance tests 19 (RN-12a), 20 (couch pair), and 22 (RN-12a no tick < D).

use game::replay::verify;
use game::session::Session;
use game::{Inputs, Netplay, PlayerInput};
use netplay::conformance::{Counter, MatchHarness};
use netplay::peer::{JoinRole, LinkCaps, Peer, RoomMember};
use netplay::sim::LinkModel;
use netplay::start::{DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup};
use netplay::wire::{Datagram, decode_datagram};
use netplay::{InputScript, PeerId, local_slots};
use pong::{Controller, Pong, PongConfig};
use serde_json::json;

fn make_setup(
    config: serde_json::Value,
    seed: u32,
    delay: DelayPolicy,
    netplay: Netplay,
) -> HostSetup {
    let mut s = 0x1234_5678u64;
    HostSetup {
        config,
        seed,
        launch: None,
        delay,
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay,
        random: Box::new(move || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
            s
        }),
    }
}

fn run_pong_match(
    seed: u64,
    model: LinkModel,
    ticks: u32,
) -> (game::replay::GameReplay, game::replay::GameReplay) {
    let match_id = 0x1900_0001u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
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
    let pong_cfg = serde_json::to_value(PongConfig {
        p1: Controller::Human,
        p2: Controller::Human,
        ..PongConfig::default()
    })
    .unwrap();
    let script = InputScript::new(0x504F_4E47);

    let mut h = MatchHarness::new(seed, match_id);
    h.sim_mut().set_default_model(model);
    h.add_peer(
        Peer::<Pong>::host(
            make_setup(pong_cfg, 11, DelayPolicy::Fixed(2), Netplay::players(2, 2)),
            match_id,
            p1,
            &[(p1, 1), (p2, 1)],
        )
        .unwrap(),
    );
    h.add_peer(Peer::<Pong>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &members,
    ));
    h.set_script(p1, move |tick| vec![script.at(tick, 0)]);
    h.set_script(p2, move |tick| vec![script.at(tick, 1)]);
    h.run_until_confirmed(ticks, 120_000);

    // RN-12a test 22 clause: no Inputs datagram ever carries a tick before D = 2.
    for (_, _, raw) in h.sent_datagrams() {
        if let Ok((_, Datagram::Inputs(dg))) = decode_datagram(raw) {
            for run in &dg.runs {
                assert!(
                    run.first_tick >= 2,
                    "input datagram carried tick {} before D=2",
                    run.first_tick
                );
            }
        }
    }

    let r1 = h.record(p1).expect("p1 record");
    let r2 = h.record(p2).expect("p2 record");
    assert!(
        r1.hashes.len() >= ticks as usize && r2.hashes.len() >= ticks as usize,
        "both peers must confirm at least {ticks} ticks (got {} and {})",
        r1.hashes.len(),
        r2.hashes.len()
    );
    (r1, r2)
}

#[test]
fn two_peers_match_a_plain_session() {
    // Test 19 network model: 40 ms latency, 15 ms jitter, 2% loss, 1% reordering, 3600 ticks of Pong.
    let model = LinkModel {
        latency_ms: 40,
        jitter_ms: 15,
        loss_per_mille: 20,
        duplicate_per_mille: 0,
        reorder_per_mille: 10,
        bandwidth_bytes_per_ms: 0,
        mtu: 1200,
    };
    let (r1, r2) = run_pong_match(0x19_A1, model, 3600);
    let common = r1.hashes.len().min(r2.hashes.len());
    assert!(common >= 3600);
    assert_eq!(r1.inputs[..common], r2.inputs[..common]);
    assert_eq!(r1.hashes[..common], r2.hashes[..common]);
    assert_eq!(verify::<Pong>(&r1).unwrap(), None);
    assert_eq!(verify::<Pong>(&r2).unwrap(), None);

    // Plain Session::<Pong> on the same merged inputs matches every hash.
    let mut plain = Session::<Pong>::from_json(r1.config.clone(), r1.seed, u32::MAX).unwrap();
    for (tick, inp) in r1.inputs[..common].iter().enumerate() {
        let h = plain.step(inp);
        assert_eq!(
            h.to_hex(),
            r1.hashes[tick],
            "plain session differed at tick {tick}"
        );
    }

    // Determinism: identical seed and script yield byte-identical records.
    let (r1_again, _) = run_pong_match(0x19_A1, model, 300);
    assert_eq!(r1_again.inputs[..300], r1.inputs[..300]);
    assert_eq!(r1_again.hashes[..300], r1.hashes[..300]);

    // Also passes at 0 ms and at 150 ms with 10% loss (RN-12a done criterion).
    for (seed, m) in [
        (0x19_B2, LinkModel::default()),
        (
            0x19_C3,
            LinkModel {
                latency_ms: 150,
                jitter_ms: 10,
                loss_per_mille: 100,
                ..LinkModel::default()
            },
        ),
    ] {
        let (a, b) = run_pong_match(seed, m, 300);
        let c = a.hashes.len().min(b.hashes.len());
        assert!(c >= 300);
        assert_eq!(a.inputs[..c], b.inputs[..c]);
        assert_eq!(a.hashes[..c], b.hashes[..c]);
        assert_eq!(verify::<Pong>(&a).unwrap(), None);
    }
}

#[test]
fn four_peers_and_a_couch_pair_and_three_ticks_sample_three_times() {
    // Test 20 (RN-12a part): Counter with 3 peers owning slots {0}, {1, 2}, and {3}.
    let match_id = 0x2000_0001u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let p3 = PeerId(3);
    let members = vec![
        RoomMember {
            peer: p1,
            name: "p1".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
        RoomMember {
            peer: p2,
            name: "couch".into(),
            slots: 2,
            links: LinkCaps::RELAY_ONLY,
        },
        RoomMember {
            peer: p3,
            name: "p3".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
    ];

    let mut h = MatchHarness::new(0x20_A1, match_id);
    h.sim_mut().set_default_model(LinkModel {
        latency_ms: 25,
        jitter_ms: 5,
        loss_per_mille: 20,
        ..LinkModel::default()
    });
    h.add_peer(
        Peer::<Counter>::host(
            make_setup(
                json!(null),
                7,
                DelayPolicy::Fixed(2),
                Netplay::players(4, 4),
            ),
            match_id,
            p1,
            &[(p1, 1), (p2, 2), (p3, 1)],
        )
        .unwrap(),
    );
    h.add_peer(Peer::<Counter>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &members,
    ));
    h.add_peer(Peer::<Counter>::join(
        match_id,
        p1,
        p3,
        JoinRole::Start,
        &members,
    ));

    let script = InputScript::new(0xC00C_4001);
    h.set_script(p1, move |tick| vec![script.at(tick, 0)]);
    // Rule 11 mapping for couch pair owning slots {1, 2} from local players 0 and 1.
    h.set_script(p2, move |tick| {
        let mut raw = Inputs::default();
        raw.players[0] = PlayerInput {
            axis: [1, 0],
            buttons: ((tick % 4) + 1) as u16,
        };
        raw.players[1] = PlayerInput {
            axis: [0, -1],
            buttons: ((tick % 3) + 2) as u16,
        };
        let mapped = local_slots(&raw, 0b0110);
        vec![mapped[1].unwrap(), mapped[2].unwrap()]
    });
    h.set_script(p3, move |tick| vec![script.at(tick, 3)]);

    // Also verify a frame running 3 ticks samples 3 times (p1 at 50 ms frame period = 3 ticks per frame).
    h.set_due_ticks(p1, 3);
    h.set_frame_us(p1, 50_000);
    h.run_until_confirmed(200, 30_000);

    let r1 = h.record(p1).unwrap();
    let r2 = h.record(p2).unwrap();
    let r3 = h.record(p3).unwrap();
    let c = r1.hashes.len().min(r2.hashes.len()).min(r3.hashes.len());
    assert!(c >= 200);
    assert_eq!(r1.inputs[..c], r2.inputs[..c]);
    assert_eq!(r1.inputs[..c], r3.inputs[..c]);
    assert_eq!(r1.hashes[..c], r2.hashes[..c]);
    assert_eq!(r1.hashes[..c], r3.hashes[..c]);
    assert_eq!(verify::<Counter>(&r1).unwrap(), None);
    for inp in &r1.inputs[..c] {
        assert_eq!(inp.net.unwrap().present, 0b1111);
    }
    // Check that p1 ran frames with 3 ticks and sampled exactly once per tick run.
    assert_eq!(h.sample_count(p1), h.current_tick(p1) as u64);
    assert!(h.max_samples_in_one_frame(p1) >= 3);
}
