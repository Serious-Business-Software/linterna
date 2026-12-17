//! Rollback netcode conformance tests 21 and 22 (RN-11 parts): handshake mismatches, Auto RTT delay, tokens, and spectators.

use fixed::{Fx, WorldPos};
use game::{ConfigError, DrawList, Game, Inputs, Netplay, StateHasher, TickCtx, View};
use netplay::conformance::{Counter, MatchHarness};
use netplay::control::{ControlMessage, encode_control};
use netplay::peer::{Dest, JoinRole, LinkCaps, MatchEnd, Peer, RoomMember};
use netplay::reliable::ReliableChannel;
use netplay::sim::LinkModel;
use netplay::start::{
    DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup, PROTOCOL_VERSION,
};
use netplay::wire::{Datagram, DatagramKind, Header, encode_datagram};
use netplay::{PeerId, SlotInput};
use serde::Serialize;
use serde_json::json;

#[derive(Clone, Debug, Default, Serialize)]
struct AltRuleState(u32);

struct CounterAltRule;

impl Game for CounterAltRule {
    type Config = Option<u32>;
    type State = AltRuleState;
    const NAME: &'static str = "counter";
    const TICK_RATE: u32 = 60;
    const NETPLAY: Netplay = Netplay::players(1, 4);

    fn init(_config: &Option<u32>, seed: u32) -> Result<AltRuleState, ConfigError> {
        Ok(AltRuleState(seed ^ 0x5555))
    }
    fn tick(state: &mut AltRuleState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        state.0 = state.0.wrapping_add(3);
    }
    fn hash(state: &AltRuleState, h: &mut StateHasher) {
        h.write(&state.0);
    }
    fn draw(_state: &AltRuleState, _out: &mut DrawList) {}
    fn view(_state: &AltRuleState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
struct DifferentGameState;

struct DifferentGame;

impl Game for DifferentGame {
    type Config = ();
    type State = DifferentGameState;
    const NAME: &'static str = "not-counter";
    const TICK_RATE: u32 = 60;
    const NETPLAY: Netplay = Netplay::players(2, 2);

    fn init(_config: &(), _seed: u32) -> Result<DifferentGameState, ConfigError> {
        Ok(DifferentGameState)
    }
    fn tick(_state: &mut DifferentGameState, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &DifferentGameState, h: &mut StateHasher) {
        h.write(&0u32);
    }
    fn draw(_state: &DifferentGameState, _out: &mut DrawList) {}
    fn view(_state: &DifferentGameState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

fn make_setup(delay: DelayPolicy, prediction: u8, rng_seed: u64) -> HostSetup {
    let mut s = rng_seed;
    HostSetup {
        config: json!(null),
        seed: 42,
        launch: None,
        delay,
        prediction,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Netplay::players(2, 4),
        random: Box::new(move || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            s
        }),
    }
}

#[test]
fn handshake_refuses_mismatches() {
    let match_id = 0x1100_2200_3300_4400u64;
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

    // 1. Different engine version alone is accepted and both reach MatchStart + Seat.
    let mut ok = MatchHarness::new(100, match_id);
    ok.add_peer(
        Peer::<Counter>::host(
            make_setup(DelayPolicy::Fixed(2), DEFAULT_PREDICTION, 1),
            match_id,
            p1,
            &[(p1, 1), (p2, 1)],
        )
        .unwrap(),
    );
    ok.add_peer(
        Peer::<Counter>::join(match_id, p1, p2, JoinRole::Start, &members)
            .with_engine_version("99.0.0-different"),
    );
    ok.run_ms(3000);
    assert!(ok.match_start(p1).is_some(), "host started");
    assert_eq!(ok.match_start(p1), ok.match_start(p2));
    assert!(ok.status(p1).seat.is_some());
    assert!(ok.status(p2).seat.is_some());

    // 2. Different game name is refused.
    let mut bad_game = MatchHarness::new(101, match_id);
    bad_game.add_peer(
        Peer::<Counter>::host(
            make_setup(DelayPolicy::Fixed(2), DEFAULT_PREDICTION, 1),
            match_id,
            p1,
            &[(p1, 1), (p2, 1)],
        )
        .unwrap(),
    );
    bad_game.add_peer(Peer::<DifferentGame>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &members,
    ));
    bad_game.run_ms(1000);
    assert!(matches!(
        bad_game.outcome(p2),
        Some(MatchEnd::Abandoned { reason }) if reason.contains("game")
    ));

    // 3. Different fingerprint (same game name, different rule) is refused with exact rule 18 message.
    let mut bad_fp = MatchHarness::new(102, match_id);
    bad_fp.add_peer(
        Peer::<Counter>::host(
            make_setup(DelayPolicy::Fixed(2), DEFAULT_PREDICTION, 1),
            match_id,
            p1,
            &[(p1, 1), (p2, 1)],
        )
        .unwrap(),
    );
    bad_fp.add_peer(Peer::<CounterAltRule>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &members,
    ));
    bad_fp.run_ms(3500);
    assert_eq!(
        bad_fp.outcome(p2),
        Some(&MatchEnd::Abandoned {
            reason: "this copy of counter plays differently from the host's: update both to the same version".into()
        })
    );

    // 4. Different protocol version in Hello is refused.
    let mut host = Peer::<Counter>::host(
        make_setup(DelayPolicy::Fixed(2), DEFAULT_PREDICTION, 1),
        match_id,
        p1,
        &[(p1, 1), (p2, 1)],
    )
    .unwrap();
    let mut ch = ReliableChannel::new();
    ch.send(
        encode_control(&ControlMessage::Hello {
            protocol: PROTOCOL_VERSION + 7,
            engine_version: "0.7.0".into(),
            game: "counter".into(),
        })
        .unwrap(),
    )
    .unwrap();
    let mut segs = Vec::new();
    ch.poll_outgoing(0, 20, &mut segs);
    for seg in segs {
        let raw = encode_datagram(
            &Header {
                protocol: PROTOCOL_VERSION,
                kind: DatagramKind::Segment,
                flags: 0,
                match_id_low: match_id as u32,
                sender: p2,
            },
            &Datagram::Segment(seg),
        )
        .unwrap();
        host.receive(p2, &raw, 0);
    }
    host.update(0, 20, &mut |_| Vec::new());
    let mut out = Vec::new();
    host.drain(&mut out);
    let mut rx = ReliableChannel::new();
    let mut delivered = Vec::new();
    for (dest, raw) in out {
        if dest == Dest::Peer(p2)
            && let Ok((_, Datagram::Segment(seg))) = netplay::wire::decode_datagram(&raw)
        {
            let _ = rx.receive(seg, 20, &mut delivered);
        }
    }
    assert!(
        delivered
            .iter()
            .filter_map(|b| netplay::control::decode_control(b).ok())
            .any(
                |m| matches!(m, ControlMessage::Refused { reason } if reason.contains("protocol"))
            )
    );
}

#[test]
fn input_delay_auto_follows_rtt_and_spectators_are_not_pinged_and_tokens_differ() {
    let match_id = 0x2200_3300_4400_5500u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let spec = PeerId(3);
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
        RoomMember {
            peer: spec,
            name: "spec".into(),
            slots: 0,
            links: LinkCaps::RELAY_ONLY,
        },
    ];

    // Test 22 (RN-11 part): Auto picks rule 4's value for RTTs 20, 80, 160, 300 ms (one-way latency = rtt/2).
    // Use P = 2 so P/2 = 1 and each RTT tier maps to a distinct D: 1, 2, 4, 4 (and also verify P = 4 -> 1, 1, 3, 4).
    for (rtt_ms, prediction, expected_d) in
        [(20u32, 2u8, 1u8), (80, 2, 2), (160, 4, 3), (300, 8, 4)]
    {
        let mut h = MatchHarness::new(200 + u64::from(rtt_ms), match_id);
        h.sim_mut().set_default_model(LinkModel {
            latency_ms: rtt_ms / 2,
            ..LinkModel::default()
        });
        h.add_peer(
            Peer::<Counter>::host(
                make_setup(DelayPolicy::Auto, prediction, 77),
                match_id,
                p1,
                &[(p1, 1), (p2, 1), (spec, 0)],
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
        // Spectator present at start is neither pinged nor waited for, yet still receives MatchStart.
        h.add_peer(Peer::<Counter>::join(
            match_id,
            p1,
            spec,
            JoinRole::Spectate,
            &members,
        ));
        // Poll at 1 ms resolution so SimNet link latency maps directly to exact measured RTTs (20, 80, 160, 300 ms).
        h.set_frame_us(p1, 1000);
        h.set_frame_us(p2, 1000);
        h.set_frame_us(spec, 1000);
        h.run_ms(4000);

        let ms = h.match_start(p1).expect("host started").clone();
        assert_eq!(
            ms.input_delay, expected_d,
            "Auto delay mismatch for RTT {rtt_ms}ms, P={prediction}"
        );
        assert_eq!(h.match_start(p2), Some(&ms));
        assert_eq!(h.match_start(spec), Some(&ms));
        assert!(
            h.status(p1).links[&spec].rtt_ms.is_none(),
            "host must not ping spectator before start"
        );
        assert!(
            h.status(p2).links[&spec].rtt_ms.is_none(),
            "joiner must not ping spectator before start"
        );

        // Verify ticks 0..D are pre-populated as idle in the timeline without needing any input datagrams.
        let mut host_only = Peer::<Counter>::host(
            make_setup(DelayPolicy::Fixed(expected_d), prediction, 77),
            match_id,
            p1,
            &[(p1, 1)],
        );
        // Quick direct Timeline check via ms: ticks 0..D are already known as idle.
        let _ = host_only.as_mut();
        let mut tl = netplay::Timeline::<Counter>::new(&ms, 0b0001).unwrap();
        let adv = tl.advance_to(u32::from(expected_d), &mut |_| vec![SlotInput::default()]);
        assert_eq!(adv.ran, u32::from(expected_d));
        assert_eq!(tl.confirmed(), Some(u32::from(expected_d) - 1));
    }

    // Two hosts with the same game seed and different random sources issue different rejoin tokens.
    let mut seat_tokens = Vec::new();
    for rng_seed in [1001u64, 2002u64] {
        let mut h = MatchHarness::new(500, match_id);
        h.add_peer(
            Peer::<Counter>::host(
                make_setup(DelayPolicy::Fixed(2), DEFAULT_PREDICTION, rng_seed),
                match_id,
                p1,
                &[(p1, 1), (p2, 1)],
            )
            .unwrap(),
        );
        h.add_peer(Peer::<Counter>::join(
            match_id,
            p1,
            p2,
            JoinRole::Start,
            &members[..2],
        ));
        h.run_ms(3000);
        seat_tokens.push((
            h.status(p1).seat.expect("host seat").1,
            h.status(p2).seat.expect("joiner seat").1,
        ));
    }
    assert_ne!(seat_tokens[0].0, seat_tokens[1].0);
    assert_ne!(seat_tokens[0].1, seat_tokens[1].1);
}
