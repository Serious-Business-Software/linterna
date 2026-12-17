//! RN-11-3: Hello/Welcome/Refused/Ready/MatchStart/Seat handshake, Auto delay formula, and rejoin tokens.

use fixed::{Fx, WorldPos};
use game::{ConfigError, DrawList, Game, Inputs, Netplay, StateHasher, TickCtx, View};
use netplay::conformance::Counter;
use netplay::control::{ControlMessage, encode_control};
use netplay::peer::{Dest, JoinRole, LinkCaps, MatchEnd, Peer, RoomMember, START_READY_TIMEOUT_MS};
use netplay::reliable::ReliableChannel;
use netplay::start::{
    DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup, PROTOCOL_VERSION,
};
use netplay::wire::{Datagram, DatagramKind, Header, encode_datagram};
use netplay::{PeerId, fingerprint};
use serde::Serialize;
use serde_json::json;

fn host_setup(seed: u32, delay: DelayPolicy, prediction: u8, rng_seed: u64) -> HostSetup {
    let mut state = rng_seed;
    HostSetup {
        config: json!(null),
        seed,
        launch: None,
        delay,
        prediction,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Netplay::players(2, 4),
        random: Box::new(move || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            state
        }),
    }
}

fn send_ctrl_raw(
    ch: &mut ReliableChannel,
    from: PeerId,
    match_id: u64,
    msg: &ControlMessage,
    now_ms: u64,
) -> Vec<Vec<u8>> {
    ch.send(encode_control(msg).unwrap()).unwrap();
    let mut segs = Vec::new();
    ch.poll_outgoing(now_ms, 20, &mut segs);
    segs.into_iter()
        .map(|s| {
            let hdr = Header {
                protocol: PROTOCOL_VERSION,
                kind: DatagramKind::Segment,
                flags: 0,
                match_id_low: match_id as u32,
                sender: from,
            };
            encode_datagram(&hdr, &Datagram::Segment(s)).unwrap()
        })
        .collect()
}

fn pump<G1: Game, G2: Game>(a: &mut Peer<G1>, b: &mut Peer<G2>, now_ms: u64) {
    let mut out_a = Vec::new();
    let mut out_b = Vec::new();
    a.update(0, now_ms, &mut |_| Vec::new());
    b.update(0, now_ms, &mut |_| Vec::new());
    a.drain(&mut out_a);
    b.drain(&mut out_b);
    for (dest, bytes) in out_a {
        if dest == Dest::Peer(b.me()) {
            b.receive(a.me(), &bytes, now_ms);
        }
    }
    for (dest, bytes) in out_b {
        if dest == Dest::Peer(a.me()) {
            a.receive(b.me(), &bytes, now_ms);
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
struct BadRuleState(u32);

struct CounterBadRule;

impl Game for CounterBadRule {
    type Config = Option<u32>;
    type State = BadRuleState;
    const NAME: &'static str = "counter";
    const TICK_RATE: u32 = 60;
    const NETPLAY: Netplay = Netplay::players(1, 4);

    fn init(_config: &Option<u32>, seed: u32) -> Result<BadRuleState, ConfigError> {
        Ok(BadRuleState(seed.wrapping_add(999)))
    }
    fn tick(state: &mut BadRuleState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        state.0 = state.0.wrapping_add(7);
    }
    fn hash(state: &BadRuleState, h: &mut StateHasher) {
        h.write(&state.0);
    }
    fn draw(_state: &BadRuleState, _out: &mut DrawList) {}
    fn view(_state: &BadRuleState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

#[test]
fn handshake_completes_checks_fingerprint_computes_auto_delay_and_issues_unique_tokens() {
    // Rule 4 integer Auto delay formula: clamp(ceil(max_rtt_ms * TICK_RATE / 2000) - P / 2, 1, 4).
    assert_eq!(Peer::<Counter>::auto_input_delay(20, 60, 4), 1);
    assert_eq!(Peer::<Counter>::auto_input_delay(80, 60, 4), 1);
    assert_eq!(Peer::<Counter>::auto_input_delay(160, 60, 4), 3);
    assert_eq!(Peer::<Counter>::auto_input_delay(300, 60, 4), 4);
    assert_eq!(Peer::<Counter>::auto_input_delay(80, 60, 2), 2);

    let match_id = 0xDEAD_BEEF_1234_5678u64;
    let host_id = PeerId(1);
    let join_id = PeerId(2);
    let members = vec![
        RoomMember {
            peer: host_id,
            name: "host".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
        RoomMember {
            peer: join_id,
            name: "join".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
    ];

    // Fingerprint mismatch is refused with rule 18's exact message.
    let mut host_fp = Peer::<Counter>::host(
        host_setup(7, DelayPolicy::Fixed(2), DEFAULT_PREDICTION, 1),
        match_id,
        host_id,
        &[(host_id, 1), (join_id, 1)],
    )
    .unwrap();
    let mut bad_join =
        Peer::<CounterBadRule>::join(match_id, host_id, join_id, JoinRole::Start, &members);
    let bad_fp = fingerprint::<CounterBadRule>(json!(null), 7, None).unwrap();
    // Exchange Hello/Welcome, then send Ready with mismatched fingerprint.
    for step in 0..6 {
        pump(&mut host_fp, &mut bad_join, step * 20);
    }
    let mut ch = ReliableChannel::new();
    for raw in send_ctrl_raw(
        &mut ch,
        join_id,
        match_id,
        &ControlMessage::Ready {
            fingerprint: bad_fp,
            rtt_ms: vec![(host_id, 40)],
        },
        120,
    ) {
        // Send Ready via host's own sequence (or check via host_fp directly with fresh host).
        let _ = raw;
    }
    // Drive a fresh host with a raw Hello + Ready carrying the wrong fingerprint.
    let mut host_check = Peer::<Counter>::host(
        host_setup(7, DelayPolicy::Fixed(2), DEFAULT_PREDICTION, 2),
        match_id,
        host_id,
        &[(host_id, 1), (join_id, 1)],
    )
    .unwrap();
    let mut jch = ReliableChannel::new();
    for raw in send_ctrl_raw(
        &mut jch,
        join_id,
        match_id,
        &ControlMessage::Hello {
            protocol: PROTOCOL_VERSION,
            engine_version: "0.9.0-different".into(),
            game: "counter".into(),
        },
        0,
    ) {
        host_check.receive(join_id, &raw, 0);
    }
    for raw in send_ctrl_raw(
        &mut jch,
        join_id,
        match_id,
        &ControlMessage::Ready {
            fingerprint: bad_fp,
            rtt_ms: vec![(host_id, 20)],
        },
        10,
    ) {
        host_check.receive(join_id, &raw, 10);
    }
    let mut out = Vec::new();
    host_check.update(0, 20, &mut |_| Vec::new());
    host_check.drain(&mut out);
    let mut rx = ReliableChannel::new();
    let mut delivered = Vec::new();
    for (dest, raw) in out {
        if dest == Dest::Peer(join_id)
            && let Ok((_, Datagram::Segment(seg))) = netplay::wire::decode_datagram(&raw)
        {
            let _ = rx.receive(seg, 20, &mut delivered);
        }
    }
    let msgs: Vec<ControlMessage> = delivered
        .iter()
        .filter_map(|b| netplay::control::decode_control(b).ok())
        .collect();
    assert!(
        msgs.iter().any(|m| matches!(
            m,
            ControlMessage::Refused { reason }
                if reason == "this copy of counter plays differently from the host's: update both to the same version"
        )),
        "expected exact rule 18 refusal message, got {msgs:?}"
    );

    // Two hosts with the same game seed and different random sources issue different rejoin tokens.
    let good_fp = fingerprint::<Counter>(json!(null), 7, None).unwrap();
    let mut tokens = Vec::new();
    for rng_seed in [11u64, 22u64] {
        let mut h = Peer::<Counter>::host(
            host_setup(7, DelayPolicy::Auto, 4, rng_seed),
            match_id,
            host_id,
            &[(host_id, 1), (join_id, 1)],
        )
        .unwrap();
        let mut c = ReliableChannel::new();
        for raw in send_ctrl_raw(
            &mut c,
            join_id,
            match_id,
            &ControlMessage::Hello {
                protocol: PROTOCOL_VERSION,
                engine_version: "1.2.3".into(),
                game: "counter".into(),
            },
            0,
        ) {
            h.receive(join_id, &raw, 0);
        }
        for raw in send_ctrl_raw(
            &mut c,
            join_id,
            match_id,
            &ControlMessage::Ready {
                fingerprint: good_fp,
                rtt_ms: vec![(host_id, 160)],
            },
            10,
        ) {
            h.receive(join_id, &raw, 10);
        }
        h.update(0, 20, &mut |_| Vec::new());
        let ms = h.match_start().expect("match started");
        assert_eq!(ms.input_delay, 3, "Auto delay for 160ms RTT with P=4 is 3");
        tokens.push(h.status().seat.expect("host seat token").1);
    }
    assert_ne!(
        tokens[0], tokens[1],
        "different random sources must produce different tokens"
    );

    // Ready timeout (10s) with fewer than min_players fails with rule 18's message.
    let mut timeout_host = Peer::<Counter>::host(
        host_setup(7, DelayPolicy::Fixed(2), DEFAULT_PREDICTION, 3),
        match_id,
        host_id,
        &[(host_id, 1), (join_id, 1)],
    )
    .unwrap();
    timeout_host.update(0, 0, &mut |_| Vec::new());
    timeout_host.update(0, START_READY_TIMEOUT_MS - 1, &mut |_| Vec::new());
    assert!(timeout_host.outcome().is_none());
    timeout_host.update(0, START_READY_TIMEOUT_MS, &mut |_| Vec::new());
    assert_eq!(
        timeout_host.outcome(),
        Some(&MatchEnd::Abandoned {
            reason: "Not enough players ready".into()
        })
    );
}
