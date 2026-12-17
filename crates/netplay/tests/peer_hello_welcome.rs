//! RN-11-3: Hello/Welcome/Refused exchange, fingerprint computation, and rule 36 role checks.

use fixed::{Fx, WorldPos};
use game::{ConfigError, DrawList, Game, Inputs, Netplay, StateHasher, TickCtx, View};
use netplay::PeerId;
use netplay::conformance::Counter;
use netplay::control::{ControlMessage, encode_control};
use netplay::peer::{Dest, JoinRole, LinkCaps, MatchEnd, Peer, RoomMember};
use netplay::reliable::ReliableChannel;
use netplay::start::{
    DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup, PROTOCOL_VERSION,
};
use netplay::wire::{Datagram, DatagramKind, Header, encode_datagram};
use serde::Serialize;
use serde_json::json;

fn host_setup() -> HostSetup {
    let mut seq = 1u64;
    HostSetup {
        config: json!(null),
        seed: 7,
        launch: None,
        delay: DelayPolicy::Fixed(2),
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Netplay::players(2, 4),
        random: Box::new(move || {
            seq += 1;
            seq
        }),
    }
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
struct OtherState;

struct OtherGame;

impl Game for OtherGame {
    type Config = ();
    type State = OtherState;
    const NAME: &'static str = "other-game";
    const TICK_RATE: u32 = 60;
    const NETPLAY: Netplay = Netplay::players(2, 2);

    fn init(_config: &(), _seed: u32) -> Result<OtherState, ConfigError> {
        Ok(OtherState)
    }
    fn tick(_state: &mut OtherState, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &OtherState, h: &mut StateHasher) {
        h.write(&1u32);
    }
    fn draw(_state: &OtherState, _out: &mut DrawList) {}
    fn view(_state: &OtherState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

#[test]
fn hello_welcome_refuses_mismatches_and_computes_matching_fingerprint() {
    let match_id = 0xCAFE_0001u64;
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

    // Valid Hello with different engine version is accepted and Welcome computes matching fingerprint.
    let mut host = Peer::<Counter>::host(
        host_setup(),
        match_id,
        host_id,
        &[(host_id, 1), (join_id, 1)],
    )
    .unwrap();
    let mut joiner = Peer::<Counter>::join(match_id, host_id, join_id, JoinRole::Start, &members)
        .with_engine_version("9.9.9-other");
    for step in 0..8 {
        pump(&mut host, &mut joiner, step * 20);
    }
    assert!(joiner.outcome().is_none());
    assert_eq!(joiner.local_fingerprint(), host.local_fingerprint());
    assert!(joiner.local_fingerprint().is_some());

    // Wrong game name is refused with Refused -> Abandoned.
    let mut host2 = Peer::<Counter>::host(
        host_setup(),
        match_id,
        host_id,
        &[(host_id, 1), (join_id, 1)],
    )
    .unwrap();
    let mut wrong_game =
        Peer::<OtherGame>::join(match_id, host_id, join_id, JoinRole::Start, &members);
    for step in 0..8 {
        pump(&mut host2, &mut wrong_game, step * 20);
    }
    assert!(matches!(
        wrong_game.outcome(),
        Some(MatchEnd::Abandoned { reason }) if reason.contains("game")
    ));

    // Spoofed header sender is dropped and counted against transport's PeerId (rule 36a).
    let spoofed = encode_datagram(
        &Header {
            protocol: PROTOCOL_VERSION,
            kind: DatagramKind::Ping,
            flags: 0,
            match_id_low: match_id as u32,
            sender: host_id, // claims to be host, arrived from join_id!
        },
        &Datagram::Ping { stamp: 1 },
    )
    .unwrap();
    host.receive(join_id, &spoofed, 200);
    assert_eq!(host.status().links[&join_id].hostile_dropped, 1);

    // Non-host sending Refused (HostOnly) is dropped and counted (rule 36).
    let mut ch = ReliableChannel::new();
    ch.send(
        encode_control(&ControlMessage::Refused {
            reason: "forged".into(),
        })
        .unwrap(),
    )
    .unwrap();
    let mut segs = Vec::new();
    ch.poll_outgoing(200, 20, &mut segs);
    for seg in segs {
        let raw = encode_datagram(
            &Header {
                protocol: PROTOCOL_VERSION,
                kind: DatagramKind::Segment,
                flags: 0,
                match_id_low: match_id as u32,
                sender: PeerId(3),
            },
            &Datagram::Segment(seg),
        )
        .unwrap();
        joiner.receive(PeerId(3), &raw, 200);
    }
    assert!(
        joiner.outcome().is_none(),
        "non-host Refused must be ignored"
    );
    assert_eq!(joiner.status().links[&PeerId(3)].hostile_dropped, 1);
}
