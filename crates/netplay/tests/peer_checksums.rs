//! RN-14-2: periodic Checksum agreement, mismatch detection, RecordDigest checking, and Peer::resumed.

use game::{Game, Netplay};
use netplay::conformance::{Counter, CounterDrift, MatchHarness};
use netplay::peer::{JoinRole, LinkCaps, MatchEnd, Peer, RoomMember};
use netplay::start::{
    DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup, PROTOCOL_VERSION,
};
use netplay::{MatchStart, PeerId, Roster, fingerprint};
use serde_json::json;

fn setup(checksum_every: u16) -> HostSetup {
    let mut s = 0x1420u64;
    HostSetup {
        config: json!(null),
        seed: 20,
        launch: None,
        delay: DelayPolicy::Fixed(2),
        prediction: DEFAULT_PREDICTION,
        checksum_every,
        netplay: Netplay::players(2, 4),
        random: Box::new(move || {
            s = s.wrapping_add(1);
            s
        }),
    }
}

#[test]
fn periodic_checksums_agree_and_detect_drift_and_resumed_peer_works() {
    let match_id = 0x1420_0001u64;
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

    // Honest match agrees on checksums every 30 ticks without desync.
    let mut ok = MatchHarness::new(142, match_id);
    ok.add_peer(
        Peer::<Counter>::host(
            setup(DEFAULT_CHECKSUM_EVERY),
            match_id,
            p1,
            &[(p1, 1), (p2, 1)],
        )
        .unwrap(),
    );
    ok.add_peer(Peer::<Counter>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &members,
    ));
    ok.run_until_confirmed(95, 8000);
    assert!(ok.outcome(p1).is_none());
    assert!(ok.outcome(p2).is_none());

    // Resumed peer pair starts cleanly at tick 10_000 and detects CounterDrift at 10_050 on checksum tick 10_050.
    let roster = Roster::start(p1, &[(p1, 1), (p2, 1)]).unwrap();
    let cfg = json!(10_050u32);
    let fp = fingerprint::<Counter>(cfg.clone(), 20, None).unwrap();
    let ms = MatchStart {
        match_id: 0x1420_0002,
        game: Counter::NAME.into(),
        config: cfg,
        seed: 20,
        launch: None,
        roster,
        input_delay: 2,
        prediction: DEFAULT_PREDICTION,
        checksum_every: 30,
        fingerprint: fp,
        protocol: PROTOCOL_VERSION,
    };
    let s1 = Counter::init(&Some(10_050), 20).unwrap();
    let s2 = CounterDrift::init(&Some(10_050), 20).unwrap();
    let mut h = MatchHarness::new(1422, ms.match_id);
    h.add_peer(Peer::<Counter>::resumed(ms.clone(), p1, 10_020, s1).unwrap());
    h.add_peer(Peer::<CounterDrift>::resumed(ms, p2, 10_020, s2).unwrap());
    h.run_ms(4000);
    assert!(matches!(
        h.outcome(p1),
        Some(MatchEnd::Desync { tick: 10_050, .. })
    ));
    assert!(matches!(
        h.outcome(p2),
        Some(MatchEnd::Desync { tick: 10_050, .. })
    ));
}
