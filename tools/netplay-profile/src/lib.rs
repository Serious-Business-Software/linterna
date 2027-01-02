#![forbid(unsafe_code)]

#[global_allocator]
static ALLOC: &stats_alloc::StatsAlloc<std::alloc::System> = &stats_alloc::INSTRUMENTED_SYSTEM;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=performance)]
    fn now() -> f64;
}
use game::Netplay;

use netplay::conformance::Counter;
use netplay::peer::{Dest, JoinRole, LinkCaps, Peer, RoomMember, STALL_WAITING_TICKS};
use netplay::sim::SimNet;
use netplay::start::{DEFAULT_CHECKSUM_EVERY, DelayPolicy, HostSetup};
use netplay::{Group, PeerId};
use serde_json::json;

fn setup(delay: u8, prediction: u8) -> HostSetup {
    let mut s = 0x1313_0001u64;
    HostSetup {
        config: json!(null),
        seed: 23,
        launch: None,
        delay: DelayPolicy::Fixed(delay),
        prediction,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Netplay::players(2, 4),
        random: Box::new(move || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
            s
        }),
    }
}

fn route_out(sim: &mut SimNet, from: PeerId, other: PeerId, out: &mut Vec<(Dest, Vec<u8>)>) {
    for (dest, raw) in out.drain(..) {
        match dest {
            Dest::Peer(to) => {
                sim.send(from, to, raw);
            }
            Dest::Group(Group::Players | Group::Members) => {
                sim.send(from, other, raw);
            }
            Dest::Group(Group::Spectators) => {}
        }
    }
}

fn sample() -> serde_json::Value {
    let match_id = 0x3300_0001u64;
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
    let mut sim = SimNet::new(33);
    sim.add_endpoint(p1);
    sim.add_endpoint(p2);
    let mut a = Peer::<Counter>::host(setup(2, 4), match_id, p1, &[(p1, 1), (p2, 1)]).unwrap();
    let mut b = Peer::<Counter>::join(match_id, p1, p2, JoinRole::Start, &members);
    let mut inbox = Vec::new();
    let mut out = Vec::new();

    // Finish handshake and run 20 ticks cleanly.
    let mut now_us: u64 = 0;
    let frame_us: u64 = 16_667;
    for _ in 0..200 {
        now_us += frame_us;
        sim.advance_to_us(now_us);
        let ms = sim.now_ms();
        for is_a in [true, false] {
            let (id, other) = if is_a { (p1, p2) } else { (p2, p1) };
            inbox.clear();
            sim.deliver(id, &mut inbox);
            let p = if is_a { &mut a } else { &mut b };
            for (from, raw) in inbox.drain(..) {
                p.receive(from, &raw, ms);
            }
            let due = u32::from(p.match_start().is_some());
            p.update(due, ms, &mut |_| Vec::new());
            p.drain(&mut out);
            route_out(&mut sim, id, other, &mut out);
        }
        if a.timeline().is_some_and(|tl| tl.current_tick() >= 20) {
            break;
        }
    }

    assert!(a.timeline().unwrap().current_tick() >= 20);
    // Stop delivering the remote peer's inputs, then wait for the indicator.
    let mut ms = now_us / 1000;
    for _ in 0..STALL_WAITING_TICKS + 10 {
        ms += 17;
        a.update(1, ms, &mut |_| Vec::new());
        a.drain(&mut out);
        out.clear();
    }
    assert_eq!(a.status().waiting_for, [p2]);
    let mut times = [0u64; 100];
    let start = ALLOC.stats();
    for t in &mut times {
        #[cfg(target_arch = "wasm32")]
        let timer = now();
        #[cfg(not(target_arch = "wasm32"))]
        let timer = std::time::Instant::now();
        for _ in 0..32 {
            ms += 1;
            assert!(a.update(1, ms, &mut |_| Vec::new()).stalled);
            a.drain(&mut out);
            out.clear();
        }
        #[cfg(target_arch = "wasm32")]
        {
            *t = ((now() - timer) * 1e6).round() as u64;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            *t = timer.elapsed().as_nanos() as u64;
        }
    }
    let stats = ALLOC.stats() - start;
    assert_eq!(a.status().waiting_for, [p2]);
    assert!(a.status().links[&p2].waiting);
    times.sort_unstable();
    let state = a.timeline().unwrap().current_tick();
    serde_json::json!({"median_ns":times[49],"p99_ns":times[98],"bytes":stats.bytes_allocated,"allocations":stats.allocations,"reallocations":stats.reallocations,"state":state})
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn measure() -> String {
    serde_json::json!({"stall":sample()}).to_string()
}
