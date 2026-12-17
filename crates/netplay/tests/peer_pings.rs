//! RN-11-5: pre-start Ping/Pong exchange, median RTT over last 16 samples, and joiner Ready emission.

use game::Netplay;
use netplay::PeerId;
use netplay::conformance::Counter;
use netplay::peer::{Dest, JoinRole, LinkCaps, Peer, RoomMember};
use netplay::sim::{LinkModel, SimNet};
use netplay::start::{DEFAULT_CHECKSUM_EVERY, DelayPolicy, HostSetup};
use serde_json::json;

fn setup(delay: DelayPolicy, prediction: u8) -> HostSetup {
    let mut s = 99u64;
    HostSetup {
        config: json!(null),
        seed: 7,
        launch: None,
        delay,
        prediction,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Netplay::players(2, 4),
        random: Box::new(move || {
            s = s.wrapping_add(13);
            s
        }),
    }
}

#[test]
fn prestart_pings_measure_median_rtt_and_trigger_ready_and_match_start() {
    let match_id = 0x5555_6666u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let mut sim = SimNet::new(42);
    sim.add_endpoint(p1);
    sim.add_endpoint(p2);
    sim.set_default_model(LinkModel {
        latency_ms: 40, // 80 ms RTT
        ..LinkModel::default()
    });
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
    let mut host = Peer::<Counter>::host(
        setup(DelayPolicy::Auto, 2),
        match_id,
        p1,
        &[(p1, 1), (p2, 1)],
    )
    .unwrap();
    let mut joiner = Peer::<Counter>::join(match_id, p1, p2, JoinRole::Start, &members);

    let mut inbox = Vec::new();
    let mut out = Vec::new();
    for ms in 0..3000u64 {
        sim.advance_to_us(ms * 1000);
        inbox.clear();
        sim.deliver(p1, &mut inbox);
        for (from, raw) in inbox.drain(..) {
            host.receive(from, &raw, ms);
        }
        host.update(0, ms, &mut |_| Vec::new());
        out.clear();
        host.drain(&mut out);
        for (dest, raw) in out.drain(..) {
            if let Dest::Peer(to) = dest {
                sim.send(p1, to, raw);
            }
        }

        inbox.clear();
        sim.deliver(p2, &mut inbox);
        for (from, raw) in inbox.drain(..) {
            joiner.receive(from, &raw, ms);
        }
        joiner.update(0, ms, &mut |_| Vec::new());
        out.clear();
        joiner.drain(&mut out);
        for (dest, raw) in out.drain(..) {
            if let Dest::Peer(to) = dest {
                sim.send(p2, to, raw);
            }
        }
        if host.match_start().is_some() && joiner.match_start().is_some() {
            break;
        }
    }

    assert_eq!(host.status().links[&p2].rtt_ms, Some(80));
    assert_eq!(joiner.status().links[&p1].rtt_ms, Some(80));
    let ms = host.match_start().expect("host reached MatchStart");
    assert_eq!(ms.input_delay, 2, "Auto delay for 80ms RTT and P=2 is 2");
    assert_eq!(joiner.match_start(), Some(ms));
}
