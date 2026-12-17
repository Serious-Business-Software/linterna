//! RN-11-1: Peer seam types, host validation, online_config, and joiner Hello emission.

use game::{Game, Netplay};
use netplay::conformance::Counter;
use netplay::control::{ControlMessage, decode_control};
use netplay::peer::{Dest, JoinRole, LinkCaps, MatchEnd, Peer, Role, RoomMember};
use netplay::reliable::ReliableChannel;
use netplay::start::{
    DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup, PROTOCOL_VERSION,
};
use netplay::wire::{Datagram, decode_datagram};
use netplay::{LinkEvent, NetError, PeerId};
use pong::{Controller, Pong, PongConfig};
use serde_json::json;

fn host_setup(config: serde_json::Value, netplay: Netplay) -> HostSetup {
    let mut seq = 100u64;
    HostSetup {
        config,
        seed: 7,
        launch: None,
        delay: DelayPolicy::Fixed(2),
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay,
        random: Box::new(move || {
            seq += 1;
            seq
        }),
    }
}

#[test]
fn peer_host_validation_and_join_emits_hello() {
    let match_id = 0x1122_3344_5566_7788u64;
    let host_id = PeerId(1);
    let join_id = PeerId(2);

    // D=0, P=0 is refused at Peer::host (rule 2).
    let mut bad = host_setup(json!(null), Counter::NETPLAY);
    bad.delay = DelayPolicy::Fixed(0);
    bad.prediction = 0;
    assert!(matches!(
        Peer::<Counter>::host(bad, match_id, host_id, &[(host_id, 1), (join_id, 1)]),
        Err(NetError::Config(_))
    ));

    // Netplay::OFF is refused.
    assert!(matches!(
        Peer::<Counter>::host(
            host_setup(json!(null), Netplay::OFF),
            match_id,
            host_id,
            &[(host_id, 1)]
        ),
        Err(NetError::Config(_))
    ));

    // Too few slots for min_players is refused.
    assert!(matches!(
        Peer::<Counter>::host(
            host_setup(json!(null), Netplay::players(2, 4)),
            match_id,
            host_id,
            &[(host_id, 1)]
        ),
        Err(NetError::Config(_))
    ));

    // LinkCaps union & common direct detection.
    assert!(!LinkCaps::RELAY_ONLY.has_common_direct(LinkCaps::UDP_LAN));
    assert!(!LinkCaps::WEBRTC.has_common_direct(LinkCaps::UDP_LAN));
    assert!(
        LinkCaps::WEBRTC
            .union(LinkCaps::UDP_LAN)
            .has_common_direct(LinkCaps::UDP_LAN)
    );

    // Peer::host succeeds with valid Pong config and explicit netplay limits.
    let pong_cfg = serde_json::to_value(PongConfig {
        p1: Controller::Human,
        p2: Controller::Human,
        ..PongConfig::default()
    })
    .unwrap();
    let mut host = Peer::<Pong>::host(
        host_setup(pong_cfg, Netplay::players(2, 2)),
        match_id,
        host_id,
        &[(host_id, 1), (join_id, 1)],
    )
    .unwrap();
    assert_eq!(host.me(), host_id);
    assert_eq!(host.host_id(), host_id);
    assert_eq!(host.status().links[&join_id].role, Role::Player);
    host.lobby_lost();
    assert!(host.status().lobby_lost);
    host.link(LinkEvent::Down(join_id), 10);
    assert!(!host.status().links[&join_id].connected);

    // Peer::join queues a valid Hello with the configured engine version.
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
    let mut joiner = Peer::<Counter>::join(match_id, host_id, join_id, JoinRole::Start, &members)
        .with_engine_version("9.9.9-test");
    let mut out = Vec::new();
    joiner.update(0, 0, &mut |_| Vec::new());
    joiner.drain(&mut out);
    assert!(!out.is_empty());

    let mut rx = ReliableChannel::new();
    let mut delivered = Vec::new();
    for (dest, raw) in out {
        assert_eq!(dest, Dest::Peer(host_id));
        let (hdr, Datagram::Segment(seg)) = decode_datagram(&raw).unwrap() else {
            panic!("expected Segment");
        };
        assert_eq!(hdr.match_id_low, match_id as u32);
        assert_eq!(hdr.sender, join_id);
        rx.receive(seg, 0, &mut delivered).unwrap();
    }
    let decoded: Vec<ControlMessage> = delivered
        .iter()
        .map(|b| decode_control(b).unwrap())
        .collect();
    assert_eq!(
        decoded,
        vec![ControlMessage::Hello {
            protocol: PROTOCOL_VERSION,
            engine_version: "9.9.9-test".into(),
            game: Counter::NAME.into(),
        }]
    );

    joiner.leave(10);
    assert_eq!(joiner.outcome(), Some(&MatchEnd::Left));
}
