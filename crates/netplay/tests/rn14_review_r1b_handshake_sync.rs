//! Regression tests for RN-14 R1b: handshake edge cases, Auto delay pair fallback, online_config,
//! 10s Ready timeout demotion, 120 Hz stall waiting, 3-peer time sync, and echo deduplication.

use game::{ConfigError, DrawList, Game, Inputs, Netplay, StateHasher, TickCtx, View};
use netplay::conformance::{Counter, MatchHarness};
use netplay::control::{ControlMessage, encode_control};
use netplay::peer::{Dest, JoinRole, LinkCaps, Peer, Role, RoomMember, START_READY_TIMEOUT_MS};
use netplay::reliable::ReliableChannel;
use netplay::sim::LinkModel;
use netplay::start::{
    DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup, PROTOCOL_VERSION,
};
use netplay::wire::{
    Datagram, DatagramKind, Header, InputsDatagram, PingEcho, decode_datagram, encode_datagram,
};
use netplay::{MatchStart, PeerId, Roster, SlotInput, fingerprint};
use serde_json::json;

struct OnlineCfgGame;

impl Game for OnlineCfgGame {
    type Config = String;
    type State = <Counter as Game>::State;
    const NAME: &'static str = "online-cfg-game";
    const TICK_RATE: u32 = Counter::TICK_RATE;
    const NETPLAY: Netplay = Netplay::players(2, 4);

    fn online_config(_config: Self::Config) -> Self::Config {
        "forced-online".into()
    }

    fn init(config: &Self::Config, seed: u32) -> Result<Self::State, ConfigError> {
        let salt = if config == "forced-online" { 77 } else { 0 };
        Counter::init(&None, seed.wrapping_add(salt))
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        Counter::tick(state, inputs, ctx);
    }

    fn hash(state: &Self::State, hasher: &mut StateHasher) {
        Counter::hash(state, hasher);
    }

    fn draw(state: &Self::State, out: &mut DrawList) {
        Counter::draw(state, out);
    }

    fn view(state: &Self::State) -> View {
        Counter::view(state)
    }
}

fn setup(delay: DelayPolicy, min_p: u8, max_p: u8) -> HostSetup {
    let mut s = 0xB100_0001u64;
    HostSetup {
        config: json!(null),
        seed: 202,
        launch: None,
        delay,
        prediction: 4,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Netplay::players(min_p, max_p),
        random: Box::new(move || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
            s
        }),
    }
}

fn send_ctrl(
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

#[test]
fn online_config_transform_is_applied_by_host_and_delivered_to_joiner() {
    let match_id = 0xBB01_0001u64;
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
    let hs = HostSetup {
        config: json!("local-only"),
        seed: 11,
        launch: None,
        delay: DelayPolicy::Fixed(2),
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Netplay::players(2, 4),
        random: Box::new(|| 99),
    };
    let mut h = MatchHarness::new(11, match_id);
    h.add_peer(Peer::<OnlineCfgGame>::host(hs, match_id, p1, &[(p1, 1), (p2, 1)]).unwrap());
    h.add_peer(Peer::<OnlineCfgGame>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &members,
    ));
    h.run_until_confirmed(15, 5000);
    assert_eq!(
        h.match_start(p1).unwrap().config,
        json!("forced-online"),
        "host must apply Game::online_config"
    );
    assert_eq!(
        h.match_start(p2).unwrap().config,
        json!("forced-online"),
        "joiner must receive transformed online_config"
    );
}

#[test]
fn auto_delay_uses_non_host_bottleneck_and_falls_back_to_default_for_unmeasured_pairs() {
    // Part A: 3-peer match where p1<->p2 and p1<->p3 are 20ms RTT, but p2<->p3 is 160ms RTT.
    let match_id = 0xBB01_0002u64;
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
            name: "p2".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
        RoomMember {
            peer: p3,
            name: "p3".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
    ];
    let mut h = MatchHarness::new(12, match_id);
    h.sim_mut().set_default_model(LinkModel {
        latency_ms: 10, // 20ms RTT to/from host
        ..LinkModel::default()
    });
    h.sim_mut().set_link_model(
        p2,
        p3,
        LinkModel {
            latency_ms: 80, // 160ms RTT between non-host peers!
            ..LinkModel::default()
        },
    );
    h.sim_mut().set_link_model(
        p3,
        p2,
        LinkModel {
            latency_ms: 80,
            ..LinkModel::default()
        },
    );
    h.add_peer(
        Peer::<Counter>::host(
            setup(DelayPolicy::Auto, 3, 4),
            match_id,
            p1,
            &[(p1, 1), (p2, 1), (p3, 1)],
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
    for p in [p1, p2, p3] {
        h.set_frame_us(p, 1000);
    }
    h.run_ms(4000);
    let ms = h.match_start(p1).expect("3-peer match started");
    assert_eq!(
        ms.input_delay, 3,
        "Auto delay must pick bottleneck non-host pair p2<->p3 (160ms -> delay 3)"
    );

    // Part B: Unmeasured pair falls back to READY_DEFAULT_RTT_MS (300ms -> delay 4 with P=4).
    let match_id_b = 0xBB01_0003u64;
    let mut host = Peer::<Counter>::host(
        setup(DelayPolicy::Auto, 2, 4),
        match_id_b,
        p1,
        &[(p1, 1), (p2, 1)],
    )
    .unwrap();
    let fp = host.local_fingerprint().unwrap();
    let mut ch = ReliableChannel::new();
    for raw in send_ctrl(
        &mut ch,
        p2,
        match_id_b,
        &ControlMessage::Hello {
            protocol: PROTOCOL_VERSION,
            engine_version: "1.0".into(),
            game: Counter::NAME.into(),
        },
        0,
    ) {
        host.receive(p2, &raw, 0);
    }
    // p2 sends Ready with empty rtt_ms and host never measured p2 either -> must use 300ms default!
    for raw in send_ctrl(
        &mut ch,
        p2,
        match_id_b,
        &ControlMessage::Ready {
            fingerprint: fp,
            rtt_ms: Vec::new(),
        },
        10,
    ) {
        host.receive(p2, &raw, 10);
    }
    host.update(0, 20, &mut |_| Vec::new());
    let ms_b = host.match_start().expect("match started");
    assert_eq!(
        ms_b.input_delay, 4,
        "unmeasured pair must fall back to READY_DEFAULT_RTT_MS (300ms -> delay 4)"
    );
}

#[test]
fn ready_timeout_demotes_slow_peer_to_watcher_emits_role_change_and_sends_match_start() {
    let match_id = 0xBB01_0004u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let p3 = PeerId(3);
    let mut host = Peer::<Counter>::host(
        setup(DelayPolicy::Fixed(2), 2, 4),
        match_id,
        p1,
        &[(p1, 1), (p2, 1), (p3, 1)],
    )
    .unwrap();
    let fp = host.local_fingerprint().unwrap();
    let mut c2 = ReliableChannel::new();
    let mut c3 = ReliableChannel::new();

    // Both p2 and p3 send Hello; only p2 sends Ready.
    for raw in send_ctrl(
        &mut c2,
        p2,
        match_id,
        &ControlMessage::Hello {
            protocol: PROTOCOL_VERSION,
            engine_version: "1.0".into(),
            game: Counter::NAME.into(),
        },
        0,
    ) {
        host.receive(p2, &raw, 0);
    }
    for raw in send_ctrl(
        &mut c3,
        p3,
        match_id,
        &ControlMessage::Hello {
            protocol: PROTOCOL_VERSION,
            engine_version: "1.0".into(),
            game: Counter::NAME.into(),
        },
        0,
    ) {
        host.receive(p3, &raw, 0);
    }
    for raw in send_ctrl(
        &mut c2,
        p2,
        match_id,
        &ControlMessage::Ready {
            fingerprint: fp,
            rtt_ms: vec![(p1, 20)],
        },
        10,
    ) {
        host.receive(p2, &raw, 10);
    }

    host.update(0, 10, &mut |_| Vec::new());
    assert!(host.match_start().is_none());
    let mut discard = Vec::new();
    host.drain(&mut discard);

    // Hit 10s START_READY_TIMEOUT_MS -> host starts with [p1, p2], demotes p3 to Watcher.
    let upd = host.update(0, 10 + START_READY_TIMEOUT_MS, &mut |_| Vec::new());
    assert!(host.match_start().is_some());
    assert_eq!(host.status().links[&p3].role, Role::Watcher);
    assert!(
        upd.roles.contains(&(p3, Role::Watcher)),
        "host Update::roles must report demotion of slow peer p3 to Watcher, got {:?}",
        upd.roles
    );
    // Verify p3 still receives MatchStart from host.
    let mut out = Vec::new();
    host.drain(&mut out);
    assert!(
        out.iter().any(|(d, _)| *d == Dest::Peer(p3)),
        "host must still send MatchStart to welcomed slow peer p3"
    );
}

#[test]
fn welcome_with_start_populates_links_and_late_refused_or_unwelcomed_ready_is_ignored() {
    let match_id = 0xBB01_0005u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let spec = PeerId(3);

    // 1. Host ignores Ready from a peer that never sent Hello.
    let mut host = Peer::<Counter>::host(
        setup(DelayPolicy::Fixed(2), 2, 4),
        match_id,
        p1,
        &[(p1, 1), (p2, 1)],
    )
    .unwrap();
    let fp = host.local_fingerprint().unwrap();
    let mut c2 = ReliableChannel::new();
    for raw in send_ctrl(
        &mut c2,
        p2,
        match_id,
        &ControlMessage::Ready {
            fingerprint: fp,
            rtt_ms: vec![(p1, 20)],
        },
        0,
    ) {
        host.receive(p2, &raw, 0);
    }
    host.update(0, 10, &mut |_| Vec::new());
    assert!(
        host.match_start().is_none(),
        "host must ignore Ready from a peer that was never welcomed"
    );

    // 2. Spectator joining with members=&[] receives Welcome { start: Some(ms) },
    //    populates links for p1 & p2, and ignores a subsequent late Refused!
    let roster = Roster::start(p1, &[(p1, 1), (p2, 1)]).unwrap();
    let ms = MatchStart {
        match_id,
        game: Counter::NAME.into(),
        config: json!(null),
        seed: 202,
        launch: None,
        roster: roster.clone(),
        input_delay: 2,
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: fp,
        protocol: PROTOCOL_VERSION,
    };
    let mut watcher = Peer::<Counter>::join(match_id, p1, spec, JoinRole::Spectate, &[]);
    let mut hc = ReliableChannel::new();
    for raw in send_ctrl(
        &mut hc,
        p1,
        match_id,
        &ControlMessage::Welcome {
            config: json!(null),
            seed: 202,
            launch: None,
            roster,
            start: Some(Box::new(ms)),
        },
        10,
    ) {
        watcher.receive(p1, &raw, 10);
    }
    assert!(watcher.match_start().is_some());
    assert_eq!(
        watcher.status().links.get(&p2).map(|l| l.role),
        Some(Role::Player),
        "Welcome with MatchStart must populate roster links"
    );
    // Late Refused after MatchStart must be ignored and must not end the match!
    for raw in send_ctrl(
        &mut hc,
        p1,
        match_id,
        &ControlMessage::Refused {
            reason: "stale refusal".into(),
        },
        20,
    ) {
        watcher.receive(p1, &raw, 20);
    }
    assert!(
        watcher.outcome().is_none(),
        "late Refused after MatchStart must be ignored"
    );
}

#[test]
fn waiting_for_triggers_after_30_stalled_ticks_at_120hz_alternating_zero_due() {
    let match_id = 0xBB01_0006u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let roster = Roster::start(p1, &[(p1, 1), (p2, 1)]).unwrap();
    let fp = fingerprint::<Counter>(json!(null), 5, None).unwrap();
    let ms = MatchStart {
        match_id,
        game: Counter::NAME.into(),
        config: json!(null),
        seed: 5,
        launch: None,
        roster,
        input_delay: 2,
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: fp,
        protocol: PROTOCOL_VERSION,
    };
    let s = Counter::init(&None, 5).unwrap();
    let mut peer = Peer::<Counter>::resumed(ms, p1, 0, s).unwrap();
    let mut sample = |_: &_| vec![SlotInput::default()];

    // Step at 120 Hz (8_333 us/frame) with p2 completely silent so due_ticks alternates 1 and 0!
    let mut now_us = 0u64;
    let mut saw_zero_due_while_waiting = false;
    for frame in 0..150u32 {
        now_us += 8_333;
        let now_ms = now_us / 1000;
        let due = u32::from(frame % 2 == 0);
        peer.update(due, now_ms, &mut sample);
        if due == 0 && peer.status().waiting_for == vec![p2] {
            saw_zero_due_while_waiting = true;
        }
    }
    assert_eq!(
        peer.status().waiting_for,
        vec![p2],
        "120 Hz alternating zero-due frames must not wipe stall_since_ms before 30 ticks"
    );
    assert!(peer.status().links[&p2].waiting);
    assert!(
        saw_zero_due_while_waiting,
        "waiting_for must remain set across zero-due frames while stalled"
    );
}

#[test]
fn three_peer_time_sync_does_not_falsely_slow_synchronized_lagging_peers() {
    let match_id = 0xBB01_0007u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let p3 = PeerId(3);
    let roster = Roster::start(p1, &[(p1, 1), (p2, 1), (p3, 1)]).unwrap();
    let fp = fingerprint::<Counter>(json!(null), 7, None).unwrap();
    let ms = MatchStart {
        match_id,
        game: Counter::NAME.into(),
        config: json!(null),
        seed: 7,
        launch: None,
        roster,
        input_delay: 2,
        prediction: 8,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: fp,
        protocol: PROTOCOL_VERSION,
    };
    let s = Counter::init(&None, 7).unwrap();
    let mut peer1 = Peer::<Counter>::resumed(ms.clone(), p1, 0, s.clone()).unwrap();
    let mut peer2 = Peer::<Counter>::resumed(ms.clone(), p2, 0, s.clone()).unwrap();
    let mut peer3 = Peer::<Counter>::resumed(ms, p3, 0, s).unwrap();

    // Advance all 3 peers together for 20 ticks, then push p1 5 ticks ahead of synchronized p2 & p3.
    let mut sample = |_: &_| vec![SlotInput::default()];
    let deliver =
        |now_ms: u64, p1: &mut Peer<Counter>, p2: &mut Peer<Counter>, p3: &mut Peer<Counter>| {
            let mut o1 = Vec::new();
            let mut o2 = Vec::new();
            let mut o3 = Vec::new();
            p1.drain(&mut o1);
            p2.drain(&mut o2);
            p3.drain(&mut o3);
            for (_, raw) in o1 {
                p2.receive(PeerId(1), &raw, now_ms);
                p3.receive(PeerId(1), &raw, now_ms);
            }
            for (_, raw) in o2 {
                p1.receive(PeerId(2), &raw, now_ms);
                p3.receive(PeerId(2), &raw, now_ms);
            }
            for (_, raw) in o3 {
                p1.receive(PeerId(3), &raw, now_ms);
                p2.receive(PeerId(3), &raw, now_ms);
            }
        };

    let mut now_ms = 0u64;
    for _ in 0..20 {
        now_ms += 17;
        peer1.update(1, now_ms, &mut sample);
        peer2.update(1, now_ms, &mut sample);
        peer3.update(1, now_ms, &mut sample);
        deliver(now_ms, &mut peer1, &mut peer2, &mut peer3);
    }
    // Give p1 a 5-tick head start while p2 and p3 stay synchronized.
    peer1.update(5, now_ms, &mut sample);
    deliver(now_ms, &mut peer1, &mut peer2, &mut peer3);

    let mut slowed1 = 0u32;
    let mut slowed2 = 0u32;
    let mut slowed3 = 0u32;
    for _ in 0..180 {
        now_ms += 17;
        if peer1.update(1, now_ms, &mut sample).slowed {
            slowed1 += 1;
        }
        if peer2.update(1, now_ms, &mut sample).slowed {
            slowed2 += 1;
        }
        if peer3.update(1, now_ms, &mut sample).slowed {
            slowed3 += 1;
        }
        deliver(now_ms, &mut peer1, &mut peer2, &mut peer3);
    }
    assert!(
        slowed1 >= 3,
        "leading peer p1 must slow down, got {slowed1}"
    );
    assert_eq!(
        slowed2, 0,
        "synchronized lagging peer p2 must not falsely slow down, got {slowed2}"
    );
    assert_eq!(
        slowed3, 0,
        "synchronized lagging peer p3 must not falsely slow down, got {slowed3}"
    );
}

#[test]
fn duplicate_ping_echo_stamp_does_not_flood_rtt_window() {
    let match_id = 0xBB01_0008u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let roster = Roster::start(p1, &[(p1, 1), (p2, 1)]).unwrap();
    let fp = fingerprint::<Counter>(json!(null), 8, None).unwrap();
    let ms = MatchStart {
        match_id,
        game: Counter::NAME.into(),
        config: json!(null),
        seed: 8,
        launch: None,
        roster,
        input_delay: 2,
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: fp,
        protocol: PROTOCOL_VERSION,
    };
    let s = Counter::init(&None, 8).unwrap();
    let mut peer = Peer::<Counter>::resumed(ms, p1, 0, s).unwrap();
    let mut sample = |_: &_| vec![SlotInput::default()];

    // Peer emits stamp #1 at t = 1000 ms.
    peer.update(1, 1000, &mut sample);
    let mut out = Vec::new();
    peer.drain(&mut out);
    let stamp1 = out
        .iter()
        .find_map(|(_, raw)| match decode_datagram(raw) {
            Ok((_, Datagram::Inputs(dg))) => Some(dg.ping_stamp),
            _ => None,
        })
        .expect("stamp1 emitted");

    // p2 echoes stamp1 16 times (with 20ms RTT).
    for i in 0..16u64 {
        let dg = InputsDatagram {
            roster_epoch: 0,
            current_tick: 1,
            ping_stamp: (i + 1) as u32,
            advantage: 0,
            acks: Vec::new(),
            echoes: vec![PingEcho {
                peer: p1,
                stamp: stamp1,
                age_ms: (i * 10) as u16,
            }],
            runs: Vec::new(),
        };
        let raw = encode_datagram(
            &Header {
                protocol: PROTOCOL_VERSION,
                kind: DatagramKind::Inputs,
                flags: 0,
                match_id_low: match_id as u32,
                sender: p2,
            },
            &Datagram::Inputs(dg),
        )
        .unwrap();
        peer.receive(p2, &raw, 1020 + i * 10);
    }

    // Peer emits stamp #2 at t = 1300 ms; p2 echoes stamp2 once with 100ms RTT at t = 1400 ms.
    peer.update(1, 1300, &mut sample);
    out.clear();
    peer.drain(&mut out);
    let stamp2 = out
        .iter()
        .find_map(|(_, raw)| match decode_datagram(raw) {
            Ok((_, Datagram::Inputs(dg))) => Some(dg.ping_stamp),
            _ => None,
        })
        .expect("stamp2 emitted");
    assert_ne!(stamp2, stamp1);

    let dg2 = InputsDatagram {
        roster_epoch: 0,
        current_tick: 2,
        ping_stamp: 99,
        advantage: 0,
        acks: Vec::new(),
        echoes: vec![PingEcho {
            peer: p1,
            stamp: stamp2,
            age_ms: 0,
        }],
        runs: Vec::new(),
    };
    let raw2 = encode_datagram(
        &Header {
            protocol: PROTOCOL_VERSION,
            kind: DatagramKind::Inputs,
            flags: 0,
            match_id_low: match_id as u32,
            sender: p2,
        },
        &Datagram::Inputs(dg2),
    )
    .unwrap();
    peer.receive(p2, &raw2, 1400);

    // If stamp1 was recorded only ONCE (20ms) and stamp2 once (100ms), median([20, 100]) == 60ms!
    // If stamp1 flooded all 16 slots, median([20 x 15, 100]) would still be 20ms!
    assert_eq!(
        peer.status().links[&p2].rtt_ms,
        Some(60),
        "duplicate echo of stamp1 must not flood RTT window"
    );
}
